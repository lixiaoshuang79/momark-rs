//! Markdown 原文解析与块树模型。
//!
//! 墨记 1.x 的锚定与快照直接操作 Muya 编辑器的内存块树（`ScrollPage` / `jsonState`）。
//! 本模块把任意 Markdown 原文字符串解析为与 1.x 同构的块树（[`DocNode`]）与扁平内容块
//! 列表（[`ContentBlock`]），使锚定重定位、样式快照与行号计算完全脱离界面与编辑器实例，
//! 并且保留每个内容块在原始 Markdown 中的精确字节映射。

use crate::types::{BlockPath, PathSegment, SnapshotKind, TableCellCoord};
use crate::utf16::{byte_to_utf16_offset, utf16_len, utf16_to_byte_offset};
use pulldown_cmark::{Alignment, CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use std::ops::Range;

/// 单个树节点的元信息（对应 1.x `IStateNode.meta`）。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NodeMeta {
    /// 标题级别（1–6）。
    pub level: Option<u8>,
    /// 代码块 info string 首词。
    pub lang: Option<String>,
    /// 任务列表项勾选态。
    pub checked: Option<bool>,
    /// 有序列表起始编号。
    pub list_start: Option<u64>,
    /// 表格列对齐方式。
    pub alignments: Vec<Alignment>,
}

/// 通用块树节点（对应 1.x `IStateNode`，用于样式快照剪枝与最小 Markdown 序列化）。
#[derive(Debug, Clone, PartialEq)]
pub struct DocNode {
    /// 节点类型名，沿用 1.x 命名：`"atx-heading"`、`"setext-heading"`、`"paragraph"`、
    /// `"block-quote"`、`"bullet-list"`、`"order-list"`、`"task-list"`、`"list-item"`、
    /// `"task-list-item"`、`"table"`、`"table.row"`、`"table.cell"`、`"code-block"`、
    /// `"math-block"`、`"html-block"`、`"frontmatter"`、`"footnote"`。
    pub name: String,
    /// 节点元信息。
    pub meta: NodeMeta,
    /// 叶子内容节点的源码文本（容器节点为 `None`）。
    pub text: Option<String>,
    /// 容器节点的子节点列表。
    pub children: Vec<DocNode>,
    /// 该节点在原始 Markdown 中的字节范围（用于定位与行号映射）。
    pub source_range: Range<usize>,
    /// 叶子文本每一行在原始 Markdown 中的字节区间（按 `\n` 切分，与 `text.split('\n')` 一一对应）。
    pub line_spans: Vec<Range<usize>>,
}

/// 非递归析构：极深的嵌套（如上万层引用）逐层递归释放会压爆栈。
impl Drop for DocNode {
    fn drop(&mut self) {
        let mut stack = std::mem::take(&mut self.children);
        while let Some(mut node) = stack.pop() {
            stack.append(&mut node.children);
        }
    }
}

impl DocNode {
    fn container(name: &str, meta: NodeMeta, source_range: Range<usize>) -> Self {
        Self {
            name: name.to_string(),
            meta,
            text: None,
            children: Vec::new(),
            source_range,
            line_spans: Vec::new(),
        }
    }

    fn leaf(
        name: &str,
        meta: NodeMeta,
        text: String,
        source_range: Range<usize>,
        line_spans: Vec<Range<usize>>,
    ) -> Self {
        Self {
            name: name.to_string(),
            meta,
            text: Some(text),
            children: Vec::new(),
            source_range,
            line_spans,
        }
    }
}

/// 扁平化的内容块（对应 1.x `Content` 叶子块）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentBlock {
    /// 在文档中的内容块顺序号（从 0 起）。
    pub ordinal: usize,
    /// 块路径（与 1.x `TBlockPath` 同构，例如 `[0, "text"]`、`[3, "children", 1, "children", 0, "text"]`）。
    pub path: BlockPath,
    /// 块路径的规范字符串键（`JSON.stringify(path)`）。
    pub path_key: String,
    /// 块名称（如 `"paragraph.content"`、`"atxheading.content"`、`"table.cell.content"`、`"codeblock.content"`）。
    pub block_name: String,
    /// 从顶层块到本叶子的节点名链。
    pub trail: Vec<String>,
    /// 块样式归类。
    pub kind: SnapshotKind,
    /// 块内源码文本（与 1.x `block.text` 口径一致）。
    pub text: String,
    /// 所在章节的标题纯文本路径。
    pub heading_path: Vec<String>,
    /// 标题级别（`kind == Heading`）。
    pub level: Option<u8>,
    /// 代码块语言首词（`kind == Code`）。
    pub lang: Option<String>,
    /// 任务项勾选态（`kind == Task`）。
    pub checked: Option<bool>,
    /// 表格单元格坐标（`kind == Table`）。
    pub cell: Option<TableCellCoord>,
    /// 块在原始 Markdown 中的整体字节区间。
    pub source_range: Range<usize>,
    /// `text` 每一行在原始 Markdown 中的字节区间（用于精确换算字节偏移与行号）。
    pub line_spans: Vec<Range<usize>>,
}

impl ContentBlock {
    /// 将本块内的 UTF-16 偏移换算为原始 Markdown 文档中的 UTF-8 字节偏移。
    pub fn utf16_to_doc_byte(&self, utf16_offset: usize) -> Option<usize> {
        let local_byte = utf16_to_byte_offset(&self.text, utf16_offset);
        self.local_byte_to_doc_byte(local_byte)
    }

