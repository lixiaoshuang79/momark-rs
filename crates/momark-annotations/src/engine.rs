//! 无界面标注数据引擎（对应 1.x `packages/muya/src/annotation/index.ts` 的纯数据部分）。
//!
//! 负责维护当前文档的标注集合、由选区/文档字节区间创建标注、全局备注、
//! 全量重定位、导出结构化列表、补拍 `origin` 快照、只读历史检视（`inspect`）
//! 与历史定位目标计算（`reveal_target`）。不包含 DOM 高亮、滚动与定时器逻辑。

use crate::anchor::{
    SelectionSnapshot, compute_line_numbers, extract_anchor, is_fragment_quote,
    order_annotations_by_document, ranges_contain_offset, ranges_contain_selection,
    relocate_annotation, selection_to_ranges,
};
use crate::doc_index::DocIndex;
use crate::markdown::MarkdownDoc;
use crate::quick_phrase::{QUICK_PHRASE_MAX_COUNT, normalize_phrase_list};
use crate::snapshot::{
    CaptureOptions, bridge_range, capture_snapshot, find_replacement_block, is_quote_removed,
};
use crate::store::now_millis;
use crate::types::{
    AnchorState, Annotation, AnnotationAnchor, AnnotationExportItem, AnnotationInspection,
    AnnotationRange, BlockPath, InspectMatch, PathSegment, RevealStatus, RevealTarget,
};
use crate::utf16::utf16_len;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};

static ID_SEQ: AtomicU64 = AtomicU64::new(1);

fn next_annotation_id() -> String {
    let ts = now_millis();
    let seq = ID_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("ann-{ts:x}-{seq}")
}

/// 纯数据版单条历史检视（只读：绝不改写传入的 `annotation`，对应 1.x `_inspectFresh` + `_inspectOne`）。
///
/// 全局备注返回 `None`。
pub fn inspect_annotation(
    doc: &MarkdownDoc,
    index: &DocIndex,
    annotation: &Annotation,
) -> Option<AnnotationInspection> {
    if annotation.is_global() {
        return None;
    }

    let subject = if annotation.archived {
        let mut probe = annotation.clone();
        relocate_annotation(&mut probe, doc, Some(index));
        probe
    } else {
        annotation.clone()
    };

    Some(inspect_one(doc, index, &subject))
}

fn inspect_one(
    doc: &MarkdownDoc,
    index: &DocIndex,
    annotation: &Annotation,
) -> AnnotationInspection {
    let id = annotation.id.clone();
    let anchor = &annotation.anchor;
    let single = anchor.ranges.len() <= 1 && !anchor.quote.contains('\n');
    let whole = single && anchor.quote.trim() == anchor.block_text.trim();

    if annotation.anchor_state != AnchorState::Orphaned {
        let now_ranges = refine_now_ranges(doc, annotation, whole);
        if let Some(snapshot) = capture_snapshot(doc, &now_ranges, CaptureOptions::default()) {
            return AnnotationInspection {
                id,
                inspect_match: InspectMatch::Located,
                snapshot: Some(snapshot),
                ranges: Some(now_ranges),
                block_path: None,
            };
        }
    }

    if let Some(ord) = find_replacement_block(doc, annotation, Some(index)) {
        let block = &doc.blocks()[ord];
        let bridged = if single && !whole {
            bridge_range(&block.text, &anchor.prefix, &anchor.suffix).filter(|&(s, e)| e > s)
        } else {
            None
        };
        let (start, end) = bridged.unwrap_or((0, utf16_len(&block.text)));
        let now_range = AnnotationRange {
            block_path: block.path.clone(),
            block_name: block.block_name.clone(),
            start,
            end,
        };
        let mark = whole || bridged.is_some();
        if let Some(snapshot) = capture_snapshot(
            doc,
            std::slice::from_ref(&now_range),
            CaptureOptions {
                mark,
                captured_at: None,
            },
        ) {
            if mark {
                return AnnotationInspection {
                    id,
                    inspect_match: InspectMatch::Located,
                    snapshot: Some(snapshot),
                    ranges: Some(vec![now_range]),
                    block_path: None,
                };
            }
            let inspect_match = if is_quote_removed(annotation, &block.text) {
                InspectMatch::Missing
            } else {
                InspectMatch::Block
            };
            return AnnotationInspection {
                id,
                inspect_match,
                snapshot: Some(snapshot),
                ranges: None,
                block_path: Some(block.path.clone()),
            };
        }
    }

    AnnotationInspection {
        id,
        inspect_match: InspectMatch::Missing,
        snapshot: None,
        ranges: None,
        block_path: None,
    }
}

