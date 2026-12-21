//! 写作命令与行内/块级格式化编辑方案。

use std::ops::Range;

use momark_core::Selection;
pub use momark_markdown::paragraph::Kind as ParagraphKind;
use momark_markdown::{Markdown, cells, enter, format, paragraph};
use ropey::Rope;

use super::EditPlan;
use crate::mapping::{LiveLeaf, SourceBridge, is_url, line_end, line_text};

/// 统一的 Markdown 写作命令，覆盖块级样式切换、插入块结构与链接/图片生成。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WritingCommand<'a> {
    /// 切换选中各行的段落/标题/列表/引用类型。
    Paragraph(ParagraphKind),
    /// 将选中行包裹进围栏代码块或数学公式块。
    Fenced(&'a str),
    /// 插入两列 Markdown 表格。
    Table,
    /// 插入水平分隔线（`---`）。
    HorizontalRule,
    /// 将单行选区做成链接或图片；可选带入剪贴板中的网址。
    Link {
        /// 剪贴板当前文本（有效网址时自动填入）。
        clipboard_url: Option<&'a str>,
        /// 是否插入图片语法。
        image: bool,
    },
    /// 替换第 `first..=last` 行并按字节偏移设定新选区。
    ReplaceLines {
        /// 起始行号（含）。
        first: usize,
        /// 结束行号（含）。
        last: usize,
        /// 替换后的文本。
        text: &'a str,
        /// 替换后选中的字节范围（相对 `text`）。
        select: Range<usize>,
    },
    /// 在第 `line` 行下方空一行插入块，光标落于 `caret_byte`。
    InsertBelow {
        /// 基准行号。
        line: usize,
        /// 插入的块文本。
        block: &'a str,
        /// 光标相对 `block` 起点的字节偏移。
        caret_byte: usize,
    },
}

/// 按统一入口规划写作命令，产出原子 [`EditPlan`]。
pub fn plan_writing(
    rope: &Rope,
    selection: Selection,
    command: WritingCommand<'_>,
    crlf: bool,
) -> Option<EditPlan> {
    match command {
        WritingCommand::Paragraph(kind) => Some(plan_paragraph_kind(rope, selection, kind, crlf)),
        WritingCommand::Fenced(fence) => Some(plan_insert_fenced(rope, selection, fence, crlf)),
        WritingCommand::Table => Some(plan_insert_table(rope, selection, crlf)),
        WritingCommand::HorizontalRule => Some(plan_insert_horizontal_rule(rope, selection, crlf)),
        WritingCommand::Link {
            clipboard_url,
            image,
        } => plan_insert_link(rope, selection, clipboard_url, image, crlf),
        WritingCommand::ReplaceLines {
            first,
            last,
            text,
            select,
        } => Some(plan_replace_lines(
            rope,
            first,
            last,
            text.to_owned(),
            select,
            crlf,
        )),
        WritingCommand::InsertBelow {
            line,
            block,
            caret_byte,
        } => Some(plan_insert_below(rope, line, block, caret_byte, crlf)),
    }
}

fn prose_content_start(line: &str) -> usize {
    let mut start = enter::body_start(line).min(line.len());
    let rest = &line[start..];
    let after_hashes = rest.trim_start_matches('#');
    let hashes = rest.len() - after_hashes.len();
    if (1..=6).contains(&hashes) {
        if after_hashes.starts_with([' ', '\t']) {
            start = line.len() - after_hashes.trim_start_matches([' ', '\t']).len();
        } else if after_hashes.is_empty() {
            start = line.len();
        }
    }
    start.min(line.len())
}

fn line_looks_like_non_prose(trimmed: &str) -> bool {
    let bytes = trimmed.as_bytes();
    trimmed.starts_with("```")
        || trimmed.starts_with("~~~")
        || trimmed == "$$"
        || trimmed.starts_with('<')
        || trimmed.starts_with('|')
        || trimmed.ends_with('|')
        || (bytes.len() >= 3
            && matches!(bytes[0], b'-' | b'*' | b'_')
            && bytes
                .iter()
                .all(|&b| b == bytes[0] || matches!(b, b' ' | b'\t')))
}

