//! 墨记左侧标题轨（规范 2.4）：
//! - 默认横线态（48px 宽）：各标题按相对层级绘制 2px 高圆角横线，当前阅读位置以墨蓝高亮并加粗，
//!   悬停时横线伸长（1.45×）且相邻两行轻伸（1.15×），并在编辑区上方弹出浮动标题卡片；
//! - 常驻完整标题态（188–248px 宽）：顶部显示「大纲」与阅读进度百分比，下方以层级缩进列出标题，
//!   当前标题左侧附 2×14px 墨蓝竖条，支持 420ms 面板缓动展开/收起。
//!
//! 横线态与常驻态共用同一组行，不是整体切换成另一套内容：标题行高度、每行高度、横线的
//! 透明度、标题文字的透明度各自按 1.x 的过渡时长连续变化（用 [`crate::app::animation::tween`]
//! 模拟 CSS `transition`，目标在切换的瞬间翻转，渲染值随后用各自的时长追过去）。两套视觉因此
//! 是连续淡入淡出，没有切到一半内容整体消失、再整体淡入的空白帧（对齐 1.x `HeadingRail.vue`
//! 的 `.hr-row` / `.hr-head` / `.hr-dash` / `.hr-text` 过渡）。

use super::*;

/// 默认横线态各相对层级（0..=5）对应的基础横线长度（逻辑像素）。
const DASH_WIDTHS: [f32; 6] = [20.0, 15.0, 11.0, 8.0, 6.0, 5.0];
const DASH_PAD_LEFT: f32 = 14.0;
/// 标题列表上、下的留白（逻辑像素）：横线态、常驻态相同（1.x `.hr-list` 的 `padding`，与是否
/// 常驻无关；常驻态多出来的空间来自标题行本身从 0 长高，见 [`PINNED_HEAD_H`]）。
const LIST_PAD_TOP: f32 = 18.0;
const LIST_PAD_BOTTOM: f32 = 24.0;
const PINNED_HEAD_H: f32 = 30.0;
const PINNED_ROW_H: f32 = 28.0;

/// 绘制左侧标题轨主体（横线态或常驻完整标题态），并记录每行命中区域供点击跳转与悬停浮层使用。
pub(in crate::view) fn draw_heading_rail(app: &mut App, frame: &mut Frame<'_>) {
    let rail = app.layout.heading_rail;
    if rail.w <= 0.0 || rail.h <= 0.0 || app.panels.outline.items.is_empty() {
        return;
    }

    let max_scroll = app.heading_rail_max_scroll();
    app.panels.sidebar.heading_rail_scroll = app
        .panels
        .sidebar
        .heading_rail_scroll
        .clamp(0.0, max_scroll);
    let scroll = app.panels.sidebar.heading_rail_scroll;

    let t = app.ui_tokens;
    frame.rect(rail, t.colors.bg);

    let pinned = app.panels.sidebar.heading_rail_pinned;
    let active = app.heading_rail_active();
    let hovered = match app.pointer.hover {
        Hover::HeadingRail(i) => Some(i),
        _ => None,
    };
    let min_depth = app
        .panels
        .outline
        .items
        .iter()
        .map(|s| s.depth)
        .min()
        .unwrap_or(0);

    let ease_panel = t.motion.ease_panel;
    let key0 = |tag: &str| crate::app::animation::tween::key(tag, 0);
    // 1.x 切换常驻时，标题行高度与整条轨道宽度同时长（420ms `--ease-panel`）；横线透明度
    // 240ms 淡出；常驻专属的整体淡入淡出（标题行、悬停底色、当前标题竖条）按同一 420ms 曲线。
    let head_h = app.motion.tweens.value(
        key0("hr-head-h"),
        if pinned { PINNED_HEAD_H } else { 0.0 },
        std::time::Duration::from_millis(420),
        ease_panel,
    );
    let head_op = app.motion.tweens.value(
        key0("hr-head-op"),
        f32::from(pinned),
        std::time::Duration::from_millis(420),
        crate::theme::CubicBezier::EASE,
    );
    let pinned_amt = app.motion.tweens.value(
        key0("hr-pinned-amt"),
        f32::from(pinned),
        std::time::Duration::from_millis(420),
        ease_panel,
    );
    let dash_amt = app.motion.tweens.value(
        key0("hr-dash-amt"),
        f32::from(!pinned),
        std::time::Duration::from_millis(240),
        crate::theme::CubicBezier::EASE,
    );

    let list = Rect::new(
        rail.x,
        rail.y + head_h + LIST_PAD_TOP,
        rail.w,
        (rail.h - head_h - LIST_PAD_TOP - LIST_PAD_BOTTOM).max(0.0),
    );

    let mut hits = std::mem::take(&mut app.hits.heading_rail);
    hits.clear();

    if list.h > 0.0 {
        let pitch = (list.h / app.panels.outline.items.len() as f32).clamp(5.0, 12.0);
        let row_h = app.motion.tweens.value(
            key0("hr-row-h"),
            if pinned { PINNED_ROW_H } else { pitch },
            std::time::Duration::from_millis(420),
            ease_panel,
        );
        draw_rail_rows(
            app, frame, rail, list, scroll, row_h, min_depth, active, hovered, dash_amt,
            pinned_amt, &mut hits,
        );
    }

    if head_op > 0.004 {
        draw_pinned_head(app, frame, rail, head_h, head_op);
    }

    if pinned_amt > 0.004 {
        frame.rect(
            Rect::new(rail.right() - 1.0, rail.y, 1.0, rail.h),
            t.colors.line.alpha(t.colors.line.a * 0.65 * pinned_amt),
        );
    }

    app.hits.heading_rail = hits;
}

