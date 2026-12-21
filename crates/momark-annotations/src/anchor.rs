//! 标注锚点提取与四段式重定位（对应 1.x `packages/muya/src/annotation/anchor.ts`）。
//!
//! 两条硬约束（与 1.x 一致）：
//! - 引文（`quote`）存的是**源码原文**（块内 raw Markdown 切片，跨块按 `\n` 拼接），
//!   重定位只改写 `ranges`，`quote` 与各层提示字段是快照、永不回写。
//! - 所有区间偏移均以 UTF-16 码元计，确保与 1.x JSON 完全互操作；需要映射到原始
//!   Markdown 的 UTF-8 字节区间时，调用 [`resolve_to_markdown_bytes`]。

use crate::doc_index::DocIndex;
use crate::markdown::{ContentBlock, MarkdownDoc, inline_plain_text, path_key, same_path};
use crate::types::{AnchorState, Annotation, AnnotationAnchor, AnnotationRange, PathSegment};
use crate::utf16::{find_utf16, slice_utf16, take_prefix_utf16, utf16_len};
use std::collections::{BTreeMap, HashMap};
use std::ops::Range;

/// 模糊匹配阈值：2-gram Dice 低于此值判为失效（1.x 方案 §2.3 第 3 段）。
pub const FUZZY_THRESHOLD: f64 = 0.75;
/// `prefix` / `suffix` 消歧上下文长度（UTF-16 码元）。
pub const CONTEXT_LENGTH: usize = 32;
/// 前 / 后邻接块兜底文本长度（UTF-16 码元）。
pub const NEIGHBOR_LENGTH: usize = 48;
/// 单个块内最多枚举的候选位置数（防止超长重复文本拖慢重定位）。
const MAX_OCCURRENCES: usize = 64;

/// 2-gram 字符对。
pub type Bigram = (char, char);

/// 归一化文本结果及回原串的 UTF-16 偏移映射。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NormalizedText {
    /// 归一化后的字符串。
    pub text: String,
    /// 归一化后的字符序列（与 `map` 等长）。
    pub chars: Vec<char>,
    /// `map[i]` 表示归一化后第 `i` 个字符在原串中的起始 UTF-16 偏移。
    pub map: Vec<usize>,
    /// `end_map[i]` 表示归一化后第 `i` 个字符在原串中的结束 UTF-16 偏移（BMP 字符等于 `map[i] + 1`）。
    pub end_map: Vec<usize>,
}

/// 选区端点（纯数据版，对应 1.x `TSelectionSnapshot` 的两个端点）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectionEndpoint {
    /// 块路径。
    pub block_path: Vec<PathSegment>,
    /// 块内 UTF-16 码元偏移。
    pub offset: usize,
}

/// 选区快照（纯数据版，方向可正可反）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectionSnapshot {
    /// 选区起点。
    pub anchor: SelectionEndpoint,
    /// 选区终点（光标所在端）。
    pub focus: SelectionEndpoint,
}

impl SelectionSnapshot {
    /// 构造同块或跨块选区快照。
    pub fn new(
        anchor_path: Vec<PathSegment>,
        anchor_offset: usize,
        focus_path: Vec<PathSegment>,
        focus_offset: usize,
    ) -> Self {
        Self {
            anchor: SelectionEndpoint {
                block_path: anchor_path,
                offset: anchor_offset,
            },
            focus: SelectionEndpoint {
                block_path: focus_path,
                offset: focus_offset,
            },
        }
    }
}

/// 行号区间（1-based，对应 1.x `computeLineNumbers` 的单条结果）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineSpan {
    /// 起始行号（1-based）。
    pub start: usize,
    /// 结束行号（1-based）。
    pub end: usize,
}

fn is_zero_width(ch: char) -> bool {
    matches!(ch, '\u{200B}'..='\u{200F}' | '\u{2060}' | '\u{FEFF}')
}

fn is_inline_marker(ch: char) -> bool {
    matches!(ch, '*' | '_' | '`' | '~')
}

fn normalize_punct(ch: char) -> char {
    match ch {
        '，' | '、' => ',',
        '。' => '.',
        '？' => '?',
        '！' => '!',
        '：' => ':',
        '；' => ';',
        '（' => '(',
        '）' => ')',
        '【' => '[',
        '】' => ']',
        '「' | '」' | '『' | '』' | '“' | '”' => '"',
        '‘' | '’' => '\'',
        other => other,
    }
}