fn multiline_inline_segments(
    rope: &Rope,
    selection: Selection,
    parsed: Option<&Markdown>,
    live_leaf: Option<&LiveLeaf>,
) -> Option<Vec<(usize, String, Range<usize>)>> {
    if live_leaf.is_some_and(|leaf| !leaf.prose || leaf.table) {
        return None;
    }
    let chars = rope.len_chars();
    let (from, to) = (selection.from().min(chars), selection.to().min(chars));
    let (first_line, last_line, _) = selected_lines(rope, Selection::new(from, to));
    if first_line >= last_line {
        return None;
    }
    let from_byte = rope.char_to_byte(from);
    let to_byte = rope.char_to_byte(to);
    if parsed
        .and_then(|md| md.properties.as_ref())
        .is_some_and(|(prop_end, _)| from_byte < *prop_end)
    {
        return None;
    }
    let bridge = parsed.map(|md| SourceBridge::new(rope, md, 0, None));
    let mut segments = Vec::new();
    for line_idx in first_line..=last_line {
        let text = line_text(rope, line_idx);
        let trimmed = text.trim();
        if trimmed.is_empty() {
            continue;
        }
        let line_start = rope.line_to_byte(line_idx);
        if let Some(bridge) = &bridge {
            let lead = text.len() - text.trim_start().len();
            let probe = line_start + lead;
            if let Some(leaf) = bridge.leaf_at(probe)
                && (!leaf.prose || leaf.table)
            {
                return None;
            }
        } else if line_looks_like_non_prose(trimmed) {
            return None;
        }
        let sel_a = if line_idx == first_line {
            from_byte.saturating_sub(line_start).min(text.len())
        } else {
            0
        };
        let sel_b = if line_idx == last_line {
            to_byte.saturating_sub(line_start).min(text.len())
        } else {
            text.len()
        };
        let start = sel_a.max(prose_content_start(&text));
        if start < sel_b && !text[start..sel_b].trim().is_empty() {
            segments.push((line_idx, text, start..sel_b));
        }
    }
    (!segments.is_empty()).then_some(segments)
}

/// 返回选区内（单行或跨行纯正文）可用于行内格式检查/渲染的逐行正文片段。
pub fn inline_format_segments(
    rope: &Rope,
    selection: Selection,
    parsed: Option<&Markdown>,
    live_leaf: Option<&LiveLeaf>,
) -> Option<Vec<(String, Range<usize>)>> {
    let chars = rope.len_chars();
    let (from, to) = (selection.from().min(chars), selection.to().min(chars));
    let line = rope.char_to_line(from);
    if rope.char_to_line(to) == line {
        if !inline_format_available_in(rope, selection, parsed, live_leaf) {
            return None;
        }
        let start = rope.line_to_byte(line);
        let text = line_text(rope, line);
        let a = (rope.char_to_byte(from) - start).min(text.len());
        let b = (rope.char_to_byte(to) - start).min(text.len());
        return Some(vec![(text, a..b)]);
    }
    let segs = multiline_inline_segments(rope, selection, parsed, live_leaf)?;
    Some(
        segs.into_iter()
            .map(|(_, text, range)| (text, range))
            .collect(),
    )
}

/// 判断当前选区是否允许执行行内格式切换（支持单行正文、表格单个单元格及跨行纯正文/列表/标题）。
pub fn inline_format_available_in(
    rope: &Rope,
    selection: Selection,
    parsed: Option<&Markdown>,
    live_leaf: Option<&LiveLeaf>,
) -> bool {
    let chars = rope.len_chars();
    let (a, b) = (selection.from().min(chars), selection.to().min(chars));
    let line = rope.char_to_line(a);
    if rope.char_to_line(b) == line {
        return match live_leaf {
            Some(leaf) if leaf.table => {
                let start = rope.line_to_byte(line);
                let (a, b) = (rope.char_to_byte(a) - start, rope.char_to_byte(b) - start);
                let text = line_text(rope, line);
                !cells::is_delimiter(&text)
                    && cells::cells(&text)
                        .into_iter()
                        .any(|c| c.segment.start <= a && b <= c.segment.end)
            }
            Some(leaf) => leaf.prose,
            None => true,
        };
    }
    multiline_inline_segments(rope, selection, parsed, live_leaf).is_some()
}

/// 判断当前选区是否允许执行行内格式切换（不依赖解析结果的兼容入口）。
pub fn inline_format_available(
    rope: &Rope,
    selection: Selection,
    live_leaf: Option<&LiveLeaf>,
) -> bool {
    inline_format_available_in(rope, selection, None, live_leaf)
}

