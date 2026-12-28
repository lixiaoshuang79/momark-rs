//! Markdown 预览可见顶层块与各 `Item`（文字、控件、链接、勾选框、图形、表格、代码块）的绘制与命中收集。

use std::path::PathBuf;

use momark_i18n::t;
use momark_preview::markdown::properties::control::{NestedAction, PropertyControl, RowAction};
use momark_render::{Color, Faux, FontKind, Frame, Rect, Stroke};
use momark_richtext::{ByteOffset, overlay::ControlHandle};
use momark_typeset::{Item, Span};

use crate::app::hits::Hits;
use crate::app::preview::markdown::resize::ImageAt;
use crate::app::preview::markdown::{BlockMotion, MarkdownPreview};
use crate::icons;
use crate::theme::Palette;

use super::decorations::{
    draw_annotation, draw_badge, draw_decoration_gaps, draw_dimmed_directional,
    draw_dimmed_text_slices, draw_mark_overlay, draw_plain, starts_mark,
};
use super::selection;
use crate::app::preview::markdown::laid::*;

#[derive(Clone, Copy)]
pub(super) struct TableBarEntry {
    pub(super) block: usize,
    pub(super) scroller: usize,
    pub(super) vis_strip: Rect,
    pub(super) strip: Rect,
    pub(super) track: Rect,
    pub(super) off: f32,
    pub(super) max: f32,
    pub(super) content_left: f32,
}
pub(super) type WantedImage = (PathBuf, (u32, u32));

pub(super) struct BlockDrawCtx<'a> {
    pub(super) palette: &'a Palette,
    pub(super) annotations: crate::app::annotations::AnnotationPaint<'a>,
    pub(super) colors: &'a crate::theme::UiColors,
    pub(super) badge_baseline: f32,
    pub(super) laid: &'a Laid,
    pub(super) md: &'a MarkdownPreview,
    pub(super) motion: Option<&'a BlockMotion>,
    pub(super) drag_paint: Option<&'a super::block_handles::DragPaintPlan>,
    pub(super) search: Option<(&'a momark_editor::Search, Option<(usize, usize)>)>,
    /// 可编辑实时预览的当前匹配：查找对象是原文，范围是原文中的字节偏移。
    pub(super) live_search: Option<(&'a momark_editor::Search, (usize, usize))>,
    pub(super) selection: Option<(usize, usize)>,
    pub(super) live_selection: Option<(usize, usize)>,
    pub(super) selection_color: Color,
    pub(super) live_caret: Option<usize>,
    pub(super) focused: Option<usize>,
    pub(super) focus_active: bool,
    pub(super) live: bool,
    pub(super) can_pick_code_lang: bool,
    /// 未编辑的代码块常驻显示语言名（见 `TypesetStyle::code_lang_badge`）。
    pub(super) code_lang_badge: bool,
    pub(super) label_size: f32,
    pub(super) key_width: f32,
    pub(super) left: f32,
    pub(super) origin_y: f32,
    pub(super) area: Rect,
    pub(super) mouse: (f32, f32),
    pub(super) editing_yaml: bool,
    pub(super) property_hover: bool,
    pub(super) active_property: Option<usize>,
}

/// 当前查找匹配所在的坐标空间。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SearchSpace {
    /// 可编辑实时预览：匹配范围是原文中的字节偏移。
    SourceBytes,
    /// 只读预览：匹配范围是排版全文里的字符偏移。
    FullTextChars,
}

impl<'a> BlockDrawCtx<'a> {
    /// 返回当前匹配及其坐标空间；查找条未打开或没有当前匹配时为 `None`。
    pub(super) fn search_focus(
        &self,
    ) -> Option<(SearchSpace, &'a momark_editor::Search, (usize, usize))> {
        if let Some((search, range)) = self.live_search {
            return Some((SearchSpace::SourceBytes, search, range));
        }
        let (search, current) = self.search?;
        current.map(|range| (SearchSpace::FullTextChars, search, range))
    }
}

/// 当前匹配是否落在第 `block` 块的原文（或排版全文）范围内。
fn search_focus_in_block(
    laid: &Laid,
    block: usize,
    space: SearchSpace,
    range: (usize, usize),
) -> bool {
    match space {
        SearchSpace::SourceBytes => laid
            .block_range(block)
            .is_some_and(|r| r.start < range.1 && r.end > range.0),
        SearchSpace::FullTextChars => {
            let start = laid.block_start(block);
            let len = laid.block_at(block).map_or(0, |b| b.text().chars().count());
            start < range.1 && start + len > range.0
        }
    }
}

/// 查找条当前的查询词与是否区分大小写。
fn search_query(search: &momark_editor::Search) -> (String, bool) {
    let status = search.status();
    (status.query.to_owned(), status.options.case_sensitive)
}

/// 在 `hay` 中查找字面量 `needle`，返回字节范围。
fn literal_matches(hay: &str, needle: &str, case_sensitive: bool) -> Vec<(usize, usize)> {
    if needle.is_empty() {
        return Vec::new();
    }
    if case_sensitive {
        return hay
            .match_indices(needle)
            .map(|(start, matched)| (start, start + matched.len()))
            .collect();
    }
    let lowered: Vec<char> = hay
        .chars()
        .map(|c| c.to_lowercase().next().unwrap_or(c))
        .collect();
    let query: Vec<char> = needle
        .chars()
        .map(|c| c.to_lowercase().next().unwrap_or(c))
        .collect();
    if query.is_empty() || query.len() > lowered.len() {
        return Vec::new();
    }
    let byte_at = |index: usize| {
        hay.char_indices()
            .nth(index)
            .map_or(hay.len(), |(byte, _)| byte)
    };
    let mut found = Vec::new();
    let mut at = 0;
    while at + query.len() <= lowered.len() {
        if lowered[at..at + query.len()] == query[..] {
            found.push((byte_at(at), byte_at(at + query.len())));
            at += query.len();
        } else {
            at += 1;
        }
    }
    found
}

