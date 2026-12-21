//! 标注数据模型：与墨记 1.x (`packages/muya/src/annotation/types.ts` 与
//! `packages/desktop/src/shared/types/ipc.ts`) 的 JSON 结构完全兼容。
//!
//! 为保证与 1.x 及未来版本文件的无损往返，关键结构体通过 `#[serde(flatten)]`
//! 保留不认识的扩展字段。

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// 块路径的一段：与 1.x Muya `TBlockPath = (string | number)[]` 对应。
///
/// 例如 `[0, "text"]` 或 `[3, "children", 1, "children", 0, "text"]`。
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(untagged)]
pub enum PathSegment {
    /// 子节点下标（从 0 起）。
    Index(usize),
    /// 字段键名（常见为 `"children"` 或 `"text"`）。
    Key(String),
}

impl From<usize> for PathSegment {
    fn from(index: usize) -> Self {
        Self::Index(index)
    }
}

impl From<&str> for PathSegment {
    fn from(key: &str) -> Self {
        Self::Key(key.to_string())
    }
}

impl From<String> for PathSegment {
    fn from(key: String) -> Self {
        Self::Key(key)
    }
}

/// 块路径（由顶层块下标、容器键与叶子键组成）。
pub type BlockPath = Vec<PathSegment>;

/// 一段（块内）定位；跨块标注有多段，按文档顺序排列。
///
/// `start` 与 `end` 采用与 1.x 一致的 **UTF-16 码元偏移**。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnnotationRange {
    /// 块路径。
    pub block_path: BlockPath,
    /// 块名称（如 `"paragraph.content"`、`"atxheading.content"`、`"table.cell.content"`）。
    pub block_name: String,
    /// 块内起始偏移（UTF-16 码元）。
    pub start: usize,
    /// 块内结束偏移（UTF-16 码元，半开区间）。
    pub end: usize,
}

/// 多层锚点：`quote` 为主锚，其余字段为消歧与兜底快照（重定位时不回写）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnnotationAnchor {
    /// 当前定位区间（重定位时会更新）。
    #[serde(default)]
    pub ranges: Vec<AnnotationRange>,
    /// 标注时的源码原文（跨块按 `\n` 拼接）。
    #[serde(default)]
    pub quote: String,
    /// 引文前的上下文（最多 32 个 UTF-16 码元）。
    #[serde(default)]
    pub prefix: String,
    /// 引文后的上下文（最多 32 个 UTF-16 码元）。
    #[serde(default)]
    pub suffix: String,
    /// 首段所在块的源码文本。
    #[serde(default)]
    pub block_text: String,
    /// 跨块标注时末段所在块的源码文本。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block_text_tail: Option<String>,
    /// 首段前一个内容块的前缀文本（最多 48 个 UTF-16 码元）。
    #[serde(default)]
    pub before_block_text: String,
    /// 末段后一个内容块的前缀文本（最多 48 个 UTF-16 码元）。
    #[serde(default)]
    pub after_block_text: String,
    /// 标注时首段的块路径快照。
    #[serde(default)]
    pub block_path: BlockPath,
    /// 标注时所处的章节标题路径。
    #[serde(default)]
    pub heading_path: Vec<String>,
    /// 保留未来版本的未知扩展字段。
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<String, Value>,
}

impl AnnotationAnchor {
    /// 构造全局备注使用的空锚点（与 1.x `addGlobal` 一致）。
    pub fn empty() -> Self {
        Self {
            ranges: Vec::new(),
            quote: String::new(),
            prefix: String::new(),
            suffix: String::new(),
            block_text: String::new(),
            block_text_tail: None,
            before_block_text: String::new(),
            after_block_text: String::new(),
            block_path: Vec::new(),
            heading_path: Vec::new(),
            extra: BTreeMap::new(),
        }
    }
}

/// 锚点健康度：内部技术维度，只以一行辅助提示露出。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AnchorState {
    /// 原地精确命中。
    #[default]
    Anchored,
    /// 经全域精确或模糊匹配重新定位（具有粘性，后续原地命中不退回 `Anchored`）。
    Relocated,
    /// 未找到匹配，锚点失效。
    Orphaned,
}