/// 规划行内格式切换（`**`、`*`、`` ` ``、`~~`、`==`），支持单行及跨行正文。
pub fn plan_inline_format_in(
    rope: &Rope,
    selection: Selection,
    parsed: Option<&Markdown>,
    live_leaf: Option<&LiveLeaf>,
    mark: &str,
    crlf: bool,
) -> Option<EditPlan> {
    if !inline_format_available_in(rope, selection, parsed, live_leaf) {
        return None;
    }
    let chars = rope.len_chars();
    let (from, to) = (selection.from().min(chars), selection.to().min(chars));
    let line = rope.char_to_line(from);
    if rope.char_to_line(to) == line {
        let start = rope.line_to_byte(line);
        let text = line_text(rope, line);
        let local = |c: usize| (rope.char_to_byte(c) - start).min(text.len());
        let toggled = format::toggle(&text, local(from)..local(to), mark);
        let first = rope.line_to_char(line);
        let chars_to = |s: &str, byte: usize| first + s[..byte].chars().count();
        let (a, b) = (
            chars_to(&text, toggled.range.start),
            chars_to(&text, toggled.range.end),
        );
        let edited = format!(
            "{}{}{}",
            &text[..toggled.range.start],
            toggled.text,
            &text[toggled.range.end..]
        );
        let select = Selection::new(
            chars_to(&edited, toggled.select.start),
            chars_to(&edited, toggled.select.end),
        );
        return Some(EditPlan {
            replace: a..b,
            insert: toggled.text,
            selection: select,
            paste: true,
            slide: false,
        });
    }

    let segments = multiline_inline_segments(rope, selection, parsed, live_leaf)?;
    let enable = !segments
        .iter()
        .all(|(_, text, range)| format::active(text, range.clone(), mark));
    let (first_line, last_line, _) = selected_lines(rope, Selection::new(from, to));

    let mut out = String::new();
    let mut sel_start = None;
    let mut sel_end = 0usize;
    let mut seg_iter = segments.into_iter().peekable();
    for line_idx in first_line..=last_line {
        if line_idx > first_line {
            out.push('\n');
        }
        let line_offset = out.len();
        if let Some((_, text, range)) = seg_iter.next_if(|(idx, _, _)| *idx == line_idx) {
            let toggled = format::set_mark(&text, range, mark, enable);
            out.push_str(&text[..toggled.range.start]);
            out.push_str(&toggled.text);
            out.push_str(&text[toggled.range.end..]);
            if sel_start.is_none() {
                sel_start = Some(line_offset + toggled.select.start);
            }
            sel_end = line_offset + toggled.select.end;
        } else {
            out.push_str(&line_text(rope, line_idx));
        }
    }
    let sel_start = sel_start?;
    Some(plan_replace_lines(
        rope,
        first_line,
        last_line,
        out,
        sel_start..sel_end,
        crlf,
    ))
}

/// 规划行内格式切换（`**`、`*`、`` ` ``、`~~`、`==`）。
pub fn plan_inline_format(
    rope: &Rope,
    selection: Selection,
    live_leaf: Option<&LiveLeaf>,
    mark: &str,
) -> Option<EditPlan> {
    plan_inline_format_in(rope, selection, None, live_leaf, mark, false)
}

/// 计算单选区覆盖的起止行号；无选区时另返回光标在行中的字节偏移。
pub fn selected_lines(rope: &Rope, selection: Selection) -> (usize, usize, Option<usize>) {
    let chars = rope.len_chars();
    let (from, to) = (selection.from().min(chars), selection.to().min(chars));
    let first = rope.char_to_line(from);
    let mut last = rope.char_to_line(to);
    if last > first && to == rope.line_to_char(last) {
        last -= 1;
    }
    let caret = (from == to).then(|| rope.char_to_byte(from) - rope.line_to_byte(first));
    (first, last, caret)
}

/// `text` 前 `byte` 个字节在文档里占的字符数（CRLF 下每个换行多占 1 个字符）。
pub(super) fn chars_in(text: &str, byte: usize, crlf: bool) -> usize {
    let head = &text[..byte];
    head.chars().count() + if crlf { head.matches('\n').count() } else { 0 }
}

/// 构造替换第 `first..=last` 行（不含末行换行符）的 [`EditPlan`]。
pub fn plan_replace_lines(
    rope: &Rope,
    first: usize,
    last: usize,
    text: String,
    select_bytes: Range<usize>,
    crlf: bool,
) -> EditPlan {
    let start = rope.line_to_char(first);
    let end = line_end(rope, last);
    let at = |byte: usize| start + chars_in(&text, byte, crlf);
    let selection = Selection::new(at(select_bytes.start), at(select_bytes.end));
    EditPlan {
        replace: start..end,
        insert: text,
        selection,
        paste: true,
        slide: false,
    }
}