    /// 将本块 `text` 内的 UTF-8 字节偏移换算为原始 Markdown 文档中的 UTF-8 字节偏移。
    pub fn local_byte_to_doc_byte(&self, local_byte: usize) -> Option<usize> {
        if self.line_spans.is_empty() {
            return Some(
                self.source_range
                    .start
                    .saturating_add(local_byte)
                    .min(self.source_range.end),
            );
        }

        let clamped = local_byte.min(self.text.len());
        let mut cursor = 0usize;
        for (line_idx, line) in self.text.split('\n').enumerate() {
            let line_end = cursor + line.len();
            let span = self
                .line_spans
                .get(line_idx)
                .cloned()
                .unwrap_or_else(|| self.source_range.clone());
            if clamped <= line_end {
                let offset_in_line = clamped - cursor;
                return Some((span.start + offset_in_line).min(span.end));
            }
            // 若正好指向行尾的 `\n` 之后的下一行起点，由下一轮处理；
            // 若已经是最后一行则落在末尾。
            cursor = line_end + 1;
        }
        self.line_spans.last().map(|s| s.end)
    }

    /// 将本块内的 UTF-16 半开区间 `[start, end)` 换算为原始 Markdown 中的 UTF-8 字节区间。
    pub fn utf16_range_to_doc_bytes(&self, start: usize, end: usize) -> Option<Range<usize>> {
        let b_start = self.utf16_to_doc_byte(start)?;
        let b_end = self.utf16_to_doc_byte(end.max(start))?;
        Some(b_start..b_end.max(b_start))
    }
}

/// 解析后的 Markdown 文档视图。
#[derive(Debug, Clone)]
pub struct MarkdownDoc {
    source: String,
    nodes: Vec<DocNode>,
    blocks: Vec<ContentBlock>,
    /// 每行起始字节偏移（0-based 索引对应 1-based 行号 `idx + 1`）。
    line_starts: Vec<usize>,
}

impl MarkdownDoc {
    /// 解析 Markdown 原文，构建块树与内容块索引。
    pub fn parse(markdown: &str) -> Self {
        let source = markdown.to_string();
        let line_starts = compute_line_starts(&source);
        let nodes = parse_doc_nodes(&source);
        let blocks = flatten_blocks(&nodes);
        Self {
            source,
            nodes,
            blocks,
            line_starts,
        }
    }

    /// 原始 Markdown 源码。
    pub fn source(&self) -> &str {
        &self.source
    }

    /// 顶层块树节点列表。
    pub fn nodes(&self) -> &[DocNode] {
        &self.nodes
    }

    /// 按文档深度优先顺序排列的所有内容块。
    pub fn blocks(&self) -> &[ContentBlock] {
        &self.blocks
    }

    /// 按块路径查找内容块。
    pub fn block_by_path(&self, path: &[PathSegment]) -> Option<&ContentBlock> {
        let key = path_key(path);
        self.blocks.iter().find(|b| b.path_key == key)
    }

    /// 按路径键查找内容块。
    pub fn block_by_key(&self, key: &str) -> Option<&ContentBlock> {
        self.blocks.iter().find(|b| b.path_key == key)
    }

    /// 按内容块下标访问。
    pub fn block(&self, ordinal: usize) -> Option<&ContentBlock> {
        self.blocks.get(ordinal)
    }

    /// 查找原始 Markdown 中某个字节偏移所在的 1-based 行号。
    pub fn line_number_at_byte(&self, byte_offset: usize) -> usize {
        let clamped = byte_offset.min(self.source.len());
        match self.line_starts.binary_search(&clamped) {
            Ok(idx) => idx + 1,
            Err(idx) => idx.max(1),
        }
    }

    /// 计算块内起点 / 终点偏移对应的 1-based 行号。
    ///
    /// 当 `is_end` 为 `true` 且落点紧跟换行符 `\n`（引文正好包含行尾换行）时，
    /// 与 1.x `computeLineNumbers` 一致回退一行。
    pub fn line_number_for_block_offset(
        &self,
        block: &ContentBlock,
        utf16_offset: usize,
        is_end: bool,
    ) -> Option<usize> {
        let local_byte = utf16_to_byte_offset(&block.text, utf16_offset);
        if is_end && local_byte > 0 && block.text.as_bytes().get(local_byte - 1) == Some(&b'\n') {
            let prev_doc_byte = block.local_byte_to_doc_byte(local_byte - 1)?;
            return Some(self.line_number_at_byte(prev_doc_byte));
        }

        let doc_byte = block.local_byte_to_doc_byte(local_byte)?;
        let mut line = self.line_number_at_byte(doc_byte);
        if is_end
            && doc_byte > 0
            && self.source.as_bytes().get(doc_byte - 1) == Some(&b'\n')
            && line > 1
        {
            line -= 1;
        }
        Some(line)
    }

    /// 给定原始 Markdown 中的字节区间 `[byte_start, byte_end)`，反查覆盖到的内容块区间
    /// （供原生编辑器从文档字节选区创建标注用）。
    pub fn byte_range_to_ranges(
        &self,
        byte_start: usize,
        byte_end: usize,
    ) -> Vec<crate::types::AnnotationRange> {
        let (start, end) = if byte_start <= byte_end {
            (byte_start, byte_end)
        } else {
            (byte_end, byte_start)
        };
        if start == end {
            return Vec::new();
        }

        let mut out = Vec::new();
        for block in &self.blocks {
            if block.source_range.end <= start || block.source_range.start >= end {
                continue;
            }
            if let Some((u16_s, u16_e)) = doc_bytes_to_block_utf16_range(block, start, end)
                && u16_e > u16_s
            {
                out.push(crate::types::AnnotationRange {
                    block_path: block.path.clone(),
                    block_name: block.block_name.clone(),
                    start: u16_s,
                    end: u16_e,
                });
            }
        }
        out
    }
}

