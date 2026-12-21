//! 设置中的「插件」页绘制：概览工具条、插件卡片（徽章、权限、开关与操作按钮）。

use momark_i18n::t;
use momark_render::{Faux, FontKind, Frame, Rect};

use super::*;
use crate::layout::settings::agent::{CARD_PAD_X, CARD_PAD_Y, CARD_RADIUS};
use crate::layout::settings::extensions::{ExtActionButton, ExtItemCard, PillTone, compute};
use crate::layout::{SettingsPage, settings_thumb};
use crate::theme::SETTINGS_DESC_LINE;

const BOLD: Faux = Faux {
    bold: true,
    italic: false,
    weight: None,
};

/// 绘制「扩展 (Beta)」卡片页，并记录当前帧全部可点击区域。
pub(super) fn draw(app: &mut App, frame: &mut Frame<'_>, body: Rect) -> Option<Rect> {
    let layout = compute(app, body, &mut |font, size, text| {
        frame.measure(font, size, text)
    });
    let max_scroll = layout.max_scroll();
    app.settings.extensions_content_h = layout.content_h;

    draw_overview(app, frame, &layout.overview, body);
    if let Some((rect, lines, desc_top)) = &layout.empty_card {
        draw_empty_card(app, frame, *rect, lines, *desc_top, body);
    }
    for card in &layout.items {
        draw_item_card(app, frame, card, body);
    }

    let page = SettingsPage::Extensions as u64;
    let thumb = settings_thumb(body, app.settings.scroll, max_scroll);
    let look = app.scrollbar_look(
        ScrollArea::Settings,
        page,
        app.settings.scroll,
        thumb.map(|_| body),
    );
    if let Some(thumb) = thumb {
        let color = look.color(app.palette.scrollbar, app.palette.scrollbar_active);
        frame.rounded(thumb, color, 2.0);
    }

    app.hits.extensions_parts = layout.parts;
    None
}

fn draw_card_box(app: &App, frame: &mut Frame<'_>, rect: Rect, clip: Rect) {
    let p = &app.palette;
    frame.rect_clipped(rect, p.editor_bg, CARD_RADIUS, clip);
    let outline = icons::rounded_outline(rect.x, rect.y, rect.w, rect.h, CARD_RADIUS);
    frame.stroke(&outline, 1.0, p.border, clip);
}

fn draw_pill(app: &App, frame: &mut Frame<'_>, rect: Rect, text: &str, tone: PillTone, clip: Rect) {
    let p = &app.palette;
    let (bg, fg) = match tone {
        PillTone::Plain => (p.group_bg, p.text_muted),
        PillTone::Accent => (p.selection, p.accent),
        PillTone::Warn => (p.group_bg, p.error),
    };
    frame.rect_clipped(rect, bg, rect.h / 2.0, clip);
    if tone == PillTone::Plain {
        let outline = icons::rounded_outline(rect.x, rect.y, rect.w, rect.h, rect.h / 2.0);
        frame.stroke(&outline, 1.0, p.border, clip);
    }
    let w = frame.measure(FontKind::Ui, app.fonts.ui_small, text);
    let x = rect.x + (rect.w - w) / 2.0;
    ui_text_small(frame, app, x, rect, text, fg, clip);
}

fn draw_button(app: &App, frame: &mut Frame<'_>, btn: &ExtActionButton, clip: Rect) {
    let p = &app.palette;
    let hovered = app.settings.hover == Some(btn.part);
    if btn.primary {
        frame.rect_clipped(btn.rect, p.accent, RADIUS_ROW, clip);
        if hovered {
            frame.rect_clipped(btn.rect, p.hover, RADIUS_ROW, clip);
        }
    } else {
        let bg = if hovered { p.hover } else { p.editor_bg };
        frame.rect_clipped(btn.rect, bg, RADIUS_ROW, clip);
        let border =
            icons::rounded_outline(btn.rect.x, btn.rect.y, btn.rect.w, btn.rect.h, RADIUS_ROW);
        frame.stroke(&border, 1.0, p.border, clip);
    }
    let w = frame.measure(FontKind::Ui, app.fonts.ui_small, &btn.label);
    let x = btn.rect.x + (btn.rect.w - w) / 2.0;
    let color = if btn.primary {
        p.text_on_accent
    } else {
        p.text
    };
    ui_text_small(frame, app, x, btn.rect, &btn.label, color, clip);
}