/// 精修「现在」的展示区间（对应 1.x `_refineNowRanges`）：
/// 模糊匹配挪过的区间仅与原引文等长，整块标注取整块、局部标注用前后文夹取。
fn refine_now_ranges(
    doc: &MarkdownDoc,
    annotation: &Annotation,
    whole: bool,
) -> Vec<AnnotationRange> {
    let anchor = &annotation.anchor;
    if anchor.ranges.len() != 1 || annotation.current_text.as_deref() == Some(anchor.quote.as_str())
    {
        return anchor.ranges.clone();
    }

    let range = &anchor.ranges[0];
    let Some(block) = doc.block_by_path(&range.block_path) else {
        return anchor.ranges.clone();
    };

    if whole {
        return vec![AnnotationRange {
            block_path: range.block_path.clone(),
            block_name: range.block_name.clone(),
            start: 0,
            end: utf16_len(&block.text),
        }];
    }

    if let Some((bs, be)) = bridge_range(&block.text, &anchor.prefix, &anchor.suffix)
        && bs <= range.end
        && be >= range.start
    {
        return vec![AnnotationRange {
            block_path: range.block_path.clone(),
            block_name: range.block_name.clone(),
            start: bs,
            end: be,
        }];
    }

    anchor.ranges.clone()
}

/// 计算历史条目的定位目标（纯数据版，对应 1.x `reveal()` 的目标解析逻辑，不含 DOM 滚动与闪烁）。
pub fn reveal_target(doc: &MarkdownDoc, index: &DocIndex, annotation: &Annotation) -> RevealTarget {
    if annotation.is_global() {
        return RevealTarget {
            id: annotation.id.clone(),
            status: RevealStatus::Global,
            ranges: Vec::new(),
            block_path: None,
            inspection: None,
        };
    }

    let inspection = inspect_annotation(doc, index, annotation);
    let live = |path: &[PathSegment]| doc.block_by_path(path).is_some();

    if let Some(ref insp) = inspection {
        match insp.inspect_match {
            InspectMatch::Located => {
                if let Some(ref ranges) = insp.ranges
                    && !ranges.is_empty()
                    && ranges.iter().all(|r| live(&r.block_path))
                {
                    return RevealTarget {
                        id: annotation.id.clone(),
                        status: RevealStatus::Range,
                        block_path: Some(ranges[0].block_path.clone()),
                        ranges: ranges.clone(),
                        inspection,
                    };
                }
            }
            InspectMatch::Block => {
                if let Some(ref path) = insp.block_path
                    && live(path)
                {
                    return RevealTarget {
                        id: annotation.id.clone(),
                        status: RevealStatus::Block,
                        ranges: Vec::new(),
                        block_path: Some(path.clone()),
                        inspection,
                    };
                }
            }
            InspectMatch::Missing => {
                if let Some(ref path) = insp.block_path
                    && live(path)
                {
                    return RevealTarget {
                        id: annotation.id.clone(),
                        status: RevealStatus::Context,
                        ranges: Vec::new(),
                        block_path: Some(path.clone()),
                        inspection,
                    };
                }
            }
        }
    }

    if let Some(near) = near_path(doc, index, annotation) {
        return RevealTarget {
            id: annotation.id.clone(),
            status: RevealStatus::Near,
            ranges: Vec::new(),
            block_path: Some(near),
            inspection,
        };
    }

    RevealTarget {
        id: annotation.id.clone(),
        status: RevealStatus::None,
        ranges: Vec::new(),
        block_path: None,
        inspection,
    }
}