/// 归一化：去零宽字符、去行内标记符号（`*`、`_`、`` ` ``、`~`）、折叠空白、全半角标点统一。
///
/// 返回值同时给出 `map`——归一化后第 `i` 个字符在原串中的 UTF-16 码元下标，
/// 用于把模糊命中的区间映射回真实偏移（折叠空白时指向该空白之后的字符）。
pub fn normalize_text(text: &str) -> NormalizedText {
    let mut chars = Vec::with_capacity(text.len());
    let mut map = Vec::with_capacity(text.len());
    let mut end_map = Vec::with_capacity(text.len());
    let mut pending_space = false;
    let mut u16_pos = 0usize;

    for ch in text.chars() {
        let ch_u16 = ch.len_utf16();
        let pos = u16_pos;
        u16_pos += ch_u16;

        if is_zero_width(ch) {
            continue;
        }
        if ch.is_whitespace() {
            pending_space = !chars.is_empty();
            continue;
        }
        if is_inline_marker(ch) {
            continue;
        }
        if pending_space {
            chars.push(' ');
            map.push(pos);
            end_map.push(pos + 1);
            pending_space = false;
        }
        chars.push(normalize_punct(ch));
        map.push(pos);
        end_map.push(pos + ch_u16);
    }

    let normalized_str: String = chars.iter().collect();
    NormalizedText {
        text: normalized_str,
        chars,
        map,
        end_map,
    }
}

/// 2-gram 计数表。
pub fn gram_counts(chars: &[char]) -> HashMap<Bigram, usize> {
    let mut counts = HashMap::new();
    for pair in chars.windows(2) {
        *counts.entry((pair[0], pair[1])).or_insert(0) += 1;
    }
    counts
}

/// 两份 2-gram 计数的多重集交集大小（遍历较小的一方）。
pub fn gram_intersection(a: &HashMap<Bigram, usize>, b: &HashMap<Bigram, usize>) -> usize {
    let (small, large) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    let mut total = 0usize;
    for (gram, &count) in small {
        if let Some(&other) = large.get(gram) {
            total += count.min(other);
        }
    }
    total
}

/// 2-gram Dice 系数（0.0–1.0）。任一串为空返回 0.0；任一串短于 2 字符时退化为相等判断。
pub fn dice_coefficient(a: &str, b: &str) -> f64 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let chars_a: Vec<char> = a.chars().collect();
    let chars_b: Vec<char> = b.chars().collect();
    if chars_a.len() < 2 || chars_b.len() < 2 {
        return if chars_a == chars_b { 1.0 } else { 0.0 };
    }

    let grams_a = gram_counts(&chars_a);
    let grams_b = gram_counts(&chars_b);
    let inter = gram_intersection(&grams_a, &grams_b);
    let total_a = chars_a.len() - 1;
    let total_b = chars_b.len() - 1;
    (2 * inter) as f64 / (total_a + total_b) as f64
}

/// 在 `chars` 上滑动定长 `size` 窗口，返回与 `quote_grams` 交集最大的窗口起点与交集数。
fn best_window(
    quote_grams: &HashMap<Bigram, usize>,
    chars: &[char],
    size: usize,
) -> (usize, usize) {
    let mut window: HashMap<Bigram, usize> = HashMap::new();
    let mut inter = 0usize;

    let add = |gram: Bigram, window: &mut HashMap<Bigram, usize>, inter: &mut usize| {
        let count = window.entry(gram).or_insert(0);
        *count += 1;
        if let Some(&q_count) = quote_grams.get(&gram)
            && *count <= q_count
        {
            *inter += 1;
        }
    };

    let remove = |gram: Bigram, window: &mut HashMap<Bigram, usize>, inter: &mut usize| {
        let next_count = if let Some(c) = window.get_mut(&gram) {
            *c -= 1;
            let val = *c;
            if val == 0 {
                window.remove(&gram);
            }
            val
        } else {
            0
        };
        if let Some(&q_count) = quote_grams.get(&gram)
            && next_count < q_count
        {
            *inter = inter.saturating_sub(1);
        }
    };

    for i in 0..size.saturating_sub(1) {
        add((chars[i], chars[i + 1]), &mut window, &mut inter);
    }

    let mut best_start = 0usize;
    let mut best_inter = inter;

    for start in 1..=(chars.len() - size) {
        let entering = (chars[start + size - 2], chars[start + size - 1]);
        let leaving = (chars[start - 1], chars[start]);
        add(entering, &mut window, &mut inter);
        remove(leaving, &mut window, &mut inter);
        if inter > best_inter {
            best_inter = inter;
            best_start = start;
        }
    }

    (best_start, best_inter)
}

