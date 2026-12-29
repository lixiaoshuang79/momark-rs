//! 墨记 1.x 的常用语设置弹窗（`components/quickPhraseSettings.vue`）：卡片头的「管理常用语」
//! 打开，窗口模态、居中覆盖整个窗口。
//!
//! 宽 320、内距 16、圆角 12；头部标题 + 「恢复默认」；每条常用语一行（拖拽手柄、可点开就地
//! 编辑的文字、删除）；末尾「添加常用语」行，满 9 条后换成提示；删除 / 恢复默认后 5 秒内在
//! 底部出现可撤销的提示条；底部右下角「完成」。
//!
//! 入场：200ms 标准缓动，整体淡入并从下方 6px 落位（[`crate::app::annotations::PHRASE_OPEN`]）；
//! 拖动排序松手后，刚放下的那一行从松手时的视觉偏移平滑归零
//! （[`crate::app::annotations::PHRASE_SHIFT`]）。关闭没有退场动画，与数据模型一致（`close_phrase_sheet`
//! 直接清空状态）。

use std::time::Instant;

use super::*;
use crate::app::Focus;
use crate::app::animation::stage;
use crate::app::annotations::{
    PHRASE_ERROR, PHRASE_OPEN, PHRASE_ROW_H, PHRASE_SHAKE, PHRASE_SHIFT, PHRASE_UNDO, PhraseKey,
    PhrasePart, phrase_len_hint,
};
use crate::icons::{Shape, SvgIcon, svg_icon};

const W: f32 = 320.0;
const PAD: f32 = 16.0;
const HEAD_H: f32 = 22.0;
const ROW_GAP: f32 = 4.0;
const ICON_W: f32 = 18.0;
const TEXT_GAP: f32 = 6.0;
const FOOT_H: f32 = 27.0;
const EMPTY_H: f32 = 118.0;
const UNDO_H: f32 = 34.0;

const fn icon(stroke_width: f32, shapes: &'static [Shape]) -> SvgIcon {
    SvgIcon {
        stroke_width,
        shapes,
    }
}
/// 拖拽手柄：2 列 3 行圆点。
const GRIP: SvgIcon = icon(
    1.2,
    &[
        Shape::Dot(6.0, 4.5, 1.0),
        Shape::Dot(6.0, 8.0, 1.0),
        Shape::Dot(6.0, 11.5, 1.0),
        Shape::Dot(10.0, 4.5, 1.0),
        Shape::Dot(10.0, 8.0, 1.0),
        Shape::Dot(10.0, 11.5, 1.0),
    ],
);
const DELETE: SvgIcon = icon(
    1.3,
    &[Shape::Path(
        "M3.2 4.4h9.6M5.2 4.4V2.9h5.6v1.5M4.4 4.4l.6 9.1h6l.6-9.1",
    )],
);
const PLUS: SvgIcon = icon(1.4, &[Shape::Path("M8 3.2v9.6M3.2 8h9.6")]);

fn outline(frame: &mut Frame<'_>, r: Rect, radius: f32, color: Color, clip: Rect) {
    let o = icons::rounded_outline(
        r.x + 0.5,
        r.y + 0.5,
        r.w - 1.0,
        r.h - 1.0,
        (radius - 0.5).max(0.0),
    );
    frame.stroke(&o, 1.0, color, clip);
}

fn dashed_outline(frame: &mut Frame<'_>, r: Rect, color: Color, clip: Rect) {
    // 没有现成的虚线描边：沿四条直边手绘等距短线段，不做圆角——用于空状态的「添加」提示框，
    // 边框本就是视觉提示，不必追求精确的圆角虚线。
    const DASH: f32 = 5.0;
    const GAP: f32 = 4.0;
    let edges = [
        (r.x, r.y, r.right(), r.y),
        (r.right(), r.y, r.right(), r.bottom()),
        (r.right(), r.bottom(), r.x, r.bottom()),
        (r.x, r.bottom(), r.x, r.y),
    ];
    let mut strokes = Vec::new();
    for (x0, y0, x1, y1) in edges {
        let len = ((x1 - x0).powi(2) + (y1 - y0).powi(2)).sqrt();
        if len <= 0.0 {
            continue;
        }
        let dir = ((x1 - x0) / len, (y1 - y0) / len);
        let mut t = 0.0_f32;
        while t < len {
            let seg = DASH.min(len - t);
            let p0 = (x0 + dir.0 * t, y0 + dir.1 * t);
            let p1 = (x0 + dir.0 * (t + seg), y0 + dir.1 * (t + seg));
            strokes.push(momark_render::Stroke::Line(p0.0, p0.1, p1.0, p1.1));
            t += DASH + GAP;
        }
    }
    frame.stroke(&strokes, 1.0, color, clip);
}