/// 将文档字节区间映射回单个内容块内的 UTF-16 偏移区间。
fn doc_bytes_to_block_utf16_range(
    block: &ContentBlock,
    doc_start: usize,
    doc_end: usize,
) -> Option<(usize, usize)> {
    let mut local_start: Option<usize> = None;
    let mut local_end: Option<usize> = None;
    let mut cursor = 0usize;

    let lines: Vec<&str> = block.text.split('\n').collect();
    for (idx, line) in lines.iter().enumerate() {
        let span = block
            .line_spans
            .get(idx)
            .cloned()
            .unwrap_or_else(|| block.source_range.clone());
        let line_byte_start = cursor;
        let line_byte_end = cursor + line.len();

        let ov_start = doc_start.max(span.start);
        let ov_end = doc_end.min(span.end);
        if ov_start < ov_end {
            let ls = line_byte_start + (ov_start - span.start).min(line.len());
            let le = line_byte_start + (ov_end - span.start).min(line.len());
            if local_start.is_none() {
                local_start = Some(ls);
            }
            local_end = Some(le);
        } else if doc_start <= span.end && doc_end > span.end && idx + 1 < lines.len() {
            // 跨行覆盖了行尾换行符
            if local_start.is_none() {
                local_start = Some(line_byte_end);
            }
            local_end = Some(line_byte_end + 1);
        }

        cursor = line_byte_end + 1;
    }

    let (ls, le) = (local_start?, local_end?);
    if le <= ls {
        return None;
    }
    Some((
        byte_to_utf16_offset(&block.text, ls),
        byte_to_utf16_offset(&block.text, le),
    ))
}

/// 块路径的字符串键（与 1.x `JSON.stringify(path)` 一致）。
pub fn path_key(path: &[PathSegment]) -> String {
    serde_json::to_string(path).unwrap_or_default()
}

/// 比较两条块路径是否完全相同。
pub fn same_path(a: &[PathSegment], b: &[PathSegment]) -> bool {
    a == b
}

/// 沿 `trail` 推导块样式归类（对应 1.x `snapshot.ts:kindOfTrail`）。
pub fn kind_of_trail<S: AsRef<str>>(trail: &[S]) -> SnapshotKind {
    let leaf = trail.last().map(AsRef::as_ref).unwrap_or("");
    match leaf {
        "atx-heading" | "setext-heading" => return SnapshotKind::Heading,
        "code-block" => return SnapshotKind::Code,
        "math-block" => return SnapshotKind::Math,
        "html-block" => return SnapshotKind::Html,
        "diagram" => return SnapshotKind::Diagram,
        "frontmatter" => return SnapshotKind::Frontmatter,
        _ => {}
    }

    if trail.iter().any(|s| s.as_ref() == "table") {
        return SnapshotKind::Table;
    }

    for item in trail.iter().rev().skip(1) {
        match item.as_ref() {
            "task-list" => return SnapshotKind::Task,
            "bullet-list" | "order-list" => return SnapshotKind::List,
            "block-quote" => return SnapshotKind::Quote,
            "footnote" => return SnapshotKind::Footnote,
            _ => {}
        }
    }

    if leaf == "paragraph" {
        SnapshotKind::Paragraph
    } else {
        SnapshotKind::Other
    }
}

/// 将单行行内 Markdown 转为渲染后的纯文本（去除 `**`/`*`/`_`/`~`/`` ` ``/链接 URL 等）。
///
/// 对应 1.x `anchor.ts:plainTextOf`（单行版本）。通过前置安全哨兵防止
/// `1. xxx` / `- xxx` / `# xxx` / `> xxx` 被误解析为块级语法。
pub fn inline_plain_text(source: &str) -> String {
    if source.is_empty() {
        return String::new();
    }

    let mut result = String::new();
    for (idx, line) in source.split('\n').enumerate() {
        if idx > 0 {
            result.push('\n');
        }
        if line.is_empty() {
            continue;
        }
        result.push_str(&inline_plain_single_line(line));
    }
    result
}

fn inline_plain_single_line(line: &str) -> String {
    const GUARD: &str = "mUy ";
    let mut wrapped = String::with_capacity(GUARD.len() + line.len());
    wrapped.push_str(GUARD);
    wrapped.push_str(line);

    let opts = Options::ENABLE_STRIKETHROUGH | Options::ENABLE_MATH;
    let parser = Parser::new_ext(&wrapped, opts);

    let mut out = String::with_capacity(line.len());
    for event in parser {
        match event {
            Event::Text(t) | Event::Code(t) | Event::InlineMath(t) | Event::DisplayMath(t) => {
                out.push_str(&t);
            }
            Event::SoftBreak => out.push('\n'),
            Event::HardBreak => out.push('\n'),
            Event::Html(h) | Event::InlineHtml(h) => out.push_str(&h),
            Event::FootnoteReference(r) => {
                out.push_str("[^");
                out.push_str(&r);
                out.push(']');
            }
            _ => {}
        }
    }

    if let Some(stripped) = out.strip_prefix(GUARD) {
        stripped.to_string()
    } else {
        out
    }
}

/// 剥离 ATX 标题行首的 `#{1,6}\s+` 前缀。
pub(crate) fn strip_atx_heading_prefix(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut i = 0;
    // 允许最多 3 个前导空格
    while i < bytes.len() && i < 3 && bytes[i] == b' ' {
        i += 1;
    }
    let hash_start = i;
    while i < bytes.len() && bytes[i] == b'#' {
        i += 1;
    }
    let hash_count = i - hash_start;
    if !(1..=6).contains(&hash_count) {
        return line;
    }
    let ws_start = i;
    while i < bytes.len() && matches!(bytes[i], b' ' | b'\t') {
        i += 1;
    }
    if i == ws_start {
        return line;
    }
    &line[i..]
}

/// 计算 ATX 标题前缀的 UTF-16 码元长度（`## ` → 3）。
pub(crate) fn atx_heading_prefix_utf16_len(line: &str) -> usize {
    let stripped = strip_atx_heading_prefix(line);
    utf16_len(line) - utf16_len(stripped)
}

