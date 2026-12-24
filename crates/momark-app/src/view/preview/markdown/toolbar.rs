//! 格式工具栏的绘制：选区上方（放不下时在下方）的一行按钮。
//!
//! 出现时按 macOS 浮层的短促节奏过渡：以贴近选区的那一边为原点，从 0.94 倍放大到原大、
//! 向选区外上浮 3 像素，同时淡入（见 [`toolbar_pose`]）。

use momark_render::{Frame, Rect};

use crate::app::App;
use crate::app::Hover;
use crate::app::animation::{Clock, TOOLBAR_FADE, TOOLBAR_IN};
use crate::app::preview::markdown::toolbar::Tool;
use crate::icons;
use crate::theme::{CubicBezier, RADIUS_POPUP};
use crate::view::posed::{Pose, draw_posed};

/// 按钮的边长（逻辑像素）。
const BUTTON: f32 = 28.0;
/// 按钮之间、按钮与卡片边缘的距离（逻辑像素）。
const GAP: f32 = 4.0;
/// 按钮组之间分隔线所占的宽度（逻辑像素）。
const SEPARATOR: f32 = 1.0;
/// 工具栏与选区之间的距离（逻辑像素）。
const OFFSET: f32 = 6.0;
/// 出现时起点的大小（0.94 倍）与上浮距离（逻辑像素）。
const ENTER_SCALE: f32 = 0.94;
const ENTER_RISE: f32 = 3.0;

/// 工具栏出现途中的姿态：`above` 为真表示工具栏位于选区上方，此时以下边中点为缩放原点、
/// 从下往上浮入；在选区下方时相反，像从选区边缘长出来。静止或动画结束后返回 [`Pose::REST`]。
pub(super) fn toolbar_pose(clock: Option<Clock>, above: bool) -> Pose {
    let Some(clock) = clock.filter(|clock| !clock.done()) else {
        return Pose::REST;
    };
    let t = clock.linear();
    // 淡入先完成（120ms），放大与上浮用稍长的 180ms 标准缓出，收尾轻、不弹跳。
    let fade = CubicBezier::EASE.sample(
        (t * TOOLBAR_IN.as_secs_f32() / TOOLBAR_FADE.as_secs_f32()).min(1.0),
    );
    let k = CubicBezier::STANDARD.sample(t);
    let rise = ENTER_RISE * (1.0 - k) * if above { 1.0 } else { -1.0 };
    Pose {
        opacity: fade,
        offset: (0.0, rise),
        scale: ENTER_SCALE + (1.0 - ENTER_SCALE) * k,
        origin: (0.5, if above { 1.0 } else { 0.0 }),
    }
}

