//! 标注落盘存储（对应 1.x `packages/desktop/src/main/annotationStore/index.ts`）。
//!
//! 路径规则：`userData/annotations/<sha1(绝对路径)>.json`，一个文档一个文件。
//! 提供原子落盘（同目录临时文件 → `sync_all` → `rename`）、条目级合并
//! (`merge_annotations`)、路径迁移并集合并 (`merge_union`)、版本迁移
//! (`migrate_annotation_document`) 与历史容量修剪 (`prune_annotations`)。

use crate::sha1::sha1_hex;
use crate::types::{Annotation, AnnotationDocument, AnnotationSavePayload};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// 落盘结构版本：v2（1.7.2 及以前）、v3（1.7.3+，新增 `origin` 与 `sentIndex`）。
pub const ANNOTATION_FILE_VERSION: u32 = 3;
/// 历史（已归档）保留的轮数上限。
pub const MAX_HISTORY_ROUNDS: usize = 20;
/// 历史（已归档）保留的条目数上限。
pub const MAX_HISTORY_ENTRIES: usize = 500;

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// 标注落盘存储错误。
#[derive(Debug)]
pub enum StoreError {
    /// 文件系统 I/O 错误。
    Io(std::io::Error),
    /// JSON 序列化错误。
    Json(serde_json::Error),
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(err) => write!(f, "标注存储 I/O 错误: {err}"),
            Self::Json(err) => write!(f, "标注 JSON 序列化错误: {err}"),
        }
    }
}

impl std::error::Error for StoreError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            Self::Json(err) => Some(err),
        }
    }
}

impl From<std::io::Error> for StoreError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err)
    }
}

impl From<serde_json::Error> for StoreError {
    fn from(err: serde_json::Error) -> Self {
        Self::Json(err)
    }
}

/// 获取当前 Unix 毫秒时间戳。
pub(crate) fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// 空文档结构（文件不存在 / 空路径 / 解析失败时的统一返回）。
pub fn empty_document(pathname: &str) -> AnnotationDocument {
    AnnotationDocument {
        version: ANNOTATION_FILE_VERSION,
        pathname: pathname.to_string(),
        doc_hash: None,
        round: 0,
        updated_at: None,
        annotations: Vec::new(),
        extra: BTreeMap::new(),
    }
}

/// 文档 key：`sha1(绝对路径)`（40 位小写十六进制）。
///
/// 空路径或纯空白路径（未保存文档）返回 `None`。
pub fn doc_key(pathname: &str) -> Option<String> {
    if pathname.trim().is_empty() {
        return None;
    }
    Some(sha1_hex(pathname.as_bytes()))
}

/// 合并单条记录：以 `incoming` 为基准，保留 `disk` 中有而 `incoming` 为 `None` 的可选字段。
fn merge_entry(previous: &Annotation, incoming: &Annotation) -> Annotation {
    let mut merged = incoming.clone();

    if merged.global.is_none() {
        merged.global = previous.global;
    }
    if merged.round.is_none() {
        merged.round = previous.round;
    }
    if merged.sent_quote.is_none() {
        merged.sent_quote = previous.sent_quote.clone();
    }
    if merged.sent_index.is_none() {
        merged.sent_index = previous.sent_index;
    }
    if merged.origin.is_none() {
        merged.origin = previous.origin.clone();
    }
    if merged.archived_at.is_none() {
        merged.archived_at = previous.archived_at;
    }
    if merged.current_text.is_none() {
        merged.current_text = previous.current_text.clone();
    }
    if merged.content_changed.is_none() {
        merged.content_changed = previous.content_changed;
    }
    if merged.anchor.block_text_tail.is_none() {
        merged.anchor.block_text_tail = previous.anchor.block_text_tail.clone();
    }

    // 保留磁盘上存在而 incoming 中缺失的未知扩展字段
    for (k, v) in &previous.extra {
        merged.extra.entry(k.clone()).or_insert_with(|| v.clone());
    }

    merged
}