/// 抖动偏移（水平，像素）：错误提示配合的短促左右摆动，`SHAKE` 时长内由强变弱。
fn shake_offset(now: Instant, since: Instant) -> f32 {
    let dur = PHRASE_SHAKE.as_secs_f32();
    let t = now.duration_since(since).as_secs_f32();
    if t >= dur {
        return 0.0;
    }
    let decay = 1.0 - t / dur;
    (t * 26.0).sin() * decay * 4.0
}

pub(super) fn draw_phrase_sheet(app: &mut App, frame: &mut Frame<'_>) {
    let Some(mut sheet) = app.annotations.phrase_sheet.take() else {
        return;
    };
    let now = Instant::now();
    let t = app.ui_tokens;
    let c = t.colors;
    let window = app.layout.window;
    let phrases = app.quick_phrases();
    let at_defaults = phrases == crate::app::annotations::DEFAULT_QUICK_PHRASES;
    let len = phrases.len();
    let adding_active = sheet.adding.is_some();
    let can_add = len < momark_annotations::QUICK_PHRASE_MAX_COUNT;

    // 下半部分（列表下方的「添加」或提示）的高度与分支。
    enum Below {
        Empty,
        AddField,
        AddButton,
        Limit,
    }
    let below = if len == 0 && !adding_active {
        Below::Empty
    } else if adding_active {
        Below::AddField
    } else if can_add {
        Below::AddButton
    } else {
        Below::Limit
    };
    let rows_h = len as f32 * PHRASE_ROW_H;
    let below_h = match below {
        Below::Empty => EMPTY_H,
        _ => PHRASE_ROW_H,
    };
    let list_gap = if len == 0 { 0.0 } else { ROW_GAP };
    let undo_visible = sheet
        .undo
        .as_ref()
        .is_some_and(|(_, _, at)| now.duration_since(*at) < PHRASE_UNDO);
    let undo_block = if undo_visible { 8.0 + UNDO_H } else { 0.0 };

    let h = PAD + HEAD_H + 10.0 + rows_h + list_gap + below_h + undo_block + 10.0 + FOOT_H + PAD;
    let card = Rect::new(
        (window.x + (window.w - W) / 2.0).round(),
        (window.y + (window.h - h) / 2.0).round(),
        W,
        h.round(),
    );

    // 入场：200ms 内整体淡入、从下方 6px 落位；没有退场动画。
    let share = now.duration_since(sheet.opened).as_secs_f32() / PHRASE_OPEN.as_secs_f32();
    let eased = stage(share.min(1.0), 0.0, 1.0);
    let drop = (1.0 - eased) * 6.0;
    let card = Rect::new(card.x, card.y + drop, card.w, card.h);

    frame.with_opacity(eased, |frame| {
        frame.rect(window, c.backdrop);
        super::primitives::draw_card_with_shadow(frame, card, t.radii.card, c.surface_2, t.shadows.win);
        let clip = card;
        let mut parts: Vec<(Rect, PhrasePart)> = Vec::new();
        let x = card.x + PAD;
        let inner = W - PAD * 2.0;
        let mut y = card.y + PAD;

        // 头部：标题 + 恢复默认。
        let head = Rect::new(x, y, inner, HEAD_H);
        let title_faux = Faux {
            bold: false,
            italic: false,
            weight: Some(600),
        };
        frame.text_faux(
            FontKind::Ui,
            title_faux,
            13.0,
            head.x,
            ui_baseline(app, head, 13.0),
            "常用语设置",
            c.ink,
            clip,
        );
        let reset_label = "恢复默认";
        let reset_w = frame.measure(FontKind::Ui, 12.0, reset_label);
        let reset = Rect::new(head.right() - reset_w, head.y, reset_w, HEAD_H);
        let reset_hov = !at_defaults && sheet.hover == Some(PhrasePart::Reset);
        let reset_color = if at_defaults {
            c.faint.alpha(c.faint.a * 0.5)
        } else if reset_hov {
            c.accent
        } else {
            c.muted
        };
        frame.text(
            FontKind::Ui,
            12.0,
            reset.x,
            ui_baseline(app, reset, 12.0),
            reset_label,
            reset_color,
            clip,
        );
        if !at_defaults {
            parts.push((reset, PhrasePart::Reset));
        }
        y = head.bottom() + 10.0;

        // 常用语列表：拖动排序时，被拖的一行悬浮跟随光标，其余行按插入预览让位。
        let drag = sheet.drag;
        let mut order: Vec<usize> = (0..len).collect();
        if let Some(d) = drag
            && d.to != d.from
            && d.to < len
            && d.from < len
        {
            let item = order.remove(d.from);
            order.insert(d.to, item);
        }
        let list_top = y;
        let row_rect = |slot: f32| Rect::new(x, list_top + slot, inner, PHRASE_ROW_H);
        let grip_rect = |row: Rect| Rect::new(row.x, row.y, ICON_W, row.h);
        let del_rect = |row: Rect| Rect::new(row.right() - ICON_W, row.y, ICON_W, row.h);
        let text_rect = |row: Rect| {
            Rect::new(
                row.x + ICON_W + TEXT_GAP,
                row.y,
                (row.w - 2.0 * ICON_W - 2.0 * TEXT_GAP).max(0.0),
                row.h,
            )
        };

        let mut dragged_draw: Option<(usize, Rect)> = None;
        for (slot, &idx) in order.iter().enumerate() {
            let floating = drag.is_some_and(|d| d.from == idx);
            let slot_y = if floating {
                let d = drag.unwrap();
                (d.from as f32 * PHRASE_ROW_H + d.dy).clamp(0.0, ((len.max(1) - 1) as f32) * PHRASE_ROW_H)
            } else {
                let mut sy = slot as f32 * PHRASE_ROW_H;
                if let Some((settle_to, offset, started)) = sheet.settle
                    && settle_to == idx
                {
                    let st = now.duration_since(started).as_secs_f32() / PHRASE_SHIFT.as_secs_f32();
                    sy += offset * (1.0 - stage(st.min(1.0), 0.0, 1.0));
                }
                sy
            };
            if floating {
                dragged_draw = Some((idx, row_rect(slot_y)));
                continue;
            }
            draw_phrase_row(
                app, frame, &mut sheet, &phrases, idx, row_rect(slot_y), clip, now, &mut parts,
                grip_rect, del_rect, text_rect, false,
            );
        }
        if let Some((idx, rect)) = dragged_draw {
            // 拖动中的行悬浮在最上层，略提升底色表示抬起。
            draw_phrase_row(
                app, frame, &mut sheet, &phrases, idx, rect, clip, now, &mut parts, grip_rect,
                del_rect, text_rect, true,
            );
        }
        y = list_top + rows_h + list_gap;

        // 列表下方：空状态 / 添加行 / 添加提示。
        match below {
            Below::Empty => {
                let area = Rect::new(x, y, inner, EMPTY_H);
                let box_h = 56.0;
                let box_rect = Rect::new(area.x, area.y, area.w, box_h);
                let hov = sheet.hover == Some(PhrasePart::EmptyAdd);
                if hov {
                    frame.rect_clipped(box_rect, c.accent.alpha(c.accent.a * 0.06), 8.0, clip);
                }
                dashed_outline(frame, box_rect, c.line_strong, clip);
                let label = "＋ 添加常用语";
                let lw = frame.measure(FontKind::Ui, 12.5, label);
                frame.text(
                    FontKind::Ui,
                    12.5,
                    (box_rect.x + (box_rect.w - lw) / 2.0).round(),
                    ui_baseline(app, box_rect, 12.5),
                    label,
                    if hov { c.accent } else { c.muted },
                    clip,
                );
                parts.push((box_rect, PhrasePart::EmptyAdd));

                let restore_y = box_rect.bottom() + 14.0;
                let restore = "或恢复默认的四条";
                let rw = frame.measure(FontKind::Ui, 11.5, restore);
                let restore_rect = Rect::new(
                    (area.x + (area.w - rw) / 2.0).round(),
                    restore_y,
                    rw,
                    16.0,
                );
                let rhov = sheet.hover == Some(PhrasePart::RestoreDefaults);
                frame.text(
                    FontKind::Ui,
                    11.5,
                    restore_rect.x,
                    ui_baseline(app, restore_rect, 11.5),
                    restore,
                    if rhov { c.accent } else { c.faint },
                    clip,
                );
                parts.push((restore_rect, PhrasePart::RestoreDefaults));
            }
            Below::AddField => {
                let row = Rect::new(x, y, inner, PHRASE_ROW_H);
                let field_rect = text_rect(row);
                let plus_rect = grip_rect(row);
                svg_icon(frame, &PLUS, (plus_rect.x + 1.0, plus_rect.y + 7.0), 14.0, c.accent, clip);
                frame.rect_clipped(field_rect.inset(0.0, 3.0), c.hover, 6.0, clip);
                outline(frame, field_rect.inset(0.0, 3.0), 6.0, c.accent, clip);
                if let Some(mut field) = sheet.adding.take() {
                    let baseline = ui_baseline(app, field_rect, 12.5);
                    super::fields::draw_bar_field_styled(
                        app,
                        frame,
                        field_rect.inset(10.0, 0.0),
                        &mut field,
                        "新常用语",
                        app.focus == Focus::PhraseField,
                        FontKind::Ui,
                        12.5,
                        baseline,
                    );
                    let hint = phrase_len_hint(field.text());
                    if !hint.is_empty() {
                        let hw = frame.measure(FontKind::Ui, 10.5, &hint);
                        let hr = del_rect(row);
                        frame.text(
                            FontKind::Ui,
                            10.5,
                            hr.right() - hw,
                            ui_baseline(app, hr, 10.5),
                            &hint,
                            c.faint,
                            clip,
                        );
                    }
                    sheet.adding = Some(field);
                }
                parts.push((row, PhrasePart::Field));
            }
            Below::AddButton => {
                let row = Rect::new(x, y, inner, PHRASE_ROW_H);
                let hov = sheet.hover == Some(PhrasePart::Add);
                if hov {
                    frame.rect_clipped(row, c.hover, 6.0, clip);
                }
                let plus_rect = grip_rect(row);
                svg_icon(
                    frame,
                    &PLUS,
                    (plus_rect.x + 1.0, plus_rect.y + 7.0),
                    14.0,
                    if hov { c.accent } else { c.muted },
                    clip,
                );
                let label = "添加常用语";
                frame.text(
                    FontKind::Ui,
                    12.5,
                    text_rect(row).x,
                    ui_baseline(app, text_rect(row), 12.5),
                    label,
                    if hov { c.accent } else { c.muted },
                    clip,
                );
                parts.push((row, PhrasePart::Add));
            }
            Below::Limit => {
                let row = Rect::new(x, y, inner, PHRASE_ROW_H);
                let label = format!("已达到 {} 条上限", momark_annotations::QUICK_PHRASE_MAX_COUNT);
                frame.text(
                    FontKind::Ui,
                    11.5,
                    text_rect(row).x,
                    ui_baseline(app, text_rect(row), 11.5),
                    &label,
                    c.faint,
                    clip,
                );
            }
        }
        y += below_h;

        // 撤销条：HUD 样式，5 秒内可撤销。
        if undo_visible && let Some((_, message, _)) = &sheet.undo {
            y += 8.0;
            let bar = Rect::new(x, y, inner, UNDO_H);
            frame.rect_clipped(bar, c.hud_bg, 8.0, clip);
            frame.text(
                FontKind::Ui,
                12.0,
                bar.x + 10.0,
                ui_baseline(app, bar, 12.0),
                message,
                c.hud_fg,
                clip,
            );
            let undo_label = "撤销";
            let uw = frame.measure(FontKind::Ui, 12.0, undo_label);
            let undo_rect = Rect::new(bar.right() - 10.0 - uw, bar.y, uw, bar.h);
            frame.text(
                FontKind::Ui,
                12.0,
                undo_rect.x,
                ui_baseline(app, undo_rect, 12.0),
                undo_label,
                c.accent,
                clip,
            );
            parts.push((undo_rect, PhrasePart::Undo));
            y = bar.bottom();
        }

        // 底部：右下角「完成」。
        y += 10.0;
        let done_w = (frame.measure(FontKind::Ui, 12.5, "完成") + 24.0).round();
        let done = Rect::new(x + inner - done_w, y, done_w, FOOT_H);
        let done_hov = sheet.hover == Some(PhrasePart::Done);
        frame.rect_clipped(done, if done_hov { c.accent_hover } else { c.accent }, 6.0, clip);
        let dw = frame.measure(FontKind::Ui, 12.5, "完成");
        frame.text(
            FontKind::Ui,
            12.5,
            (done.x + (done.w - dw) / 2.0).round(),
            ui_baseline(app, done, 12.5),
            "完成",
            c.accent_on,
            clip,
        );
        parts.push((done, PhrasePart::Done));

        app.hits.phrase_sheet = Some((card, parts));
    });

    app.annotations.phrase_sheet = Some(sheet);
}

