//! 标注样式快照与段落级兜底定位（对应 1.x `packages/muya/src/annotation/snapshot.ts`）。
//!
//! 样式快照保存「能重新渲染出该处外观的最小 Markdown」及标注段在其中的 UTF-16
//! 区间（`mark_start` / `mark_end`），用于历史标注的「标注时 ↔ 现在」对比。
//! 渲染层（1.x `snapshotRender.ts`）依赖浏览器 DOM 与 `DOMPurify`，不属于本纯数据
//! crate 的范围。

use crate::anchor::{dice_coefficient, normalize_text};
use crate::doc_index::{
    BLOCK_COMPARE_MAX, DocIndex, GramProfile, dice_from_grams, dice_upper_bound,
};
use crate::markdown::{
    ContentBlock, DocNode, MarkdownDoc, atx_heading_prefix_utf16_len, inline_plain_text,
    serialize_nodes, strip_atx_heading_prefix,
};
use crate::store::now_millis;
use crate::types::{Annotation, AnnotationRange, AnnotationSnapshot, PathSegment, SnapshotKind};
use crate::utf16::{
    byte_to_utf16_offset, find_utf16, rfind_utf16, slice_utf16, take_prefix_utf16,
    take_suffix_utf16, utf16_len, utf16_to_byte_offset,
};
use std::collections::{BTreeMap, BTreeSet};

/// 区间起点哨兵：CJK 扩展 A 区生僻字（与 1.x `SNAPSHOT_MARK_START` 逐码点一致）。
pub const SNAPSHOT_MARK_START: &str = "\u{3400}\u{3401}\u{3402}";
/// 区间终点哨兵：CJK 扩展 A 区生僻字（与 1.x `SNAPSHOT_MARK_END` 逐码点一致）。
pub const SNAPSHOT_MARK_END: &str = "\u{3403}\u{3404}\u{3405}";

/// 单个叶子文本超过此长度（UTF-16 码元）时按哨兵开窗截断。
const LEAF_MAX: usize = 1200;
/// 普通段落开窗：标注段前后各保留的 UTF-16 码元数。
const LEAF_WINDOW: usize = 360;
/// 代码块开窗：标注段前后各保留的行数。
const CODE_WINDOW_LINES: usize = 5;
/// 整份快照 Markdown 的上限（UTF-16 码元）；超过则退化为只存标注段源码。
const SNAPSHOT_MAX: usize = 6000;
/// 前后文夹取时退而求其次的短上下文长度（UTF-16 码元）。
const BRIDGE_SHORT: usize = 8;

/// 采集样式快照的可选参数（对应 1.x `ICaptureOptions`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CaptureOptions {
    /// `false` 表示只渲染块、不画标注段高亮（段落级兜底匹配用）。
    pub mark: bool,
    /// 自定义采集时间戳（毫秒）；为 `None` 时取当前时间。
    pub captured_at: Option<u64>,
}

impl Default for CaptureOptions {
    fn default() -> Self {
        Self {
            mark: true,
            captured_at: None,
        }
    }
}

/// 哨兵避开成对定界符时的挪动方向。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnapSide {
    /// 起点向左挪到定界符之前。
    Start,
    /// 终点向右挪到定界符之后。
    End,
}