/// 构造在第 `line` 行下方空一行插入块 `block` 的 [`EditPlan`]。
pub fn plan_insert_below(
    rope: &Rope,
    line: usize,
    block: &str,
    caret_byte: usize,
    crlf: bool,
) -> EditPlan {
    let text = format!("{}\n\n{block}", line_text(rope, line));
    let head = text.len() - block.len();
    plan_replace_lines(
        rope,
        line,
        line,
        text,
        head + caret_byte..head + caret_byte,
        crlf,
    )
}

/// 规划段落类型切换（标题、引用、无序/有序/任务列表、普通段落）。
pub fn plan_paragraph_kind(
    rope: &Rope,
    selection: Selection,
    kind: ParagraphKind,
    crlf: bool,
) -> EditPlan {
    let (first, last, caret) = selected_lines(rope, selection);
    let lines: Vec<String> = (first..=last).map(|l| line_text(rope, l)).collect();
    let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
    let changed = paragraph::change(&refs, kind);
    let text = changed
        .iter()
        .map(|l| l.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let select = match caret {
        Some(at) => {
            let line = &changed[0];
            let at = if at >= line.old_start {
                at - line.old_start + line.new_start
            } else {
                line.new_start
            };
            let at = at.min(line.text.len());
            at..at
        }
        None => 0..text.len(),
    };
    plan_replace_lines(rope, first, last, text, select, crlf)
}

/// 规划插入代码块或数学公式块。
pub fn plan_insert_fenced(rope: &Rope, selection: Selection, fence: &str, crlf: bool) -> EditPlan {
    let (first, last, caret) = selected_lines(rope, selection);
    let content = (first..=last)
        .map(|l| line_text(rope, l))
        .collect::<Vec<_>>()
        .join("\n");
    if caret.is_some() && !content.trim().is_empty() {
        let (block, at) = paragraph::fenced(fence, "");
        return plan_insert_below(rope, first, &block, at, crlf);
    }
    let body = if content.trim().is_empty() {
        ""
    } else {
        &content
    };
    let (text, at) = paragraph::fenced(fence, body);
    plan_replace_lines(rope, first, last, text, at..at, crlf)
}

/// 规划插入两列 Markdown 表格。
pub fn plan_insert_table(rope: &Rope, selection: Selection, crlf: bool) -> EditPlan {
    let (first, _, _) = selected_lines(rope, selection);
    let (table, at) = paragraph::table();
    if line_text(rope, first).trim().is_empty() {
        plan_replace_lines(rope, first, first, table, at..at, crlf)
    } else {
        plan_insert_below(rope, first, &table, at, crlf)
    }
}

/// 规划插入水平分隔线（`---`）。
pub fn plan_insert_horizontal_rule(rope: &Rope, selection: Selection, crlf: bool) -> EditPlan {
    let (first, _, _) = selected_lines(rope, selection);
    let (rule, at) = paragraph::horizontal_rule();
    if line_text(rope, first).trim().is_empty() {
        plan_replace_lines(rope, first, first, rule, at..at, crlf)
    } else {
        plan_insert_below(rope, first, &rule, at, crlf)
    }
}

/// 规划清除选中文本中的全部行内 Markdown 格式（粗体、斜体、删除线、高亮、行内代码、行内公式与链接）。
///
/// 若光标在选区内部未覆盖包裹标记（如只选中 `**粗体**` 中的 `粗体`），会自动向外扩展吸收包裹标记。
pub fn plan_clear_inline_format(
    rope: &Rope,
    selection: Selection,
    parsed: Option<&Markdown>,
    live_leaf: Option<&LiveLeaf>,
    crlf: bool,
) -> Option<EditPlan> {
    if selection.is_empty() {
        return None;
    }
    if live_leaf.is_some_and(|leaf| !leaf.prose) {
        return None;
    }
    let chars = rope.len_chars();
    let mut from = selection.from().min(chars);
    let mut to = selection.to().min(chars);
    if from >= to {
        return None;
    }
    // 尽量把紧贴选区两侧的成对包裹标记也吸收进替换范围。
    if rope.char_to_line(from) == rope.char_to_line(to) {
        let line_idx = rope.char_to_line(from);
        let line_start = rope.line_to_byte(line_idx);
        let line = line_text(rope, line_idx);
        let mut a = (rope.char_to_byte(from) - line_start).min(line.len());
        let mut b = (rope.char_to_byte(to) - line_start).min(line.len());
        loop {
            let mut expanded = false;
            for mark in ["**", "__", "~~", "==", "`", "$", "*", "_"] {
                if line[..a].ends_with(mark) && line[b..].starts_with(mark) {
                    a -= mark.len();
                    b += mark.len();
                    expanded = true;
                    break;
                }
            }
            if !expanded
                && line[..a].ends_with('[')
                && line[b..].starts_with("](")
                && let Some(close) = find_link_dest_end(&line[b + 2..])
            {
                a -= 1;
                b = b + 2 + close + 1;
                expanded = true;
            }
            if !expanded {
                break;
            }
        }
        from = rope.byte_to_char(line_start + a);
        to = rope.byte_to_char(line_start + b);
    }
    // 若解析树可用，同时合并隐藏标记边界（如未展开的行内标记）。
    if let Some(md) = parsed {
        let op =
            crate::clipboard::operation_range(rope, Selection::new(from, to), Some(md), true, None);
        if op.start <= from && op.end >= to {
            from = op.start;
            to = op.end;
        }
    }
    let raw = rope.slice(from..to).to_string();
    let stripped = strip_inline_markdown(&raw);
    if stripped == raw {
        return None;
    }
    let new_len = chars_in(&stripped, stripped.len(), crlf);
    Some(EditPlan {
        replace: from..to,
        insert: stripped,
        selection: Selection::new(from, from + new_len),
        paste: true,
        slide: false,
    })
}

/// 规划在文档字节偏移 `hint_byte` 附近将 Markdown 链接（`[text](url)`、`[[note|alias]]`、`<url>`）
/// 还原为纯文字标签。
pub fn plan_unlink_markdown_link(
    rope: &Rope,
    hint_byte: usize,
    target_url: &str,
    crlf: bool,
) -> Option<EditPlan> {
    let len = rope.len_bytes();
    if len == 0 {
        return None;
    }
    let clamped = hint_byte.min(len);
    let line_idx = rope.byte_to_line(clamped);
    let line_start = rope.line_to_byte(line_idx);
    let line = line_text(rope, line_idx);
    let rel = clamped.saturating_sub(line_start).min(line.len());

    let (span, label) = find_link_span_in_line(&line, rel, target_url)?;
    let from = rope.byte_to_char(line_start + span.start);
    let to = rope.byte_to_char(line_start + span.end);
    let inserted_chars = chars_in(&label, label.len(), crlf);
    Some(EditPlan {
        replace: from..to,
        insert: label,
        selection: Selection::point(from + inserted_chars),
        paste: true,
        slide: false,
    })
}

fn find_link_dest_end(rest: &str) -> Option<usize> {
    let mut depth = 0usize;
    let mut escaped = false;
    for (i, ch) in rest.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' => escaped = true,
            '(' => depth += 1,
            ')' if depth == 0 => return Some(i),
            ')' => depth -= 1,
            '\n' | '\r' => return None,
            _ => {}
        }
    }
    None
}