/// 模糊匹配尝试的窗口长度：引文归一化长度的 `0.9 / 1.0 / 1.1` 倍。
fn window_sizes(length: usize) -> Vec<usize> {
    let mut sizes = Vec::with_capacity(3);
    for ratio in [0.9_f64, 1.0, 1.1] {
        let size = ((length as f64) * ratio).round().max(2.0) as usize;
        if size >= 2 && !sizes.contains(&size) {
            sizes.push(size);
        }
    }
    sizes
}

/// 块路径 → 文档顺序序号表（首个内容块为 0）。
pub fn block_ordinal_map(doc: &MarkdownDoc) -> HashMap<String, usize> {
    doc.blocks()
        .iter()
        .map(|b| (b.path_key.clone(), b.ordinal))
        .collect()
}

/// 选区快照 → 标注定位段（跨块按文档顺序多段，方向自动归一）。
pub fn selection_to_ranges(doc: &MarkdownDoc, snap: &SelectionSnapshot) -> Vec<AnnotationRange> {
    let Some(anchor_block) = doc.block_by_path(&snap.anchor.block_path) else {
        return Vec::new();
    };
    let Some(focus_block) = doc.block_by_path(&snap.focus.block_path) else {
        return Vec::new();
    };

    if anchor_block.ordinal == focus_block.ordinal {
        let start = snap.anchor.offset.min(snap.focus.offset);
        let end = snap.anchor.offset.max(snap.focus.offset);
        if end > start {
            return vec![AnnotationRange {
                block_path: anchor_block.path.clone(),
                block_name: anchor_block.block_name.clone(),
                start,
                end,
            }];
        }
        return Vec::new();
    }

    let (start_ord, start_off, end_ord, end_off) = if anchor_block.ordinal < focus_block.ordinal {
        (
            anchor_block.ordinal,
            snap.anchor.offset,
            focus_block.ordinal,
            snap.focus.offset,
        )
    } else {
        (
            focus_block.ordinal,
            snap.focus.offset,
            anchor_block.ordinal,
            snap.anchor.offset,
        )
    };

    let mut ranges = Vec::new();
    for ord in start_ord..=end_ord {
        let block = &doc.blocks()[ord];
        let s = if ord == start_ord { start_off } else { 0 };
        let e = if ord == end_ord {
            end_off
        } else {
            utf16_len(&block.text)
        };
        if e > s {
            ranges.push(AnnotationRange {
                block_path: block.path.clone(),
                block_name: block.block_name.clone(),
                start: s,
                end: e,
            });
        }
    }
    ranges
}

/// 锚点提取：由定位段生成 `quote` / `prefix` / `suffix` / 块级与邻接兜底文本 / 章节路径。
///
/// 任一段的块解析不到、定位段为空或引文为空时返回 `None`。
pub fn extract_anchor(doc: &MarkdownDoc, ranges: &[AnnotationRange]) -> Option<AnnotationAnchor> {
    if ranges.is_empty() {
        return None;
    }

    let mut blocks: Vec<&ContentBlock> = Vec::with_capacity(ranges.len());
    for range in ranges {
        let block = doc.block_by_path(&range.block_path)?;
        blocks.push(block);
    }

    let quote = ranges
        .iter()
        .zip(blocks.iter())
        .map(|(r, b)| slice_utf16(&b.text, r.start, r.end))
        .collect::<Vec<_>>()
        .join("\n");

    if quote.is_empty() {
        return None;
    }

    let first = &ranges[0];
    let last = &ranges[ranges.len() - 1];
    let first_block = blocks[0];
    let last_block = blocks[blocks.len() - 1];

    let prefix_start = first.start.saturating_sub(CONTEXT_LENGTH);
    let prefix = slice_utf16(&first_block.text, prefix_start, first.start).to_string();
    let suffix = slice_utf16(&last_block.text, last.end, last.end + CONTEXT_LENGTH).to_string();

    let before_block_text = first_block
        .ordinal
        .checked_sub(1)
        .and_then(|i| doc.block(i))
        .map(|b| take_prefix_utf16(&b.text, NEIGHBOR_LENGTH).to_string())
        .unwrap_or_default();
    let after_block_text = doc
        .block(last_block.ordinal + 1)
        .map(|b| take_prefix_utf16(&b.text, NEIGHBOR_LENGTH).to_string())
        .unwrap_or_default();

    Some(AnnotationAnchor {
        ranges: ranges.to_vec(),
        quote,
        prefix,
        suffix,
        block_text: first_block.text.clone(),
        block_text_tail: if ranges.len() > 1 {
            Some(last_block.text.clone())
        } else {
            None
        },
        before_block_text,
        after_block_text,
        block_path: first.block_path.clone(),
        heading_path: first_block.heading_path.clone(),
        extra: BTreeMap::new(),
    })
}

