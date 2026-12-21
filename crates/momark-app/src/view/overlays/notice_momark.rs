//! 墨记主题的提示条（同 1.x `.mt-notification`）。

use super::*;

/// 墨记主题的提示条，同 1.x 的 `.mt-notification`：距右上角 14，最小宽 260、最大宽 400，内边距
/// 11×12，圆角 12，`surface-2` 底、细边与窗口阴影；左侧 26 的圆形色底图标，文字 13px。
pub(super) fn draw_notice_momark(
    app: &App,
    frame: &mut Frame<'_>,
    message: &str,
    label: Option<&str>,
    mark: Option<NoticeKind>,
    dy: f32,
) -> (Rect, Option<Rect>) {
    const PAD_X: f32 = 12.0;
    const ICON: f32 = 26.0;
    const GAP: f32 = 10.0;
    const MIN_W: f32 = 260.0;
    const MAX_W: f32 = 400.0;
    let t = app.ui_tokens;
    let c = t.colors;
    let margin = t.spacing.toast_offset;
    let area = app.overlay_area();
    let size = app.fonts.ui;
    let button_w = label.map_or(0.0, |label| {
        frame.measure(FontKind::Ui, size, label) + 20.0 + GAP
    });
    let text_x = PAD_X + ICON + GAP;
    let max_w = MAX_W.min(area.w - 2.0 * margin).max(text_x + PAD_X);
    let room = (max_w - text_x - PAD_X - button_w).max(0.0);
    let message = ellipsize(frame, message, size, room);
    let width = (frame.measure(FontKind::Ui, size, &message) + text_x + PAD_X + button_w)
        .clamp(MIN_W.min(max_w), max_w);
    let top = match (&app.hits.conflict_card, &app.hits.deleted_card) {
        (Some((card, _)), _) | (_, Some((card, _))) => card.bottom(),
        (None, None) => app.overlay_top(),
    } + margin;
    let rect = Rect::new(
        (area.right() - margin - width).round(),
        (top + dy).round(),
        width.round(),
        48.0,
    );
    super::primitives::draw_card_with_shadow(frame, rect, t.radii.card, c.surface_2, t.shadows.win);
    // 图标：圆形色底 + 居中的种类图标。
    let (disc, ink) = match mark {
        None => (c.toast_info_bg, c.muted),
        Some(NoticeKind::Info) => (c.toast_primary_bg, c.accent),
        Some(NoticeKind::Done) => (c.toast_primary_bg, c.accent),
        Some(NoticeKind::Warning) => (c.toast_warn_bg, c.toast_warn_fg),
        Some(NoticeKind::Error) => (c.toast_error_bg, c.danger),
    };
    let disc_rect = Rect::new(rect.x + PAD_X, rect.y + (rect.h - ICON) / 2.0, ICON, ICON);
    frame.rounded(disc_rect, disc, ICON / 2.0);
    let center = (disc_rect.x + ICON / 2.0, disc_rect.y + ICON / 2.0);
    match mark {
        None => icons::refresh_turned(frame, center, icons::spin_turn(), ink, rect),
        Some(NoticeKind::Info) => icons::info(frame, center, ink, rect),
        Some(NoticeKind::Done) => icons::done(frame, center, ink, rect),
        Some(NoticeKind::Warning) => icons::warning(frame, center, ink, rect),
        Some(NoticeKind::Error) => icons::error(frame, center, ink, rect),
    }
    let line = Rect::new(rect.x, rect.y, rect.w, rect.h);
    ui_text(frame, app, rect.x + text_x, line, &message, c.ink, rect);
    let button = label.map(|label| {
        let w = frame.measure(FontKind::Ui, size, label) + 20.0;
        let btn = Rect::new(
            rect.right() - PAD_X - w,
            rect.y + (rect.h - 26.0) / 2.0,
            w,
            26.0,
        );
        if app.pointer.hover == Hover::NoticeButton {
            frame.rounded(btn, c.hover, 6.0);
        }
        ui_text(frame, app, btn.x + 10.0, btn, label, c.accent, rect);
        btn
    });
    (rect, button)
}
