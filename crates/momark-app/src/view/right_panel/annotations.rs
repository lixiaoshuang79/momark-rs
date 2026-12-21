//! 右栏「标注」档（同 1.x `annotationMode.vue`、`annotationCard.vue`、`annotationHistoryItem.vue`）。
//!
//! 头部 36px：「当前 / 历史」二级分段（2px 墨色下划线滑动）＋右侧计数；列表可滚动；
//! 底条 36px：「＋ 全局备注」、「复制 N 条未复制的标注」、「⋯」归档菜单（历史视图为「清空历史」）。

use super::*;
use crate::app::annotations::{
    AnnView, ArchiveWhich, CardStatus, HistorySnippet, HistoryStatus, card_status,
};
use crate::app::right_panel::AnnTool;
use crate::icons::{Shape, SvgIcon, svg_icon};
use crate::theme::CubicBezier;

mod history;
use history::draw_history;

const HEAD: f32 = 36.0;
const FOOT: f32 = 36.0;
/// 1.x `--ease-grow`。
const EASE_GROW: CubicBezier = CubicBezier::new(0.18, 1.28, 0.36, 1.0);

const W500: Faux = Faux {
    bold: false,
    italic: false,
    weight: Some(500),
};
const W560: Faux = Faux {
    bold: false,
    italic: false,
    weight: Some(560),
};

const fn icon(stroke_width: f32, shapes: &'static [Shape]) -> SvgIcon {
    SvgIcon {
        stroke_width,
        shapes,
    }
}
const I_EDIT: SvgIcon = icon(
    1.4,
    &[
        Shape::Path("M11.1 2.6l2.3 2.3-8 8L2.6 13.4l.5-2.8z"),
        Shape::Path("M9.6 4.1l2.3 2.3"),
    ],
);
const I_LOCATE: SvgIcon = icon(
    1.4,
    &[
        Shape::Circle(8.0, 8.0, 4.4),
        Shape::Path("M8 1.4v2M8 12.6v2M1.4 8h2M12.6 8h2"),
    ],
);
const I_RECOPY: SvgIcon = icon(
    1.4,
    &[
        Shape::Path("M3.2 8a4.8 4.8 0 1 1 1.5 3.5"),
        Shape::Path("M3.1 13.1v-2.6h2.6"),
    ],
);
const I_ARCHIVE: SvgIcon = icon(
    1.4,
    &[
        Shape::Path("M2.2 5.6h11.6v7.2H2.2z"),
        Shape::Path("M1.6 3.2h12.8v2.4H1.6z"),
        Shape::Path("M6.4 8.6h3.2"),
    ],
);
const I_DELETE: SvgIcon = icon(
    1.4,
    &[Shape::Path(
        "M3.2 4.4h9.6M5.2 4.4V2.9h5.6v1.5M4.4 4.4l.6 9.1h6l.6-9.1",
    )],
);
const I_CHEV: SvgIcon = icon(1.6, &[Shape::Path("M6 4l4 4-4 4")]);
const I_CHEV_OPEN: SvgIcon = icon(1.6, &[Shape::Path("M4 6l4 4 4-4")]);
const I_CLOSE: SvgIcon = icon(1.4, &[Shape::Path("M4 4l8 8M12 4l-8 8")]);
const I_MORE: SvgIcon = icon(
    1.4,
    &[
        Shape::Dot(3.5, 8.0, 1.1),
        Shape::Dot(8.0, 8.0, 1.1),
        Shape::Dot(12.5, 8.0, 1.1),
    ],
);

fn mix(a: Color, alpha: f32) -> Color {
    a.alpha(a.a * alpha)
}

/// 一行文字：`(字体, 字号, 字重)` 画在 `row` 内垂直居中。返回末尾 x。
#[allow(clippy::too_many_arguments)]
fn txt(
    frame: &mut Frame<'_>,
    app: &App,
    (font, size, faux): (FontKind, f32, Option<Faux>),
    x: f32,
    row: Rect,
    text: &str,
    color: Color,
    clip: Rect,
) -> f32 {
    let baseline = ui_baseline(app, row, size);
    match faux {
        Some(f) => frame.text_faux(font, f, size, x, baseline, text, color, clip),
        None => frame.text(font, size, x, baseline, text, color, clip),
    }
}

/// 截断到宽度 `w`，末尾加「…」。
fn ellipsize(frame: &mut Frame<'_>, font: FontKind, size: f32, text: &str, w: f32) -> String {
    if frame.measure(font, size, text) <= w {
        return text.to_owned();
    }
    let mut out = String::new();
    for ch in text.chars() {
        out.push(ch);
        if frame.measure(font, size, &out) + frame.measure(font, size, "…") > w {
            out.pop();
            break;
        }
    }
    out.push('…');
    out
}