/// 选区是否完全落在某条标注的定位段内（对应 1.x `rangesContainSelection`）。
pub fn ranges_contain_selection(ranges: &[AnnotationRange], selection: &[AnnotationRange]) -> bool {
    let (Some(head), Some(tail), Some(sel_head), Some(sel_tail)) = (
        ranges.first(),
        ranges.last(),
        selection.first(),
        selection.last(),
    ) else {
        return false;
    };

    if !same_path(&head.block_path, &sel_head.block_path) {
        return false;
    }
    if !same_path(&tail.block_path, &sel_tail.block_path) {
        return false;
    }

    head.start <= sel_head.start && tail.end >= sel_tail.end
}

/// 折叠光标落在某条标注的某一段内（含两端，对应 1.x `rangesContainOffset`）。
pub fn ranges_contain_offset(
    ranges: &[AnnotationRange],
    block_path: &[PathSegment],
    offset: usize,
) -> bool {
    ranges
        .iter()
        .any(|r| same_path(&r.block_path, block_path) && offset >= r.start && offset <= r.end)
}

/// 引文是否切断了行内标记（引文首行不是所在块纯文本的子串，对应 1.x `isFragmentQuote`）。
pub fn is_fragment_quote(annotation: &Annotation) -> bool {
    let quote = &annotation.anchor.quote;
    if quote.is_empty() {
        return false;
    }
    let target = quote.split('\n').next().unwrap_or(quote);
    !inline_plain_text(&annotation.anchor.block_text).contains(target)
}

/// 单块内多候选消歧（对应 1.x `pickOccurrence`）。
fn pick_occurrence(text: &str, annotation: &Annotation) -> Option<usize> {
    let anchor = &annotation.anchor;
    let quote = &anchor.quote;
    let quote_u16 = utf16_len(quote);

    let mut positions = Vec::new();
    let mut from = 0usize;
    while positions.len() < MAX_OCCURRENCES {
        let Some(at) = find_utf16(text, quote, from) else {
            break;
        };
        positions.push(at);
        from = at + 1;
    }

    if positions.is_empty() {
        return None;
    }
    if positions.len() == 1 {
        return Some(positions[0]);
    }

    let original = anchor.ranges.first().map(|r| r.start).unwrap_or(0);
    let prefix_u16 = utf16_len(&anchor.prefix);
    let suffix_u16 = utf16_len(&anchor.suffix);

    let mut best = positions[0];
    let mut best_score = f64::NEG_INFINITY;

    for &pos in &positions {
        let mut score = 0.0;
        if !anchor.prefix.is_empty()
            && slice_utf16(text, pos.saturating_sub(prefix_u16), pos) == anchor.prefix
        {
            score += 2.0;
        }
        if !anchor.suffix.is_empty()
            && slice_utf16(text, pos + quote_u16, pos + quote_u16 + suffix_u16) == anchor.suffix
        {
            score += 2.0;
        }
        let dist = pos.abs_diff(original).min(100) as f64;
        score -= dist / 100.0;

        if score > best_score {
            best_score = score;
            best = pos;
        }
    }

    Some(best)
}

struct QuoteCandidate {
    ordinal: usize,
    index: usize,
}