/// 解析 info string 的首词（`ts title="x"` → `"ts"`）。
fn first_word(info: &str) -> Option<String> {
    info.split_whitespace().next().map(ToString::to_string)
}

fn heading_level_num(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

fn compute_line_starts(source: &str) -> Vec<usize> {
    let mut starts = vec![0usize];
    for (idx, byte) in source.bytes().enumerate() {
        if byte == b'\n' {
            starts.push(idx + 1);
        }
    }
    starts
}

/// 叶子节点对应的 1.x `blockName`。
fn block_name_for_node(node_name: &str) -> &'static str {
    match node_name {
        "atx-heading" => "atxheading.content",
        "setext-heading" => "setextheading.content",
        "table.cell" => "table.cell.content",
        "code-block" => "codeblock.content",
        "math-block" => "mathblock.content",
        "html-block" => "htmlblock.content",
        "frontmatter" => "frontmatter.content",
        "diagram" => "diagram.content",
        _ => "paragraph.content",
    }
}

/// 从原始文本切片提取按行拆分的文本及对应源码字节区间（去除每行的引用/缩进前缀）。
fn extract_paragraph_lines(
    source: &str,
    range: Range<usize>,
    quote_depth: usize,
) -> (String, Vec<Range<usize>>) {
    let slice = &source[range.clone()];
    // 去掉末尾的一个换行符（块结束换行不属于块正文）
    let trimmed_end = slice
        .strip_suffix("\r\n")
        .map(|s| s.len())
        .or_else(|| slice.strip_suffix('\n').map(|s| s.len()))
        .unwrap_or(slice.len());
    let body = &slice[..trimmed_end];

    let mut text = String::new();
    let mut spans = Vec::new();
    let mut rel = 0usize;

    for (line_idx, raw_line) in body.split('\n').enumerate() {
        let line_no_cr = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        let line_abs_start = range.start + rel;
        let line_abs_end = line_abs_start + line_no_cr.len();

        // 在引用块内，第 2 行起可能带有 `> ` 前缀；首行若范围包含 `> ` 也一并剥离。
        let strip_len = strip_quote_prefix_len(line_no_cr, quote_depth);
        let content_start = line_abs_start + strip_len;
        let content = &source[content_start..line_abs_end];

        if line_idx > 0 {
            text.push('\n');
        }
        text.push_str(content);
        spans.push(content_start..line_abs_end);

        rel += raw_line.len() + 1;
    }

    (text, spans)
}

/// 计算单行前导最多 `quote_depth` 层 `> ` 的字节长度。
fn strip_quote_prefix_len(line: &str, quote_depth: usize) -> usize {
    if quote_depth == 0 {
        return 0;
    }
    let bytes = line.as_bytes();
    let mut i = 0;
    let mut stripped = 0;
    while stripped < quote_depth {
        let mut j = i;
        let mut spaces = 0;
        while j < bytes.len() && bytes[j] == b' ' && spaces < 3 {
            j += 1;
            spaces += 1;
        }
        if j < bytes.len() && bytes[j] == b'>' {
            j += 1;
            if j < bytes.len() && bytes[j] == b' ' {
                j += 1;
            }
            i = j;
            stripped += 1;
        } else {
            break;
        }
    }
    i
}

/// 提取代码块正文（去掉首尾围栏行，保留内部原始代码与行映射）。
fn extract_code_block_lines(
    source: &str,
    range: Range<usize>,
    fenced: bool,
    quote_depth: usize,
) -> (String, Vec<Range<usize>>) {
    let slice = &source[range.clone()];
    let mut raw_lines: Vec<(usize, usize)> = Vec::new();
    let mut offset = 0usize;
    for raw_line in slice.split('\n') {
        let line_no_cr = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        let abs_start = range.start + offset;
        let abs_end = abs_start + line_no_cr.len();
        raw_lines.push((abs_start, abs_end));
        offset += raw_line.len() + 1;
    }

    // 去掉结尾因尾部 `\n` 产生的空条目
    if slice.ends_with('\n') && raw_lines.last().is_some_and(|(s, e)| s == e) {
        raw_lines.pop();
    }

    if fenced {
        // 去掉开围栏行
        if !raw_lines.is_empty() {
            raw_lines.remove(0);
        }
        // 若末行是闭围栏（``` 或 ~~~），去掉闭围栏行
        if let Some(&(s, e)) = raw_lines.last() {
            let line = &source[s..e];
            let strip = strip_quote_prefix_len(line, quote_depth);
            let trimmed = line[strip..].trim();
            let is_fence = (trimmed.len() >= 3 && trimmed.bytes().all(|b| b == b'`'))
                || (trimmed.len() >= 3 && trimmed.bytes().all(|b| b == b'~'));
            if is_fence {
                raw_lines.pop();
            }
        }
    }

    let mut text = String::new();
    let mut spans = Vec::new();
    for (idx, (s, e)) in raw_lines.into_iter().enumerate() {
        let line = &source[s..e];
        let mut strip = strip_quote_prefix_len(line, quote_depth);
        if !fenced {
            // 缩进代码块去掉 4 空格或 1 Tab
            if line[strip..].starts_with("    ") {
                strip += 4;
            } else if line[strip..].starts_with('\t') {
                strip += 1;
            }
        }
        let cs = s + strip;
        if idx > 0 {
            text.push('\n');
        }
        text.push_str(&source[cs..e]);
        spans.push(cs..e);
    }

    (text, spans)
}

/// 提取单元格文本（去除单元格两端空白与边界 `|`，保留精确源码字节区间）。
fn extract_cell_text(source: &str, range: Range<usize>) -> (String, Vec<Range<usize>>) {
    let mut s = range.start;
    let mut e = range.end;
    let bytes = source.as_bytes();
    while s < e && matches!(bytes[s], b' ' | b'\t') {
        s += 1;
    }
    while e > s && matches!(bytes[e - 1], b' ' | b'\t' | b'\r' | b'\n') {
        e -= 1;
    }
    let text = source[s..e].to_string();
    let span = s..e;
    (text, vec![span])
}

