//! 墨记 1.x 的标注卡片（`muya/src/ui/annotationTool`）：选中文字点「标注」后浮在选区下方。
//!
//! 宽 300、内距 10、各行间距 8、圆角 12；头部「标注」（11.5px、500、强调色）与右侧 16px 的常用语
//! 设置图标；常用语胶囊（高 24、12px、1px 内描边）；备注框（13px、行高 1.6、3 行起 10 行封顶，
//! 随内容增高，聚焦时强调色描边与 3px 光晕）；底部情境提示或「＋ 存为常用语」、「取消」「保存」。

use super::*;
use crate::app::{AnnCardPart, Focus};
use crate::icons::{Shape, SvgIcon, svg_icon};

const W: f32 = 300.0;
const PAD: f32 = 10.0;
const GAP: f32 = 8.0;
const CHIP_H: f32 = 24.0;
/// 备注框的行数区间（3 行起、10 行封顶），随内容增高。
const NOTE_MIN_LINES: f32 = 3.0;
const NOTE_MAX_LINES: f32 = 10.0;
/// 备注框上下内边距（逻辑像素）。
const NOTE_PAD_Y: f32 = 8.0;
const BTN_H: f32 = 27.0;


const GEAR: SvgIcon = SvgIcon {
    stroke_width: 1.3,
    shapes: &[
        Shape::Path("M2.4 4.3h11.2"),
        Shape::Path("M2.4 7.9h4.8"),
        Shape::Path("M11.5 6.5l1.4 1.4-4.4 4.4-1.9.5.5-1.9z"),
    ],
};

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