fn find_link_span_in_line(
    line: &str,
    rel: usize,
    target_url: &str,
) -> Option<(Range<usize>, String)> {
    let mut candidates: Vec<(Range<usize>, String, bool)> = Vec::new();
    let bytes = line.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        // 1. Wikilink `[[target]]` 或 `[[target|alias]]`
        if bytes[i..].starts_with(b"[[")
            && (i == 0 || bytes[i - 1] != b'!')
            && let Some(close) = line[i + 2..].find("]]")
        {
            let inner = &line[i + 2..i + 2 + close];
            let (dest, label) = match inner.split_once('|') {
                Some((d, a)) => (d.trim(), a.trim()),
                None => (inner.trim(), inner.trim()),
            };
            let matches_url = target_url
                .strip_prefix(momark_markdown::note_links::WIKI_TARGET)
                .or_else(|| target_url.strip_prefix("wiki:"))
                .is_some_and(|w| w == dest)
                || target_url == dest;
            candidates.push((i..i + 2 + close + 2, label.to_owned(), matches_url));
            i += 2 + close + 2;
            continue;
        }
        // 2. 标准行内链接 `[label](dest)`（跳过图片 `![...](...)`）
        if bytes[i] == b'['
            && (i == 0 || bytes[i - 1] != b'!')
            && let Some(mid) = line[i + 1..].find("](")
        {
            let label = &line[i + 1..i + 1 + mid];
            let dest_start = i + 1 + mid + 2;
            if let Some(end_rel) = find_link_dest_end(&line[dest_start..]) {
                let dest_raw = line[dest_start..dest_start + end_rel].trim();
                let dest_clean = dest_raw
                    .split_whitespace()
                    .next()
                    .unwrap_or(dest_raw)
                    .trim_matches(|c| c == '<' || c == '>');
                let matches_url = dest_clean == target_url || dest_raw == target_url;
                candidates.push((i..dest_start + end_rel + 1, label.to_owned(), matches_url));
                i = dest_start + end_rel + 1;
                continue;
            }
        }
        // 3. 自动链接 `<https://...>`
        if bytes[i] == b'<'
            && let Some(close) = line[i + 1..].find('>')
        {
            let inner = &line[i + 1..i + 1 + close];
            if is_url(inner) || inner.contains('@') {
                let matches_url = inner == target_url
                    || target_url
                        .strip_prefix("mailto:")
                        .is_some_and(|m| m == inner);
                candidates.push((i..i + 1 + close + 1, inner.to_owned(), matches_url));
                i += 1 + close + 1;
                continue;
            }
        }
        i += line[i..].chars().next().map_or(1, char::len_utf8);
    }

    // 优先命中包含 rel 且匹配 URL 的项，其次包含 rel，其次匹配 URL 且离 rel 最近。
    let dist = |r: &Range<usize>| {
        if rel < r.start {
            r.start - rel
        } else {
            rel.saturating_sub(r.end)
        }
    };
    candidates
        .iter()
        .filter(|(r, _, m)| *m && r.start <= rel && rel <= r.end)
        .min_by_key(|(r, _, _)| r.len())
        .or_else(|| {
            candidates
                .iter()
                .filter(|(r, _, _)| r.start <= rel && rel <= r.end)
                .min_by_key(|(r, _, _)| r.len())
        })
        .or_else(|| {
            candidates
                .iter()
                .filter(|(_, _, m)| *m)
                .min_by_key(|(r, _, _)| dist(r))
        })
        .map(|(r, l, _)| (r.clone(), l.clone()))
}