fn collect_quote_candidates(doc: &MarkdownDoc, quote: &str) -> Vec<QuoteCandidate> {
    let mut candidates = Vec::new();
    for block in doc.blocks() {
        let mut from = 0usize;
        let mut guard = 0usize;
        while guard < MAX_OCCURRENCES {
            let Some(at) = find_utf16(&block.text, quote, from) else {
                break;
            };
            candidates.push(QuoteCandidate {
                ordinal: block.ordinal,
                index: at,
            });
            from = at + 1;
            guard += 1;
        }
    }
    candidates
}

fn pick_best_candidate<'a>(
    candidates: &'a [QuoteCandidate],
    annotation: &Annotation,
    doc: &MarkdownDoc,
    index: Option<&DocIndex>,
) -> &'a QuoteCandidate {
    let anchor = &annotation.anchor;
    let quote_u16 = utf16_len(&anchor.quote);
    let prefix_u16 = utf16_len(&anchor.prefix);
    let suffix_u16 = utf16_len(&anchor.suffix);
    let orig_key = path_key(&anchor.block_path);
    let original_ordinal = match index {
        Some(idx) => idx.ordinal_of(&orig_key).unwrap_or(0),
        None => doc.block_by_key(&orig_key).map(|b| b.ordinal).unwrap_or(0),
    };
    let expected_block_name = anchor.ranges.first().map(|r| r.block_name.as_str());

    let mut best = &candidates[0];
    let mut best_score = f64::NEG_INFINITY;

    for candidate in candidates {
        let block = &doc.blocks()[candidate.ordinal];
        let pos = candidate.index;
        let mut score = 0.0;

        if !anchor.prefix.is_empty()
            && slice_utf16(&block.text, pos.saturating_sub(prefix_u16), pos) == anchor.prefix
        {
            score += 2.0;
        }
        if !anchor.suffix.is_empty()
            && slice_utf16(&block.text, pos + quote_u16, pos + quote_u16 + suffix_u16)
                == anchor.suffix
        {
            score += 2.0;
        }
        if expected_block_name.is_some_and(|name| block.block_name == name) {
            score += 1.0;
        }
        if !anchor.heading_path.is_empty() && block.heading_path == anchor.heading_path {
            score += 1.0;
        }

        let distance = block.ordinal.abs_diff(original_ordinal) as f64;
        score += 1.0 / (1.0 + distance);

        if score > best_score {
            best_score = score;
            best = candidate;
        }
    }

    best
}

struct FuzzyHit {
    ordinal: usize,
    start: usize,
    end: usize,
    score: f64,
}

fn trim_range(block: &ContentBlock, start: usize, end: usize, score: f64) -> FuzzyHit {
    let total = utf16_len(&block.text);
    let mut s = start.min(total);
    let mut e = end.min(total).max(s);

    while s < e {
        let slice = slice_utf16(&block.text, s, e);
        let Some(first) = slice.chars().next() else {
            break;
        };
        if first.is_whitespace() {
            s += first.len_utf16();
        } else {
            break;
        }
    }
    while e > s {
        let slice = slice_utf16(&block.text, s, e);
        let Some(last) = slice.chars().next_back() else {
            break;
        };
        if last.is_whitespace() {
            e -= last.len_utf16();
        } else {
            break;
        }
    }

    FuzzyHit {
        ordinal: block.ordinal,
        start: s,
        end: e,
        score,
    }
}