/// 绘制标题轨顶栏（「大纲」+ 阅读进度百分比），按 `head_op` 整体淡入淡出。
fn draw_pinned_head(app: &App, frame: &mut Frame<'_>, rail: Rect, head_h: f32, head_op: f32) {
    let t = &app.ui_tokens;
    let scale = app.fonts.ui / crate::theme::UI_FONT;
    let head = Rect::new(rail.x, rail.y, rail.w, head_h.min(rail.h));
    if head.h <= 0.0 {
        return;
    }
    let head_size = 12.0 * scale;
    frame.with_opacity(head_op, |frame| {
        label(
            frame,
            app,
            head_size,
            (head.x + 14.0, head),
            "大纲",
            t.colors.faint,
            head,
        );
        let pct = format!("{}%", app.reading_progress_percent());
        let pct_w = frame.measure(FontKind::Ui, head_size, &pct);
        if head.w > pct_w + 56.0 {
            label(
                frame,
                app,
                head_size,
                (head.right() - 14.0 - pct_w, head),
                &pct,
                t.colors.faint,
                head,
            );
        }
    });
}

/// 绘制标题轨各行：横线、常驻装饰（悬停底色、当前标题竖条）、标题文字分别按 `dash_amt` /
/// `pinned_amt` / 各行自己的过渡淡入淡出，行高统一用已经连续过渡好的 `row_h`。
#[allow(clippy::too_many_arguments)]
fn draw_rail_rows(
    app: &App,
    frame: &mut Frame<'_>,
    rail: Rect,
    list: Rect,
    scroll: f32,
    row_h: f32,
    min_depth: usize,
    active: Option<usize>,
    hovered: Option<usize>,
    dash_amt: f32,
    pinned_amt: f32,
    hits: &mut Vec<(Rect, usize)>,
) {
    let t = &app.ui_tokens;
    let items = &app.panels.outline.items;
    let scale = app.fonts.ui / crate::theme::UI_FONT;
    let item_size = 12.5 * scale;

    for (idx, sym) in items.iter().enumerate() {
        let row_y = list.y + idx as f32 * row_h - scroll;
        let row = Rect::new(rail.x, row_y, rail.w, row_h);
        if row.bottom() < list.y || row.y > list.bottom() {
            continue;
        }
        hits.push((row.intersect(list), idx));

        let rel_depth = sym.depth.saturating_sub(min_depth).min(5);
        let is_active = active == Some(idx);
        let is_hover = hovered == Some(idx);
        let is_near = hovered.is_some_and(|h| h.abs_diff(idx) == 1);
        let key = |tag: &str| crate::app::animation::tween::key(tag, idx);

        // ── 横线（横线态，1.x `.hr-dash`）──
        if dash_amt > 0.004 {
            let base_w = DASH_WIDTHS[rel_depth];
            let (scale_x, dash_h, color) = if is_active && is_hover {
                (1.45, 3.0, t.colors.accent)
            } else if is_active && is_near {
                (1.36, 3.0, t.colors.accent)
            } else if is_active {
                (1.30, 3.0, t.colors.accent)
            } else if is_hover {
                (1.45, 2.2, t.colors.heading_dash_hover)
            } else {
                let base_color = if rel_depth == 0 {
                    t.colors.heading_dash
                } else {
                    t.colors.heading_dash_deep
                };
                let sx = if is_near { 1.15 } else { 1.0 };
                (sx, 2.0, base_color)
            };
            // 1.x `.hr-dash`：伸缩 220ms（当前标题 320ms）面板缓动，颜色 180ms `ease`。
            let morph = if is_active {
                t.motion.heading_rail_morph.mul_f32(320.0 / 420.0)
            } else {
                std::time::Duration::from_millis(220)
            };
            let ease = t.motion.ease_panel;
            let scale_x = app.motion.tweens.value(key("hr-sx"), scale_x, morph, ease);
            let dash_h = app.motion.tweens.value(key("hr-h"), dash_h, morph, ease);
            let color = app.motion.tweens.color(
                key("hr-c"),
                color,
                std::time::Duration::from_millis(180),
                crate::theme::CubicBezier::EASE,
            );
            let dash_w = (base_w * scale_x).min((rail.w - DASH_PAD_LEFT - 6.0).max(4.0));
            let dash = Rect::new(
                rail.x + DASH_PAD_LEFT,
                row_y + (row_h - dash_h) * 0.5,
                dash_w,
                dash_h,
            );
            frame.rect_clipped(
                dash,
                color.alpha(color.a * dash_amt),
                dash_h * 0.5,
                list,
            );
        }

        // ── 常驻态装饰：悬停底色、当前标题竖条（1.x `.hr-row::before` / `::after`）──
        if pinned_amt > 0.004 {
            // 1.x `.heading-rail.pinned .hr-row.hover::before`：悬停底色 150ms `ease` 淡入淡出，
            // 不是直接出现。
            let hover_t = app.motion.tweens.value(
                key("hr-hover"),
                f32::from(is_hover),
                std::time::Duration::from_millis(150),
                crate::theme::CubicBezier::EASE,
            );
            if hover_t > 0.004 {
                let pill = Rect::new(
                    rail.x + 6.0,
                    row_y + 2.0,
                    (rail.w - 12.0).max(0.0),
                    (row_h - 4.0).max(0.0),
                );
                frame.rect_clipped(
                    pill,
                    t.colors.hover.alpha(t.colors.hover.a * hover_t * pinned_amt),
                    6.0,
                    list,
                );
            }
            // 1.x `.hr-row::after`：当前标题左侧的竖条从中点向上下长出（`scaleY`），进入时
            // 320ms、离开时 200ms，均为 `--ease-panel`；透明度进入 200ms、离开 160ms `ease`。
            let bar_dur = if is_active { 320 } else { 200 };
            let bar_scale = app.motion.tweens.value(
                key("hr-bar-scale"),
                f32::from(is_active),
                std::time::Duration::from_millis(bar_dur),
                t.motion.ease_panel,
            );
            let bar_fade_dur = if is_active { 200 } else { 160 };
            let bar_opacity = app.motion.tweens.value(
                key("hr-bar-op"),
                f32::from(is_active),
                std::time::Duration::from_millis(bar_fade_dur),
                crate::theme::CubicBezier::EASE,
            );
            if bar_opacity > 0.004 && bar_scale > 0.004 {
                let full_h = 14.0;
                let bar_h = full_h * bar_scale;
                let bar = Rect::new(
                    rail.x + 4.0,
                    row_y + (row_h - bar_h) * 0.5,
                    2.0,
                    bar_h,
                );
                frame.rect_clipped(
                    bar,
                    t.colors.accent.alpha(t.colors.accent.a * bar_opacity * pinned_amt),
                    1.0,
                    list,
                );
            }
        }

        // ── 标题文字（常驻态显示，横线态隐藏，1.x `.hr-text`）──
        // 按下标错峰：下标越靠后，淡入淡出的时长越长（对齐 1.x 逐行 9ms 错峰、封顶 24 行）。
        let text_dur = 300 + u64::from(idx.min(24) as u32) * 9;
        let text_op = app.motion.tweens.value(
            crate::app::animation::tween::key("hr-text-op", idx),
            f32::from(app.panels.sidebar.heading_rail_pinned),
            std::time::Duration::from_millis(text_dur),
            crate::theme::CubicBezier::EASE,
        );
        if text_op > 0.004 {
            let text_x = rail.x + 14.0 + rel_depth as f32 * 12.0;
            let max_w = (rail.right() - 12.0 - text_x).max(0.0);
            if max_w > 4.0 {
                let shown = truncate_end(frame, &sym.name, item_size, max_w);
                let color = if is_active {
                    t.colors.accent
                } else if rel_depth == 0 || is_hover {
                    t.colors.ink
                } else {
                    t.colors.muted
                };
                let color = color.alpha(color.a * text_op);
                let baseline = ui_baseline(app, row, item_size);
                if is_active || rel_depth == 0 {
                    let bold = Faux {
                        bold: true,
                        ..Faux::default()
                    };
                    frame.text_faux(
                        FontKind::Ui,
                        bold,
                        item_size,
                        text_x,
                        baseline,
                        &shown,
                        color,
                        list,
                    );
                } else {
                    frame.text(
                        FontKind::Ui,
                        item_size,
                        text_x,
                        baseline,
                        &shown,
                        color,
                        list,
                    );
                }
            }
        }
    }
}