/// 标题文本提取：ATX 保留 `## xxx` 原文（与 1.x 一致），Setext 去掉下划线行。
fn extract_heading_text(
    source: &str,
    range: Range<usize>,
    quote_depth: usize,
) -> (&'static str, String, Vec<Range<usize>>) {
    let (raw_text, raw_spans) = extract_paragraph_lines(source, range, quote_depth);
    let first_line = raw_text.split('\n').next().unwrap_or("");
    let trimmed = first_line.trim_start();
    if trimmed.starts_with('#') {
        // ATX 标题：去掉尾随可选的 ` ###` 装饰（若有）但保留前导 `## `
        let clean = raw_text.trim_end().to_string();
        let mut spans = raw_spans;
        if let Some(last) = spans.last_mut() {
            let trimmed_bytes = raw_text.len() - clean.len();
            last.end = last.end.saturating_sub(trimmed_bytes);
        }
        ("atx-heading", clean, spans)
    } else {
        // Setext 标题：去掉末尾的 `===` / `---` 行
        let mut lines: Vec<&str> = raw_text.split('\n').collect();
        let mut spans = raw_spans;
        if lines.len() >= 2 {
            lines.pop();
            spans.pop();
        }
        ("setext-heading", lines.join("\n"), spans)
    }
}

/// 容器解析帧。
struct Frame {
    node: DocNode,
    /// 当前列表项是否遇到 `TaskListMarker`，用于后续将列表项和列表升级为 `task-list`。
    has_task_marker: bool,
    /// 紧凑列表项内尚未包裹进段落的裸文本字节区间。
    inline_span: Option<Range<usize>>,
}