/// 原文连同所在段落都没了：按前后邻接块文本找回原位置附近（对应 1.x `_nearPath`）。
fn near_path(doc: &MarkdownDoc, index: &DocIndex, annotation: &Annotation) -> Option<BlockPath> {
    let before_probe = &annotation.anchor.before_block_text;
    let after_probe = &annotation.anchor.after_block_text;
    if before_probe.is_empty() && after_probe.is_empty() {
        return None;
    }

    let starts_with = |text: Option<&str>, probe: &str| -> bool {
        !probe.is_empty() && text.is_some_and(|t| t.starts_with(probe))
    };

    let entries: Vec<usize> = doc
        .blocks()
        .iter()
        .filter(|b| b.block_name != "language-input")
        .map(|b| b.ordinal)
        .collect();

    let befores: Vec<usize> = if before_probe.is_empty() {
        Vec::new()
    } else {
        entries
            .iter()
            .copied()
            .filter(|&ord| starts_with(Some(doc.blocks()[ord].text.as_str()), before_probe))
            .collect()
    };
    let afters: Vec<usize> = if after_probe.is_empty() {
        Vec::new()
    } else {
        entries
            .iter()
            .copied()
            .filter(|&ord| starts_with(Some(doc.blocks()[ord].text.as_str()), after_probe))
            .collect()
    };

    for &ord in &befores {
        let (_, next) = index.neighbors(ord);
        let matched = if after_probe.is_empty() {
            next.is_none()
        } else {
            starts_with(next, after_probe)
        };
        if matched {
            return Some(doc.blocks()[ord].path.clone());
        }
    }

    for &ord in &afters {
        let (prev, _) = index.neighbors(ord);
        if before_probe.is_empty() && prev.is_none() {
            return Some(doc.blocks()[ord].path.clone());
        }
    }

    if befores.len() == 1 {
        return Some(doc.blocks()[befores[0]].path.clone());
    }
    if afters.len() == 1 {
        return Some(doc.blocks()[afters[0]].path.clone());
    }

    None
}

/// 纯数据版标注引擎（对应 1.x `AnnotationModule` 的无 UI 状态机）。
#[derive(Debug, Clone)]
pub struct AnnotationEngine {
    doc: MarkdownDoc,
    annotations: Vec<Annotation>,
    quick_phrases: Vec<String>,
    active_id: Option<String>,
}

impl AnnotationEngine {
    /// 以给定的 Markdown 原文初始化标注引擎。
    pub fn new(markdown: &str) -> Self {
        Self {
            doc: MarkdownDoc::parse(markdown),
            annotations: Vec::new(),
            quick_phrases: Vec::new(),
            active_id: None,
        }
    }

    /// 返回当前解析后的 Markdown 文档视图。
    pub fn doc(&self) -> &MarkdownDoc {
        &self.doc
    }

    /// 返回原始标注列表（内部存储顺序）。
    pub fn raw_annotations(&self) -> &[Annotation] {
        &self.annotations
    }

    /// 返回可变标注列表（供调用方设置归档 / 复制轮次等业务字段）。
    pub fn annotations_mut(&mut self) -> &mut [Annotation] {
        &mut self.annotations
    }

    /// 按 id 查找单条标注。
    pub fn get(&self, id: &str) -> Option<&Annotation> {
        self.annotations.iter().find(|a| a.id == id)
    }

    /// 按 id 获取单条标注的可变引用。
    pub fn get_mut(&mut self, id: &str) -> Option<&mut Annotation> {
        self.annotations.iter_mut().find(|a| a.id == id)
    }

    /// 当前激活条目 id。
    pub fn active_id(&self) -> Option<&str> {
        self.active_id.as_deref()
    }

    /// 设置当前激活条目 id。
    pub fn set_active(&mut self, id: Option<String>) {
        self.active_id = id;
    }