/// 条目级合并（普通保存）：以传入条目为准（删除必须生效），磁盘上的同 id 条目
/// 仅补齐传入版本中为 `None`（对应 JS `undefined`）的可选字段。
pub fn merge_annotations(disk: &[Annotation], incoming: &[Annotation]) -> Vec<Annotation> {
    let mut disk_by_id: HashMap<&str, &Annotation> = HashMap::with_capacity(disk.len());
    for entry in disk {
        disk_by_id.insert(entry.id.as_str(), entry);
    }

    incoming
        .iter()
        .map(|entry| match disk_by_id.get(entry.id.as_str()) {
            Some(previous) => merge_entry(previous, entry),
            None => entry.clone(),
        })
        .collect()
}

/// 并集合并（**仅用于路径迁移**）：目标原有条目保留在前，源条目追加在后；
/// 同 id 冲突取 `updated_at` 严格更新的那份（相等时保留目标原对象）。
pub fn merge_union(source: &[Annotation], target: &[Annotation]) -> Vec<Annotation> {
    let mut by_id: HashMap<String, Annotation> =
        HashMap::with_capacity(source.len() + target.len());
    let mut order: Vec<String> = Vec::with_capacity(source.len() + target.len());

    let mut put = |entry: &Annotation| {
        if let Some(existing) = by_id.get_mut(&entry.id) {
            if entry.updated_at > existing.updated_at {
                *existing = entry.clone();
            }
        } else {
            order.push(entry.id.clone());
            by_id.insert(entry.id.clone(), entry.clone());
        }
    };

    for entry in target {
        put(entry);
    }
    for entry in source {
        put(entry);
    }

    order
        .into_iter()
        .filter_map(|id| by_id.remove(&id))
        .collect()
}

/// 快照的最小形状校验（与 1.x `isSnapshotLike` 逐项一致）。
fn is_snapshot_like(value: &Value) -> bool {
    let Some(obj) = value.as_object() else {
        return false;
    };
    obj.get("markdown").is_some_and(Value::is_string)
        && obj.get("kind").is_some_and(Value::is_string)
        && obj.get("markStart").is_some_and(Value::is_number)
        && obj.get("markEnd").is_some_and(Value::is_number)
        && obj.get("text").is_some_and(Value::is_string)
        && obj.get("plain").is_some_and(Value::is_string)
        && obj.get("trail").is_some_and(Value::is_array)
}

/// 判断 JSON 值是否为正整数（`> 0`）。
fn is_positive_integer(value: &Value) -> bool {
    if let Some(u) = value.as_u64() {
        return u > 0;
    }
    if let Some(i) = value.as_i64() {
        return i > 0;
    }
    if let Some(f) = value.as_f64() {
        return f.is_finite() && f > 0.0 && f.fract() == 0.0;
    }
    false
}

/// 从 JSON 值中容错读取 `u32` 轮次（缺省 / 非法 / 负数 → 0）。
fn parse_round(value: Option<&Value>) -> u32 {
    let Some(v) = value else {
        return 0;
    };
    if let Some(u) = v.as_u64() {
        return u32::try_from(u).unwrap_or(u32::MAX);
    }
    if let Some(f) = v.as_f64()
        && f.is_finite()
        && f >= 0.0
    {
        return f as u32;
    }
    0
}

/// 从 JSON 值中容错读取 `u64` 时间戳。
fn parse_u64_opt(value: Option<&Value>) -> Option<u64> {
    let v = value?;
    if let Some(u) = v.as_u64() {
        return Some(u);
    }
    if let Some(f) = v.as_f64()
        && f.is_finite()
        && f >= 0.0
    {
        return Some(f as u64);
    }
    None
}

/// 清理单条原始 JSON 标注对象中的脏辅助字段（坏 `origin` / 非正整数 `sentIndex`）。
fn sanitize_raw_annotation(raw: &Value) -> Option<Annotation> {
    let obj = raw.as_object()?;
    let mut cleaned: Map<String, Value> = obj.clone();

    if let Some(origin) = cleaned.get("origin")
        && !is_snapshot_like(origin)
    {
        cleaned.remove("origin");
    }
    if let Some(sent_index) = cleaned.get("sentIndex")
        && !is_positive_integer(sent_index)
    {
        cleaned.remove("sentIndex");
    }

    serde_json::from_value(Value::Object(cleaned)).ok()
}