/// 用 `pulldown-cmark` 将 Markdown 解析为与 1.x 同构的 `Vec<DocNode>`。
fn parse_doc_nodes(source: &str) -> Vec<DocNode> {
    let opts = Options::ENABLE_TABLES
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS
        | Options::ENABLE_MATH;

    let mut roots: Vec<DocNode> = Vec::new();
    let mut stack: Vec<Frame> = Vec::new();

    // 正在收集单个叶子内容块（避免嵌套行内事件拆散它）
    struct LeafCapture {
        kind: LeafKind,
        start_byte: usize,
        meta: NodeMeta,
        fenced: bool,
    }
    enum LeafKind {
        Paragraph,
        Heading,
        CodeBlock,
        TableCell,
        HtmlBlock,
        MetadataBlock,
    }

    let mut active_leaf: Option<LeafCapture> = None;

    let push_node = |node: DocNode, stack: &mut Vec<Frame>, roots: &mut Vec<DocNode>| {
        if let Some(parent) = stack.last_mut() {
            parent.node.children.push(node);
        } else {
            roots.push(node);
        }
    };

    let quote_depth = |stack: &[Frame]| -> usize {
        stack
            .iter()
            .filter(|f| f.node.name == "block-quote")
            .count()
    };

    // 将紧凑列表项里累计的裸行内范围收敛成一个 `paragraph` 叶子节点。
    let flush_tight_item = |frame: &mut Frame, depth: usize| {
        if let Some(span) = frame.inline_span.take() {
            let (text, line_spans) = extract_paragraph_lines(source, span.clone(), depth);
            if !text.is_empty() {
                frame.node.children.push(DocNode::leaf(
                    "paragraph",
                    NodeMeta::default(),
                    text,
                    span,
                    line_spans,
                ));
            }
        }
    };

    for (event, range) in Parser::new_ext(source, opts).into_offset_iter() {
        if let Some(ref leaf) = active_leaf {
            // 等待当前叶子块结束
            let is_end = matches!(
                (&leaf.kind, &event),
                (LeafKind::Paragraph, Event::End(TagEnd::Paragraph))
                    | (LeafKind::Heading, Event::End(TagEnd::Heading(_)))
                    | (LeafKind::CodeBlock, Event::End(TagEnd::CodeBlock))
                    | (LeafKind::TableCell, Event::End(TagEnd::TableCell))
                    | (LeafKind::HtmlBlock, Event::End(TagEnd::HtmlBlock))
                    | (
                        LeafKind::MetadataBlock,
                        Event::End(TagEnd::MetadataBlock(_))
                    )
            );
            if is_end {
                let leaf = active_leaf.take().expect("checked Some");
                let full_range = leaf.start_byte..range.end;
                let depth = quote_depth(&stack);
                let node = match leaf.kind {
                    LeafKind::Paragraph => {
                        let (text, line_spans) =
                            extract_paragraph_lines(source, full_range.clone(), depth);
                        DocNode::leaf(
                            "paragraph",
                            NodeMeta::default(),
                            text,
                            full_range,
                            line_spans,
                        )
                    }
                    LeafKind::Heading => {
                        let (name, text, line_spans) =
                            extract_heading_text(source, full_range.clone(), depth);
                        DocNode::leaf(name, leaf.meta, text, full_range, line_spans)
                    }
                    LeafKind::CodeBlock => {
                        let (text, line_spans) = extract_code_block_lines(
                            source,
                            full_range.clone(),
                            leaf.fenced,
                            depth,
                        );
                        DocNode::leaf("code-block", leaf.meta, text, full_range, line_spans)
                    }
                    LeafKind::TableCell => {
                        let (text, line_spans) = extract_cell_text(source, full_range.clone());
                        DocNode::leaf(
                            "table.cell",
                            NodeMeta::default(),
                            text,
                            full_range,
                            line_spans,
                        )
                    }
                    LeafKind::HtmlBlock => {
                        let (text, line_spans) =
                            extract_paragraph_lines(source, full_range.clone(), depth);
                        DocNode::leaf(
                            "html-block",
                            NodeMeta::default(),
                            text,
                            full_range,
                            line_spans,
                        )
                    }
                    LeafKind::MetadataBlock => {
                        let (text, line_spans) =
                            extract_code_block_lines(source, full_range.clone(), true, depth);
                        DocNode::leaf(
                            "frontmatter",
                            NodeMeta::default(),
                            text,
                            full_range,
                            line_spans,
                        )
                    }
                };
                push_node(node, &mut stack, &mut roots);
            }
            continue;
        }

        match event {
            Event::Start(tag) => {
                // 若正在紧凑列表项里收集裸行内文本，遇到子块前先落盘为段落
                let depth = quote_depth(&stack);
                if matches!(
                    tag,
                    Tag::Paragraph
                        | Tag::Heading { .. }
                        | Tag::BlockQuote(_)
                        | Tag::CodeBlock(_)
                        | Tag::List(_)
                        | Tag::Table(_)
                        | Tag::HtmlBlock
                ) && let Some(top) = stack.last_mut()
                    && matches!(top.node.name.as_str(), "list-item" | "task-list-item")
                {
                    flush_tight_item(top, depth);
                }

                match tag {
                    Tag::Paragraph => {
                        active_leaf = Some(LeafCapture {
                            kind: LeafKind::Paragraph,
                            start_byte: range.start,
                            meta: NodeMeta::default(),
                            fenced: false,
                        });
                    }
                    Tag::Heading { level, .. } => {
                        active_leaf = Some(LeafCapture {
                            kind: LeafKind::Heading,
                            start_byte: range.start,
                            meta: NodeMeta {
                                level: Some(heading_level_num(level)),
                                ..NodeMeta::default()
                            },
                            fenced: false,
                        });
                    }
                    Tag::CodeBlock(kind) => {
                        let (fenced, lang) = match kind {
                            CodeBlockKind::Fenced(info) => (true, first_word(&info)),
                            CodeBlockKind::Indented => (false, None),
                        };
                        active_leaf = Some(LeafCapture {
                            kind: LeafKind::CodeBlock,
                            start_byte: range.start,
                            meta: NodeMeta {
                                lang,
                                ..NodeMeta::default()
                            },
                            fenced,
                        });
                    }
                    Tag::HtmlBlock => {
                        active_leaf = Some(LeafCapture {
                            kind: LeafKind::HtmlBlock,
                            start_byte: range.start,
                            meta: NodeMeta::default(),
                            fenced: false,
                        });
                    }
                    Tag::MetadataBlock(_) => {
                        active_leaf = Some(LeafCapture {
                            kind: LeafKind::MetadataBlock,
                            start_byte: range.start,
                            meta: NodeMeta::default(),
                            fenced: true,
                        });
                    }
                    Tag::BlockQuote(_) => {
                        stack.push(Frame {
                            node: DocNode::container(
                                "block-quote",
                                NodeMeta::default(),
                                range.clone(),
                            ),
                            has_task_marker: false,
                            inline_span: None,
                        });
                    }
                    Tag::List(start_num) => {
                        let (name, list_start) = match start_num {
                            Some(n) => ("order-list", Some(n)),
                            None => ("bullet-list", None),
                        };
                        stack.push(Frame {
                            node: DocNode::container(
                                name,
                                NodeMeta {
                                    list_start,
                                    ..NodeMeta::default()
                                },
                                range.clone(),
                            ),
                            has_task_marker: false,
                            inline_span: None,
                        });
                    }
                    Tag::Item => {
                        stack.push(Frame {
                            node: DocNode::container(
                                "list-item",
                                NodeMeta::default(),
                                range.clone(),
                            ),
                            has_task_marker: false,
                            inline_span: None,
                        });
                    }
                    Tag::FootnoteDefinition(_) => {
                        stack.push(Frame {
                            node: DocNode::container(
                                "footnote",
                                NodeMeta::default(),
                                range.clone(),
                            ),
                            has_task_marker: false,
                            inline_span: None,
                        });
                    }
                    Tag::Table(alignments) => {
                        stack.push(Frame {
                            node: DocNode::container(
                                "table",
                                NodeMeta {
                                    alignments,
                                    ..NodeMeta::default()
                                },
                                range.clone(),
                            ),
                            has_task_marker: false,
                            inline_span: None,
                        });
                    }
                    Tag::TableHead | Tag::TableRow => {
                        stack.push(Frame {
                            node: DocNode::container(
                                "table.row",
                                NodeMeta::default(),
                                range.clone(),
                            ),
                            has_task_marker: false,
                            inline_span: None,
                        });
                    }
                    Tag::TableCell => {
                        active_leaf = Some(LeafCapture {
                            kind: LeafKind::TableCell,
                            start_byte: range.start,
                            meta: NodeMeta::default(),
                            fenced: false,
                        });
                    }
                    // 紧凑列表项里的行内标签（加粗、链接等）：扩充当前紧凑项的裸行内范围
                    _ => {
                        if let Some(top) = stack.last_mut()
                            && matches!(top.node.name.as_str(), "list-item" | "task-list-item")
                        {
                            extend_span(&mut top.inline_span, range);
                        }
                    }
                }
            }
            Event::End(tag_end) => match tag_end {
                TagEnd::BlockQuote(_)
                | TagEnd::Table
                | TagEnd::TableHead
                | TagEnd::TableRow
                | TagEnd::FootnoteDefinition => {
                    if let Some(frame) = stack.pop() {
                        push_node(frame.node, &mut stack, &mut roots);
                    }
                }
                TagEnd::Item => {
                    let depth = quote_depth(&stack);
                    if let Some(mut frame) = stack.pop() {
                        flush_tight_item(&mut frame, depth);
                        let is_task = frame.has_task_marker;
                        if is_task {
                            frame.node.name = "task-list-item".to_string();
                            if let Some(parent) = stack.last_mut()
                                && parent.node.name == "bullet-list"
                            {
                                parent.node.name = "task-list".to_string();
                            }
                        }
                        push_node(frame.node, &mut stack, &mut roots);
                    }
                }
                TagEnd::List(_) => {
                    if let Some(frame) = stack.pop() {
                        push_node(frame.node, &mut stack, &mut roots);
                    }
                }
                _ => {
                    if let Some(top) = stack.last_mut()
                        && matches!(top.node.name.as_str(), "list-item" | "task-list-item")
                    {
                        extend_span(&mut top.inline_span, range);
                    }
                }
            },
            Event::TaskListMarker(checked) => {
                if let Some(top) = stack.last_mut()
                    && matches!(top.node.name.as_str(), "list-item" | "task-list-item")
                {
                    top.has_task_marker = true;
                    top.node.meta.checked = Some(checked);
                }
            }
            Event::DisplayMath(math_text) => {
                // 独立公式块
                let text = math_text.to_string();
                let node = DocNode::leaf(
                    "math-block",
                    NodeMeta::default(),
                    text,
                    range.clone(),
                    vec![range],
                );
                push_node(node, &mut stack, &mut roots);
            }
            Event::Text(_)
            | Event::Code(_)
            | Event::InlineMath(_)
            | Event::InlineHtml(_)
            | Event::Html(_)
            | Event::SoftBreak
            | Event::HardBreak
            | Event::FootnoteReference(_) => {
                if let Some(top) = stack.last_mut()
                    && matches!(top.node.name.as_str(), "list-item" | "task-list-item")
                {
                    extend_span(&mut top.inline_span, range);
                }
            }
            Event::Rule => {}
        }
    }

    roots
}