/// 标注段源码 → 渲染后的纯文本（逐行去行内标记；标题首行去前导井号）。
///
/// 对应 1.x `snapshot.ts:plainOfQuote`。
pub fn plain_of_quote(text: &str, kind: SnapshotKind) -> String {
    text.split('\n')
        .enumerate()
        .map(|(index, line)| {
            let source = if kind == SnapshotKind::Heading && index == 0 {
                strip_atx_heading_prefix(line)
            } else {
                line
            };
            if matches!(
                kind,
                SnapshotKind::Code
                    | SnapshotKind::Math
                    | SnapshotKind::Html
                    | SnapshotKind::Diagram
                    | SnapshotKind::Frontmatter
            ) {
                source.to_string()
            } else {
                inline_plain_text(source)
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn is_snap_delimiter(ch: char) -> bool {
    matches!(ch, '*' | '_' | '~')
}

/// 哨兵落点避开成对定界符内部：偏移若正好切在一串 `**` / `__` / `~~` 中间，
/// 起点挪到这串定界符之前、终点挪到这串定界符之后，避免拆坏加粗/斜体/删除线。
pub fn snap_offset(text: &str, utf16_offset: usize, side: SnapSide) -> usize {
    let chars: Vec<(usize, char)> = {
        let mut out = Vec::new();
        let mut u16_pos = 0usize;
        for ch in text.chars() {
            out.push((u16_pos, ch));
            u16_pos += ch.len_utf16();
        }
        out
    };
    let total_u16 = utf16_len(text);
    let clamped = utf16_offset.min(total_u16);

    // 找到对应字符边界的索引（0..=chars.len()）
    let mut idx = chars
        .binary_search_by_key(&clamped, |&(pos, _)| pos)
        .unwrap_or_else(|i| i);

    let inside = |i: usize| -> bool {
        i > 0
            && i < chars.len()
            && is_snap_delimiter(chars[i - 1].1)
            && chars[i - 1].1 == chars[i].1
    };

    match side {
        SnapSide::Start => {
            while inside(idx) {
                idx -= 1;
            }
        }
        SnapSide::End => {
            while inside(idx) {
                idx += 1;
            }
        }
    }

    chars.get(idx).map(|&(pos, _)| pos).unwrap_or(total_u16)
}

/// 在克隆子树里按相对路径插入哨兵（路径末段必须为 `"text"`）。
fn inject_at(root: &mut DocNode, rel: &[PathSegment], utf16_offset: usize, sentinel: &str) -> bool {
    if rel.is_empty() {
        return false;
    }

    let mut current = root;
    let mut i = 0;
    while i + 1 < rel.len() {
        match (&rel[i], rel.get(i + 1)) {
            (PathSegment::Key(k), Some(PathSegment::Index(idx))) if k == "children" => {
                let Some(child) = current.children.get_mut(*idx) else {
                    return false;
                };
                current = child;
                i += 2;
            }
            _ => return false,
        }
    }

    if !matches!(rel.last(), Some(PathSegment::Key(k)) if k == "text") {
        return false;
    }
    let Some(ref mut text) = current.text else {
        return false;
    };

    let byte_at = utf16_to_byte_offset(text, utf16_offset);
    text.insert_str(byte_at, sentinel);
    true
}

/// 超长叶子按哨兵开窗（段落按 UTF-16 码元、代码按行）；无哨兵时截头。
fn window_leaf(text: &str, is_code: bool) -> String {
    let total_u16 = utf16_len(text);
    if total_u16 <= LEAF_MAX {
        return text.to_string();
    }

    let start_at = find_utf16(text, SNAPSHOT_MARK_START, 0);
    let end_at = find_utf16(text, SNAPSHOT_MARK_END, 0);
    let start_len = utf16_len(SNAPSHOT_MARK_START);
    let end_len = utf16_len(SNAPSHOT_MARK_END);

    let from = start_at.or(end_at).unwrap_or(0);
    let to = end_at
        .map(|e| e + end_len)
        .or_else(|| start_at.map(|s| s + start_len))
        .unwrap_or(LEAF_MAX);

    if is_code {
        let lines: Vec<&str> = text.split('\n').collect();
        let mut cursor = 0usize;
        let mut from_line = 0usize;
        let mut to_line = lines.len().saturating_sub(1);
        for (index, line) in lines.iter().enumerate() {
            let line_end = cursor + utf16_len(line);
            if from >= cursor && from <= line_end {
                from_line = index;
            }
            if to >= cursor && to <= line_end {
                to_line = index;
            }
            cursor = line_end + 1;
        }
        let a = from_line.saturating_sub(CODE_WINDOW_LINES);
        let b = (to_line + CODE_WINDOW_LINES + 1).min(lines.len());
        let mut kept: Vec<&str> = lines[a..b].to_vec();
        if a > 0 {
            kept.insert(0, "…");
        }
        if b < lines.len() {
            kept.push("…");
        }
        return kept.join("\n");
    }

    let a = from.saturating_sub(LEAF_WINDOW);
    let b = (to + LEAF_WINDOW).min(total_u16);
    let mut out = String::new();
    if a > 0 {
        out.push('…');
    }
    out.push_str(slice_utf16(text, a, b));
    if b < total_u16 {
        out.push('…');
    }
    out
}

fn window_tree(node: &mut DocNode) {
    if let Some(ref text) = node.text {
        let is_code = matches!(node.name.as_str(), "code-block" | "html-block" | "diagram");
        node.text = Some(window_leaf(text, is_code));
    }
    for child in &mut node.children {
        window_tree(child);
    }
}

/// 只保留通向标注段的子树（对应 1.x `pruneTree`）。
fn prune_tree(node: &DocNode, rels: &[&[PathSegment]]) -> DocNode {
    if node.children.is_empty() || node.name == "table.row" {
        return node.clone();
    }

    let mut kept: BTreeSet<usize> = BTreeSet::new();
    for rel in rels {
        if let (Some(PathSegment::Key(k)), Some(PathSegment::Index(idx))) =
            (rel.first(), rel.get(1))
            && k == "children"
        {
            kept.insert(*idx);
        }
    }
    if kept.is_empty() {
        return node.clone();
    }

    if node.name == "table" {
        kept.insert(0);
    }
    if node.name == "list-item" || node.name == "task-list-item" {
        kept.insert(0);
    }

    let order: Vec<usize> = kept
        .into_iter()
        .filter(|&i| i < node.children.len())
        .collect();

    let mut next = node.clone();
    next.children = order
        .iter()
        .map(|&idx| {
            let sub_rels: Vec<&[PathSegment]> = rels
                .iter()
                .filter_map(|rel| match (rel.first(), rel.get(1)) {
                    (Some(PathSegment::Key(k)), Some(PathSegment::Index(i)))
                        if k == "children" && *i == idx =>
                    {
                        Some(&rel[2..])
                    }
                    _ => None,
                })
                .collect();
            prune_tree(&node.children[idx], &sub_rels)
        })
        .collect();

    if node.name == "order-list"
        && let Some(&first_idx) = order.first()
    {
        let start = node.meta.list_start.unwrap_or(1);
        next.meta.list_start = Some(start + first_idx as u64);
    }

    next
}

/// 从序列化后的 Markdown 中摘掉哨兵并换算成 UTF-16 偏移区间。
fn extract_marks(markdown: &str) -> (String, i64, i64) {
    let mut text = markdown.to_string();

    let start_at = if let Some(b_pos) = text.find(SNAPSHOT_MARK_START) {
        let u16_pos = byte_to_utf16_offset(&text, b_pos);
        text.replace_range(b_pos..b_pos + SNAPSHOT_MARK_START.len(), "");
        Some(u16_pos)
    } else {
        None
    };

    let end_at = if let Some(b_pos) = text.find(SNAPSHOT_MARK_END) {
        let u16_pos = byte_to_utf16_offset(&text, b_pos);
        text.replace_range(b_pos..b_pos + SNAPSHOT_MARK_END.len(), "");
        Some(u16_pos)
    } else {
        None
    };

    if text.contains(SNAPSHOT_MARK_START) {
        text = text.replace(SNAPSHOT_MARK_START, "");
    }
    if text.contains(SNAPSHOT_MARK_END) {
        text = text.replace(SNAPSHOT_MARK_END, "");
    }

    match (start_at, end_at) {
        (Some(s), Some(e)) if e >= s => (text, s as i64, e as i64),
        _ => (text, -1, -1),
    }
}

/// 按定位段拍一张样式快照（对应 1.x `captureSnapshot`）。
///
/// 定位段为空、任一段块解析不到或顶层索引越界时返回 `None`。
pub fn capture_snapshot(
    doc: &MarkdownDoc,
    ranges: &[AnnotationRange],
    options: CaptureOptions,
) -> Option<AnnotationSnapshot> {
    if ranges.is_empty() {
        return None;
    }

    let mut blocks: Vec<&ContentBlock> = Vec::with_capacity(ranges.len());
    for range in ranges {
        blocks.push(doc.block_by_path(&range.block_path)?);
    }

    let first = &ranges[0];
    let last = &ranges[ranges.len() - 1];
    let first_block = blocks[0];
    let last_block = blocks[blocks.len() - 1];

    let text = ranges
        .iter()
        .zip(blocks.iter())
        .map(|(r, b)| slice_utf16(&b.text, r.start, r.end))
        .collect::<Vec<_>>()
        .join("\n");

    let mut tops: BTreeSet<usize> = BTreeSet::new();
    for range in ranges {
        if let Some(PathSegment::Index(top)) = range.block_path.first()
            && *top < doc.nodes().len()
        {
            tops.insert(*top);
        }
    }
    if tops.is_empty() {
        return None;
    }

    let mut clones: BTreeMap<usize, DocNode> = tops
        .iter()
        .map(|&top| (top, doc.nodes()[top].clone()))
        .collect();

    let can_mark = options.mark
        && first_block.kind != SnapshotKind::Math
        && !ranges.iter().any(|r| r.block_name == "language-input");

    if can_mark {
        let heading_prefix = |txt: &str, name: &str| -> usize {
            if name.contains("heading") {
                atx_heading_prefix_utf16_len(txt)
            } else {
                0
            }
        };
        let start = snap_offset(
            &first_block.text,
            first
                .start
                .max(heading_prefix(&first_block.text, &first.block_name)),
            SnapSide::Start,
        );
        let end = snap_offset(
            &last_block.text,
            last.end
                .max(heading_prefix(&last_block.text, &last.block_name)),
            SnapSide::End,
        );

        // 先插终点再插起点，同一叶子时起点偏移不受影响
        if let Some(PathSegment::Index(last_top)) = last.block_path.first()
            && let Some(root) = clones.get_mut(last_top)
        {
            inject_at(root, &last.block_path[1..], end, SNAPSHOT_MARK_END);
        }
        if let Some(PathSegment::Index(first_top)) = first.block_path.first()
            && let Some(root) = clones.get_mut(first_top)
        {
            inject_at(root, &first.block_path[1..], start, SNAPSHOT_MARK_START);
        }
    }

    let pruned: Vec<DocNode> = tops
        .iter()
        .filter_map(|&top| {
            let root = clones.get(&top)?;
            let rels: Vec<&[PathSegment]> = ranges
                .iter()
                .filter_map(|r| match r.block_path.first() {
                    Some(PathSegment::Index(t)) if *t == top => Some(&r.block_path[1..]),
                    _ => None,
                })
                .collect();
            let mut node = prune_tree(root, &rels);
            window_tree(&mut node);
            Some(node)
        })
        .collect();

    let serialized = serialize_nodes(&pruned);
    let trimmed = serialized.trim_end_matches('\n');
    let (mut markdown, mut mark_start, mut mark_end) = extract_marks(trimmed);

    if markdown.is_empty() || utf16_len(&markdown) > SNAPSHOT_MAX {
        markdown = text.clone();
        if can_mark {
            mark_start = 0;
            mark_end = utf16_len(&text) as i64;
        } else {
            mark_start = -1;
            mark_end = -1;
        }
    }

    Some(AnnotationSnapshot {
        kind: first_block.kind,
        trail: first_block.trail.clone(),
        level: first_block.level,
        lang: first_block.lang.clone(),
        checked: first_block.checked,
        cell: first_block.cell,
        markdown,
        mark_start,
        mark_end,
        plain: plain_of_quote(&text, first_block.kind),
        text,
        captured_at: options.captured_at.unwrap_or_else(now_millis),
        legacy: None,
        extra: BTreeMap::new(),
    })
}

/// 引文在块文本中的 UTF-16 位置：优先 `prefix + quote` 精确命中，其次 `quote` 首次出现。
fn locate_quote(block_text: &str, quote: &str, prefix: &str) -> Option<usize> {
    if !prefix.is_empty() {
        let mut combined = String::with_capacity(prefix.len() + quote.len());
        combined.push_str(prefix);
        combined.push_str(quote);
        if let Some(at) = find_utf16(block_text, &combined, 0) {
            return Some(at + utf16_len(prefix));
        }
    }
    find_utf16(block_text, quote, 0)
}

/// 解析 ATX 标题行首井号数量（1..=6）。
fn parse_heading_level_from_text(text: &str) -> u8 {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() && i < 3 && bytes[i] == b' ' {
        i += 1;
    }
    let start = i;
    while i < bytes.len() && bytes[i] == b'#' {
        i += 1;
    }
    let count = i - start;
    if (1..=6).contains(&count) && bytes.get(i).is_some_and(|b| b.is_ascii_whitespace()) {
        count as u8
    } else {
        1
    }
}

/// 旧版（v2）条目没有快照：用锚点里留下的 `blockText` / `blockName` / `quote`
/// 尽力反推一张近似快照（`legacy: Some(true)`，对应 1.x `legacySnapshot`）。
pub fn legacy_snapshot(annotation: &Annotation) -> Option<AnnotationSnapshot> {
    if annotation.is_global() || annotation.anchor.quote.is_empty() {
        return None;
    }

    let anchor = &annotation.anchor;
    let quote = &anchor.quote;
    let base = &anchor.block_text;
    let block_name = anchor
        .ranges
        .first()
        .map(|r| r.block_name.as_str())
        .unwrap_or("");

    let mut kind = SnapshotKind::Paragraph;
    let mut trail = vec!["paragraph".to_string()];
    let mut level: Option<u8> = None;
    let mut head = "";
    let mut tail = "";

    if block_name.contains("heading") {
        kind = SnapshotKind::Heading;
        trail = vec!["atx-heading".to_string()];
        level = Some(parse_heading_level_from_text(base));
    } else if block_name.contains("table") {
        kind = SnapshotKind::Table;
        trail = vec![
            "table".to_string(),
            "table.row".to_string(),
            "table.cell".to_string(),
        ];
        head = "| ";
        tail = " |\n| --- |";
    } else if block_name.contains("code") {
        kind = SnapshotKind::Code;
        trail = vec!["code-block".to_string()];
        head = "```\n";
        tail = "\n```";
    } else if !block_name.is_empty() && !block_name.contains("paragraph") {
        kind = SnapshotKind::Other;
        trail = Vec::new();
    }

    let lines: Vec<&str> = quote.split('\n').collect();
    let head_u16 = utf16_len(head);
    let base_u16 = utf16_len(base);
    let tail_u16 = utf16_len(tail);

    let mut markdown = format!("{head}{base}{tail}");
    let mut mark_start: i64 = -1;
    let mut mark_end: i64 = -1;

    if lines.len() > 1
        && let Some(ref block_text_tail) = anchor.block_text_tail
        && !block_text_tail.is_empty()
    {
        let first_line = lines[0];
        let last_line = lines[lines.len() - 1];
        let first_at = locate_quote(base, first_line, &anchor.prefix);
        let tail_at = rfind_utf16(block_text_tail, last_line);
        markdown = format!("{head}{base}{tail}\n\n{block_text_tail}");
        if let (Some(fa), Some(ta)) = (first_at, tail_at) {
            mark_start = (head_u16 + fa) as i64;
            mark_end = (head_u16 + base_u16 + tail_u16 + 2 + ta + utf16_len(last_line)) as i64;
        }
    } else if let Some(at) = locate_quote(base, quote, &anchor.prefix) {
        mark_start = (head_u16 + at) as i64;
        mark_end = mark_start + utf16_len(quote) as i64;
    }

    if base.is_empty() {
        markdown = quote.clone();
        mark_start = 0;
        mark_end = utf16_len(quote) as i64;
    }

    Some(AnnotationSnapshot {
        kind,
        trail,
        level,
        lang: None,
        checked: None,
        cell: None,
        markdown,
        mark_start,
        mark_end,
        plain: plain_of_quote(quote, kind),
        text: quote.clone(),
        captured_at: annotation.created_at,
        legacy: Some(true),
        extra: BTreeMap::new(),
    })
}

/// 返回该条标注「标注时」的快照：有真快照优先用真快照，否则按 v2 字段反推。
pub fn origin_snapshot_of(annotation: &Annotation) -> Option<AnnotationSnapshot> {
    if let Some(ref origin) = annotation.origin {
        return Some(origin.clone());
    }
    legacy_snapshot(annotation)
}

fn neighbor_matches(text: Option<&str>, expected: &str) -> bool {
    if expected.is_empty() {
        text.is_none()
    } else {
        text.is_some_and(|t| t.starts_with(expected))
    }
}

/// 段落级兜底：引文已找不到（整句改写，Dice 跌破 0.75），按前后邻接块与段落整体
/// 相似度找回原所在段落的块序号（对应 1.x `findReplacementBlock`）。
///
/// 判定条件（与 1.x 逐分支等价）：
/// - 前后邻居都对得上；或
/// - 一侧邻居对得上且整体 Dice `>= 0.35`；或
/// - 整体 Dice `>= 0.6`。
pub fn find_replacement_block(
    doc: &MarkdownDoc,
    annotation: &Annotation,
    index: Option<&DocIndex>,
) -> Option<usize> {
    let anchor = &annotation.anchor;
    let orig_prefix = take_prefix_utf16(&anchor.block_text, BLOCK_COMPARE_MAX);
    let orig_norm = normalize_text(orig_prefix);
    let orig_profile = GramProfile::from_chars(orig_norm.chars);
    let expected_name = anchor.ranges.first().map(|r| r.block_name.as_str());

    let mut best: Option<(usize, f64)> = None;

    for block in doc.blocks() {
        if block.block_name == "language-input" {
            continue;
        }

        let (prev, next) = match index {
            Some(idx) => idx.neighbors(block.ordinal),
            None => {
                let p = block
                    .ordinal
                    .checked_sub(1)
                    .and_then(|i| doc.block(i))
                    .map(|b| b.text.as_str());
                let n = doc.block(block.ordinal + 1).map(|b| b.text.as_str());
                (p, n)
            }
        };

        let before = neighbor_matches(prev, &anchor.before_block_text);
        let after = neighbor_matches(next, &anchor.after_block_text);
        let bonus = (if before { 0.5 } else { 0.0 })
            + (if after { 0.5 } else { 0.0 })
            + (if expected_name.is_some_and(|name| block.block_name == name) {
                0.1
            } else {
                0.0
            });
        let need = if before && after {
            0.0
        } else if before || after {
            0.35
        } else {
            0.6
        };

        let dice = if !orig_profile.is_empty() {
            if let Some(idx) = index {
                let head = idx.blocks()[block.ordinal].head();
                let upper = dice_upper_bound(orig_profile.len(), head.len());
                if upper < need || best.is_some_and(|(_, score)| upper + bonus <= score) {
                    continue;
                }
                dice_from_grams(&orig_profile, head)
            } else {
                let b_prefix = take_prefix_utf16(&block.text, BLOCK_COMPARE_MAX);
                let b_norm = normalize_text(b_prefix);
                let b_profile = GramProfile::from_chars(b_norm.chars);
                dice_from_grams(&orig_profile, &b_profile)
            }
        } else if need > 0.0 || best.is_some_and(|(_, score)| bonus <= score) {
            continue;
        } else {
            0.0
        };

        if dice < need {
            continue;
        }

        let score = dice + bonus;
        if best.is_none_or(|(_, best_score)| score > best_score) {
            best = Some((block.ordinal, score));
        }
    }

    best.map(|(ord, _)| ord)
}

/// 用原引文的前后文（`prefix` / `suffix`）在对应到的段落里夹出「现在的那一段」
/// UTF-16 区间（对应 1.x `bridgeRange`）。
///
/// 前文 / 后文先用完整串，找不到（或前文不唯一）时退而求其次用贴近引文的
/// 8 个 UTF-16 码元；原在块首 / 块尾（上下文为空）则直接取 `0` / 末尾。
pub fn bridge_range(text: &str, prefix: &str, suffix: &str) -> Option<(usize, usize)> {
    let start = if prefix.is_empty() {
        0
    } else {
        let short = take_suffix_utf16(prefix, BRIDGE_SHORT);
        let mut found = None;
        for probe in [prefix, short] {
            if probe.is_empty() {
                continue;
            }
            if let Some(at) = find_utf16(text, probe, 0)
                && find_utf16(text, probe, at + 1).is_none()
            {
                found = Some(at + utf16_len(probe));
                break;
            }
        }
        found?
    };

    let end = if suffix.is_empty() {
        utf16_len(text)
    } else {
        let short = take_prefix_utf16(suffix, BRIDGE_SHORT);
        let mut found = None;
        for probe in [suffix, short] {
            if probe.is_empty() {
                continue;
            }
            if let Some(at) = find_utf16(text, probe, start) {
                found = Some(at);
                break;
            }
        }
        found?
    };

    if end < start {
        return None;
    }

    Some((start, end))
}

/// 判断引文是否是「从这段里被删掉了」（对应 1.x `isQuoteRemoved`）：
/// 原段落去掉引文后，比原段落整体更像现在这段，且相似度 `>= 0.8`。
pub fn is_quote_removed(annotation: &Annotation, block_text: &str) -> bool {
    let quote = &annotation.anchor.quote;
    let orig_block = &annotation.anchor.block_text;
    if quote.is_empty() || orig_block.is_empty() {
        return false;
    }

    let Some(at) = locate_quote(orig_block, quote, &annotation.anchor.prefix) else {
        return false;
    };

    let now = normalize_text(take_prefix_utf16(block_text, BLOCK_COMPARE_MAX)).text;
    if now.is_empty() {
        return false;
    }

    let before_part = slice_utf16(orig_block, 0, at);
    let after_part = slice_utf16(orig_block, at + utf16_len(quote), utf16_len(orig_block));
    let mut without_raw = String::with_capacity(before_part.len() + after_part.len());
    without_raw.push_str(before_part);
    without_raw.push_str(after_part);

    let without = normalize_text(take_prefix_utf16(&without_raw, BLOCK_COMPARE_MAX)).text;
    let original = normalize_text(take_prefix_utf16(orig_block, BLOCK_COMPARE_MAX)).text;

    let without_score = dice_coefficient(&without, &now);
    without_score >= 0.8 && without_score > dice_coefficient(&original, &now) + 0.02
}