/// 当前匹配在文字项 `span` 内对应的局部字符范围（相对这一段文字）。
fn span_current_range(
    laid: &Laid,
    block: usize,
    span: &Span,
    text: &str,
    space: SearchSpace,
    range: (usize, usize),
) -> Option<(usize, usize)> {
    let chars = span.advances.len();
    match space {
        SearchSpace::FullTextChars => {
            let from = laid.block_start(block) + span.start;
            let to = from + chars;
            if from < range.1 && to > range.0 {
                let a = range.0.saturating_sub(from).min(chars);
                let b = range.1.saturating_sub(from).min(chars);
                (a < b).then_some((a, b))
            } else {
                None
            }
        }
        SearchSpace::SourceBytes => {
            let source = span.source? as usize;
            let block_start = laid.block_range(block)?.start;
            let start = block_start + source;
            let end = block_start + span.source_of(text, chars)?;
            if start >= range.1 || end <= range.0 {
                return None;
            }
            let a = span
                .chars_before(text, range.0.saturating_sub(block_start))
                .min(chars);
            let b = span
                .chars_before(text, range.1.saturating_sub(block_start))
                .min(chars);
            (a < b).then_some((a, b))
        }
    }
}

/// 当前匹配落在 mermaid 图所在块内时，返回要在图中高亮的查询词与大小写选项。
fn diagram_search<'a>(
    ctx: &BlockDrawCtx<'a>,
    laid: &Laid,
    block: usize,
    items: &[Item],
) -> Option<(String, bool)> {
    if !items
        .iter()
        .any(|item| matches!(item, Item::Code { diagram: true, .. }))
    {
        return None;
    }
    let (space, search, range) = ctx.search_focus()?;
    if !search_focus_in_block(laid, block, space, range) {
        return None;
    }
    let (query, case_sensitive) = search_query(search);
    (!query.is_empty()).then_some((query, case_sensitive))
}

/// 在当前匹配所在行的整行铺一层底色（画在块的各项之前，不会盖住同一行的其他文字）；
/// 匹配落在 mermaid 图内时，改为在图中对应标签的关键词后面铺关键词底色。
#[allow(clippy::too_many_arguments)]
fn draw_search_backdrop(
    frame: &mut Frame<'_>,
    ctx: &BlockDrawCtx<'_>,
    block: usize,
    block_top: f32,
    items: &[Item],
    shown: &[u32],
    area: Rect,
) {
    let Some((space, search, range)) = ctx.search_focus() else {
        return;
    };
    let p = ctx.palette;
    let left = ctx.left;
    // mermaid 图的标签底色要画在节点形状之后，代码块和表格的行底色要画在块/单元格底色之后，
    // 都在 `Item::Text` 分支绘制；这里只处理普通文字行的整行底色。
    if items
        .iter()
        .any(|item| matches!(item, Item::Code { .. } | Item::Table { .. }))
    {
        return;
    }
    let _ = search;
    let mut last: Option<(i32, i32)> = None;
    for &index in shown {
        let Item::Text {
            baseline,
            size,
            span: Some(span),
            text,
            ..
        } = &items[index as usize]
        else {
            continue;
        };
        if span_current_range(ctx.laid, block, span, text, space, range).is_none() {
            continue;
        }
        let (y, h) = line_box(block_top + baseline, *size);
        let key = (y.round() as i32, h.round() as i32);
        if last == Some(key) {
            continue;
        }
        last = Some(key);
        frame.rect_clipped(
            Rect::new(left, y - 1.0, ctx.key_width, h + 2.0),
            p.search_line_color(),
            3.0,
            area,
        );
    }
}

pub(super) struct DrawnBlocks {
    pub(super) wanted: Vec<WantedImage>,
    pub(super) images: Vec<PathBuf>,
    pub(super) bars: Vec<TableBarEntry>,
}