/// 第 3 段：归一化 + 2-gram Dice 滑窗，取最高分且 `>= 0.75` 的区间。
fn fuzzy_locate(doc: &MarkdownDoc, quote: &str, index: Option<&DocIndex>) -> Option<FuzzyHit> {
    let target = normalize_text(quote);
    if target.chars.len() < 4 {
        return None;
    }

    let quote_grams = gram_counts(&target.chars);
    let quote_gram_total = target.chars.len() - 1;
    let sizes = window_sizes(target.chars.len());
    let min_size = sizes.iter().copied().min().unwrap_or(2);
    let mut best: Option<FuzzyHit> = None;

    for block in doc.blocks() {
        if block.text.is_empty() {
            continue;
        }

        let owned_norm;
        let normalized = match index {
            Some(idx) => idx.blocks()[block.ordinal].normalized(),
            None => {
                owned_norm = normalize_text(&block.text);
                &owned_norm
            }
        };

        if normalized.chars.len() < 2 {
            continue;
        }

        if let Some(idx) = index {
            let block_grams = idx.blocks()[block.ordinal].grams();
            let ceiling = gram_intersection(&quote_grams, block_grams);
            let upper = (2 * ceiling) as f64 / (quote_gram_total + min_size - 1) as f64;
            if upper < FUZZY_THRESHOLD || best.as_ref().is_some_and(|b| upper <= b.score) {
                continue;
            }
        }

        for &size in &sizes {
            if normalized.chars.len() < size {
                continue;
            }
            let (win_start, inter) = best_window(&quote_grams, &normalized.chars, size);
            let score = (2 * inter) as f64 / (quote_gram_total + size - 1) as f64;
            if score < FUZZY_THRESHOLD {
                continue;
            }
            if best.as_ref().is_some_and(|b| score <= b.score) {
                continue;
            }

            let start = normalized.map.get(win_start).copied().unwrap_or(0);
            let end = normalized
                .end_map
                .get(win_start + size - 1)
                .copied()
                .unwrap_or(start + 1);
            best = Some(trim_range(block, start, end, score));
        }
    }

    best
}

/// 第 1 段：原地精确（块路径与偏移都还成立，或单段引文在块内被移动）。
fn relocate_in_place(annotation: &mut Annotation, doc: &MarkdownDoc) -> bool {
    if annotation.anchor.ranges.is_empty() {
        return false;
    }

    let mut blocks: Vec<&ContentBlock> = Vec::with_capacity(annotation.anchor.ranges.len());
    for range in &annotation.anchor.ranges {
        let Some(block) = doc.block_by_path(&range.block_path) else {
            return false;
        };
        blocks.push(block);
    }

    let current = annotation
        .anchor
        .ranges
        .iter()
        .zip(blocks.iter())
        .map(|(r, b)| slice_utf16(&b.text, r.start, r.end))
        .collect::<Vec<_>>()
        .join("\n");

    if current == annotation.anchor.quote {
        return true;
    }

    if annotation.anchor.ranges.len() == 1 {
        let block = blocks[0];
        if let Some(pos) = pick_occurrence(&block.text, annotation) {
            let quote_u16 = utf16_len(&annotation.anchor.quote);
            annotation.anchor.ranges[0].start = pos;
            annotation.anchor.ranges[0].end = pos + quote_u16;
            return true;
        }
    }

    false
}

fn apply_single_range(annotation: &mut Annotation, block: &ContentBlock, start: usize, end: usize) {
    annotation.anchor.ranges = vec![AnnotationRange {
        block_path: block.path.clone(),
        block_name: block.block_name.clone(),
        start,
        end,
    }];
}

/// 重定位后回写 `current_text`，并按 `sent_quote` 给已复制条目写 `content_changed`。
fn refresh_current_text(annotation: &mut Annotation, doc: &MarkdownDoc) {
    let mut parts = Vec::with_capacity(annotation.anchor.ranges.len());
    for range in &annotation.anchor.ranges {
        let Some(block) = doc.block_by_path(&range.block_path) else {
            annotation.current_text = None;
            return;
        };
        parts.push(slice_utf16(&block.text, range.start, range.end));
    }

    let text = parts.join("\n");
    if annotation.copied
        && let Some(ref sent) = annotation.sent_quote
    {
        annotation.content_changed = Some(text != *sent);
    }
    annotation.current_text = Some(text);
}