/// 绘制格式工具栏，记录卡片和各按钮的位置；选区已改变或不在视口中时不绘制。
pub(in crate::view) fn draw_selection_toolbar(app: &mut App, frame: &mut Frame<'_>, area: Rect) {
    let Some(selection) = app.selection_toolbar() else {
        app.preview.markdown.toolbar = None;
        app.preview.markdown.toolbar_left = None;
        app.preview.markdown.toolbar_motion = None;
        return;
    };
    let Some(rope) = app.editor.active().and_then(|d| d.text().rope()) else {
        return;
    };
    let chars = rope.len_chars();
    let byte = |pos: usize| rope.char_to_byte(pos.min(chars));
    let (from, to) = (byte(selection.from()), byte(selection.to()));
    let Some(laid) = app.preview.markdown.session.layout.as_ref() else {
        return;
    };
    let (Some(start), Some(end)) = (laid.caret_point(from), laid.caret_point(to)) else {
        return;
    };
    let top = area.y - app.preview.markdown.scroll();
    let tools = app.toolbar_tools();
    let groups = tools.iter().filter(|t| t.starts_group()).count() as f32;
    let (left, n) = (laid.column_bounds().0, tools.len() as f32);
    let w = n * BUTTON + (n + 1.0) * GAP + groups * (SEPARATOR + GAP);
    let h = BUTTON + GAP * 2.0;
    if area.w < w + 16.0 {
        return;
    }
    let x = if (start.1 - end.1).abs() < 0.5 {
        left + (start.0 + end.0) / 2.0 - w / 2.0
    } else {
        left + start.0
    };
    let x = app.preview.markdown.toolbar_left.unwrap_or(x);
    let x = x.clamp(area.x + 8.0, area.right() - w - 8.0).round();
    let above_y = top + start.1 - OFFSET - h;
    let above = above_y >= area.y + 4.0;
    let y = if above {
        above_y
    } else {
        top + end.1 + end.2 + OFFSET
    };
    if y < area.y || y + h > area.bottom() {
        return;
    }
    let card = Rect::new(x, y.round(), w, h);
    let pose = toolbar_pose(app.preview.markdown.toolbar_motion, above);
    let window = app.layout.window;
    let shadow = app.ui_tokens.shadows.win;
    let p = &app.palette;
    let active = app.active_tools();
    let hover = app.pointer.hover;
    let hits = &mut app.hits.selection_tools;
    draw_posed(frame, window, RADIUS_POPUP, Some(shadow), pose, |frame| {
        crate::view::draw_card(frame, p, card, RADIUS_POPUP, p.popup_bg);
        let mut x = card.x + GAP;
        for tool in tools {
            if tool.starts_group() {
                let line = Rect::new(x + GAP / 2.0 - 0.5, card.y + h / 2.0 - 8.0, 1.0, 16.0);
                frame.rect_clipped(line, p.separator, 0.0, card);
                x += SEPARATOR + GAP;
            }
            let button = Rect::new(x, card.y + GAP, BUTTON, BUTTON);
            let enabled = tool != Tool::ClearFormat || !active.is_empty();
            let hovered = enabled && hover == Hover::SelectionTool(tool);
            let on = active.contains(&tool);
            // 选区已有的格式：按钮铺强调色的淡底，图标用强调色。
            if on {
                frame.rect_clipped(button, p.accent.alpha(p.accent.a * 0.14), 6.0, card);
            } else if hovered {
                frame.rect_clipped(button, p.hover, 6.0, card);
            }
            let color = if !enabled {
                p.text_muted.alpha(p.text_muted.a * 0.35)
            } else {
                match (on, hovered) {
                    (true, _) => p.accent,
                    (false, true) => p.text,
                    (false, false) => p.text_muted,
                }
            };
            let center = (button.x + BUTTON / 2.0, button.y + BUTTON / 2.0);
            if tool == Tool::Annotate {
                icons::pencil(frame, center, color, card);
            } else {
                icons::writing(frame, center, tool.glyph(), color, card);
            }
            hits.push((button, tool));
            x += BUTTON + GAP;
        }
        (card, ())
    });
    app.hits.selection_card = Some(card);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toolbar_pose_rises_and_fades_in_from_the_selection_edge() {
        assert!(toolbar_pose(None, true).is_rest());
        assert!(toolbar_pose(Some(Clock::stopped(TOOLBAR_IN, TOOLBAR_IN)), true).is_rest());
        let half = toolbar_pose(Some(Clock::stopped(TOOLBAR_IN, TOOLBAR_IN / 2)), true);
        assert!(half.opacity > 0.0 && half.opacity < 1.0, "{}", half.opacity);
        assert!(half.scale > ENTER_SCALE && half.scale < 1.0, "{}", half.scale);
        assert_eq!(half.origin, (0.5, 1.0), "在选区上方时以下边中点为原点");
        assert!(half.offset.1 > 0.0 && half.offset.1 <= ENTER_RISE, "{:?}", half.offset);
        let below = toolbar_pose(Some(Clock::stopped(TOOLBAR_IN, TOOLBAR_IN / 2)), false);
        assert_eq!(below.origin, (0.5, 0.0));
        assert!(below.offset.1 < 0.0);
    }
}