fn extend_span(slot: &mut Option<Range<usize>>, range: Range<usize>) {
    match slot {
        Some(existing) => {
            existing.start = existing.start.min(range.start);
            existing.end = existing.end.max(range.end);
        }
        None => *slot = Some(range),
    }
}

/// 将块树深度优先展平为 `Vec<ContentBlock>`，同时计算章节路径 `heading_path`。
fn flatten_blocks(nodes: &[DocNode]) -> Vec<ContentBlock> {
    let mut blocks = Vec::new();
    let mut heading_stack: Vec<(u8, String)> = Vec::new();

    for (top_idx, node) in nodes.iter().enumerate() {
        // 先算本顶层块之前的章节路径（与 1.x `headingPathOf` 一致：标题自身不包含在自己的 headingPath 里）
        let current_heading_path: Vec<String> = heading_stack
            .iter()
            .filter_map(|(_, text)| {
                if text.is_empty() {
                    None
                } else {
                    Some(text.clone())
                }
            })
            .collect();

        let mut path = vec![PathSegment::Index(top_idx)];
        let mut trail = vec![node.name.clone()];
        let mut ctx = FlattenContext {
            heading_path: &current_heading_path,
            checked: None,
            table_row: None,
            table_col: None,
        };
        collect_leaf_blocks(node, &mut path, &mut trail, &mut ctx, &mut blocks);

        // 若本顶层块是标题，更新标题栈供后续顶层块使用
        if node.name == "atx-heading" || node.name == "setext-heading" {
            let level = node.meta.level.unwrap_or(1);
            let raw = node.text.as_deref().unwrap_or("");
            let source = if node.name == "setext-heading" {
                raw.trim()
            } else {
                strip_atx_heading_prefix(raw).trim()
            };
            let plain = inline_plain_text(source).trim().to_string();
            while heading_stack.last().is_some_and(|(l, _)| *l >= level) {
                heading_stack.pop();
            }
            heading_stack.push((level, plain));
        }
    }

    blocks
}

struct FlattenContext<'a> {
    heading_path: &'a [String],
    checked: Option<bool>,
    table_row: Option<usize>,
    table_col: Option<usize>,
}

fn collect_leaf_blocks(
    node: &DocNode,
    path: &mut BlockPath,
    trail: &mut Vec<String>,
    ctx: &mut FlattenContext<'_>,
    out: &mut Vec<ContentBlock>,
) {
    let prev_checked = ctx.checked;
    let prev_row = ctx.table_row;
    let prev_col = ctx.table_col;

    if node.name == "task-list-item" {
        ctx.checked = Some(node.meta.checked.unwrap_or(false));
    } else if node.name == "bullet-list" || node.name == "order-list" {
        // 勾选态只属于最近的任务列表：任务项里嵌套的普通列表不继承
        ctx.checked = None;
    }

    if let Some(ref text) = node.text {
        let mut leaf_path = path.clone();
        leaf_path.push(PathSegment::Key("text".to_string()));
        let kind = kind_of_trail(trail);
        let cell = match (ctx.table_row, ctx.table_col) {
            (Some(row), Some(col)) => Some(TableCellCoord { row, col }),
            _ => None,
        };
        let key = path_key(&leaf_path);
        let ordinal = out.len();
        out.push(ContentBlock {
            ordinal,
            path: leaf_path,
            path_key: key,
            block_name: block_name_for_node(&node.name).to_string(),
            trail: trail.clone(),
            kind,
            text: text.clone(),
            heading_path: ctx.heading_path.to_vec(),
            level: if kind == SnapshotKind::Heading {
                node.meta.level
            } else {
                None
            },
            lang: if kind == SnapshotKind::Code {
                node.meta.lang.clone()
            } else {
                None
            },
            checked: if kind == SnapshotKind::Task {
                ctx.checked
            } else {
                None
            },
            cell,
            source_range: node.source_range.clone(),
            line_spans: node.line_spans.clone(),
        });
    } else {
        for (child_idx, child) in node.children.iter().enumerate() {
            if node.name == "table" {
                ctx.table_row = Some(child_idx);
            } else if node.name == "table.row" {
                ctx.table_col = Some(child_idx);
            }
            path.push(PathSegment::Key("children".to_string()));
            path.push(PathSegment::Index(child_idx));
            trail.push(child.name.clone());

            collect_leaf_blocks(child, path, trail, ctx, out);

            trail.pop();
            path.pop();
            path.pop();
        }
    }

    ctx.checked = prev_checked;
    ctx.table_row = prev_row;
    ctx.table_col = prev_col;
}

