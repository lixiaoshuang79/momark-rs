//! 标注历史「标注时 / 现在」对照片段的富文本渲染（对齐 1.x `snapshotRender.ts` 的视觉效果，
//! 办法不同）。
//!
//! 1.x 的做法：往 `markdown` 里标注段首尾插入哨兵字符串，整段按正常导出流程渲染成（已消毒的）
//! HTML，再到渲染产物的 DOM 里把哨兵找回来（可能被语法高亮拆成了好几个文字节点），删掉哨兵、
//! 在两者之间包一层 `<mark class="mu-snap-mark">`。这里没有 DOM，直接解析 `markdown` 成带样式的
//! [`Inline`]，再在渲染出的纯文字里定位 `AnnotationSnapshot::plain`（标注段本身已经算好的纯文本）
//! 这段子串，记下它的字节区间——不用再往源码里插哨兵、重新解析一次。
//!
//! 找不到时（`plain` 为空、`mark_start`/`mark_end` 无法定位、或子串在渲染结果里就是找不到）
//! 整段仍然按样式正常显示，只是不加高亮，不当作错误。

use std::ops::Range;

use momark_annotations::AnnotationSnapshot;
use momark_markdown::{Block, Inline, Run, Style};

use super::panel::kind_label;

/// 「标注时」或「现在」一侧可渲染的内容：带样式的行内文字＋标注段在其中的高亮区间（字节偏移，
/// 相对 [`Inline::text`]）＋块类型说明（同原先纯文本元组的第二项）。
#[derive(Debug, Clone)]
pub(crate) struct HistorySnippet {
    pub(crate) inline: Inline,
    pub(crate) mark: Option<Range<usize>>,
    pub(crate) kind: String,
}

/// 纯文字的行内结构：补一条覆盖全文的默认样式段，否则绘制端按 `runs` 遍历时什么也画不出来。
fn plain_inline(text: String) -> Inline {
    let runs = if text.is_empty() {
        Vec::new()
    } else {
        vec![Run {
            end: text.len(),
            style: Style::default(),
        }]
    };
    Inline {
        text,
        runs,
        ..Inline::default()
    }
}

impl HistorySnippet {
    /// 没有完整快照时的兜底（如找不到标注原点、只剩锚点里存的引文）：按纯文本显示，不加高亮。
    pub(crate) fn plain(text: String) -> Self {
        Self {
            inline: plain_inline(text),
            mark: None,
            kind: String::new(),
        }
    }
}

/// 把一份标注快照渲染成可绘制的片段。
pub(crate) fn render(snapshot: &AnnotationSnapshot) -> HistorySnippet {
    let parsed = momark_markdown::parse(&snapshot.markdown);
    let inline = first_inline(&parsed.blocks, snapshot.cell)
        .unwrap_or_else(|| plain_inline(snapshot.plain.clone()));
    let mark = locate_mark(&inline, snapshot);
    HistorySnippet {
        inline,
        mark,
        kind: kind_label(snapshot),
    }
}

/// 找顶层块（递归进引用、列表项、`<details>`、脚注）里第一段可展示的行内文字；表格按标注所在
/// 单元格取，没有坐标时取第一格。代码块、公式等结构化内容没有行内样式，直接拿纯文字占位。
fn first_inline(
    blocks: &[Block],
    cell: Option<momark_annotations::TableCellCoord>,
) -> Option<Inline> {
    for block in blocks {
        match block {
            Block::Paragraph(inline) | Block::Heading(_, inline) => return Some(inline.clone()),
            Block::Quote(_, inner) | Block::Footnote(_, inner) => {
                if let Some(found) = first_inline(inner, cell) {
                    return Some(found);
                }
            }
            Block::List(_, items) => {
                for item in items {
                    if let Some(found) = first_inline(&item.blocks, cell) {
                        return Some(found);
                    }
                }
            }
            Block::Table(_, rows, _) => {
                let row = cell.map(|c| c.row).and_then(|r| rows.get(r)).or_else(|| rows.first());
                if let Some(row) = row {
                    let picked = cell
                        .map(|c| c.col)
                        .and_then(|c| row.get(c))
                        .or_else(|| row.first());
                    if let Some(inline) = picked {
                        return Some(inline.clone());
                    }
                }
            }
            Block::Details { summary, blocks, .. } => {
                if let Some(found) = first_inline(blocks, cell) {
                    return Some(found);
                }
                return Some(summary.clone());
            }
            Block::Code { text, .. } => return Some(plain_inline(text.clone())),
            Block::Math(src, _) => return Some(plain_inline(src.clone())),
            Block::Rule(_) => continue,
        }
    }
    None
}