fn draw_overview(
    app: &App,
    frame: &mut Frame<'_>,
    card: &crate::layout::settings::extensions::ExtOverviewCard,
    clip: Rect,
) {
    if card.rect.bottom() < clip.y || card.rect.y > clip.bottom() {
        return;
    }
    let p = &app.palette;
    draw_card_box(app, frame, card.rect, clip);

    let title_row = Rect::new(
        card.rect.x + CARD_PAD_X,
        card.rect.y + CARD_PAD_Y,
        card.rect.w,
        22.0,
    );
    let metrics = frame.metrics(FontKind::Ui, app.fonts.ui);
    let title_baseline = baseline_in(title_row, metrics.ascent, metrics.descent);
    frame.text_faux(
        FontKind::Ui,
        BOLD,
        app.fonts.ui,
        title_row.x,
        title_baseline,
        card.title,
        p.text,
        clip,
    );

    for btn in &card.buttons {
        draw_button(app, frame, btn, clip);
    }

    for (i, line) in card.desc_lines.iter().enumerate() {
        let row = Rect::new(
            card.rect.x + CARD_PAD_X,
            card.desc_top + i as f32 * SETTINGS_DESC_LINE,
            card.rect.w - CARD_PAD_X * 2.0,
            SETTINGS_DESC_LINE,
        );
        ui_text_small(frame, app, row.x, row, line, p.text_muted, clip);
    }
}

fn draw_empty_card(
    app: &App,
    frame: &mut Frame<'_>,
    rect: Rect,
    lines: &[String],
    desc_top: f32,
    clip: Rect,
) {
    if rect.bottom() < clip.y || rect.y > clip.bottom() {
        return;
    }
    let p = &app.palette;
    draw_card_box(app, frame, rect, clip);
    let title_row = Rect::new(rect.x + CARD_PAD_X, rect.y + CARD_PAD_Y, rect.w, 22.0);
    ui_text(
        frame,
        app,
        title_row.x,
        title_row,
        t!("settings-extensions-empty-title"),
        p.text,
        clip,
    );
    for (i, line) in lines.iter().enumerate() {
        let row = Rect::new(
            rect.x + CARD_PAD_X,
            desc_top + i as f32 * SETTINGS_DESC_LINE,
            rect.w - CARD_PAD_X * 2.0,
            SETTINGS_DESC_LINE,
        );
        ui_text_small(frame, app, row.x, row, line, p.text_muted, clip);
    }
}

fn draw_item_card(app: &App, frame: &mut Frame<'_>, card: &ExtItemCard, clip: Rect) {
    if card.rect.bottom() < clip.y || card.rect.y > clip.bottom() {
        return;
    }
    let p = &app.palette;
    draw_card_box(app, frame, card.rect, clip);

    let title_row = Rect::new(
        card.rect.x + CARD_PAD_X,
        card.rect.y + CARD_PAD_Y,
        card.rect.w,
        22.0,
    );
    let metrics = frame.metrics(FontKind::Ui, app.fonts.ui);
    let title_baseline = baseline_in(title_row, metrics.ascent, metrics.descent);
    frame.text_faux(
        FontKind::Ui,
        BOLD,
        app.fonts.ui,
        title_row.x,
        title_baseline,
        &card.title,
        p.text,
        clip,
    );

    for (label, rect, tone) in &card.pills {
        draw_pill(app, frame, *rect, label, *tone, clip);
    }

    if let Some((track, on)) = card.toggle {
        super::controls::switch(frame, p, track, if on { 1.0 } else { 0.0 }, clip);
    }

    let meta_row = Rect::new(
        card.rect.x + CARD_PAD_X,
        card.rect.y + CARD_PAD_Y + 24.0,
        card.rect.w - CARD_PAD_X * 2.0,
        18.0,
    );
    ui_text_small(
        frame, app, meta_row.x, meta_row, &card.meta, p.text_dim, clip,
    );

    for (i, line) in card.desc_lines.iter().enumerate() {
        let color = if card.error_from.is_some_and(|from| i >= from) {
            p.error
        } else if card.notice_line == Some(i) {
            p.accent
        } else {
            p.text_muted
        };
        let row = Rect::new(
            card.rect.x + CARD_PAD_X,
            card.desc_top + i as f32 * SETTINGS_DESC_LINE,
            card.rect.w - CARD_PAD_X * 2.0,
            SETTINGS_DESC_LINE,
        );
        ui_text_small(frame, app, row.x, row, line, color, clip);
    }
    for btn in &card.buttons {
        draw_button(app, frame, btn, clip);
    }
}
