//! 块与块之间的外边距（按主题的排版参数）。

use super::*;

/// 使用已解析主题计算块的上下外边距。
pub fn themed_margins(
    block: &Block,
    base: f32,
    paragraph_gap: f32,
    tight: bool,
    style: &momark_theme::TypesetStyle,
) -> (f32, f32) {
    let list_gap = style.list_gap.unwrap_or(LIST_GAP);
    match block {
        // 项里的文字之后接嵌套的容器或列表时，间距与相邻两项之间相同（见 [`LIST_GAP`]）。
        Block::Paragraph(_) => (0.0, if tight { 0.0 } else { base * paragraph_gap }),
        Block::List(..) if tight => (base * list_gap, 0.0),
        Block::Heading(level, ..) => {
            let heading = style.headings[usize::from(*level).clamp(1, 6) - 1];
            (
                base * heading.margin_top.unwrap_or(1.25),
                base * heading.margin_bottom.unwrap_or(paragraph_gap),
            )
        }
        Block::Rule(_) => {
            let margin = base * style.hr_margin.unwrap_or(0.625);
            (margin, margin)
        }
        Block::Footnote(..) => (0.0, base * paragraph_gap),
        Block::Quote(None, _) if style.quote_margin.is_some() && !tight => {
            let m = style.quote_margin.unwrap_or_default();
            (m, m)
        }
        Block::Code { .. } if style.code_margin.is_some() && !tight => {
            let m = style.code_margin.unwrap_or_default();
            (m, m)
        }
        Block::Table(..) if style.table_margin.is_some() && !tight => {
            style.table_margin.unwrap_or_default()
        }
        _ if tight => (base * list_gap, 0.0),
        _ => (0.0, base * paragraph_gap),
    }
}