/// 绘制单条常用语行：手柄、文字（或就地编辑的输入框）、删除按钮；错误提示与抖动叠在行下方。
#[allow(clippy::too_many_arguments)]
fn draw_phrase_row(
    app: &mut App,
    frame: &mut Frame<'_>,
    sheet: &mut crate::app::annotations::PhraseSheet,
    phrases: &[String],
    idx: usize,
    row: Rect,
    clip: Rect,
    now: Instant,
    parts: &mut Vec<(Rect, PhrasePart)>,
    grip_rect: impl Fn(Rect) -> Rect,
    del_rect: impl Fn(Rect) -> Rect,
    text_rect: impl Fn(Rect) -> Rect,
    lifted: bool,
) {
    let t = app.ui_tokens;
    let c = t.colors;
    let shake = sheet
        .shake
        .as_ref()
        .filter(|(key, at)| *key == PhraseKey::Row(idx) && now.duration_since(*at) < PHRASE_SHAKE)
        .map(|(_, at)| shake_offset(now, *at))
        .unwrap_or(0.0);
    let row = Rect::new(row.x + shake, row.y, row.w, row.h);

    if lifted {
        frame.rect_clipped(row, c.surface_2, 6.0, clip);
        frame.stroke(
            &icons::rounded_outline(row.x + 0.5, row.y + 0.5, row.w - 1.0, row.h - 1.0, 5.5),
            1.0,
            c.line_strong,
            clip,
        );
    } else if sheet.row_focus == Some(idx) || sheet.hover == Some(PhrasePart::Grip(idx)) {
        frame.rect_clipped(row, c.hover, 6.0, clip);
    }

    let grip = grip_rect(row);
    let grip_color = if sheet.hover == Some(PhrasePart::Grip(idx)) || lifted {
        c.muted
    } else {
        c.faint
    };
    svg_icon(frame, &GRIP, (grip.x + 2.0, grip.y + 8.0), 12.0, grip_color, clip);
    parts.push((grip, PhrasePart::Grip(idx)));

    let text = text_rect(row);
    let editing = sheet
        .editing
        .as_mut()
        .filter(|(i, _)| *i == idx)
        .map(|(_, f)| f);
    if let Some(field) = editing {
        frame.rect_clipped(text.inset(-6.0, 3.0), c.hover, 6.0, clip);
        outline(frame, text.inset(-6.0, 3.0), 6.0, c.accent, clip);
        let baseline = ui_baseline(app, text, 12.5);
        super::fields::draw_bar_field_styled(
            app,
            frame,
            text,
            field,
            "",
            app.focus == Focus::PhraseField,
            FontKind::Ui,
            12.5,
            baseline,
        );
        let hint = phrase_len_hint(field.text());
        if !hint.is_empty() {
            let hw = frame.measure(FontKind::Ui, 10.5, &hint);
            frame.text(
                FontKind::Ui,
                10.5,
                text.right() - hw,
                ui_baseline(app, text, 10.5),
                &hint,
                c.faint,
                clip,
            );
        }
        parts.push((text, PhrasePart::Field));
    } else {
        let phrase = phrases.get(idx).map(String::as_str).unwrap_or_default();
        let hov = sheet.hover == Some(PhrasePart::Text(idx));
        let shown = super::text::ellipsize(frame, phrase, 12.5, text.w).into_owned();
        frame.text(
            FontKind::Ui,
            12.5,
            text.x,
            ui_baseline(app, text, 12.5),
            &shown,
            if hov { c.ink } else { c.muted },
            clip,
        );
        parts.push((text, PhrasePart::Text(idx)));
    }

    let del = del_rect(row);
    let del_hov = sheet.hover == Some(PhrasePart::Delete(idx));
    if del_hov {
        frame.rect_clipped(del.inset(-2.0, 3.0), c.hover, 5.0, clip);
    }
    svg_icon(
        frame,
        &DELETE,
        (del.x + 2.0, del.y + 8.0),
        12.0,
        if del_hov { c.danger } else { c.faint },
        clip,
    );
    parts.push((del, PhrasePart::Delete(idx)));

    // 行下方的错误提示（超长 / 重复）。
    if let Some((key, message, at)) = &sheet.error
        && *key == PhraseKey::Row(idx)
        && now.duration_since(*at) < PHRASE_ERROR
    {
        let hint_y = row.bottom() - 2.0;
        frame.text(
            FontKind::Ui,
            10.5,
            text.x,
            hint_y + 10.5,
            message,
            c.danger,
            clip,
        );
    }
}