/// 绘制横线态悬停浮层（`.hr-label`）：在编辑区正文之上浮动显示当前悬停标题的级别徽标与完整文案。
///
/// 常驻态下或正在切换常驻途中都不显示（1.x 切换的瞬间即调用 `hideLabel(true)`，不等切换完成）。
pub(in crate::view) fn draw_heading_rail_overlay(app: &App, frame: &mut Frame<'_>) {
    let rail = app.layout.heading_rail;
    if rail.w <= 0.0
        || app.panels.sidebar.heading_rail_pinned
        || app.panels.sidebar.heading_rail_motion.is_some()
    {
        return;
    }
    let Hover::HeadingRail(idx) = app.pointer.hover else {
        return;
    };
    let Some(sym) = app.panels.outline.items.get(idx) else {
        return;
    };

    let t = &app.ui_tokens;
    let window = app.layout.window;
    let scale = app.fonts.ui / crate::theme::UI_FONT;
    let tag_size = 10.5 * scale;
    let text_size = 13.0 * scale;
    let line_h = (text_size * 1.42).round();
    let pad_x = 11.0;
    let pad_top = 6.0;
    let pad_bottom = 7.0;
    let tag_gap = 7.0;

    let tag = format!("H{}", (sym.depth + 1).clamp(1, 6));
    let tag_w = frame.measure(FontKind::Ui, tag_size, &tag);
    let max_card_w = (window.w - 80.0).clamp(140.0, 380.0);
    let max_text_w = (max_card_w - pad_x * 2.0 - tag_w - tag_gap).max(60.0);

    let lines = wrap_heading_lines(frame, &sym.name, text_size, max_text_w, 4);
    let max_line_w = lines
        .iter()
        .map(|line| frame.measure(FontKind::Ui, text_size, line))
        .fold(0.0_f32, f32::max);
    let card_w = (pad_x * 2.0 + tag_w + tag_gap + max_line_w)
        .ceil()
        .min(max_card_w);
    let card_h = (pad_top + pad_bottom + lines.len().max(1) as f32 * line_h).ceil();

    let row_center = app
        .heading_rail_label_y()
        .or_else(|| {
            app.hits
                .heading_rail
                .iter()
                .find(|(_, i)| *i == idx)
                .map(|(r, _)| r.y + r.h * 0.5)
        })
        .unwrap_or(rail.y + 24.0);
    let left = rail.x + 44.0;
    let top = (row_center - card_h * 0.5).clamp(
        rail.y + 8.0,
        (rail.bottom() - card_h - 8.0).max(rail.y + 8.0),
    );
    let card = Rect::new(left, top, card_w, card_h);

    let bg = if t.dark {
        t.colors.surface_1
    } else {
        t.colors.surface_2
    };
    draw_card_with_shadow(frame, card, t.radii.row, bg, t.shadows.pop);

    let first_row = Rect::new(
        card.x + pad_x,
        card.y + pad_top,
        card.w - pad_x * 2.0,
        line_h,
    );
    label(
        frame,
        app,
        tag_size,
        (first_row.x, first_row),
        &tag,
        t.colors.faint,
        card,
    );

    let text_x = first_row.x + tag_w + tag_gap;
    for (i, line) in lines.iter().enumerate() {
        let row = Rect::new(
            text_x,
            card.y + pad_top + i as f32 * line_h,
            max_text_w,
            line_h,
        );
        label(
            frame,
            app,
            text_size,
            (text_x, row),
            line,
            t.colors.ink,
            card,
        );
    }
}