/// 将一棵（已剪枝的）`DocNode` 列表重新序列化回最小可渲染 Markdown（供 `snapshot.rs` 使用）。
pub(crate) fn serialize_nodes(nodes: &[DocNode]) -> String {
    let mut parts = Vec::with_capacity(nodes.len());
    for node in nodes {
        let s = serialize_node(node, "");
        if !s.is_empty() {
            parts.push(s);
        }
    }
    parts.join("\n\n")
}

fn serialize_node(node: &DocNode, indent: &str) -> String {
    match node.name.as_str() {
        "paragraph" | "atx-heading" | "setext-heading" | "html-block" => {
            let text = node.text.as_deref().unwrap_or("");
            prefix_lines(text, indent)
        }
        "code-block" => {
            let lang = node.meta.lang.as_deref().unwrap_or("");
            let text = node.text.as_deref().unwrap_or("");
            let mut out = String::new();
            out.push_str(indent);
            out.push_str("```");
            out.push_str(lang);
            out.push('\n');
            if !text.is_empty() {
                out.push_str(&prefix_lines(text, indent));
                out.push('\n');
            }
            out.push_str(indent);
            out.push_str("```");
            out
        }
        "math-block" => {
            let text = node.text.as_deref().unwrap_or("");
            format!("{indent}$$\n{}\n{indent}$$", prefix_lines(text, indent))
        }
        "frontmatter" => {
            let text = node.text.as_deref().unwrap_or("");
            format!("{indent}---\n{}\n{indent}---", prefix_lines(text, indent))
        }
        "block-quote" => {
            let inner = node
                .children
                .iter()
                .map(|c| serialize_node(c, ""))
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join("\n\n");
            inner
                .split('\n')
                .map(|line| {
                    if line.is_empty() {
                        format!("{indent}>")
                    } else {
                        format!("{indent}> {line}")
                    }
                })
                .collect::<Vec<_>>()
                .join("\n")
        }
        "bullet-list" | "task-list" => node
            .children
            .iter()
            .map(|item| serialize_list_item(item, indent, None))
            .collect::<Vec<_>>()
            .join("\n"),
        "order-list" => {
            let start = node.meta.list_start.unwrap_or(1);
            node.children
                .iter()
                .enumerate()
                .map(|(i, item)| serialize_list_item(item, indent, Some(start + i as u64)))
                .collect::<Vec<_>>()
                .join("\n")
        }
        "table" => serialize_table(node, indent),
        "footnote" => node
            .children
            .iter()
            .map(|c| serialize_node(c, indent))
            .collect::<Vec<_>>()
            .join("\n\n"),
        _ => {
            if let Some(ref text) = node.text {
                prefix_lines(text, indent)
            } else {
                node.children
                    .iter()
                    .map(|c| serialize_node(c, indent))
                    .collect::<Vec<_>>()
                    .join("\n\n")
            }
        }
    }
}

fn serialize_list_item(item: &DocNode, indent: &str, order_num: Option<u64>) -> String {
    let marker = if let Some(n) = order_num {
        format!("{n}. ")
    } else if item.name == "task-list-item" {
        if item.meta.checked.unwrap_or(false) {
            "- [x] ".to_string()
        } else {
            "- [ ] ".to_string()
        }
    } else {
        "- ".to_string()
    };

    let cont_indent = format!("{indent}{}", " ".repeat(marker.len()));
    let mut out = String::new();
    for (idx, child) in item.children.iter().enumerate() {
        if idx == 0 {
            let rendered = serialize_node(child, "");
            for (li, line) in rendered.split('\n').enumerate() {
                if li == 0 {
                    out.push_str(indent);
                    out.push_str(&marker);
                    out.push_str(line);
                } else {
                    out.push('\n');
                    out.push_str(&cont_indent);
                    out.push_str(line);
                }
            }
        } else {
            out.push('\n');
            out.push_str(&serialize_node(child, &cont_indent));
        }
    }
    out
}

fn serialize_table(table: &DocNode, indent: &str) -> String {
    if table.children.is_empty() {
        return String::new();
    }
    let mut lines = Vec::new();
    for (row_idx, row) in table.children.iter().enumerate() {
        let cells: Vec<&str> = row
            .children
            .iter()
            .map(|c| c.text.as_deref().unwrap_or(""))
            .collect();
        lines.push(format!("{indent}| {} |", cells.join(" | ")));
        if row_idx == 0 {
            let col_count = cells.len().max(1);
            let sep: Vec<&str> = (0..col_count)
                .map(|c| match table.meta.alignments.get(c) {
                    Some(Alignment::Left) => ":---",
                    Some(Alignment::Center) => ":---:",
                    Some(Alignment::Right) => "---:",
                    _ => "---",
                })
                .collect();
            lines.push(format!("{indent}| {} |", sep.join(" | ")));
        }
    }
    lines.join("\n")
}

fn prefix_lines(text: &str, indent: &str) -> String {
    if indent.is_empty() {
        return text.to_string();
    }
    text.split('\n')
        .map(|l| format!("{indent}{l}"))
        .collect::<Vec<_>>()
        .join("\n")
}