/// 读盘后的版本迁移（纯函数，对应 1.x `migrateAnnotationDocument`）。
///
/// - 只要 `raw` 是 JSON 对象且 `annotations` 是数组，即可成功读取；
/// - 兼容 v2、v3 及不认识的更高版本（如 v4、v99），输出 `version` 统一抬升为
///   [`ANNOTATION_FILE_VERSION`]（3），旧条目字段保持原样；
/// - 自动摘除损坏的 `origin` 快照与非正整数的 `sentIndex`，避免脏辅助字段阻塞整份文档加载。
pub fn migrate_annotation_document(raw: &Value, pathname: &str) -> Option<AnnotationDocument> {
    let obj = raw.as_object()?;
    let raw_annotations = obj.get("annotations")?.as_array()?;

    let mut annotations = Vec::with_capacity(raw_annotations.len());
    for entry in raw_annotations {
        if let Some(ann) = sanitize_raw_annotation(entry) {
            annotations.push(ann);
        }
    }

    let doc_hash = obj
        .get("docHash")
        .and_then(Value::as_str)
        .map(ToString::to_string);
    let round = parse_round(obj.get("round"));
    let updated_at = parse_u64_opt(obj.get("updatedAt"));

    let mut extra = BTreeMap::new();
    for (k, v) in obj {
        if !matches!(
            k.as_str(),
            "version" | "pathname" | "docHash" | "round" | "updatedAt" | "annotations"
        ) {
            extra.insert(k.clone(), v.clone());
        }
    }

    Some(AnnotationDocument {
        version: ANNOTATION_FILE_VERSION,
        pathname: pathname.to_string(),
        doc_hash,
        round,
        updated_at,
        annotations,
        extra,
    })
}

/// 历史容量修剪：仅修剪**已归档**条目（当前未归档列表永不丢弃）。
///
/// 1. 先按 `round`（缺失视为 0）分组，轮数超过 `max_rounds` 时丢弃轮次最小的组；
/// 2. 再按条数，超过 `max_entries` 时按 `archived_at` 降序保留最新的 `max_entries` 条
///    （缺失视为 0，最先丢弃）。
pub fn prune_annotations(
    annotations: &[Annotation],
    max_rounds: usize,
    max_entries: usize,
) -> Vec<Annotation> {
    let mut live: Vec<Annotation> = Vec::new();
    let mut archived: Vec<Annotation> = Vec::new();

    for entry in annotations {
        if entry.archived {
            archived.push(entry.clone());
        } else {
            live.push(entry.clone());
        }
    }

    if archived.is_empty() {
        return live;
    }

    let round_of = |entry: &Annotation| entry.round.unwrap_or(0);
    let archived_at_of = |entry: &Annotation| entry.archived_at.unwrap_or(0);

    let rounds: Vec<u32> = archived
        .iter()
        .map(round_of)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();

    if rounds.len() > max_rounds {
        let keep_from = rounds.len() - max_rounds;
        let kept: BTreeSet<u32> = rounds[keep_from..].iter().copied().collect();
        archived.retain(|entry| kept.contains(&round_of(entry)));
    }

    if archived.len() > max_entries {
        archived.sort_by_key(|a| std::cmp::Reverse(archived_at_of(a)));
        archived.truncate(max_entries);
    }

    live.extend(archived);
    live
}

/// 原子写文件：先写同目录临时文件并 `sync_all`，再 `rename` 覆盖目标。
fn write_file_atomic(target: &Path, bytes: &[u8]) -> Result<(), StoreError> {
    let parent = target.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;

    let pid = std::process::id();
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let file_name = target
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("annotation");
    let tmp_path = parent.join(format!(".{file_name}.{pid}.{seq}.tmp"));

    let write_result = (|| -> Result<(), StoreError> {
        let mut file = File::create(&tmp_path)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        Ok(())
    })();

    if let Err(err) = write_result {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }

    if let Err(err) = fs::rename(&tmp_path, target) {
        let _ = fs::remove_file(&tmp_path);
        return Err(StoreError::Io(err));
    }

    Ok(())
}

/// 标注文件落盘库（对应 1.x `AnnotationStore`）。
#[derive(Debug, Clone)]
pub struct AnnotationStore {
    root_dir: PathBuf,
}

impl AnnotationStore {
    /// 创建并初始化存储目录（不存在时自动递归创建）。
    ///
    /// # Errors
    /// 当存储目录创建失败时返回 [`StoreError::Io`]。
    pub fn new(root_dir: impl Into<PathBuf>) -> Result<Self, StoreError> {
        let root_dir = root_dir.into();
        fs::create_dir_all(&root_dir)?;
        Ok(Self { root_dir })
    }

