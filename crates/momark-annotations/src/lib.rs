//! 墨记官方「标注」插件（`momark.annotations`）的数据与锚定内核。
//!
//! 本 crate 完全独立于任何界面与编辑器实现，提供与墨记 1.x 完全兼容的纯 Rust 数据内核：
//! - **数据模型与落盘**（[`types`]、[`store`]）：与 1.x `types.ts` 及 `annotationStore/index.ts`
//!   的 JSON 结构与路径规则（`userData/annotations/<sha1(绝对路径)>.json`）完全兼容，支持
//!   v2/v3 及更高版本无损读写、条目级合并（[`merge_annotations`]）、路径迁移并集合并
//!   （[`merge_union`]）与历史容量修剪（[`prune_annotations`]）。
//! - **Markdown 解析与四段式锚定重定位**（[`markdown`]、[`doc_index`]、[`anchor`]）：
//!   以 Markdown 原文为输入解析块树，沿用 1.x 的 UTF-16 码元偏移口径实现四段式重定位
//!   （原地精确 → 全域精确 → 归一化 2-gram Dice 模糊匹配 → 失效），并提供向原始 Markdown
//!   UTF-8 字节区间的无损映射。
//! - **样式快照与历史对比**（[`snapshot`]、[`snapshot_compare`]、[`engine`]）：
//!   剪枝序列化最小上下文 Markdown 快照、v2 旧数据反推、段落级兜底、前后文夹取与三维度
//!   历史比对（含 Myers 字符级差异与语义去噪）。
//! - **常用语**（[`quick_phrase`]）：规范化（含全角空格 `U+3000`）、备注合成与采集判定。

pub mod anchor;
pub mod copy;
pub mod doc_index;
pub mod engine;
pub mod markdown;
pub mod quick_phrase;
pub mod sha1;
pub mod snapshot;
pub mod snapshot_compare;
pub mod store;
pub mod types;
pub mod utf16;

pub use anchor::{
    CONTEXT_LENGTH, FUZZY_THRESHOLD, LineSpan, NEIGHBOR_LENGTH, NormalizedText, SelectionEndpoint,
    SelectionSnapshot, block_ordinal_map, compute_line_numbers, dice_coefficient, extract_anchor,
    is_fragment_quote, normalize_text, order_annotations_by_document, ranges_contain_offset,
    ranges_contain_selection, relocate_annotation, resolve_to_markdown_bytes, selection_to_ranges,
};
pub use copy::{build_copy_text, fence_for};
pub use doc_index::{BLOCK_COMPARE_MAX, DocIndex, GramProfile, dice_from_grams, dice_upper_bound};
pub use engine::{AnnotationEngine, inspect_annotation, reveal_target};
pub use markdown::{
    ContentBlock, DocNode, MarkdownDoc, NodeMeta, inline_plain_text, kind_of_trail, path_key,
    same_path,
};
pub use quick_phrase::{
    QUICK_PHRASE_MAX_COUNT, QUICK_PHRASE_MAX_LEN, collectable_phrase, collectable_phrase_default,
    compose_note, normalize_phrase, normalize_phrase_list,
};
pub use snapshot::{
    CaptureOptions, SNAPSHOT_MARK_END, SNAPSHOT_MARK_START, SnapSide, bridge_range,
    capture_snapshot, find_replacement_block, is_quote_removed, legacy_snapshot,
    origin_snapshot_of, plain_of_quote, snap_offset,
};
pub use snapshot_compare::{
    CompareStatus, DiffOp, DiffSegment, SnapshotComparison, compare_snapshots, diff_text,
    style_key_of,
};
pub use store::{
    ANNOTATION_FILE_VERSION, AnnotationStore, MAX_HISTORY_ENTRIES, MAX_HISTORY_ROUNDS, StoreError,
    doc_key, empty_document, merge_annotations, merge_union, migrate_annotation_document,
    prune_annotations,
};
pub use types::{
    AnchorState, Annotation, AnnotationAnchor, AnnotationDocument, AnnotationExportItem,
    AnnotationInspection, AnnotationRange, AnnotationSavePayload, AnnotationSnapshot, BlockPath,
    InspectMatch, PathSegment, RevealStatus, RevealTarget, SnapshotKind, TableCellCoord,
};