    /// 返回常用语列表。
    pub fn quick_phrases(&self) -> &[String] {
        &self.quick_phrases
    }

    /// 整表替换常用语（自动规范化、去重与截断），返回内容是否发生变化。
    pub fn set_quick_phrases<S: AsRef<str>>(&mut self, list: &[S]) -> bool {
        let next = normalize_phrase_list(list, QUICK_PHRASE_MAX_COUNT);
        if next == self.quick_phrases {
            return false;
        }
        self.quick_phrases = next;
        true
    }

    /// 更新 Markdown 原文并重新解析文档（不自动重定位；调用 [`Self::relocate`] 触发重定位）。
    pub fn replace_content(&mut self, markdown: &str) {
        self.doc = MarkdownDoc::parse(markdown);
    }

    /// 整表替换标注并执行一次全量重定位（对应 1.x `setAnnotations`）。
    pub fn set_annotations(&mut self, list: Vec<Annotation>) {
        self.annotations = list;
        self.active_id = None;
        self.relocate();
    }

    /// 按文档顺序返回全表副本（含已归档条目，失效条目排最后，对应 1.x `list()`）。
    pub fn list(&self) -> Vec<Annotation> {
        order_annotations_by_document(&self.annotations, &self.doc)
    }

    /// 新增一条全局备注（备注 trim 后为空返回 `None`，对应 1.x `addGlobal`）。
    pub fn add_global(&mut self, note: &str) -> Option<&Annotation> {
        let text = note.trim();
        if text.is_empty() {
            return None;
        }
        let now = now_millis();
        let annotation = Annotation {
            id: next_annotation_id(),
            anchor: AnnotationAnchor::empty(),
            note: text.to_string(),
            global: Some(true),
            copied: false,
            round: None,
            sent_quote: None,
            sent_index: None,
            origin: None,
            archived: false,
            archived_at: None,
            anchor_state: AnchorState::Anchored,
            current_text: None,
            content_changed: None,
            created_at: now,
            updated_at: now,
            extra: BTreeMap::new(),
        };
        self.annotations.push(annotation);
        self.annotations.last()
    }

    /// 由选区快照新建一条标注（对应 1.x `addFromSnapshot`）。
    ///
    /// 备注为空、选区为空或块解析失败时返回 `None`。新建时自动采集 `origin` 样式快照。
    pub fn add_from_selection(
        &mut self,
        snapshot: &SelectionSnapshot,
        note: &str,
    ) -> Option<&Annotation> {
        let text = note.trim();
        if text.is_empty() {
            return None;
        }
        let ranges = selection_to_ranges(&self.doc, snapshot);
        if ranges.is_empty() {
            return None;
        }
        let anchor = extract_anchor(&self.doc, &ranges)?;
        let now = now_millis();
        let origin = capture_snapshot(
            &self.doc,
            &anchor.ranges,
            CaptureOptions {
                mark: true,
                captured_at: Some(now),
            },
        );
        let current_text = anchor.quote.clone();
        let annotation = Annotation {
            id: next_annotation_id(),
            anchor,
            note: text.to_string(),
            global: None,
            copied: false,
            round: None,
            sent_quote: None,
            sent_index: None,
            origin,
            archived: false,
            archived_at: None,
            anchor_state: AnchorState::Anchored,
            current_text: Some(current_text),
            content_changed: None,
            created_at: now,
            updated_at: now,
            extra: BTreeMap::new(),
        };
        self.annotations.push(annotation);
        self.annotations.last()
    }