    /// 返回标注存储根目录路径。
    pub fn root_dir(&self) -> &Path {
        &self.root_dir
    }

    /// 绝对路径 → 标注文件完整路径（空路径返回 `None`）。
    pub fn file_for_path(&self, pathname: &str) -> Option<PathBuf> {
        let key = doc_key(pathname)?;
        Some(self.root_dir.join(format!("{key}.json")))
    }

    /// 读取一个文档的标注。
    ///
    /// 文件不存在、空文件、JSON 损坏或缺少 `annotations` 数组时返回空文档结构
    /// （标注为辅助数据，不阻塞文档打开）。
    pub fn load(&self, pathname: &str) -> AnnotationDocument {
        let Some(file_path) = self.file_for_path(pathname) else {
            return empty_document(pathname);
        };
        if !file_path.exists() {
            return empty_document(pathname);
        }
        let Ok(content) = fs::read_to_string(&file_path) else {
            return empty_document(pathname);
        };
        if content.trim().is_empty() {
            return empty_document(pathname);
        }
        let Ok(parsed) = serde_json::from_str::<Value>(&content) else {
            return empty_document(pathname);
        };
        migrate_annotation_document(&parsed, pathname).unwrap_or_else(|| empty_document(pathname))
    }

    /// 原子落盘一份文档的标注（空路径表示未保存文档，直接跳过并返回 `Ok(())`）。
    ///
    /// 写入前会先读盘做条目级合并（[`merge_annotations`]）和历史容量修剪
    /// （[`prune_annotations`]）。
    ///
    /// # Errors
    /// 当 JSON 序列化或原子写盘失败时返回 [`StoreError`]。
    pub fn save(&self, payload: &AnnotationSavePayload) -> Result<(), StoreError> {
        let Some(file_path) = self.file_for_path(&payload.pathname) else {
            return Ok(());
        };

        let disk = self.load(&payload.pathname);
        let merged = merge_annotations(&disk.annotations, &payload.annotations);
        let document = AnnotationDocument {
            version: ANNOTATION_FILE_VERSION,
            pathname: payload.pathname.clone(),
            doc_hash: payload.doc_hash.clone(),
            round: payload.round,
            updated_at: Some(now_millis()),
            annotations: prune_annotations(&merged, MAX_HISTORY_ROUNDS, MAX_HISTORY_ENTRIES),
            extra: disk.extra,
        };

        let json = serde_json::to_vec(&document)?;
        write_file_atomic(&file_path, &json)
    }

    /// 改名 / 另存为：把旧路径的标注迁移到新路径的 key 下，同时改写 `pathname`。
    ///
    /// - 源文件不存在或 `from == to` 时幂等返回 `Ok(())`；
    /// - 目标路径已有标注时做**并集合并**（[`merge_union`]），轮次取两者较大值；
    /// - 原子写盘成功后删除旧文件。
    ///
    /// # Errors
    /// 当写目标文件或删除源文件失败时返回 [`StoreError`]。
    pub fn migrate_path(&self, from: &str, to: &str) -> Result<(), StoreError> {
        let (Some(from_path), Some(to_path)) = (self.file_for_path(from), self.file_for_path(to))
        else {
            return Ok(());
        };
        if from == to || from_path == to_path || !from_path.exists() {
            return Ok(());
        }

        let source = self.load(from);
        let target = if to_path.exists() {
            self.load(to)
        } else {
            empty_document(to)
        };

        let mut extra = source.extra;
        for (k, v) in target.extra {
            extra.insert(k, v);
        }

        let document = AnnotationDocument {
            version: ANNOTATION_FILE_VERSION,
            pathname: to.to_string(),
            doc_hash: target.doc_hash.or(source.doc_hash),
            round: source.round.max(target.round),
            updated_at: Some(now_millis()),
            annotations: prune_annotations(
                &merge_union(&source.annotations, &target.annotations),
                MAX_HISTORY_ROUNDS,
                MAX_HISTORY_ENTRIES,
            ),
            extra,
        };

        let json = serde_json::to_vec(&document)?;
        write_file_atomic(&to_path, &json)?;
        fs::remove_file(&from_path)?;
        Ok(())
    }
}