/// 递归剥离一段文字中的所有行内 Markdown 格式标记，仅保留可见纯文字。
fn strip_inline_markdown(input: &str) -> String {
    let mut current = input.to_owned();
    for _ in 0..8 {
        let next = strip_inline_pass(&current);
        if next == current {
            break;
        }
        current = next;
    }
    current
}

fn strip_inline_pass(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        // 1. Wikilink `[[target|alias]]` / `[[target]]`
        if bytes[i..].starts_with(b"[[")
            && (i == 0 || bytes[i - 1] != b'!')
            && let Some(close) = input[i + 2..].find("]]")
        {
            let inner = &input[i + 2..i + 2 + close];
            let label = inner.split_once('|').map_or(inner, |(_, a)| a);
            out.push_str(label);
            i += 2 + close + 2;
            continue;
        }
        // 2. 链接 `[label](url)`（不破坏图片 `![alt](src)`）
        if bytes[i] == b'['
            && (i == 0 || bytes[i - 1] != b'!')
            && let Some(mid) = input[i + 1..].find("](")
        {
            let label = &input[i + 1..i + 1 + mid];
            let dest_start = i + 1 + mid + 2;
            if let Some(end_rel) = find_link_dest_end(&input[dest_start..]) {
                out.push_str(label);
                i = dest_start + end_rel + 1;
                continue;
            }
        }
        // 3. 成对定界符（先双字符后单字符）
        let mut matched_pair = false;
        for mark in ["***", "___", "**", "__", "~~", "==", "`", "$", "*", "_"] {
            let mlen = mark.len();
            if input[i..].starts_with(mark) {
                // 对单下划线避免拆裂 snake_case 标识符
                if mark == "_"
                    && i > 0
                    && input[..i]
                        .chars()
                        .next_back()
                        .is_some_and(char::is_alphanumeric)
                {
                    continue;
                }
                if let Some(rel_end) = input[i + mlen..].find(mark)
                    && rel_end > 0
                {
                    let inner = &input[i + mlen..i + mlen + rel_end];
                    if !inner.contains('\n') {
                        out.push_str(inner);
                        i += mlen + rel_end + mlen;
                        matched_pair = true;
                        break;
                    }
                }
            }
        }
        if matched_pair {
            continue;
        }
        let ch = input[i..].chars().next().unwrap_or('\0');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// 规划插入链接或图片标记（若 `clipboard_url` 是有效网址则自动填入）。
pub fn plan_insert_link(
    rope: &Rope,
    selection: Selection,
    clipboard_url: Option<&str>,
    image: bool,
    crlf: bool,
) -> Option<EditPlan> {
    let chars = rope.len_chars();
    let (from, to) = (selection.from().min(chars), selection.to().min(chars));
    let text = rope.slice(from..to).to_string();
    if text.contains('\n') {
        return None;
    }
    let url = clipboard_url.map(str::trim).filter(|u| is_url(u));
    let (link, select) = paragraph::link(&text, url, image);
    let at = |byte: usize| from + chars_in(&link, byte, crlf);
    let selection = Selection::new(at(select.start), at(select.end));
    Some(EditPlan {
        replace: from..to,
        insert: link,
        selection,
        paste: true,
        slide: false,
    })
}

/// 虚拟空尾激活时，按内核动作路由结果执行的状态迁移与宿主动作。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VirtualTailKeyAction {
    /// 退出虚拟空尾并消费按键（不再触发正文退格/左移/上移）。
    ClearAndConsume,
    /// 退出虚拟空尾并继续执行向上翻页。
    ClearAndPageUp,
    /// 保持在虚拟空尾且消费按键（末尾右移/下移/前删无操作）。
    Consume,
    /// 透传给编辑框处理常规空格或围栏字符输入。
    PassThrough,
    /// 交由编辑器插入真实换行。
    InsertNewline,
    /// 退出虚拟空尾并回退到常规按键处理。
    ClearAndFallback,
}