/// 按宽度折行，最多 `max` 行（超出时最后一行加「…」）。
fn wrap(
    frame: &mut Frame<'_>,
    font: FontKind,
    size: f32,
    text: &str,
    w: f32,
    max: usize,
) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for para in text.split('\n') {
        let parts = crate::layout::wrap_text(para, w, |s| frame.measure(font, size, s));
        if parts.is_empty() {
            lines.push(String::new());
        }
        lines.extend(parts.into_iter().map(str::to_owned));
    }
    if lines.len() > max {
        lines.truncate(max);
        if let Some(last) = lines.last_mut() {
            let s = format!("{last}…");
            *last = ellipsize(frame, font, size, &s, w);
        }
    }
    lines
}

/// 1.x `.mini` 小按钮（高 21、圆角 5、11.5px、内描边 `line-strong`）；`primary` 为墨蓝实底。
#[allow(clippy::too_many_arguments)]
fn mini(
    frame: &mut Frame<'_>,
    app: &App,
    rect: Rect,
    text: &str,
    primary: bool,
    enabled: bool,
    hovered: bool,
    clip: Rect,
) {
    let c = app.ui_tokens.colors;
    if primary && enabled {
        frame.rect_clipped(rect, c.accent, 5.0, clip);
        let w = frame.measure(FontKind::Ui, 11.5, text);
        txt(
            frame,
            app,
            (FontKind::Ui, 11.5, Some(W500)),
            (rect.x + (rect.w - w) / 2.0).round(),
            rect,
            text,
            c.accent_on,
            clip,
        );
        return;
    }
    let (fill, ring, fg) = if primary {
        (c.surface_2, c.line, c.faint)
    } else if hovered {
        (c.hover, c.line_strong, c.ink)
    } else {
        (Color::hex(0).alpha(0.0), c.line_strong, c.muted)
    };
    if fill.a > 0.0 {
        frame.rect_clipped(rect, fill, 5.0, clip);
    }
    outline(frame, rect, 5.0, ring, clip);
    let w = frame.measure(FontKind::Ui, 11.5, text);
    txt(
        frame,
        app,
        (FontKind::Ui, 11.5, None),
        (rect.x + (rect.w - w) / 2.0).round(),
        rect,
        text,
        fg,
        clip,
    );
}

/// 1px 内描边（CSS `box-shadow: inset 0 0 0 1px`）。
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

fn mini_w(frame: &mut Frame<'_>, text: &str) -> f32 {
    (frame.measure(FontKind::Ui, 11.5, text) + 16.0).round()
}

fn hovered(app: &App, hit: PanelHit) -> bool {
    app.pointer.hover == Hover::RightPanel(hit)
}

/// 21px 图标按钮。
fn icon_btn(
    app: &mut App,
    frame: &mut Frame<'_>,
    rect: Rect,
    glyph: &SvgIcon,
    hit: PanelHit,
    danger: bool,
    clip: Rect,
) {
    let c = app.ui_tokens.colors;
    let hov = hovered(app, hit);
    if hov {
        frame.rect_clipped(rect, c.hover, 5.0, clip);
    }
    let color = match (hov, danger) {
        (true, true) => c.danger,
        (true, false) => c.ink,
        _ => c.muted,
    };
    svg_icon(
        frame,
        glyph,
        (
            rect.x + (rect.w - 14.0) / 2.0,
            rect.y + (rect.h - 14.0) / 2.0,
        ),
        14.0,
        color,
        clip,
    );
    app.hits.right_panel.push((rect, hit));
}