pub(super) fn draw_blocks(
    frame: &mut Frame<'_>,
    ctx: &BlockDrawCtx<'_>,
    hits: &mut Hits,
) -> DrawnBlocks {
    let p = ctx.palette;
    let laid = ctx.laid;
    let md = ctx.md;
    let motion = ctx.motion;
    let area = ctx.area;
    let left = ctx.left;
    let origin_y = ctx.origin_y;
    let mouse = ctx.mouse;

    let mut wanted = Vec::new();
    let mut images = Vec::new();
    let mut shown = Vec::new();
    let mut bars = Vec::new();
    let first = if ctx.drag_paint.is_some() {
        0
    } else {
        laid.first_visible_block(origin_y, area.y)
    };

    if let Some(range) = ctx
        .live_selection
        .filter(|_| motion.is_none_or(|m| !m.moving()))
    {
        selection::draw_gaps(
            frame,
            laid,
            left,
            origin_y,
            area,
            range,
            ctx.selection_color,
        );
    }
    if !md.session.decorations.is_empty() && motion.is_none_or(|m| !m.moving()) {
        draw_decoration_gaps(frame, laid, &md.session.decorations, left, origin_y, area);
    }

    for (i, block_top, block) in laid.iter_blocks().skip(first) {
        let opacity = if ctx.focus_active {
            if ctx.focused == Some(i) {
                1.0
            } else {
                crate::theme::FOCUS_DIM
            }
        } else {
            1.0
        };
        let offset = |i: usize| motion.map_or(0.0, |m| m.offset(i));
        let top = origin_y + block_top + offset(i);
        let drag_units: Vec<&super::block_handles::DragUnitPaint> = ctx
            .drag_paint
            .map(|dp| dp.units_for_block(i).collect())
            .unwrap_or_default();
        if drag_units.len() == 1 && drag_units[0].top_block && drag_units[0].hidden {
            continue;
        }
        let drag_reach = ctx.drag_paint.map_or(0.0, |dp| dp.max_abs_dy(i));
        if top - drag_reach > area.bottom() {
            break;
        }
        if top + block.height + drag_reach < area.y {
            continue;
        }
        let whole = area;
        // 滑动过程中每块只绘制到下一块（同样在滑动）的上边缘：变高的块逐渐显露，
        // 变矮的块不与下方滑上来的块重叠。
        let area = match motion {
            Some(m) if m.moving() => {
                let next = laid
                    .tops()
                    .get(i + 1)
                    .map_or(f32::INFINITY, |t| origin_y + t + offset(i + 1));
                let (y0, y1) = (top.max(area.y), next.min(area.bottom()));
                Rect::new(area.x, y0, area.w, (y1 - y0).max(0.0))
            }
            _ => area,
        };
        let fading = motion.map_or(&[][..], |m| m.fading(i));
        let fade = motion.map_or(1.0, |m| m.clock.progress());
        let fixed = |r: &Rect| Rect::new(left + r.x, top + r.y, r.w, r.h);
        // 刚显示原文的块：渲染结果另有偏移，原文裁剪到渲染结果的上边缘。
        let inner = motion.and_then(|m| m.inner(i));
        let reach = inner.map_or(0.0, |(_, d)| d.abs());
        block.visible(
            area.y - top - reach - drag_reach,
            area.bottom() - top + reach + drag_reach,
            &mut shown,
        );
        if let Some(leaving) = motion.and_then(|m| m.leaving(i)) {
            let at = origin_y + laid.top(i) + leaving.offset * (1.0 - fade);
            let clip = Rect::new(whole.x, whole.y, whole.w, (top - whole.y).max(0.0));
            let alpha = 1.0 - motion.map_or(1.0, |m| m.clock.linear());
            let source = &leaving.old.items()[..leaving.items as usize];
            frame.with_opacity(alpha, |frame| draw_plain(frame, source, (left, at), clip));
        }
        // The inline YAML editor paints directly on the panel, replacing the preview text.
        let yaml_editor = (i == 0 && ctx.editing_yaml)
            .then(|| block.property_control_box(&PropertyControl::Raw))
            .flatten();
        let is_toc_block = md.session.parsed.as_ref().is_some_and(|parsed| {
            parsed.has_toc
                && matches!(
                    parsed.blocks.get(i),
                    Some(momark_preview::markdown::Block::List(None, items))
                        if items.first().is_some_and(|it| matches!(
                            it.blocks.first(),
                            Some(momark_preview::markdown::Block::Paragraph(inline))
                                if inline.map.is_empty() && !inline.links.is_empty()
                        ))
                )
        });
        frame.with_fade(p.editor_bg, opacity, |frame| {
            let items = block.items();
            let diagram_query = diagram_search(ctx, laid, i, items);
            // 表格当前匹配所在行的底色：等单元格底色画完、画该行文字之前铺一行；
            // 代码块同理，块底色先画、行底色后画。
            let table_band = items
                .iter()
                .find_map(|item| match item {
                    Item::Table { rect, .. } | Item::Code { rect, .. } => Some(*rect),
                    _ => None,
                })
                .and_then(|rect| {
                    let (space, _, range) = ctx.search_focus()?;
                    shown.iter().find_map(|&index| {
                        let Item::Text {
                            baseline,
                            size,
                            span: Some(span),
                            text,
                            ..
                        } = &items[index as usize]
                        else {
                            return None;
                        };
                        span_current_range(laid, i, span, text, space, range)?;
                        let (y, h) = line_box(top + baseline, *size);
                        Some((rect, y, h))
                    })
                });
            let mut table_band_drawn = false;
            draw_search_backdrop(frame, ctx, i, top, items, &shown, area);
            let fx = &ctx.annotations;
            if let Some(alpha) = fx.block_outline
                && let Some(range) = laid.block_range(i)
                && fx.flash.iter().any(|r| range.contains(&r.start))
            {
                let r = Rect::new(left, top, ctx.key_width, block.height);
                frame.rect_clipped(r, ctx.colors.warn.alpha(fx.flash_alpha), 4., area);
                let outline = icons::rounded_outline(r.x - 3., r.y - 3., r.w + 6., r.h + 6., 6.);
                frame.stroke(&outline, 2., ctx.colors.warn.alpha(alpha), area);
            }
            let row_selection = ctx.live_selection.filter(|_| {
                inner.is_none()
                    && motion.is_none_or(|m| !m.moving())
                    && !shown.iter().any(|&k| {
                        matches!(items[k as usize], Item::Code { .. } | Item::Table { .. })
                    })
            });
            if let Some(range) = row_selection {
                selection::draw(
                    frame,
                    laid,
                    i,
                    &shown,
                    Rect::new(left, top, ctx.key_width, block.height),
                    area,
                    range,
                    ctx.selection_color,
                );
            }
            let hovered_property = (i == 0 && ctx.property_hover)
                .then(|| {
                    shown.iter().find_map(|&index| {
                        let Item::Control {
                            rect,
                            handle: PropertyControl::Row(index, RowAction::Highlight),
                        } = &items[index as usize]
                        else {
                            return None;
                        };
                        fixed(rect)
                            .intersect(area)
                            .contains(mouse.0, mouse.1)
                            .then_some(*index)
                    })
                })
                .flatten();
            let block_start = laid.block_range(i).map_or(0, |r| r.start);
            for (k, item) in shown.iter().map(|&k| (k as usize, &items[k as usize])) {
                let drag_shift = if drag_units.is_empty() {
                    (0.0, 0.0)
                } else {
                    let unit =
                        super::block_handles::item_unit_index(item, block_start, top, &drag_units)
                            .map(|idx| drag_units[idx]);
                    if unit.is_some_and(|u| u.hidden) {
                        continue;
                    }
                    unit.map_or((0.0, 0.0), |u| u.offset)
                };
                let (top, area) = match inner {
                    Some((first, d)) if k >= first => (top + d, area),
                    Some((_, d)) => {
                        let edge = (top + block.preview_split().map_or(0.0, |p| p.1) + d)
                            .min(area.bottom());
                        (
                            top,
                            Rect::new(area.x, area.y, area.w, (edge - area.y).max(0.0)),
                        )
                    }
                    None => (top, area),
                };
                let top = top + drag_shift.1;
                // 可横向滚动的表格中的项：按滚动位置左移，裁剪到正文一栏内。
                let (off, strip) = laid.shift(i, k);
                let area = strip.map_or(area, |s| area.intersect(fixed(&s)));
                let left = left - off + drag_shift.0;
                let at = |r: &Rect| Rect::new(left + r.x, top + r.y, r.w, r.h);
                match item {
                    Item::Text {
                        x,
                        baseline,
                        text,
                        font,
                        faux,
                        size,
                        color,
                        span,
                    } => {
                        if yaml_editor.is_some_and(|(y, h)| (y..y + h).contains(baseline)) {
                            continue;
                        }
                        let fade_alpha = fading.contains(&k).then_some(fade);
                        // 表格当前匹配所在行：在第一个进入这一行的文字项之前铺整行底色（只铺一次）。
                        if !table_band_drawn && let Some((table_rect, band_y, band_h)) = table_band
                        {
                            let (line_y, _) = line_box(top + baseline, *size);
                            if (line_y - band_y).abs() <= 2.0 {
                                let r = at(&table_rect);
                                frame.rect_clipped(
                                    Rect::new(r.x, band_y - 1.0, r.w, band_h + 2.0),
                                    p.search_line_color(),
                                    3.0,
                                    area,
                                );
                                table_band_drawn = true;
                            }
                        }
                        // mermaid 图里的标签：先铺关键词底色（在节点形状之上、文字之下）。
                        if let Some((query, case_sensitive)) = &diagram_query {
                            let (y, h) = line_box(top + baseline, *size);
                            for (start, end) in literal_matches(text, query, *case_sensitive) {
                                let prefix = frame.measure(*font, *size, &text[..start]);
                                let width = frame.measure(*font, *size, &text[start..end]);
                                frame.rect_clipped(
                                    Rect::new(left + x + prefix, y, width.max(2.0), h),
                                    p.search_keyword_color(),
                                    3.0,
                                    area,
                                );
                            }
                        }
                        draw_text_item(
                            frame,
                            ctx,
                            &mut hits.annotation_marks,
                            (i, k),
                            (
                                *x,
                                *baseline,
                                text,
                                *font,
                                *faux,
                                *size,
                                *color,
                                span.as_ref(),
                            ),
                            (left, top),
                            area,
                            row_selection.is_some(),
                            fade_alpha,
                        );
                        // mermaid 图里的标签文字：把命中的关键词用更深的颜色加粗重画一遍。
                        if let Some((query, case_sensitive)) = &diagram_query {
                            let ink = match fade_alpha {
                                Some(fade) => p.search_ink().alpha(fade),
                                None => p.search_ink(),
                            };
                            let bold = Faux {
                                bold: true,
                                ..*faux
                            };
                            for (start, end) in literal_matches(text, query, *case_sensitive) {
                                let prefix = frame.measure(*font, *size, &text[..start]);
                                frame.text_faux(
                                    *font,
                                    bold,
                                    *size,
                                    left + x + prefix,
                                    top + baseline,
                                    &text[start..end],
                                    ink,
                                    area,
                                );
                            }
                        }
                    }
                    Item::Fill {
                        rect,
                        color,
                        radius,
                    } => frame.rect_clipped(at(rect), *color, *radius, area),
                    Item::Corners { rect, color, radii } => {
                        frame.rect_corners(at(rect), *color, *radii, area);
                    }
                    Item::Embed { rect, key, heavy } => {
                        // 占位底：卡片色圆角框。网页视图由宿主在绘制后按 `hits.markdown_embeds` 叠上去；
                        // 重量块与尚未就绪时，这块底就是用户看到的样子。
                        let r = at(rect);
                        let p = ctx.palette;
                        frame.rect_clipped(r, p.border, 8.0, area);
                        let inner = Rect::new(
                            r.x + 1.0,
                            r.y + 1.0,
                            (r.w - 2.0).max(0.0),
                            (r.h - 2.0).max(0.0),
                        );
                        frame.rect_clipped(inner, p.popup_bg, 7.0, area);
                        hits.markdown_embeds.push(crate::app::hits::EmbedAt {
                            key: *key,
                            rect: r,
                            clip: area,
                            heavy: *heavy,
                        });
                    }
                    Item::Image {
                        rect,
                        path,
                        at: spot,
                    } => {
                        let r = at(rect);
                        let image = ImageAt {
                            rect: r,
                            block: i,
                            item: k,
                            editable: spot.is_some() && ctx.live,
                        };
                        hits.markdown_images.push(image);
                        let scale = frame.scale();
                        let size = ((r.w * scale).round() as u32, (r.h * scale).round() as u32);
                        let drawn = md.images.pixels_for(path, size);
                        match drawn {
                            Some(px) => {
                                frame.pixels((r.x, r.y), px.width, px.height, &px.rgba, area)
                            }
                            None => wanted.push((path.clone(), size)),
                        }
                        images.push(path.clone());
                        // 本地图片可从右键菜单在新标签中打开。
                        if md.images.is_local(path) {
                            hits.markdown_pictures.push((r, path.clone()));
                        }
                    }
                    Item::Control { rect, handle } => {
                        let r = at(rect).intersect(area);
                        if r.w <= 0.0 || r.h <= 0.0 {
                            continue;
                        }
                        draw_control_item(
                            frame,
                            p,
                            r,
                            handle,
                            ctx.property_hover,
                            hovered_property,
                            ctx.active_property,
                            mouse,
                            area,
                            hits,
                        );
                    }
                    Item::Link {
                        rect,
                        url,
                        underline,
                    } => {
                        let r = at(rect).intersect(area);
                        if r.w > 0.0 && r.h > 0.0 {
                            if let Some((line, color)) = underline
                                && r.contains(mouse.0, mouse.1)
                            {
                                frame.rect_clipped(at(line), *color, 0.0, area);
                            }
                            if let Some(rel) = url.strip_prefix(CALLOUT)
                                && let Ok(rel) = rel.parse::<usize>()
                            {
                                if ctx.live && r.contains(mouse.0, mouse.1) {
                                    frame.rect_clipped(r, p.hover, 5.0, area);
                                }
                                let start = laid.block_range(i).map_or(0, |br| br.start);
                                let abs = start.saturating_add(rel);
                                hits.push_control(
                                    r,
                                    ControlHandle::CalloutKindBadge(ByteOffset::range(abs..abs)),
                                );
                                continue;
                            }
                            let idx = hits.markdown_links.len();
                            hits.markdown_links.push((r, url.to_string()));
                            if is_toc_block && url.starts_with('#') {
                                hits.markdown_direct_links.push(idx);
                            }
                        }
                    }
                    Item::Check {
                        rect,
                        checked,
                        source,
                    } => {
                        let r = at(rect);
                        draw_check(frame, p, r, *checked, area);
                        // 可点击范围比框向外扩展一圈，较小的框也易于点中。
                        let hit = r.inset(-3.0, -3.0).intersect(area);
                        if hit.w > 0.0 && hit.h > 0.0 {
                            let start = laid.block_range(i).map_or(0, |r| r.start);
                            let at = start.saturating_add(*source as usize);
                            hits.markdown_links.push((hit, format!("{TASK}{at}")));
                        }
                    }
                    Item::Path {
                        strokes,
                        width,
                        color,
                        ..
                    } => {
                        let moved: Vec<Stroke> = strokes
                            .iter()
                            .map(|&s| momark_typeset::shift(s, left, top))
                            .collect();
                        frame.stroke(&moved, *width, *color, area);
                    }
                    Item::Polygon { points, color, .. } => {
                        let moved: Vec<(f32, f32)> =
                            points.iter().map(|&(x, y)| (x + left, y + top)).collect();
                        frame.polygon(&moved, *color, area);
                    }
                    Item::Table {
                        rect,
                        aligns,
                        cols,
                        rows,
                        ..
                    } => {
                        let r = at(rect);
                        let visible = r.intersect(area);
                        if visible.w > 0.0 && visible.h > 0.0 {
                            let range = laid.block_range(i).cloned().unwrap_or(0..0);
                            hits.markdown_tables.push(crate::app::hits::TableHit {
                                block: i,
                                range,
                                rect: r,
                                visible,
                                cols: cols.clone(),
                                rows: rows.clone(),
                                aligns: aligns.clone(),
                            });
                        }
                    }
                    Item::Spot { .. } => {}
                    Item::Code {
                        rect,
                        text,
                        lang,
                        fence,
                        diagram,
                    } => {
                        draw_code_item(
                            frame,
                            ctx,
                            i,
                            (at(rect), text, lang, *fence, *diagram),
                            area,
                            hits,
                        );
                    }
                }
            }
        });
        for (s, scroller) in block.scrollers().iter().enumerate() {
            let max = laid.scroller_max(scroller);
            if max <= 0.0 {
                continue;
            }
            bars.push(TableBarEntry {
                block: i,
                scroller: s,
                vis_strip: fixed(&laid.scroller_visible_strip(i, s, scroller)),
                strip: fixed(&laid.scroller_strip(scroller)),
                track: fixed(&laid.scroller_track(scroller)),
                off: laid.hscroll_of(i, s),
                max,
                content_left: left + scroller.rect.x,
            });
        }
    }

    DrawnBlocks {
        wanted,
        images,
        bars,
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_text_item(
    frame: &mut Frame<'_>,
    ctx: &BlockDrawCtx<'_>,
    annotation_marks: &mut Vec<Rect>,
    (block_idx, item_idx): (usize, usize),
    item: (f32, f32, &str, FontKind, Faux, f32, Color, Option<&Span>),
    (left, top): (f32, f32),
    area: Rect,
    has_row_selection: bool,
    fade_alpha: Option<f32>,
) {
    let (x, baseline, text, font, faux, size, color, span) = item;
    let p = ctx.palette;
    let laid = ctx.laid;
    let md = ctx.md;
    let mut span_overlays: Vec<(Rect, momark_richtext::MarkStyle)> = Vec::new();
    let mut badges = Vec::new();
    let mut dimmed_ranges: Vec<(usize, usize, f32)> = Vec::new();
    let mut keyword_ink: Vec<(usize, usize)> = Vec::new();

    if let Some(span) = span {
        let from = laid.block_start(block_idx) + span.start;
        let to = from + span.advances.len();
        let span_rect = |a: usize, b: usize| -> Option<Rect> {
            let (a, b) = (a.max(from), b.min(to));
            if a >= b {
                return None;
            }
            let (a, b) = (a - from, b - from);
            let (x0, x1) = span.visual_range(a, b);
            let (y0, h) = line_box(top + baseline, size);
            Some(Rect::new(left + x + x0, y0, x1 - x0, h))
        };
        let mark = |frame: &mut Frame<'_>, a: usize, b: usize, color: Color| {
            if a == b {
                let (x0, _) = span.visual_range(a - from, a - from);
                let (y0, h) = line_box(top + baseline, size);
                let rect = Rect::new(left + x + x0, y0, 2.0, h);
                frame.rect_clipped(rect, color, 1.0, area);
            } else if let Some(r) = span_rect(a, b) {
                frame.rect_clipped(r, color, 2.0, area);
            }
        };
        if let Some((search, current)) = ctx.search {
            for &(a, b) in search.matches_in(from, to) {
                if current == Some((a, b)) {
                    // 当前匹配：关键词用更浓的底色，并把文字重画成更深的颜色。
                    mark(frame, a, b, p.search_keyword_color());
                    keyword_ink.push((a.saturating_sub(from), b.saturating_sub(from)));
                } else {
                    mark(frame, a, b, p.search_match);
                }
            }
        }
        // 查找当前匹配已用更浓的关键词底色标出；预览选区不再叠一层底色把它盖住。
        let search_current = ctx.search.and_then(|(_, current)| current);
        if let Some((a, b)) = ctx.selection
            && search_current != Some((a, b))
        {
            mark(frame, a, b, p.selection);
        }
        let start = laid.block_range(block_idx).map_or(0, |r| r.start);
        let local = |s: usize| span.chars_before(text, s.saturating_sub(start));
        if !md.session.decorations.is_empty()
            && let Some(first) = span.source_of(text, 0)
            && let Some(last) = span.source_of(text, span.advances.len())
        {
            let (s0, s1) = (start + first, start + last);
            for dec in md
                .session
                .decorations
                .in_range(momark_richtext::ByteOffset::range(s0..s1.max(s0 + 1)))
            {
                if let momark_richtext::DecorationKind::Mark { style } = dec.kind {
                    let l0 = local(dec.range.start.0).min(span.advances.len());
                    let l1 = local(dec.range.end.0).min(span.advances.len());
                    let (a, b) = (from + l0, from + l1);
                    match style {
                        momark_richtext::MarkStyle::Background(bg) => {
                            let live_current = ctx
                                .live_search
                                .map(|(_, range)| range)
                                .filter(|_| dec.layer == momark_richtext::DecorationLayer::Search);
                            if live_current == Some((dec.range.start.0, dec.range.end.0)) {
                                // 实时编辑预览的当前匹配：同样铺浓底色并记录关键词范围，稍后加深文字。
                                mark(frame, a, b, p.search_keyword_color());
                                if l0 < l1 {
                                    keyword_ink.push((l0, l1));
                                }
                            } else {
                                mark(frame, a, b, bg);
                            }
                        }
                        momark_richtext::MarkStyle::Annotation {
                            index,
                            first,
                            copied,
                        } => {
                            let Some(r) = span_rect(a, b).filter(|r| r.w > 0.) else {
                                continue;
                            };
                            let hit = r.intersect(area);
                            annotation_marks.push(hit);
                            let hover = hit.contains(ctx.mouse.0, ctx.mouse.1);
                            draw_annotation(frame, ctx, r, area, index, copied, hover);
                            if first
                                && starts_mark(
                                    laid,
                                    block_idx,
                                    item_idx,
                                    start,
                                    s0,
                                    dec.range.start.0,
                                )
                            {
                                badges.push((r, index, copied));
                            }
                        }
                        momark_richtext::MarkStyle::Dimmed(factor) => {
                            if l0 < l1 {
                                dimmed_ranges.push((l0, l1, factor));
                            }
                        }
                        other => {
                            if let Some(r) = span_rect(a, b) {
                                span_overlays.push((r, other));
                            }
                        }
                    }
                }
            }
        }
        if ctx.annotations.block_outline.is_none() && span.source.is_some() {
            for range in ctx.annotations.flash {
                let (a, b) = (local(range.start), local(range.end));
                if a < b {
                    mark(
                        frame,
                        from + a,
                        from + b,
                        ctx.colors.warn.alpha(ctx.annotations.flash_alpha),
                    );
                }
            }
        }
        // 查找当前匹配已经用关键词底色标出；选区与它重合时不再盖一层底色。
        let live_current = ctx.live_search.map(|(_, range)| range);
        if let Some((a, b)) = ctx.live_selection
            && !has_row_selection
            && span.source.is_some()
            && live_current != Some((a, b))
        {
            let span_start = start + span.source_of(text, 0).unwrap_or(0);
            let span_end = start + span.source_of(text, span.advances.len()).unwrap_or(0);
            if a < span_end && b > span_start {
                let l0 = local(a).min(span.advances.len());
                let l1 = local(b).min(span.advances.len());
                if l0 < l1 {
                    mark(frame, from + l0, from + l1, ctx.selection_color);
                }
            }
        }
    }

    let draw_color = match fade_alpha {
        Some(fade) => color.alpha(color.a * fade),
        None => color,
    };
    if let Some(span) = span {
        if span.rtl || text.chars().any(momark_render::needs_shaping) {
            if dimmed_ranges.is_empty() {
                frame.directional_text(
                    font,
                    faux,
                    size,
                    (left + x, top + baseline),
                    text,
                    &span.advances,
                    span.rtl,
                    draw_color,
                    area,
                );
            } else {
                draw_dimmed_directional(
                    frame,
                    (font, faux, size),
                    (left + x, top + baseline),
                    text,
                    span,
                    (draw_color, &dimmed_ranges),
                    area,
                );
            }
        } else if dimmed_ranges.is_empty() {
            frame.text_faux_advances(
                font,
                faux,
                size,
                left + x,
                top + baseline,
                text,
                &span.advances,
                span.lead_shift,
                draw_color,
                area,
            );
        } else {
            draw_dimmed_text_slices(
                frame,
                (font, faux, size),
                (left + x, top + baseline),
                text,
                (&span.advances, span.lead_shift),
                (draw_color, &dimmed_ranges),
                area,
            );
        }
    } else {
        frame.text_faux(
            font,
            faux,
            size,
            left + x,
            top + baseline,
            text,
            draw_color,
            area,
        );
    }
    if let Some(span) = span
        && !keyword_ink.is_empty()
        && !span.rtl
        && dimmed_ranges.is_empty()
        && !text.chars().any(momark_render::needs_shaping)
    {
        let ink = match fade_alpha {
            Some(fade) => p.search_ink().alpha(fade),
            None => p.search_ink(),
        };
        let bold = Faux { bold: true, ..faux };
        let chars = text.chars().count().min(span.advances.len());
        for (a, b) in keyword_ink {
            let (a, b) = (a.min(chars), b.min(chars));
            if a >= b {
                continue;
            }
            let byte_of = |index: usize| {
                text.char_indices()
                    .nth(index)
                    .map_or(text.len(), |(byte, _)| byte)
            };
            let (b0, b1) = (byte_of(a), byte_of(b));
            let x0 = span.visual_range(a, b).0;
            let lead = if a == 0 { span.lead_shift } else { 0.0 };
            frame.text_faux_advances(
                font,
                bold,
                size,
                left + x + x0,
                top + baseline,
                &text[b0..b1],
                &span.advances[a..b],
                lead,
                ink,
                area,
            );
        }
    }
    for (r, style) in span_overlays {
        draw_mark_overlay(frame, r, style, area);
    }
    for (r, index, copied) in badges {
        draw_badge(frame, ctx, r, area, index, copied);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_control_item(
    frame: &mut Frame<'_>,
    p: &Palette,
    r: Rect,
    handle: &PropertyControl,
    property_hover: bool,
    hovered_property: Option<usize>,
    active_property: Option<usize>,
    mouse: (f32, f32),
    area: Rect,
    hits: &mut Hits,
) {
    let hovered = property_hover && r.contains(mouse.0, mouse.1);
    match handle {
        PropertyControl::Row(index, RowAction::Highlight) => {
            if active_property == Some(*index) {
                frame.rect_clipped(r, p.selected_unfocused, 6.0, area);
            } else if hovered_property == Some(*index) {
                frame.rect_clipped(r, p.hover, 6.0, area);
            }
            return;
        }
        PropertyControl::Row(index, RowAction::Delete) => {
            if hovered_property == Some(*index) || active_property == Some(*index) {
                if hovered {
                    frame.rect_clipped(r.inset(2.0, 3.0), p.error.alpha(0.12), 5.0, area);
                }
                draw_property_delete(frame, r, if hovered { p.error } else { p.text_muted }, area);
            }
        }
        PropertyControl::Row(_, RowAction::RemoveItem(_))
        | PropertyControl::Nested(_, NestedAction::Delete)
            if hovered =>
        {
            let (rx, ry) = (r.x + r.w * 0.48, r.y + r.h * 0.5);
            let d = 2.6;
            frame.rect_clipped(r.inset(1.5, 2.5), p.hover, 4.0, area);
            frame.stroke(
                &[
                    Stroke::Line(rx - d, ry - d, rx + d, ry + d),
                    Stroke::Line(rx + d, ry - d, rx - d, ry + d),
                ],
                1.1,
                p.text_muted,
                area,
            );
        }
        _ if hovered && property_button(handle) => {
            frame.rect_clipped(r.inset(1.0, 1.0), p.hover, 6.0, area);
        }
        _ => {}
    }
    hits.push_control(r, ControlHandle::Property(handle.clone()));
}

fn draw_code_item(
    frame: &mut Frame<'_>,
    ctx: &BlockDrawCtx<'_>,
    block_idx: usize,
    code: (Rect, &str, &str, Option<u32>, bool),
    area: Rect,
    hits: &mut Hits,
) {
    let (r, text, lang, fence, diagram) = code;
    let p = ctx.palette;
    let mouse = ctx.mouse;
    hits.markdown_codes.push(r);
    let hovered = r.contains(mouse.0, mouse.1) && area.contains(mouse.0, mouse.1);
    let button = copy_button(r);
    let leftmost = if diagram {
        Rect {
            x: button.x - button.w - 4.0,
            ..button
        }
    } else {
        button
    };
    let label = if lang.is_empty() {
        t!("preview-markdown-code-plain")
    } else if lang.eq_ignore_ascii_case("mermaid") {
        "Mermaid"
    } else {
        momark_syntax::resolve_fence(lang).map_or(lang, |l| l.name)
    };
    let can_pick = fence.is_some() && ctx.can_pick_code_lang;
    let label_size = ctx.label_size;
    let lang_w = (frame.measure(FontKind::Ui, label_size, label) + 16.0).ceil();
    let active_block = ctx.live_caret.is_some_and(|c| {
        ctx.laid
            .block_range(block_idx)
            .is_some_and(|br| br.start <= c && c <= br.end)
    });
    let lang_rect = if hovered {
        let x = leftmost.x - lang_w - 4.0;
        (x >= r.x + 6.0).then(|| Rect::new(x, button.y, lang_w, button.h))
    } else if (ctx.code_lang_badge && !diagram && !lang.is_empty()) || (can_pick && active_block) {
        let x = r.right() - lang_w - 6.0;
        (x >= r.x + 6.0).then(|| Rect::new(x, button.y, lang_w, button.h))
    } else {
        None
    };
    if let Some(lang_rect) = lang_rect {
        let pill_hovered = can_pick && lang_rect.contains(mouse.0, mouse.1);
        if hovered || (lang.is_empty() && can_pick && active_block) {
            frame.rect_clipped(lang_rect, p.editor_bg, 6.0, area);
            let bg_alpha = if pill_hovered {
                0.14
            } else if hovered {
                0.08
            } else {
                0.05
            };
            frame.rect_clipped(lang_rect, p.text.alpha(bg_alpha), 6.0, area);
        }
        let ink = if pill_hovered {
            p.text
        } else if hovered {
            p.text_muted
        } else {
            p.text_muted.alpha(p.text_muted.a * 0.8)
        };
        let ty = lang_rect.y + lang_rect.h * 0.5 + label_size * 0.35;
        frame.text(
            FontKind::Ui,
            label_size,
            lang_rect.x + 8.0,
            ty,
            label,
            ink,
            area,
        );
        if can_pick && let Some(fence) = fence {
            let abs_fence =
                ctx.laid.block_range(block_idx).map_or(0, |br| br.start) + fence as usize;
            hits.push_control(
                lang_rect,
                ControlHandle::CodeLanguageBadge(ByteOffset::range(abs_fence..abs_fence)),
            );
        }
    }
    if hovered {
        code_button(frame, p, button, area, icons::copy);
        hits.markdown_links.push((button, COPY.to_owned()));
        hits.markdown_copy = Some(std::sync::Arc::from(text));
        // 图的复制按钮左侧另有全屏查看按钮。
        if diagram {
            code_button(frame, p, leftmost, area, icons::expand);
            hits.markdown_links.push((leftmost, EXPAND.to_owned()));
            hits.markdown_expand = Some(std::sync::Arc::from(text));
        }
    }
}

fn draw_property_delete(frame: &mut Frame<'_>, rect: Rect, color: Color, clip: Rect) {
    let x = rect.x + rect.w * 0.5;
    let y = rect.y + rect.h * 0.5;
    frame.stroke(
        &[
            Stroke::Line(x - 5.0, y - 3.0, x + 5.0, y - 3.0),
            Stroke::Line(x - 1.5, y - 5.0, x + 1.5, y - 5.0),
            Stroke::Line(x - 3.5, y - 3.0, x - 3.0, y + 5.0),
            Stroke::Line(x + 3.5, y - 3.0, x + 3.0, y + 5.0),
            Stroke::Line(x - 3.0, y + 5.0, x + 3.0, y + 5.0),
            Stroke::Line(x - 1.0, y - 0.75, x - 1.0, y + 2.5),
            Stroke::Line(x + 1.0, y - 0.75, x + 1.0, y + 2.5),
        ],
        1.1,
        color,
        clip,
    );
}

fn property_button(handle: &PropertyControl) -> bool {
    matches!(
        handle,
        PropertyControl::Add
            | PropertyControl::Toggle
            | PropertyControl::Fields
            | PropertyControl::Source
            | PropertyControl::Cancel
            | PropertyControl::Row(_, RowAction::Type | RowAction::AddItem)
            | PropertyControl::Nested(
                _,
                NestedAction::Type
                    | NestedAction::Bool
                    | NestedAction::AddKey
                    | NestedAction::AddItem
            )
    )
}

/// 绘制代码块或图右上角的一个按钮：不透明底色遮住下方内容，中间绘制图标 `icon`。
fn code_button(
    frame: &mut Frame<'_>,
    p: &Palette,
    button: Rect,
    clip: Rect,
    icon: fn(&mut Frame<'_>, (f32, f32), Color, Rect),
) {
    frame.rect_clipped(button, p.editor_bg, 6.0, clip);
    frame.rect_clipped(button, p.text.alpha(0.08), 6.0, clip);
    let center = (button.x + button.w / 2.0, button.y + button.h / 2.0);
    icon(frame, center, p.text_muted, clip);
}

/// 返回代码块 `code`（屏幕坐标，逻辑像素）右上角的复制按钮。
///
/// 边长 28 逻辑像素，离代码块右边和上边各 6 逻辑像素（经验值）。
pub(crate) fn copy_button(code: Rect) -> Rect {
    const SIZE: f32 = 28.0;
    Rect::new(code.right() - SIZE - 6.0, code.y + 6.0, SIZE, SIZE)
}

/// 任务列表的勾选框（逻辑像素）：选中时填强调色并画对勾，未选中时只画一个细边框。
pub(super) fn draw_check(frame: &mut Frame<'_>, p: &Palette, r: Rect, checked: bool, clip: Rect) {
    // 18px 的大方框只出现在墨记主题（`TypesetStyle::task_box`），按 1.x 画：2px 次要色边框、
    // 圆角 4px；勾选为墨蓝底、底色对勾（2px 线宽）并带 `0 3px 12px` 选区色柔光。
    let like_1x = r.w >= 17.0;
    let radius = if like_1x { 4.0 } else { 3.0 };
    if checked {
        if like_1x {
            frame.shadow(r, radius, 12.0, 3.0, p.selection, None);
        }
        frame.rect_clipped(r, p.accent, radius, clip);
        let (x, y, w, h) = (r.x, r.y, r.w, r.h);
        let mark = [
            Stroke::Line(x + w * 0.26, y + h * 0.52, x + w * 0.43, y + h * 0.69),
            Stroke::Line(x + w * 0.43, y + h * 0.69, x + w * 0.75, y + h * 0.33),
        ];
        let (width, ink) = if like_1x {
            (2.0, p.editor_bg)
        } else {
            (1.5, p.text_on_accent)
        };
        frame.stroke(&mark, width, ink, clip);
    } else if like_1x {
        frame.rect_clipped(r, p.text_muted, radius, clip);
        frame.rect_clipped(r.inset(2.0, 2.0), p.editor_bg, 2.0, clip);
    } else {
        frame.rect_clipped(r, p.text_muted.alpha(0.6), 3.0, clip);
        frame.rect_clipped(r.inset(1.0, 1.0), p.editor_bg, 2.0, clip);
    }
}