pub(super) fn draw_annotation_card(app: &mut App, frame: &mut Frame<'_>) {
    let Some(composer) = app.annotations.composer.as_ref() else {
        return;
    };
    let Some(initial) = composer.anchor else {
        return;
    };
    // 标注档展开会改变正文的列宽，跟随重新折行后的选区末尾。
    let anchor = app.annotation_anchor_rect(composer.end).unwrap_or(initial);
    let editing = composer.fx.editing.is_some();
    let t = app.ui_tokens;
    let c = t.colors;
    let phrases = app.quick_phrases();
    // 常用语按行排（换行，间距 6）。
    let inner = W - PAD * 2.0;
    let mut chips: Vec<(Rect, usize, String)> = Vec::new();
    let (mut cx, mut cy) = (0.0_f32, 0.0_f32);
    for (i, phrase) in phrases.iter().enumerate() {
        let w = (frame.measure(FontKind::Ui, 12.0, phrase) + 18.0)
            .min(inner)
            .ceil();
        if cx > 0.0 && cx + w > inner {
            cx = 0.0;
            cy += CHIP_H + 6.0;
        }
        chips.push((Rect::new(cx, cy, w, CHIP_H), i, phrase.clone()));
        cx += w + 6.0;
    }
    let chips_h = if chips.is_empty() { 0.0 } else { cy + CHIP_H };
    let head_h = 16.0;

    // 悬停态先于卡片定位算出：备注框占位提示、常用语高亮都要用到。
    let hover = match app.pointer.hover {
        Hover::AnnotationCard(part) => Some(part),
        _ => None,
    };
    let hovered_phrase = match hover {
        Some(AnnCardPart::Chip(i)) => phrases.get(i).cloned(),
        _ => None,
    };
    let placeholder = hovered_phrase
        .clone()
        .unwrap_or_else(|| "写一句修改说明，例如：这段逻辑不通".to_owned());
    let focused = app.focus == Focus::AnnotationNote;

    // 备注框随内容折行增高（3 行起、10 行封顶）：先按宽度折一次行定下卡片高度，绘制时直接
    // 复用这份折行结果，不再重新测量。
    let note_w = inner - 22.0;
    let mut note_wrap = None;
    if let Some(mut composer) = app.annotations.composer.take() {
        note_wrap = Some(super::fields::wrap_area_field(
            app,
            frame,
            note_w,
            &mut composer.field,
            focused,
        ));
        app.annotations.composer = Some(composer);
    }
    let note_lines = note_wrap.as_ref().map_or(NOTE_MIN_LINES, |w| {
        (w.lines() as f32).clamp(NOTE_MIN_LINES, NOTE_MAX_LINES)
    });
    let note_h = note_lines * AREA_LINE + NOTE_PAD_Y * 2.0;

    let h = PAD
        + head_h
        + GAP
        + if chips_h > 0.0 { chips_h + GAP } else { 0.0 }
        + note_h
        + GAP
        + BTN_H
        + PAD;
    let placed = crate::ui::place_below_or_above(
        anchor,
        app.layout.editor,
        (W, h),
        crate::ui::PopoverOptions {
            margin: 8.0,
            gap: 6.0,
            offset_x: ((anchor.w - W) / 2.0).round(),
            prefer_larger_side: false,
            min_height: None,
        },
    );
    let card = Rect::new(placed.x.round(), placed.y.round(), W, h.round());
    super::primitives::draw_card_with_shadow(frame, card, t.radii.card, c.surface_2, t.shadows.win);
    let clip = card;
    let mut parts: Vec<(Rect, AnnCardPart)> = Vec::new();
    let x = card.x + PAD;
    let mut y = card.y + PAD;

    // 头部。
    let head = Rect::new(x, y, inner, head_h);
    let faux = Faux {
        bold: false,
        italic: false,
        weight: Some(500),
    };
    frame.text_faux(
        FontKind::Ui,
        faux,
        11.5,
        x,
        ui_baseline(app, head, 11.5),
        if editing {
            "标注 · 编辑"
        } else {
            "标注"
        },
        c.accent,
        clip,
    );
    let gear = Rect::new(head.right() - 16.0, head.y + 1.0, 16.0, 16.0);
    let gear_color = if hover == Some(AnnCardPart::Gear) || app.phrase_sheet_open() {
        c.accent
    } else {
        c.faint
    };
    svg_icon(frame, &GEAR, (gear.x, gear.y), 16.0, gear_color, clip);
    parts.push((gear, AnnCardPart::Gear));
    y = head.bottom() + GAP;

    // 常用语胶囊。
    for (r, i, phrase) in &chips {
        let rect = Rect::new(x + r.x, y + r.y, r.w, r.h);
        let hov = hover == Some(AnnCardPart::Chip(*i));
        if hov {
            frame.rect_clipped(rect, c.hover, CHIP_H / 2.0, clip);
        }
        outline(frame, rect, CHIP_H / 2.0, c.line_strong, clip);
        let text = super::text::ellipsize(frame, phrase, 12.0, rect.w - 18.0).into_owned();
        frame.text(
            FontKind::Ui,
            12.0,
            rect.x + 9.0,
            ui_baseline(app, rect, 12.0),
            &text,
            if hov { c.ink } else { c.muted },
            clip,
        );
        parts.push((rect, AnnCardPart::Chip(*i)));
    }
    if chips_h > 0.0 {
        y += chips_h + GAP;
    }

    // 备注框：多行，聚焦时强调色描边与 3px 光晕。
    let note = Rect::new(x, y, inner, note_h);
    if focused {
        frame.rect_clipped(
            note.inset(-3.0, -3.0),
            c.accent.alpha(c.accent.a * 0.12),
            11.0,
            clip,
        );
        frame.rect_clipped(note, c.surface_2, 8.0, clip);
    } else {
        frame.rect_clipped(note, c.hover, 8.0, clip);
    }
    let border = if focused {
        c.accent
    } else if hover == Some(AnnCardPart::Note) {
        c.line_strong
    } else {
        c.line
    };
    outline(frame, note, 8.0, border, clip);
    let text_area = Rect::new(
        note.x + 11.0,
        note.y + NOTE_PAD_Y,
        note.w - 22.0,
        note.h - NOTE_PAD_Y * 2.0,
    );
    if let Some(wrap) = note_wrap
        && let Some(mut composer) = app.annotations.composer.take()
    {
        super::fields::draw_area_field(
            app,
            frame,
            text_area,
            &mut composer.field,
            wrap,
            &placeholder,
            focused,
        );
        app.annotations.composer = Some(composer);
    }
    parts.push((note, AnnCardPart::Note));
    y = note.bottom() + GAP;

    // 底部：能「存为常用语」时换成按钮，否则是情境提示；右侧固定取消、保存。
    let typed = app
        .annotations
        .composer
        .as_ref()
        .is_some_and(|c| !c.field.text().trim().is_empty());
    let now = std::time::Instant::now();
    let override_hint = app.annotations.composer.as_ref().and_then(|c| {
        c.fx
            .hint_override
            .as_ref()
            .filter(|(_, until, _)| now < *until)
            .map(|(_, _, text)| text.clone())
    });
    let collectable =
        override_hint.is_none() && hovered_phrase.is_none() && app.card_collectable().is_some();

    let foot = Rect::new(x, y, inner, BTN_H);
    let save_w = (frame.measure(FontKind::Ui, 12.5, "保存") + 24.0).round();
    let cancel_w = (frame.measure(FontKind::Ui, 12.5, "取消") + 24.0).round();
    let save = Rect::new(foot.right() - save_w, foot.y, save_w, BTN_H);
    let cancel = Rect::new(save.x - 6.0 - cancel_w, foot.y, cancel_w, BTN_H);

    if collectable {
        let label = "＋ 存为常用语";
        let hov = hover == Some(AnnCardPart::Collect);
        let max_w = cancel.x - 6.0 - foot.x;
        let w = (frame.measure_faux(FontKind::Ui, faux, 12.0, label) + 18.0)
            .min(max_w)
            .round();
        let r = Rect::new(foot.x, foot.y, w, BTN_H);
        if hov {
            frame.rect_clipped(r, c.accent.alpha(c.accent.a * 0.12), 6.0, clip);
        }
        outline(frame, r, 6.0, c.accent.alpha(if hov { 0.6 } else { 0.35 }), clip);
        let text = super::text::ellipsize(frame, label, 12.0, r.w - 10.0).into_owned();
        let tw = frame.measure_faux(FontKind::Ui, faux, 12.0, &text);
        frame.text_faux(
            FontKind::Ui,
            faux,
            12.0,
            (r.x + ((r.w - tw) / 2.0).max(5.0)).round(),
            ui_baseline(app, r, 12.0),
            &text,
            c.accent,
            clip,
        );
        parts.push((r, AnnCardPart::Collect));
    } else {
        let hint = override_hint.unwrap_or_else(|| {
            if hovered_phrase.is_some() {
                "点击即以这句为备注保存".to_owned()
            } else if typed {
                "Esc 取消 · ⌘↵ 保存".to_owned()
            } else if phrases.is_empty() {
                "写一句自己的备注".to_owned()
            } else {
                "点常用语直接标注，或写一句自己的".to_owned()
            }
        });
        let hint_w = cancel.x - 6.0 - foot.x;
        let hint = super::text::ellipsize(frame, &hint, 10.5, hint_w).into_owned();
        frame.text(
            FontKind::Ui,
            10.5,
            foot.x,
            ui_baseline(app, foot, 10.5),
            &hint,
            c.faint,
            clip,
        );
    }

    if hover == Some(AnnCardPart::Cancel) {
        frame.rect_clipped(cancel, c.hover, 6.0, clip);
    }
    outline(frame, cancel, 6.0, c.line, clip);
    let w = frame.measure(FontKind::Ui, 12.5, "取消");
    frame.text(
        FontKind::Ui,
        12.5,
        (cancel.x + (cancel.w - w) / 2.0).round(),
        ui_baseline(app, cancel, 12.5),
        "取消",
        c.ink,
        clip,
    );
    parts.push((cancel, AnnCardPart::Cancel));
    let (fill, fg) = if typed {
        (c.accent, Color::hex(0xFFFFFF))
    } else {
        (c.hover, c.faint)
    };
    frame.rect_clipped(save, fill, 6.0, clip);
    let w = frame.measure_faux(FontKind::Ui, faux, 12.5, "保存");
    frame.text_faux(
        FontKind::Ui,
        faux,
        12.5,
        (save.x + (save.w - w) / 2.0).round(),
        ui_baseline(app, save, 12.5),
        "保存",
        fg,
        clip,
    );
    if typed {
        parts.push((save, AnnCardPart::Save));
    }
    app.hits.annotation_card = Some((card, parts));
}