pub(super) fn draw_annotations(
    app: &mut App,
    frame: &mut Frame<'_>,
    panel: Rect,
    top: f32,
    clip: Rect,
) {
    app.sync_annotations();
    let c = app.ui_tokens.colors;
    app.annotations.ui.ids.clear();
    let view = app.annotations.ui.view;

    // ── 头部 ──
    let head = Rect::new(panel.x, top, panel.w, HEAD);
    let x0 = head.x + 12.0;
    let labels = [(AnnView::Current, "当前"), (AnnView::History, "历史")];
    let cell_w = labels
        .iter()
        .map(|(_, l)| frame.measure(FontKind::Ui, 12.5, l) + 16.0)
        .fold(0.0_f32, f32::max)
        .ceil();
    for (i, (v, label)) in labels.iter().enumerate() {
        let cell = Rect::new(x0 + cell_w * i as f32, head.y, cell_w, HEAD);
        let on = *v == view;
        let hit = PanelHit::AnnView(*v);
        let color = if on || hovered(app, hit) {
            c.ink
        } else {
            c.muted
        };
        let faux = on.then_some(W560);
        let w = frame.measure(FontKind::Ui, 12.5, label);
        txt(
            frame,
            app,
            (FontKind::Ui, 12.5, faux),
            (cell.x + (cell.w - w) / 2.0).round(),
            cell,
            label,
            color,
            clip,
        );
        app.hits.right_panel.push((cell, hit));
    }
    let pos = app.annotations.ui.seg_position();
    frame.rect_clipped(
        Rect::new(x0 + cell_w * pos, head.bottom() - 2.0 + 0.5, cell_w, 2.0),
        c.ink,
        2.0,
        clip,
    );
    let (pending, copied, orphan) = app.annotation_counts();
    let counts = [
        ("未复制 ", pending),
        (" · 已复制 ", copied),
        (" · 失效 ", orphan),
    ];
    let mut w = 0.0;
    for (label, n) in counts {
        w += frame.measure(FontKind::Ui, 11.5, label);
        w += frame.measure(FontKind::Ui, 11.5, &n.to_string());
    }
    let min_x = x0 + cell_w * 2.0 + 12.0;
    let mut cx = (head.right() - 12.0 - w).max(min_x);
    let count_clip =
        Rect::new(min_x, head.y, (head.right() - 12.0 - min_x).max(0.0), HEAD).intersect(clip);
    for (label, n) in counts {
        cx = txt(
            frame,
            app,
            (FontKind::Ui, 11.5, None),
            cx,
            head,
            label,
            c.faint,
            count_clip,
        );
        cx = txt(
            frame,
            app,
            (FontKind::Ui, 11.5, Some(W500)),
            cx,
            head,
            &n.to_string(),
            c.muted,
            count_clip,
        );
    }
    frame.rect_clipped(
        Rect::new(panel.x, head.bottom() - 0.5, panel.w, 0.5),
        c.line,
        0.0,
        clip,
    );
    let mut y = head.bottom();

    // ── 「上一轮的 n 条可归档」提示条 ──
    let archivable = app.archive_hint_ids().len();
    if view == AnnView::Current && app.annotations.ui.archive_hint && archivable > 0 {
        let bar = Rect::new(panel.x, y, panel.w, 35.0);
        frame.rect_clipped(bar, mix(c.accent, 0.08), 0.0, clip);
        frame.rect_clipped(
            Rect::new(bar.x, bar.bottom() - 1.0, bar.w, 1.0),
            c.line,
            0.0,
            clip,
        );
        txt(
            frame,
            app,
            (FontKind::Ui, 11.5, None),
            bar.x + 12.0,
            bar,
            &format!("上一轮的 {archivable} 条可归档"),
            c.muted,
            clip,
        );
        let close = Rect::new(bar.right() - 10.0 - 18.0, bar.y + 8.5, 18.0, 18.0);
        let ch = hovered(app, PanelHit::AnnHintClose);
        if ch {
            frame.rect_clipped(close, c.hover, 4.0, clip);
        }
        svg_icon(
            frame,
            &I_CLOSE,
            (close.x + 3.0, close.y + 3.0),
            12.0,
            if ch { c.ink } else { c.faint },
            clip,
        );
        app.hits.right_panel.push((close, PanelHit::AnnHintClose));
        let bw = mini_w(frame, "归档");
        let btn = Rect::new(close.x - 8.0 - bw, bar.y + 7.0, bw, 21.0);
        let hov = hovered(app, PanelHit::AnnHintArchive);
        mini(frame, app, btn, "归档", false, true, hov, clip);
        app.hits.right_panel.push((btn, PanelHit::AnnHintArchive));
        y = bar.bottom();
    }

    // ── 外部批量修改后自动切到历史的横幅（1.x `.auto-hist`） ──
    if view == AnnView::History
        && let Some(shown) = app.annotations.auto_history.clone()
    {
        let (changed, rewritten, deleted) = shown.counts;
        let n = changed + rewritten + deleted;
        let text = format!("外部修改改动了第 {} 轮的 {n} 处标注", shown.round);
        let mut summary: Vec<(&str, usize, Color)> = Vec::new();
        if changed > 0 {
            summary.push(("改", changed, c.success));
        }
        if rewritten > 0 {
            summary.push(("改写", rewritten, c.success));
        }
        if deleted > 0 {
            summary.push(("删", deleted, c.danger));
        }
        let line_h = 12.5 * 1.7;
        let bar = Rect::new(panel.x, y, panel.w, 10.0 + line_h * 2.0 + 10.0);
        frame.rect_clipped(bar, mix(c.accent, 0.08), 0.0, clip);
        frame.rect_clipped(
            Rect::new(bar.x, bar.bottom() - 1.0, bar.w, 1.0),
            c.line,
            0.0,
            clip,
        );
        let text_row = Rect::new(bar.x + 12.0, bar.y + 8.0, bar.w - 24.0, line_h);
        txt(
            frame,
            app,
            (FontKind::Ui, 12.0, None),
            text_row.x,
            text_row,
            &text,
            c.ink,
            clip,
        );
        let chip_row = Rect::new(bar.x + 12.0, text_row.bottom(), bar.w - 24.0, line_h);
        let mut sx = chip_row.x;
        for (label, count, dot) in &summary {
            let cy = chip_row.y + chip_row.h / 2.0;
            frame.rect_clipped(Rect::new(sx, cy - 3.0, 6.0, 6.0), *dot, 3.0, clip);
            let text = format!("{label} {count}");
            sx = txt(
                frame,
                app,
                (FontKind::Ui, 11.0, None),
                sx + 10.0,
                chip_row,
                &text,
                c.muted,
                clip,
            ) + 10.0;
        }
        let disable_label = "不再自动切换";
        let dw = frame.measure(FontKind::Ui, 11.0, disable_label);
        let disable_hit = PanelHit::AnnAutoHistoryDisable;
        let disable_rect = Rect::new(chip_row.right() - dw, chip_row.y, dw, chip_row.h);
        txt(
            frame,
            app,
            (FontKind::Ui, 11.0, None),
            disable_rect.x,
            disable_rect,
            disable_label,
            if hovered(app, disable_hit) { c.ink } else { c.faint },
            clip,
        );
        app.hits.right_panel.push((disable_rect.intersect(clip), disable_hit));
        if shown.restorable {
            let restore_label = "返回";
            let rw = mini_w(frame, restore_label);
            let restore_rect = Rect::new(disable_rect.x - 8.0 - rw, chip_row.y - 2.0, rw, 21.0);
            let restore_hit = PanelHit::AnnAutoHistoryRestore;
            mini(
                frame,
                app,
                restore_rect,
                restore_label,
                false,
                true,
                hovered(app, restore_hit),
                clip,
            );
            app.hits.right_panel.push((restore_rect.intersect(clip), restore_hit));
        }
        y = bar.bottom();
    }

    // ── 底条与全局备注输入区（自下而上排）──
    let foot = Rect::new(panel.x, panel.bottom() - FOOT, panel.w, FOOT);
    let mut list_bottom = foot.y;
    let composer_h = if app.annotations.ui.global.is_some() && view == AnnView::Current {
        8.0 + 54.0 + 6.0 + 21.0 + 8.0
    } else {
        0.0
    };
    if composer_h > 0.0 {
        list_bottom -= composer_h;
    }

    // ── 列表 ──
    let list = Rect::new(panel.x, y, panel.w, (list_bottom - y).max(0.0));
    let list_clip = list.intersect(clip);
    let scroll = app
        .annotations
        .ui
        .scroll
        .clamp(0.0, app.annotations.ui.scroll_max);
    let start = list.y + 4.0 - scroll;
    let end = match view {
        AnnView::Current => draw_current(app, frame, list, start, list_clip),
        AnnView::History => draw_history(app, frame, list, start, list_clip),
    };
    let content = end + scroll - list.y + 4.0;
    app.annotations.ui.scroll_max = (content - list.h).max(0.0);
    app.annotations.ui.scroll = scroll.min(app.annotations.ui.scroll_max);

    if composer_h > 0.0 {
        draw_global_composer(
            app,
            frame,
            Rect::new(panel.x, list_bottom, panel.w, composer_h),
            clip,
        );
    }
    draw_foot(app, frame, foot, clip);
}