/// 在渲染出的 `inline.text` 里找标注段本身的纯文本（`snapshot.plain`），取离标注段在原
/// `markdown` 里相对位置最接近的一处，减少同一个词在上下文里出现多次时选错。
fn locate_mark(inline: &Inline, snapshot: &AnnotationSnapshot) -> Option<Range<usize>> {
    let needle = snapshot.plain.trim();
    if needle.is_empty() || snapshot.mark_start < 0 || snapshot.mark_end <= snapshot.mark_start {
        return None;
    }
    let md_len_u16 = snapshot.markdown.encode_utf16().count().max(1) as f64;
    let target_frac = (snapshot.mark_start as f64 / md_len_u16).clamp(0.0, 1.0);
    let text_len = inline.text.len().max(1) as f64;
    let mut best: Option<(f64, Range<usize>)> = None;
    let mut from = 0usize;
    while from <= inline.text.len() {
        let Some(pos) = inline.text[from..].find(needle) else {
            break;
        };
        let start = from + pos;
        let end = start + needle.len();
        let frac = start as f64 / text_len;
        let dist = (frac - target_frac).abs();
        if best.as_ref().is_none_or(|(d, _)| dist < *d) {
            best = Some((dist, start..end));
        }
        // 往后挪一个字符（而非一个字节）找下一次出现，否则在多字节字符中间切片会越界崩溃。
        from = start + inline.text[start..].chars().next().map_or(1, char::len_utf8);
    }
    best.map(|(_, range)| range)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use momark_annotations::SnapshotKind;

    use super::*;

    fn snapshot(markdown: &str, mark_start: i64, mark_end: i64, plain: &str) -> AnnotationSnapshot {
        AnnotationSnapshot {
            kind: SnapshotKind::Paragraph,
            trail: Vec::new(),
            level: None,
            lang: None,
            checked: None,
            cell: None,
            markdown: markdown.to_owned(),
            mark_start,
            mark_end,
            text: String::new(),
            plain: plain.to_owned(),
            captured_at: 0,
            legacy: None,
            extra: BTreeMap::new(),
        }
    }

    /// 标注段落在加粗文字里时，渲染结果应保留加粗样式，并能在纯文字里把标注段定位出来
    /// （对应 1.x 用 `<mark>` 包起来的那一段）。
    #[test]
    fn render_locates_the_marked_span_inside_bold_text() {
        let markdown = "这是 **重点** 内容";
        let plain = "重点";
        let mark_start = "这是 **".encode_utf16().count() as i64;
        let mark_end = mark_start + plain.encode_utf16().count() as i64;
        let snap = snapshot(markdown, mark_start, mark_end, plain);

        let rendered = render(&snap);

        assert!(rendered.inline.text.contains(plain));
        let mark = rendered.mark.clone().expect("应能在渲染结果里定位标注段");
        assert_eq!(&rendered.inline.text[mark.clone()], plain);
        let in_strong_run = rendered
            .inline
            .runs
            .iter()
            .any(|run| run.style.has(momark_markdown::Style::STRONG) && run.end >= mark.end);
        assert!(in_strong_run, "标注段应落在加粗样式段内");
        assert_eq!(rendered.kind, "段落");
    }

    /// 定位不到标注段（空 `plain`，或 `mark_start`/`mark_end` 本就是 -1）时不当作错误，整段仍按
    /// 样式正常显示，只是不加高亮。
    #[test]
    fn render_without_a_locatable_mark_renders_plain_with_no_highlight() {
        let snap = snapshot("普通段落文字", -1, -1, "");
        let rendered = render(&snap);
        assert_eq!(rendered.inline.text, "普通段落文字");
        assert!(rendered.mark.is_none());
    }

    /// 多次出现同一段文字时，按标注段在原 markdown 里的相对位置找最接近的一次，不要选错。
    #[test]
    fn render_picks_the_occurrence_closest_to_the_marks_relative_position() {
        let markdown = "重点 一 重点 二 **重点**";
        let plain = "重点";
        let mark_start = "重点 一 重点 二 **".encode_utf16().count() as i64;
        let mark_end = mark_start + plain.encode_utf16().count() as i64;
        let snap = snapshot(markdown, mark_start, mark_end, plain);

        let rendered = render(&snap);

        let mark = rendered.mark.clone().expect("应能定位到最后一次出现");
        // 最后一次出现的「重点」前面还有「重点 一 重点 二 」共 7 个字符（含两个空格）。
        let expected_start = "重点 一 重点 二 ".len();
        assert_eq!(mark.start, expected_start);
    }
}