/// 四段式重定位（命中即停，对应 1.x `relocateAnnotation`）。
///
/// 就地改写 `ranges`、`anchor_state`、`current_text`、`content_changed`；
/// **绝不改写** `quote` 与各层消歧提示字段。全局备注直接忽略、保持原状。
pub fn relocate_annotation(
    annotation: &mut Annotation,
    doc: &MarkdownDoc,
    index: Option<&DocIndex>,
) {
    if annotation.is_global() {
        return;
    }

    let quote = annotation.anchor.quote.clone();
    if quote.is_empty() {
        annotation.anchor_state = AnchorState::Orphaned;
        annotation.current_text = None;
        annotation.content_changed = None;
        return;
    }

    // 1. 原地精确
    if relocate_in_place(annotation, doc) {
        // 「已重定位」是粘性的，不退回 Anchored
        if annotation.anchor_state != AnchorState::Relocated {
            annotation.anchor_state = AnchorState::Anchored;
        }
        refresh_current_text(annotation, doc);
        return;
    }

    // 2. 全域精确
    let candidates = collect_quote_candidates(doc, &quote);
    if !candidates.is_empty() {
        let hit = if candidates.len() == 1 {
            &candidates[0]
        } else {
            pick_best_candidate(&candidates, annotation, doc, index)
        };
        let block = &doc.blocks()[hit.ordinal];
        apply_single_range(annotation, block, hit.index, hit.index + utf16_len(&quote));
        annotation.anchor_state = AnchorState::Relocated;
        refresh_current_text(annotation, doc);
        return;
    }

    // 3. 模糊匹配
    if let Some(fuzzy) = fuzzy_locate(doc, &quote, index) {
        let block = &doc.blocks()[fuzzy.ordinal];
        apply_single_range(annotation, block, fuzzy.start, fuzzy.end);
        annotation.anchor_state = AnchorState::Relocated;
        refresh_current_text(annotation, doc);
        return;
    }

    // 4. 失效
    annotation.anchor_state = AnchorState::Orphaned;
    annotation.current_text = None;
    annotation.content_changed = None;
}

/// 按文档顺序排列标注（失效条目排最后，同块按块内起始偏移，再按原顺序稳定排序）。
pub fn order_annotations_by_document(
    annotations: &[Annotation],
    doc: &MarkdownDoc,
) -> Vec<Annotation> {
    if annotations.is_empty() {
        return Vec::new();
    }

    let ordinals = block_ordinal_map(doc);
    let mut indexed: Vec<(usize, usize, usize, &Annotation)> = annotations
        .iter()
        .enumerate()
        .map(|(order, ann)| {
            let first = ann.anchor.ranges.first();
            let ordinal = if ann.anchor_state == AnchorState::Orphaned || first.is_none() {
                usize::MAX
            } else {
                first
                    .and_then(|r| ordinals.get(&path_key(&r.block_path)).copied())
                    .unwrap_or(usize::MAX)
            };
            let start = first.map(|r| r.start).unwrap_or(0);
            (ordinal, start, order, ann)
        })
        .collect();

    indexed.sort_by_key(|&(ordinal, start, order, _)| (ordinal, start, order));
    indexed
        .into_iter()
        .map(|(_, _, _, ann)| ann.clone())
        .collect()
}

/// 批量计算每条标注在原始 Markdown 中的 1-based 起止行号（对应 1.x `computeLineNumbers`）。
///
/// 失效或无定位段的条目不在返回表中；引文正好在行尾换行处结束时自动回退一行。
pub fn compute_line_numbers(
    annotations: &[Annotation],
    doc: &MarkdownDoc,
) -> HashMap<String, LineSpan> {
    let mut result = HashMap::new();
    for ann in annotations {
        if ann.anchor_state == AnchorState::Orphaned {
            continue;
        }
        let (Some(first), Some(last)) = (ann.anchor.ranges.first(), ann.anchor.ranges.last())
        else {
            continue;
        };
        let (Some(first_block), Some(last_block)) = (
            doc.block_by_path(&first.block_path),
            doc.block_by_path(&last.block_path),
        ) else {
            continue;
        };
        let (Some(start_line), Some(end_line)) = (
            doc.line_number_for_block_offset(first_block, first.start, false),
            doc.line_number_for_block_offset(last_block, last.end, true),
        ) else {
            continue;
        };
        result.insert(
            ann.id.clone(),
            LineSpan {
                start: start_line,
                end: end_line.max(start_line),
            },
        );
    }
    result
}

/// 将一条标注的当前定位段映射为原始 Markdown 字符串中的 UTF-8 字节区间列表
/// （供纯 Rust 宿主层如 Momark `DecorationSet` 绘制高亮用）。
pub fn resolve_to_markdown_bytes(doc: &MarkdownDoc, annotation: &Annotation) -> Vec<Range<usize>> {
    if annotation.is_global() || annotation.anchor_state == AnchorState::Orphaned {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(annotation.anchor.ranges.len());
    for range in &annotation.anchor.ranges {
        if let Some(block) = doc.block_by_path(&range.block_path)
            && let Some(bytes) = block.utf16_range_to_doc_bytes(range.start, range.end)
            && bytes.end > bytes.start
        {
            out.push(bytes);
        }
    }
    out
}