/// 标注处所在块的「样子」归类（历史对比用）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SnapshotKind {
    /// 普通段落。
    #[default]
    Paragraph,
    /// 标题（ATX / Setext）。
    Heading,
    /// 有序 / 无序列表项。
    List,
    /// 任务列表项。
    Task,
    /// GFM 表格单元格。
    Table,
    /// 引用块。
    Quote,
    /// 围栏 / 缩进代码块。
    Code,
    /// 公式块。
    Math,
    /// HTML 块。
    Html,
    /// 图表块（Mermaid 等）。
    Diagram,
    /// YAML Frontmatter。
    Frontmatter,
    /// 脚注。
    Footnote,
    /// 其它未知块类型。
    #[serde(other)]
    Other,
}

impl SnapshotKind {
    /// 返回与 1.x 序列化一致的小写名称。
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Paragraph => "paragraph",
            Self::Heading => "heading",
            Self::List => "list",
            Self::Task => "task",
            Self::Table => "table",
            Self::Quote => "quote",
            Self::Code => "code",
            Self::Math => "math",
            Self::Html => "html",
            Self::Diagram => "diagram",
            Self::Frontmatter => "frontmatter",
            Self::Footnote => "footnote",
            Self::Other => "other",
        }
    }
}

/// 表格单元格坐标（`row = 0` 为表头行）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TableCellCoord {
    /// 行号（0 为表头）。
    pub row: usize,
    /// 列号（从 0 起）。
    pub col: usize,
}

/// 标注处的样式快照（对应 1.x `IAnnotationSnapshot`）。
///
/// 保存「能重新渲染出同样样子的最小 Markdown」以及标注段在其中的位置区间。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnnotationSnapshot {
    /// 块样式归类。
    pub kind: SnapshotKind,
    /// 顶层到叶子的节点名链，如 `["block-quote", "bullet-list", "list-item", "paragraph"]`。
    #[serde(default)]
    pub trail: Vec<String>,
    /// 标题级别（`kind == Heading`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<u8>,
    /// 代码块语言首词（`kind == Code`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lang: Option<String>,
    /// 任务项勾选状态（`kind == Task`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checked: Option<bool>,
    /// 表格坐标（`kind == Table`，`row == 0` 为表头）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cell: Option<TableCellCoord>,
    /// 可渲染的上下文 Markdown（已剪枝）。
    pub markdown: String,
    /// 标注段在 `markdown` 内的起始偏移（UTF-16 码元；`-1` 表示无法定位）。
    pub mark_start: i64,
    /// 标注段在 `markdown` 内的结束偏移（UTF-16 码元；`-1` 表示无法定位）。
    pub mark_end: i64,
    /// 标注段源码（跨块按 `\n` 拼接）。
    pub text: String,
    /// 标注段渲染后的纯文本（去行内标记、去标题井号）。
    pub plain: String,
    /// 采集时间戳（毫秒）。
    #[serde(default)]
    pub captured_at: u64,
    /// 是否由旧版（v2）锚点字段反推出的近似快照。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legacy: Option<bool>,
    /// 保留未来版本的未知扩展字段。
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<String, Value>,
}

/// 单条标注记录（对应 1.x `IAnnotation`）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Annotation {
    /// 唯一标识。
    pub id: String,
    /// 多层锚点。
    pub anchor: AnnotationAnchor,
    /// 批注正文。
    pub note: String,
    /// 是否为全局备注（不锚定正文、`ranges` 为空、不参与重定位）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub global: Option<bool>,
    /// 是否已复制到外部工具。
    #[serde(default)]
    pub copied: bool,
    /// 复制所属轮次。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub round: Option<u32>,
    /// 复制时发送出去的引文快照（用于核对正文是否变化）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sent_quote: Option<String>,
    /// 复制那一轮中在复制文本里的 1-based 序号（`[n]`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sent_index: Option<u32>,
    /// 标注时的样式快照（新建时写一次、永不回写；v2 旧数据没有）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<AnnotationSnapshot>,
    /// 是否已归档进入历史。
    #[serde(default)]
    pub archived: bool,
    /// 归档时间戳（毫秒）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archived_at: Option<u64>,
    /// 锚点健康度。
    #[serde(default)]
    pub anchor_state: AnchorState,
    /// 重定位后当前命中的正文文本。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_text: Option<String>,
    /// 已复制条目的当前正文相对 `sent_quote` 是否发生变化。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_changed: Option<bool>,
    /// 创建时间戳（毫秒）。
    #[serde(default)]
    pub created_at: u64,
    /// 最后更新时间戳（毫秒）。
    #[serde(default)]
    pub updated_at: u64,
    /// 保留未来版本的未知扩展字段。
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<String, Value>,
}