/// 当前视图：卡片、失效组。返回内容末尾 y。
fn draw_current(app: &mut App, frame: &mut Frame<'_>, list: Rect, mut y: f32, clip: Rect) -> f32 {
    let c = app.ui_tokens.colors;
    // 选区新建标注的输入卡片（原生在右栏顶部写要求）。
    y = super::draw_annotation_composer(app, frame, list, y, clip);
    let (healthy, orphans) = app.annotation_lists();
    if healthy.is_empty() && orphans.is_empty() {
        let lh = 12.5 * 1.8;
        for (i, line) in ["选中正文中的内容，", "就可以开始标注"].iter().enumerate()
        {
            let row = Rect::new(list.x, y + 38.0 - 4.0 + lh * i as f32, list.w, lh);
            let w = frame.measure(FontKind::Ui, 12.5, line);
            txt(
                frame,
                app,
                (FontKind::Ui, 12.5, None),
                (row.x + (row.w - w) / 2.0).round(),
                row,
                line,
                c.muted,
                clip,
            );
        }
        return y + 38.0 * 2.0 + lh * 2.0;
    }
    for a in &healthy {
        y = draw_card(app, frame, list, y, a, clip);
    }
    if !orphans.is_empty() {
        let row = Rect::new(list.x, y, list.w, 9.0 * 2.0 + 18.0);
        let hit = PanelHit::AnnOrphanToggle;
        let hov = hovered(app, hit);
        if hov {
            frame.rect_clipped(row, c.hover, 0.0, clip);
        }
        let color = if hov { c.ink } else { c.muted };
        let open = app.annotations.ui.orphan_open;
        svg_icon(
            frame,
            if open { &I_CHEV_OPEN } else { &I_CHEV },
            (row.x + 12.0, row.y + (row.h - 12.0) / 2.0),
            12.0,
            color,
            clip,
        );
        txt(
            frame,
            app,
            (FontKind::Ui, 11.5, None),
            row.x + 12.0 + 12.0 + 5.0,
            row,
            &format!("失效（{}）", orphans.len()),
            color,
            clip,
        );
        let note = "正文无高亮";
        let w = frame.measure(FontKind::Ui, 11.5, note);
        txt(
            frame,
            app,
            (FontKind::Ui, 11.5, None),
            row.right() - 12.0 - w,
            row,
            note,
            c.faint,
            clip,
        );
        frame.rect_clipped(
            Rect::new(row.x, row.bottom() - 1.0, row.w, 1.0),
            c.line,
            0.0,
            clip,
        );
        app.hits.right_panel.push((row.intersect(clip), hit));
        y = row.bottom();
        if open {
            for a in &orphans {
                y = draw_card(app, frame, list, y, a, clip);
            }
        }
    }
    y
}