/// 将标题文案按像素宽度软折成最多 `max_lines` 行，末行超出时加省略号。
fn wrap_heading_lines(
    frame: &mut Frame<'_>,
    text: &str,
    size: f32,
    max_w: f32,
    max_lines: usize,
) -> Vec<String> {
    if text.is_empty() || max_lines == 0 {
        return vec![String::new()];
    }
    if frame.measure(FontKind::Ui, size, text) <= max_w {
        return vec![text.to_owned()];
    }
    let mut lines = Vec::new();
    let mut rest = text;
    while !rest.is_empty() && lines.len() + 1 < max_lines {
        let mut split = 0usize;
        let mut last_space = None;
        for (idx, ch) in rest.char_indices() {
            let end = idx + ch.len_utf8();
            if frame.measure(FontKind::Ui, size, &rest[..end]) > max_w {
                break;
            }
            split = end;
            if ch.is_whitespace() {
                last_space = Some(end);
            }
        }
        if split == 0 {
            split = rest.chars().next().map_or(rest.len(), char::len_utf8);
        } else if split < rest.len()
            && let Some(sp) = last_space
            && sp > split / 2
        {
            split = sp;
        }
        lines.push(rest[..split].trim_end().to_owned());
        rest = rest[split..].trim_start();
    }
    if !rest.is_empty() {
        lines.push(truncate_end(frame, rest, size, max_w).into_owned());
    }
    lines
}