    /// 由原始 Markdown 的 UTF-8 字节区间新建一条标注（面向纯 Rust 编辑器的便捷入口）。
    pub fn add_from_byte_range(
        &mut self,
        byte_start: usize,
        byte_end: usize,
        note: &str,
    ) -> Option<&Annotation> {
        let text = note.trim();
        if text.is_empty() {
            return None;
        }
        let ranges = self.doc.byte_range_to_ranges(byte_start, byte_end);
        if ranges.is_empty() {
            return None;
        }
        let anchor = extract_anchor(&self.doc, &ranges)?;
        let now = now_millis();
        let origin = capture_snapshot(
            &self.doc,
            &anchor.ranges,
            CaptureOptions {
                mark: true,
                captured_at: Some(now),
            },
        );
        let current_text = anchor.quote.clone();
        let annotation = Annotation {
            id: next_annotation_id(),
            anchor,
            note: text.to_string(),
            global: None,
            copied: false,
            round: None,
            sent_quote: None,
            sent_index: None,
            origin,
            archived: false,
            archived_at: None,
            anchor_state: AnchorState::Anchored,
            current_text: Some(current_text),
            content_changed: None,
            created_at: now,
            updated_at: now,
            extra: BTreeMap::new(),
        };
        self.annotations.push(annotation);
        self.annotations.last()
    }

    /// 编辑备注（对应 1.x `updateNote`）：条目不存在或 trim 后为空返回 `false`，
    /// 内容与现值相同视为成功返回 `true`。
    pub fn update_note(&mut self, id: &str, note: &str) -> bool {
        let text = note.trim();
        if text.is_empty() {
            return false;
        }
        let Some(ann) = self.annotations.iter_mut().find(|a| a.id == id) else {
            return false;
        };
        if ann.note == text {
            return true;
        }
        ann.note = text.to_string();
        ann.updated_at = now_millis();
        true
    }

    /// 删除条目（对应 1.x `remove`）。
    pub fn remove(&mut self, id: &str) -> bool {
        let Some(pos) = self.annotations.iter().position(|a| a.id == id) else {
            return false;
        };
        if self.active_id.as_deref() == Some(id) {
            self.active_id = None;
        }
        self.annotations.remove(pos);
        true
    }

    /// 原始 Markdown 字节区间 `[start, end)` 完全落在某条未归档、未失效的标注内时返回它的 id
    /// （对应 1.x `findAtSnapshot` 的非折叠分支：卡片据此进入「标注 · 编辑」态）。
    pub fn find_at_byte_range(&self, start: usize, end: usize) -> Option<String> {
        let selection = self.doc.byte_range_to_ranges(start, end);
        if selection.is_empty() {
            return None;
        }
        self.annotations.iter().find_map(|ann| {
            (!ann.archived
                && ann.anchor_state != AnchorState::Orphaned
                && ranges_contain_selection(&ann.anchor.ranges, &selection))
            .then(|| ann.id.clone())
        })
    }

    /// 选区或折叠光标命中已有未归档且未失效的标注（对应 1.x `findAtSnapshot`），
    /// 命中时自动置为激活条目并返回其 id。
    pub fn find_at_selection(&mut self, snapshot: &SelectionSnapshot) -> Option<&Annotation> {
        let selection = selection_to_ranges(&self.doc, snapshot);
        let found_id = if selection.is_empty() {
            // 折叠光标退化分支
            self.annotations.iter().find_map(|ann| {
                if ann.archived || ann.anchor_state == AnchorState::Orphaned {
                    return None;
                }
                if ranges_contain_offset(
                    &ann.anchor.ranges,
                    &snapshot.anchor.block_path,
                    snapshot.anchor.offset,
                ) {
                    Some(ann.id.clone())
                } else {
                    None
                }
            })
        } else {
            self.annotations.iter().find_map(|ann| {
                if ann.archived || ann.anchor_state == AnchorState::Orphaned {
                    return None;
                }
                if ranges_contain_selection(&ann.anchor.ranges, &selection) {
                    Some(ann.id.clone())
                } else {
                    None
                }
            })
        }?;

        self.active_id = Some(found_id.clone());
        self.get(&found_id)
    }