/// 将实时按键动作映射为虚拟空尾状态下的处理意图。
pub fn route_virtual_tail_key(action: super::LiveKeyAction) -> VirtualTailKeyAction {
    use super::LiveKeyAction;
    match action {
        LiveKeyAction::Backspace
        | LiveKeyAction::Horizontal { right: false }
        | LiveKeyAction::Vertical {
            down: false,
            page: false,
        }
        | LiveKeyAction::LineEdge { .. } => VirtualTailKeyAction::ClearAndConsume,
        LiveKeyAction::Vertical {
            down: false,
            page: true,
        } => VirtualTailKeyAction::ClearAndPageUp,
        LiveKeyAction::Horizontal { right: true }
        | LiveKeyAction::Vertical { down: true, .. }
        | LiveKeyAction::Delete => VirtualTailKeyAction::Consume,
        LiveKeyAction::SpaceRule | LiveKeyAction::FenceChar(_) | LiveKeyAction::InlinePair(_) => {
            VirtualTailKeyAction::PassThrough
        }
        LiveKeyAction::Enter { .. } => VirtualTailKeyAction::InsertNewline,
        _ => VirtualTailKeyAction::ClearAndFallback,
    }
}

/// 检查由 [`inline_format_segments`] 产出的行内选区片段是否全部应用了指定格式标记。
pub fn inline_mark_active(segments: &[(String, Range<usize>)], mark: &str) -> bool {
    !segments.is_empty()
        && segments
            .iter()
            .all(|(text, range)| format::active(text, range.clone(), mark))
}

/// 检查由 [`inline_format_segments`] 产出的单行片段是否正好落在 Markdown 链接文本内部。
pub fn inline_link_active(segments: &[(String, Range<usize>)]) -> bool {
    matches!(
        segments,
        [(text, range)] if text[..range.start].ends_with('[') && text[range.end..].starts_with("](")
    )
}

/// 光标占位符 `\u{1}`，用于内部与 `/` 片段模板展开。
pub const SNIPPET_CARET_MARKER: char = '\u{1}';

/// 展开后的片段文本与对应的字节/字符光标偏移。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpandedSnippet {
    /// 移除光标占位符后待写入的文本。
    pub text: String,
    /// 光标在 [`Self::text`] 中的 UTF-8 字节偏移（适用于整行或块级替换）。
    pub caret_byte: usize,
    /// 光标在 [`Self::text`] 中的字符偏移（适用于行内插入）。
    pub caret_chars: usize,
}