/// 一张标注卡片（1.x `.ann-card`）。返回卡片底 y。
fn draw_card(
    app: &mut App,
    frame: &mut Frame<'_>,
    list: Rect,
    y: f32,
    a: &momark_annotations::Annotation,
    clip: Rect,
) -> f32 {
    let c = app.ui_tokens.colors;
    let index = u16::try_from(app.annotations.ui.ids.len()).unwrap_or(u16::MAX);
    app.annotations.ui.ids.push(a.id.clone());
    let status = card_status(a);
    let hov = matches!(
        app.pointer.hover,
        Hover::RightPanel(PanelHit::AnnCard(i) | PanelHit::AnnTool(i, _)) if i == index
    );
    let editing = app
        .annotations
        .ui
        .editing
        .as_ref()
        .is_some_and(|(id, _)| *id == a.id);
    let body_x = list.x + 12.0 + 16.0 + 8.0;
    let body_w = (list.right() - 12.0 - body_x).max(10.0);

    // 先量高度。
    let note_lh = (13.0_f32 * 1.6).round();
    let note_lines = if editing {
        Vec::new()
    } else {
        wrap(
            frame,
            FontKind::Ui,
            13.0,
            &a.note,
            body_w,
            if hov { 6 } else { 2 },
        )
    };
    let hint: Option<(&str, Color)> = match status {
        CardStatus::Orphan => Some(("原文已删除", c.faint)),
        CardStatus::Copied => match a.content_changed {
            Some(true) => Some(("内容已变化", c.success)),
            Some(false) => Some(("内容未变化", c.warn)),
            None => None,
        },
        CardStatus::Pending => None,
    };
    let mut h = 10.0 + 18.0 + 5.0;
    h += if editing {
        40.0 + 6.0 + 21.0 + 4.0
    } else {
        note_lines.len() as f32 * note_lh + 6.0
    };
    h += 18.0;
    if hint.is_some() {
        h += 3.0 + 16.0;
    }
    h += 9.0;
    let card = Rect::new(list.x, y, list.w, h.round());
    if card.bottom() < clip.y || card.y > clip.bottom() {
        return card.bottom();
    }

    // 入场：位移淡入 280ms（`--ease-grow`）＋底色强调色 8% → 0（1200ms）。
    let entering = app
        .annotations
        .ui
        .entering
        .iter()
        .find(|(id, clock)| *id == a.id && !clock.done())
        .map(|(_, clock)| clock.progress());
    let (dy, opacity, glow) = match entering {
        Some(p) => {
            let ms = p * crate::app::annotations::ENTER_GLOW.as_millis() as f32;
            let enter = crate::app::annotations::ENTER_IN.as_millis() as f32;
            let k = EASE_GROW.sample((ms / enter).min(1.0));
            let g = 0.08 * (1.0 - CubicBezier::STANDARD.sample(p));
            (-4.0 * (1.0 - k), (ms / enter).clamp(0.0, 1.0), g)
        }
        None => (0.0, 1.0, 0.0),
    };
    let active = false;
    if hov || active {
        frame.rect_clipped(card, c.hover, 0.0, clip);
    }
    if glow > 0.0 {
        frame.rect_clipped(card, mix(c.accent, glow), 0.0, clip);
    }
    frame.rect_clipped(
        Rect::new(card.x, card.bottom() - 1.0, card.w, 1.0),
        c.line,
        0.0,
        clip,
    );

    let paint = |app: &mut App, frame: &mut Frame<'_>| {
        let top = card.y + dy;
        // 序号圆点。
        let dot = Rect::new(list.x + 12.0, top + 10.0 + 1.0, 16.0, 16.0);
        let (bg, fg) = match status {
            CardStatus::Pending => (c.accent, c.accent_on),
            CardStatus::Copied => (mix(c.accent, 0.14), c.accent),
            CardStatus::Orphan => (mix(c.ink, 0.07), c.faint),
        };
        frame.rect_clipped(dot, bg, 8.0, clip);
        let order = app.annotation_order(&a.id).to_string();
        let w = frame.measure(FontKind::Mono, 10.0, &order);
        txt(
            frame,
            app,
            (FontKind::Mono, 10.0, Some(W500)),
            (dot.x + (dot.w - w) / 2.0).round(),
            dot,
            &order,
            fg,
            clip,
        );

        // 引文：等宽 12px、左侧 3px 竖线。
        let qrow = Rect::new(body_x, top + 10.0, body_w, 18.0);
        let bar_color = if status == CardStatus::Pending {
            c.accent
        } else {
            c.line_strong
        };
        frame.rect_clipped(Rect::new(qrow.x, qrow.y, 3.0, qrow.h), bar_color, 0.0, clip);
        let (qfont, qcolor, qtext) = if a.is_global() {
            (FontKind::Ui, c.muted, "全局备注".to_owned())
        } else {
            let quote = a
                .anchor
                .quote
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            (FontKind::Mono, if hov { c.muted } else { c.faint }, quote)
        };
        let qtext = ellipsize(frame, qfont, 12.0, &qtext, qrow.w - 11.0);
        txt(
            frame,
            app,
            (qfont, 12.0, None),
            qrow.x + 11.0,
            qrow,
            &qtext,
            qcolor,
            clip,
        );
        let mut ny = qrow.bottom() + 5.0;

        if editing {
            let boxr = Rect::new(body_x, ny, body_w, 40.0);
            let focused = app.focus == Focus::AnnotationEdit;
            if focused {
                frame.rect_clipped(boxr.inset(-3.0, -3.0), mix(c.accent, 0.12), 11.0, clip);
            }
            frame.rect_clipped(
                boxr,
                if focused { c.accent } else { c.line_strong },
                8.0,
                clip,
            );
            frame.rect_clipped(boxr.inset(1.0, 1.0), c.surface_2, 7.0, clip);
            let area = Rect::new(boxr.x + 10.0, boxr.y + 8.0, boxr.w - 20.0, 21.0);
            if let Some((_, mut field)) = app.annotations.ui.editing.take() {
                let baseline = ui_baseline(app, area, 13.0);
                super::super::fields::draw_bar_field_styled(
                    app,
                    frame,
                    area,
                    &mut field,
                    "",
                    focused,
                    FontKind::Body,
                    13.0,
                    baseline,
                );
                app.annotations.ui.editing = Some((a.id.clone(), field));
            }
            app.hits.right_panel.push((boxr, PanelHit::AnnEditField));
            ny = boxr.bottom() + 6.0;
            let can = app
                .annotations
                .ui
                .editing
                .as_ref()
                .is_some_and(|(_, f)| !f.text().trim().is_empty());
            let sw = mini_w(frame, "保存");
            let cw = mini_w(frame, "取消");
            let save = Rect::new(body_x + body_w - sw, ny, sw, 21.0);
            let cancel = Rect::new(save.x - 6.0 - cw, ny, cw, 21.0);
            let hc = hovered(app, PanelHit::AnnEditCancel);
            mini(frame, app, cancel, "取消", false, true, hc, clip);
            mini(frame, app, save, "保存", true, can, false, clip);
            app.hits.right_panel.push((cancel, PanelHit::AnnEditCancel));
            app.hits.right_panel.push((save, PanelHit::AnnEditSave));
            ny = save.bottom() + 4.0;
        } else {
            for line in &note_lines {
                let row = Rect::new(body_x, ny, body_w, note_lh);
                txt(
                    frame,
                    app,
                    (FontKind::Ui, 13.0, None),
                    body_x,
                    row,
                    line,
                    c.ink,
                    clip,
                );
                ny += note_lh;
            }
            ny += 6.0;
        }

        // 状态行与悬停浮出的动作。
        let meta = Rect::new(body_x, ny, body_w, 18.0);
        let status_text = match status {
            CardStatus::Pending => "未复制".to_owned(),
            CardStatus::Copied => format!("第 {} 轮 · 已复制", a.round.unwrap_or(1)),
            CardStatus::Orphan => "失效 · 原文已不存在".to_owned(),
        };
        let mut tools: Vec<(AnnTool, &SvgIcon, bool)> = Vec::new();
        if status != CardStatus::Orphan {
            tools.push((AnnTool::Edit, &I_EDIT, false));
        }
        tools.push((AnnTool::Locate, &I_LOCATE, false));
        if status == CardStatus::Copied {
            tools.push((AnnTool::Recopy, &I_RECOPY, false));
        }
        tools.push((AnnTool::Archive, &I_ARCHIVE, false));
        tools.push((AnnTool::Delete, &I_DELETE, true));
        let tools_w = tools.len() as f32 * 22.0 - 1.0;
        let status_w = if hov { body_w - tools_w - 8.0 } else { body_w };
        let st = ellipsize(frame, FontKind::Ui, 11.5, &status_text, status_w.max(0.0));
        txt(
            frame,
            app,
            (FontKind::Ui, 11.5, None),
            body_x,
            meta,
            &st,
            c.muted,
            clip,
        );
        if hov {
            let mut tx = meta.right() - tools_w;
            for (tool, glyph, danger) in tools {
                let r = Rect::new(tx, meta.y + (meta.h - 21.0) / 2.0, 21.0, 21.0);
                icon_btn(
                    app,
                    frame,
                    r,
                    glyph,
                    PanelHit::AnnTool(index, tool),
                    danger,
                    clip,
                );
                tx += 22.0;
            }
        }
        ny = meta.bottom();
        if let Some((text, dot_color)) = hint {
            let row = Rect::new(body_x, ny + 3.0, body_w, 16.0);
            let cy = row.y + row.h / 2.0;
            frame.rect_clipped(Rect::new(body_x, cy - 2.5, 5.0, 5.0), dot_color, 2.5, clip);
            txt(
                frame,
                app,
                (FontKind::Ui, 11.0, None),
                body_x + 10.0,
                row,
                text,
                c.muted,
                clip,
            );
        }
    };
    if opacity < 1.0 {
        frame.with_opacity(opacity, |frame| paint(app, frame));
    } else {
        paint(app, frame);
    }
    app.hits
        .right_panel
        .push((card.intersect(clip), PanelHit::AnnCard(index)));
    card.bottom()
}