impl Annotation {
    /// 是否为全局备注。
    #[inline]
    pub fn is_global(&self) -> bool {
        self.global.unwrap_or(false)
    }
}

/// 落盘文件结构（对应 `userData/annotations/<sha1(abspath)>.json`）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnnotationDocument {
    /// 落盘版本号：v2（1.7.2 及以前）、v3（1.7.3+，新增 `origin` / `sentIndex`）。
    pub version: u32,
    /// 绑定的文档绝对路径。
    pub pathname: String,
    /// 文档内容哈希（可选，透传字段）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doc_hash: Option<String>,
    /// 当前复制轮次计数器。
    #[serde(default)]
    pub round: u32,
    /// 最近落盘时间戳（毫秒）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<u64>,
    /// 标注列表（含当前列表与已归档历史）。
    #[serde(default)]
    pub annotations: Vec<Annotation>,
    /// 保留未来版本的未知扩展字段。
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<String, Value>,
}

/// 保存标注时的输入载荷（对应 1.x `AnnotationSavePayload`）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnnotationSavePayload {
    /// 文档绝对路径（空路径表示未保存文档，跳过落盘）。
    pub pathname: String,
    /// 当前复制轮次。
    pub round: u32,
    /// 文档内容哈希（可选）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doc_hash: Option<String>,
    /// 全量标注列表（含已归档条目）。
    pub annotations: Vec<Annotation>,
}

/// 历史检视的匹配状态（对应 1.x `TInspectMatch`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InspectMatch {
    /// 按原锚点（或前后文夹取 / 整块对应）命中。
    Located,
    /// 原句找不到，但按原位置对应到了所在段落（整句改写）。
    Block,
    /// 原文已删除（段落还在时附带段落快照作为语境）。
    Missing,
}

/// 单条标注的历史检视结果（对应 1.x `IAnnotationInspection`）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnnotationInspection {
    /// 条目 id。
    pub id: String,
    /// 匹配结果。
    #[serde(rename = "match")]
    pub inspect_match: InspectMatch,
    /// 「现在」的样式快照；完全找不到时为 `None`。
    pub snapshot: Option<AnnotationSnapshot>,
    /// `Located` 时标注段现在在正文里的区间。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ranges: Option<Vec<AnnotationRange>>,
    /// `Block` 或 `Missing`（段落还在）时原段落现在的块路径。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block_path: Option<BlockPath>,
}

/// 历史条目点击定位的目标状态（对应 1.x `TRevealStatus`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RevealStatus {
    /// 定位到标注段现在的位置。
    Range,
    /// 原句被整句改写，定位到原段落。
    Block,
    /// 原句从段落中删除，定位到原段落。
    Context,
    /// 原文连同段落都被删除，退回原相邻段落附近。
    Near,
    /// 找不到任何可用位置。
    None,
    /// 全局备注，无正文位置。
    Global,
}

/// 历史定位目标（纯数据版，不含 DOM 滚动与定时器）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RevealTarget {
    /// 条目 id。
    pub id: String,
    /// 定位状态。
    pub status: RevealStatus,
    /// `Range` 时的目标区间（其他状态为空）。
    #[serde(default)]
    pub ranges: Vec<AnnotationRange>,
    /// 定位目标所在的块路径（`None` / `Global` 时为 `None`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block_path: Option<BlockPath>,
    /// 顺带算出的检视结果。
    pub inspection: Option<AnnotationInspection>,
}

/// 导出给宿主生成复制文本的结构化数据（对应 1.x `IAnnotationExportItem`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnnotationExportItem {
    /// 条目 id。
    pub id: String,
    /// 返回数组内的 1-based 序号（对应 `[1] [2]`）。
    pub index: usize,
    /// 章节路径快照。
    pub heading_path: Vec<String>,
    /// 起始行号（1-based，失效或全局条目为 `None`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_start: Option<usize>,
    /// 结束行号（1-based，失效或全局条目为 `None`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_end: Option<usize>,
    /// 引文源码。
    pub quote: String,
    /// 首段所在块的源码文本。
    pub block_text: String,
    /// 批注正文。
    pub note: String,
    /// 是否失效。
    pub orphaned: bool,
    /// 引文是否切断了行内标记。
    pub fragment: bool,
    /// 是否为全局备注。
    #[serde(default)]
    pub global: bool,
}