/// 解析片段正文中的 `\u{1}` 或首个 `$0` 占位符，返回纯文本与安全的字节/字符光标位置。
pub fn expand_snippet(body: &str) -> ExpandedSnippet {
    let text_with_marker = if body.contains(SNIPPET_CARET_MARKER) {
        std::borrow::Cow::Borrowed(body)
    } else if let Some(pos) = body.find("$0") {
        let mut replaced = String::with_capacity(body.len());
        replaced.push_str(&body[..pos]);
        replaced.push(SNIPPET_CARET_MARKER);
        replaced.push_str(&body[pos + 2..]);
        std::borrow::Cow::Owned(replaced)
    } else {
        std::borrow::Cow::Borrowed(body)
    };
    let at = text_with_marker
        .find(SNIPPET_CARET_MARKER)
        .unwrap_or(text_with_marker.len());
    let head = &text_with_marker[..at];
    let caret_chars = head.chars().count();
    let mut text = String::with_capacity(text_with_marker.len());
    text.push_str(head);
    let caret_byte = text.len();
    for ch in text_with_marker[at..].chars() {
        if ch != SNIPPET_CARET_MARKER {
            text.push(ch);
        }
    }
    ExpandedSnippet {
        text,
        caret_byte,
        caret_chars,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::LiveKeyAction;

    #[test]
    fn virtual_tail_routing_covers_all_navigation_and_edit_cases() {
        assert_eq!(
            route_virtual_tail_key(LiveKeyAction::Backspace),
            VirtualTailKeyAction::ClearAndConsume
        );
        assert_eq!(
            route_virtual_tail_key(LiveKeyAction::Horizontal { right: false }),
            VirtualTailKeyAction::ClearAndConsume
        );
        assert_eq!(
            route_virtual_tail_key(LiveKeyAction::Vertical {
                down: false,
                page: false
            }),
            VirtualTailKeyAction::ClearAndConsume
        );
        assert_eq!(
            route_virtual_tail_key(LiveKeyAction::LineEdge { end: true }),
            VirtualTailKeyAction::ClearAndConsume
        );
        assert_eq!(
            route_virtual_tail_key(LiveKeyAction::Vertical {
                down: false,
                page: true
            }),
            VirtualTailKeyAction::ClearAndPageUp
        );
        assert_eq!(
            route_virtual_tail_key(LiveKeyAction::Horizontal { right: true }),
            VirtualTailKeyAction::Consume
        );
        assert_eq!(
            route_virtual_tail_key(LiveKeyAction::Vertical {
                down: true,
                page: false
            }),
            VirtualTailKeyAction::Consume
        );
        assert_eq!(
            route_virtual_tail_key(LiveKeyAction::Delete),
            VirtualTailKeyAction::Consume
        );
        assert_eq!(
            route_virtual_tail_key(LiveKeyAction::SpaceRule),
            VirtualTailKeyAction::PassThrough
        );
        assert_eq!(
            route_virtual_tail_key(LiveKeyAction::FenceChar('`')),
            VirtualTailKeyAction::PassThrough
        );
        assert_eq!(
            route_virtual_tail_key(LiveKeyAction::Enter { shift: false }),
            VirtualTailKeyAction::InsertNewline
        );
        assert_eq!(
            route_virtual_tail_key(LiveKeyAction::TabOrListShift { reverse: false }),
            VirtualTailKeyAction::ClearAndFallback
        );
    }

    #[test]
    fn inline_mark_and_link_active_checks_segments() {
        let single = vec![("hello **world**!".to_owned(), 8..13)];
        assert!(inline_mark_active(&single, "**"));
        assert!(!inline_mark_active(&single, "*"));
        let mixed = vec![("**one**".to_owned(), 2..5), ("two".to_owned(), 0..3)];
        assert!(!inline_mark_active(&mixed, "**"));
        assert!(!inline_mark_active(&[], "**"));

        let link = vec![("[label](https://example.com)".to_owned(), 1..6)];
        assert!(inline_link_active(&link));
        assert!(!inline_link_active(&single));
    }

    #[test]
    fn expand_snippet_handles_utf8_and_placeholders() {
        let dollar = expand_snippet("中文$0测试");
        assert_eq!(dollar.text, "中文测试");
        assert_eq!(dollar.caret_byte, "中文".len());
        assert_eq!(dollar.caret_chars, 2);
        assert!(dollar.text.is_char_boundary(dollar.caret_byte));

        let marker = expand_snippet("> [!NOTE]\n> \u{1}");
        assert_eq!(marker.text, "> [!NOTE]\n> ");
        assert_eq!(marker.caret_byte, marker.text.len());
        assert_eq!(marker.caret_chars, 12);

        let plain = expand_snippet("abc");
        assert_eq!(plain.text, "abc");
        assert_eq!(plain.caret_byte, 3);
        assert_eq!(plain.caret_chars, 3);
    }
}