fn draw_global_composer(app: &mut App, frame: &mut Frame<'_>, area: Rect, clip: Rect) {
    let c = app.ui_tokens.colors;
    frame.rect_clipped(area, c.surface_2, 0.0, clip);
    frame.rect_clipped(Rect::new(area.x, area.y, area.w, 1.0), c.line, 0.0, clip);
    let boxr = Rect::new(area.x + 10.0, area.y + 8.0, area.w - 20.0, 54.0);
    let focused = app.focus == Focus::AnnotationGlobal;
    frame.rect_clipped(boxr, c.bg, 6.0, clip);
    outline(
        frame,
        boxr,
        6.0,
        if focused { c.accent } else { c.line_strong },
        clip,
    );
    let line = Rect::new(boxr.x + 8.0, boxr.y + 6.0, boxr.w - 16.0, 20.0);
    if let Some(mut field) = app.annotations.ui.global.take() {
        let baseline = ui_baseline(app, line, 12.5);
        super::super::fields::draw_bar_field_styled(
            app,
            frame,
            line,
            &mut field,
            "写一条对整篇文档的意见…",
            focused,
            FontKind::Ui,
            12.5,
            baseline,
        );
        app.annotations.ui.global = Some(field);
    }
    app.hits.right_panel.push((boxr, PanelHit::AnnGlobalField));
    let can = app
        .annotations
        .ui
        .global
        .as_ref()
        .is_some_and(|f| !f.text().trim().is_empty());
    let y = boxr.bottom() + 6.0;
    let sw = mini_w(frame, "保存");
    let cw = mini_w(frame, "取消");
    let save = Rect::new(boxr.right() - sw, y, sw, 21.0);
    let cancel = Rect::new(save.x - 6.0 - cw, y, cw, 21.0);
    let hc = hovered(app, PanelHit::AnnGlobalCancel);
    mini(frame, app, cancel, "取消", false, true, hc, clip);
    mini(frame, app, save, "保存", true, can, false, clip);
    app.hits
        .right_panel
        .push((cancel, PanelHit::AnnGlobalCancel));
    app.hits.right_panel.push((save, PanelHit::AnnGlobalSave));
}