    /// 全量重定位（跳过全局备注，对应 1.x `relocate()`），返回是否有条目状态发生变化。
    pub fn relocate(&mut self) -> bool {
        let index = DocIndex::new(&self.doc);
        let mut changed = false;
        for ann in &mut self.annotations {
            if ann.is_global() {
                continue;
            }
            let before = (
                ann.anchor_state,
                ann.current_text.clone(),
                ann.content_changed,
                ann.anchor.ranges.clone(),
            );
            relocate_annotation(ann, &self.doc, Some(&index));
            if (
                ann.anchor_state,
                ann.current_text.clone(),
                ann.content_changed,
                ann.anchor.ranges.clone(),
            ) != before
            {
                changed = true;
            }
        }
        changed
    }

    /// 导出结构化数据（对应 1.x `getExport`）。
    ///
    /// `ids` 为 `None` 时导出所有未归档条目；按文档顺序排列，失效条目排最后，`index` 从 1 起。
    pub fn get_export(&self, ids: Option<&[&str]>) -> Vec<AnnotationExportItem> {
        let pool: Vec<Annotation> = match ids {
            Some(list) if !list.is_empty() => {
                list.iter().filter_map(|id| self.get(id).cloned()).collect()
            }
            _ => self
                .annotations
                .iter()
                .filter(|a| !a.archived)
                .cloned()
                .collect(),
        };

        let ordered = order_annotations_by_document(&pool, &self.doc);
        let lines = compute_line_numbers(&ordered, &self.doc);

        ordered
            .into_iter()
            .enumerate()
            .map(|(i, ann)| {
                let line = lines.get(&ann.id);
                let fragment = is_fragment_quote(&ann);
                let orphaned = ann.anchor_state == AnchorState::Orphaned;
                let global = ann.is_global();
                AnnotationExportItem {
                    id: ann.id,
                    index: i + 1,
                    heading_path: ann.anchor.heading_path,
                    line_start: line.map(|l| l.start),
                    line_end: line.map(|l| l.end),
                    quote: ann.anchor.quote,
                    block_text: ann.anchor.block_text,
                    note: ann.note,
                    orphaned,
                    fragment,
                    global,
                }
            })
            .collect()
    }

    /// 给尚无 `origin` 的旧条目补拍快照（仅原样命中时补拍，对应 1.x `ensureOrigins`）。
    pub fn ensure_origins(&mut self, ids: &[&str]) -> usize {
        let mut count = 0usize;
        for &id in ids {
            let Some(ann) = self.annotations.iter_mut().find(|a| a.id == id) else {
                continue;
            };
            if ann.origin.is_some() || ann.is_global() {
                continue;
            }
            if ann.anchor_state == AnchorState::Orphaned
                || ann.current_text.as_deref() != Some(ann.anchor.quote.as_str())
            {
                continue;
            }
            if let Some(origin) =
                capture_snapshot(&self.doc, &ann.anchor.ranges, CaptureOptions::default())
            {
                ann.origin = Some(origin);
                count += 1;
            }
        }
        count
    }

    /// 只读历史检视（对应 1.x `inspect`）：`ids` 为 `None` 时检视所有已归档条目；
    /// 全局备注不在返回结果中，且绝不改写条目的原始锚点。
    pub fn inspect(&self, ids: Option<&[&str]>) -> Vec<AnnotationInspection> {
        let pool: Vec<&Annotation> = match ids {
            Some(list) if !list.is_empty() => list.iter().filter_map(|id| self.get(id)).collect(),
            _ => self.annotations.iter().filter(|a| a.archived).collect(),
        };

        let index = DocIndex::new(&self.doc);
        pool.into_iter()
            .filter_map(|ann| inspect_annotation(&self.doc, &index, ann))
            .collect()
    }

    /// 计算单条标注的定位目标（对应 1.x `reveal` 的纯数据部分）。
    pub fn reveal_target(&self, id: &str) -> RevealTarget {
        let Some(ann) = self.get(id) else {
            return RevealTarget {
                id: id.to_string(),
                status: RevealStatus::None,
                ranges: Vec::new(),
                block_path: None,
                inspection: None,
            };
        };
        let index = DocIndex::new(&self.doc);
        reveal_target(&self.doc, &index, ann)
    }
}