/// 1.x `.btn-ghost`（高 24、圆角 6、12px、内描边 `line-strong`）。
fn ghost(
    app: &mut App,
    frame: &mut Frame<'_>,
    r: Rect,
    label: &str,
    hit: PanelHit,
    enabled: bool,
    clip: Rect,
) {
    let c = app.ui_tokens.colors;
    let hov = enabled && hovered(app, hit);
    let alpha = if enabled { 1.0 } else { 0.45 };
    if hov {
        frame.rect_clipped(r, c.hover, 6.0, clip);
    }
    outline(frame, r, 6.0, mix(c.line_strong, alpha), clip);
    let w = frame.measure(FontKind::Ui, 12.0, label);
    let fg = if hov { c.ink } else { mix(c.muted, alpha) };
    txt(
        frame,
        app,
        (FontKind::Ui, 12.0, None),
        (r.x + (r.w - w) / 2.0).round(),
        r,
        label,
        fg,
        clip,
    );
    if enabled {
        app.hits.right_panel.push((r, hit));
    }
}

fn draw_foot(app: &mut App, frame: &mut Frame<'_>, foot: Rect, clip: Rect) {
    let c = app.ui_tokens.colors;
    frame.rect_clipped(Rect::new(foot.x, foot.y, foot.w, 1.0), c.line, 0.0, clip);
    let y = foot.y + (foot.h - 24.0) / 2.0;
    if app.annotations.ui.view == AnnView::History {
        let has = !app.annotation_history().is_empty();
        let r = Rect::new(foot.x + 7.0, y, foot.w - 14.0, 24.0);
        ghost(
            app,
            frame,
            r,
            "清空历史",
            PanelHit::AnnClearHistory,
            has,
            clip,
        );
        return;
    }
    let global_label = "＋ 全局备注";
    let gw = (frame.measure(FontKind::Ui, 12.0, global_label) + 18.0).round();
    let g = Rect::new(foot.x + 7.0, y, gw, 24.0);
    ghost(
        app,
        frame,
        g,
        global_label,
        PanelHit::AnnGlobalOpen,
        true,
        clip,
    );
    let more = Rect::new(
        foot.right() - 7.0 - 21.0,
        foot.y + (foot.h - 21.0) / 2.0,
        21.0,
        21.0,
    );
    let primary = Rect::new(
        g.right() + 5.0,
        y,
        (more.x - 5.0 - g.right() - 5.0).max(0.0),
        24.0,
    );
    let (pending, _, _) = app.annotation_counts();
    let done = app.annotations.ui.copy_done_now();
    let label = if done {
        "已复制 ✓".to_owned()
    } else {
        format!("复制 {pending} 条未复制的标注")
    };
    let hit = PanelHit::AnnCopy;
    if pending > 0 || done {
        let hov = hovered(app, hit);
        frame.rect_clipped(
            primary,
            if hov { c.accent_hover } else { c.accent },
            6.0,
            clip,
        );
        let label = ellipsize(frame, FontKind::Ui, 12.0, &label, primary.w - 20.0);
        let w = frame.measure(FontKind::Ui, 12.0, &label);
        txt(
            frame,
            app,
            (FontKind::Ui, 12.0, Some(W500)),
            (primary.x + (primary.w - w) / 2.0).round(),
            primary,
            &label,
            c.accent_on,
            clip,
        );
        app.hits.right_panel.push((primary, hit));
    } else {
        frame.rect_clipped(primary, c.surface_2, 6.0, clip);
        outline(frame, primary, 6.0, c.line, clip);
        let label = ellipsize(frame, FontKind::Ui, 12.0, &label, primary.w - 20.0);
        let w = frame.measure(FontKind::Ui, 12.0, &label);
        txt(
            frame,
            app,
            (FontKind::Ui, 12.0, Some(W500)),
            (primary.x + (primary.w - w) / 2.0).round(),
            primary,
            &label,
            c.faint,
            clip,
        );
    }
    icon_btn(app, frame, more, &I_MORE, PanelHit::AnnMenu, false, clip);
    if app.annotations.ui.menu_open {
        draw_archive_menu(app, frame, more, clip);
    }
}

fn draw_archive_menu(app: &mut App, frame: &mut Frame<'_>, anchor: Rect, clip: Rect) {
    let t = app.ui_tokens;
    let c = t.colors;
    let current = app.annotations.current();
    let copied = current
        .iter()
        .filter(|a| card_status(a) == CardStatus::Copied)
        .count();
    let orphan = current
        .iter()
        .filter(|a| card_status(a) == CardStatus::Orphan)
        .count();

    /// 菜单的一行：普通条目或分隔线。
    enum Row {
        Item(String, PanelHit, bool),
        Sep,
    }

    let mut rows = Vec::new();
    // 1.x：「已复制文本」只在复制过内容时出现，带一条分隔线，排在归档按钮上方。
    if app.annotations.copied_text.is_some() {
        rows.push(Row::Item(
            "已复制文本".to_owned(),
            PanelHit::AnnCopiedTextOpen,
            true,
        ));
        rows.push(Row::Sep);
    }
    rows.push(Row::Item(
        format!("归档已复制（{copied} 条）"),
        PanelHit::AnnMenuArchive(ArchiveWhich::Copied),
        copied > 0,
    ));
    rows.push(Row::Item(
        format!("归档已失效（{orphan} 条）"),
        PanelHit::AnnMenuArchive(ArchiveWhich::Orphan),
        orphan > 0,
    ));
    rows.push(Row::Item(
        "归档全部".to_owned(),
        PanelHit::AnnMenuArchive(ArchiveWhich::All),
        !current.is_empty(),
    ));

    let item_h = 12.5_f32.mul_add(1.3, 12.0).round();
    const SEP_H: f32 = 7.0;
    let w = rows
        .iter()
        .filter_map(|r| match r {
            Row::Item(l, ..) => Some(frame.measure(FontKind::Ui, 12.5, l) + 18.0),
            Row::Sep => None,
        })
        .fold(132.0_f32, f32::max)
        + 8.0;
    let h = rows
        .iter()
        .map(|r| match r {
            Row::Item(..) => item_h,
            Row::Sep => SEP_H,
        })
        .sum::<f32>()
        + 8.0
        + 2.0;
    let menu = Rect::new(anchor.right() - w, anchor.y - 9.0 - h, w, h);
    let shadow = crate::theme::ShadowSpec {
        ring: c.line_strong,
        ..t.shadows.pop
    };
    super::super::primitives::draw_card_with_shadow(frame, menu, 9.0, c.surface_2, shadow);
    let mut y = menu.y + 5.0;
    for row in rows {
        match row {
            Row::Sep => {
                let line_y = (y + SEP_H / 2.0).round() - 0.5;
                frame.rect_clipped(Rect::new(menu.x + 5.0, line_y, menu.w - 10.0, 1.0), c.line, 0.0, clip);
                y += SEP_H;
            }
            Row::Item(label, hit, enabled) => {
                let r = Rect::new(menu.x + 5.0, y, menu.w - 10.0, item_h);
                if enabled && hovered(app, hit) {
                    frame.rect_clipped(r, c.hover, 6.0, clip);
                }
                txt(
                    frame,
                    app,
                    (FontKind::Ui, 12.5, None),
                    r.x + 9.0,
                    r,
                    &label,
                    if enabled { c.ink } else { c.faint },
                    clip,
                );
                if enabled {
                    app.hits.right_panel.insert(0, (r, hit));
                } else {
                    app.hits.right_panel.insert(0, (r, PanelHit::AnnMenu));
                }
                y += item_h;
            }
        }
    }
}
