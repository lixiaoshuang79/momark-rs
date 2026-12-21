//! 墨记 1.x 编辑区里的两个浮层：
//!
//! - `/` 快速插入（`paragraphQuickInsertMenu`）：宽 230、最高 260、底部留 20；分组标题 13px、500、
//!   字距 1px；条目高 34，左侧 16px 图标（`--icon-color` 着色、0.8 不透明），右侧 12px 快捷键；
//! - 表格棋盘（`tableChessboard`）：宽 153、内距 10，6 × 8 个 16px 格子，底部「行 x 列 OK」。
//!
//! 浮层底色 `surface-2`、圆角 2、`shadow-win`（`.mu-float-wrapper`）。

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use super::*;
use crate::app::preview::markdown::slash::{MOMARK_GROUPS, Slash};
use crate::app::preview::markdown::suggest::Hit;
use crate::app::preview::markdown::table_picker::{COLUMNS, PickerPart, ROWS};

const WIDTH: f32 = 230.0;
const MAX_H: f32 = 260.0;
const ITEM_H: f32 = 34.0;
const TITLE_H: f32 = 13.0 * 1.2 + 20.0;
const BOTTOM_PAD: f32 = 20.0;

/// 图标按颜色着色后的像素（`(图标地址, 颜色)` → 40 × 40 RGBA）。
type IconCache = HashMap<(usize, u32), (u32, u32, Vec<u8>)>;

/// 1.x 图标按 `color` 着色（不打 0.8 的折扣）：图片工具条。
pub(super) fn icon_pixels_opaque(png: &'static [u8], color: Color) -> Option<(u32, u32, Vec<u8>)> {
    icon_pixels(png, color.alpha(color.a / 0.8))
}

fn icon_pixels(png: &'static [u8], color: Color) -> Option<(u32, u32, Vec<u8>)> {
    static CACHE: OnceLock<Mutex<IconCache>> = OnceLock::new();
    let key = (
        png.as_ptr() as usize,
        u32::from_be_bytes([
            (color.r * 255.0) as u8,
            (color.g * 255.0) as u8,
            (color.b * 255.0) as u8,
            (color.a * 255.0) as u8,
        ]),
    );
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(hit) = cache.lock().ok()?.get(&key) {
        return Some(hit.clone());
    }
    let picture = momark_preview::image::load_bytes(png).ok()?;
    let pixels = picture.render(picture.width, picture.height);
    let mut rgba = pixels.rgba;
    let (r, g, b) = (
        (color.r * 255.0) as u8,
        (color.g * 255.0) as u8,
        (color.b * 255.0) as u8,
    );
    for px in rgba.as_chunks_mut::<4>().0 {
        let a = f32::from(px[3]) * color.a * 0.8;
        px[0] = r;
        px[1] = g;
        px[2] = b;
        px[3] = a.round().clamp(0.0, 255.0) as u8;
    }
    let out = (pixels.width, pixels.height, rgba);
    cache.lock().ok()?.insert(key, out.clone());
    Some(out)
}

fn float_card(app: &App, frame: &mut Frame<'_>, card: Rect) {
    let t = app.ui_tokens;
    super::primitives::draw_card_with_shadow(frame, card, 2.0, t.colors.surface_2, t.shadows.win);
}

/// 一段字距为 `spacing` 的文字。返回末尾 x。
fn spaced(
    frame: &mut Frame<'_>,
    (size, faux): (f32, Faux),
    (x, baseline): (f32, f32),
    text: &str,
    spacing: f32,
    color: Color,
    clip: Rect,
) -> f32 {
    let mut pen = x;
    let mut buf = [0u8; 4];
    for ch in text.chars() {
        let s = ch.encode_utf8(&mut buf);
        pen = frame.text_faux(FontKind::Ui, faux, size, pen, baseline, s, color, clip) + spacing;
    }
    pen
}

fn spaced_width(frame: &mut Frame<'_>, size: f32, text: &str, spacing: f32) -> f32 {
    frame.measure(FontKind::Ui, size, text) + spacing * text.chars().count() as f32
}

/// 墨记主题下的 `/` 快速插入列表。返回是否画了（列表是写作命令时）。
pub(super) fn draw_quick_insert(app: &mut App, frame: &mut Frame<'_>) -> bool {
    if !app.ui_tokens.is_momark {
        return false;
    }
    let suggest = &app.preview.markdown.suggest;
    if suggest.at.is_none() {
        return false;
    }
    let commands: Vec<Slash> = suggest
        .hits
        .iter()
        .filter_map(|h| match h {
            Hit::Command(c) => Some(*c),
            _ => None,
        })
        .collect();
    if commands.is_empty() || commands.len() != suggest.hits.len() {
        return false;
    }
    let Some(caret) = suggest.anchor.or(app.ime.cursor) else {
        return false;
    };
    let c = app.ui_tokens.colors;
    // 排版：分组标题与条目的位置（相对内容顶部）。
    let mut entries: Vec<(f32, Option<usize>, Option<u8>)> = Vec::new();
    let mut y = 0.0;
    let mut group = None;
    for (i, cmd) in commands.iter().enumerate() {
        let g = cmd.momark_group();
        if group != Some(g) {
            entries.push((y, None, Some(g)));
            y += TITLE_H;
            group = Some(g);
        }
        entries.push((y, Some(i), None));
        y += ITEM_H;
    }
    let content = y + BOTTOM_PAD;
    let h = content.min(MAX_H);
    let placed = crate::ui::place_below_or_above(
        caret,
        app.layout.editor,
        (WIDTH, h),
        crate::ui::PopoverOptions {
            margin: 8.0,
            gap: 6.0,
            offset_x: 0.0,
            prefer_larger_side: false,
            min_height: None,
        },
    );
    let card = Rect::new(placed.x.round(), placed.y.round(), WIDTH, placed.h.round());
    // 滚动：选中项始终完整可见（1.x `activeEleScrollIntoView`）。
    let selected = app
        .preview
        .markdown
        .suggest
        .selected
        .min(commands.len() - 1);
    let sel_y = entries
        .iter()
        .find(|(_, i, _)| *i == Some(selected))
        .map_or(0.0, |(y, _, _)| *y);
    let mut scroll = app.preview.markdown.suggest.momark_scroll;
    let view_h = card.h;
    // 选中的是组里第一项时连同组标题一起露出。
    let title_above = entries
        .iter()
        .position(|(_, i, _)| *i == Some(selected))
        .and_then(|k| k.checked_sub(1))
        .and_then(|k| entries.get(k))
        .filter(|(_, i, _)| i.is_none())
        .map(|(y, _, _)| *y);
    let top_need = title_above.unwrap_or(sel_y);
    if top_need < scroll {
        scroll = top_need;
    }
    if sel_y + ITEM_H > scroll + view_h - TITLE_H.min(view_h / 4.0) {
        scroll = sel_y + ITEM_H - view_h + BOTTOM_PAD;
    }
    scroll = scroll.clamp(0.0, (content - view_h).max(0.0));
    app.preview.markdown.suggest.momark_scroll = scroll;

    float_card(app, frame, card);
    let clip = card;
    let hovered = match app.pointer.hover {
        Hover::Suggest(i) => Some(i),
        _ => None,
    };
    let mut hits = Vec::new();
    let mut sticky: Option<u8> = None;
    for (ey, item, title) in &entries {
        let top = card.y + ey - scroll;
        if let Some(g) = title {
            if top < card.y {
                sticky = Some(*g);
            }
            let row = Rect::new(card.x, top, card.w, TITLE_H);
            draw_title(app, frame, row, *g, clip);
            continue;
        }
        let Some(i) = item else { continue };
        let row = Rect::new(card.x, top, card.w, ITEM_H);
        if row.bottom() < card.y || row.y > card.bottom() {
            continue;
        }
        let cmd = commands[*i];
        let active = *i == selected || hovered == Some(*i);
        if active {
            frame.rect_clipped(row, c.hover, 0.0, clip);
        }
        // 图标：左距 14、20 × 20 容器里 16 × 16。
        let icon = Rect::new(row.x + 14.0 + 2.0, row.y + (row.h - 16.0) / 2.0, 16.0, 16.0);
        if let Some((w, h, rgba)) = icon_pixels(cmd.momark_icon(), c.muted) {
            frame.pixels_scaled(icon, w, h, &rgba, clip);
        }
        let label_x = row.x + 14.0 + 20.0 + 5.0;
        let baseline = ui_baseline(app, row, 13.0);
        frame.text(
            FontKind::Ui,
            13.0,
            label_x,
            baseline,
            cmd.momark_label(),
            c.ink,
            clip,
        );
        let key = cmd.momark_shortcut();
        if !key.is_empty() {
            let w = spaced_width(frame, 12.0, key, 1.0);
            let x = row.right() - 20.0 - w;
            let faux = Faux::default();
            spaced(
                frame,
                (12.0, faux),
                (x, ui_baseline(app, row, 12.0)),
                key,
                1.0,
                c.muted,
                clip,
            );
        }
        hits.push((row.intersect(card), *i));
    }
    // 1.x 的分组标题 `position: sticky`：滚过时停在顶部。
    if let Some(g) = sticky {
        let row = Rect::new(card.x, card.y, card.w, TITLE_H);
        frame.rect_clipped(row, c.surface_2, 0.0, clip);
        draw_title(app, frame, row, g, clip);
        hits.retain(|(r, _)| r.y >= row.bottom() - 1.0 || r.bottom() > row.bottom() + ITEM_H / 2.0);
    }
    app.hits.suggest = hits;
    app.hits.suggest_card = Some(card);
    app.hits.suggest_token = app.preview.markdown.suggest.token;
    true
}

fn draw_title(app: &App, frame: &mut Frame<'_>, row: Rect, group: u8, clip: Rect) {
    let c = app.ui_tokens.colors;
    let text = MOMARK_GROUPS[usize::from(group).min(MOMARK_GROUPS.len() - 1)];
    let faux = Faux {
        bold: false,
        italic: false,
        weight: Some(500),
    };
    let baseline = ui_baseline(app, row, 13.0);
    spaced(
        frame,
        (13.0, faux),
        (row.x + 14.0, baseline),
        text,
        1.0,
        c.ink,
        clip,
    );
}

/// 表格棋盘。
pub(super) fn draw_table_picker(app: &mut App, frame: &mut Frame<'_>) {
    let Some(picker) = app.preview.markdown.table_picker else {
        app.hits.table_picker = None;
        return;
    };
    if let Hover::TablePicker(PickerPart::Cell(r, cl)) = app.pointer.hover
        && picker.select != (r, cl)
        && let Some(p) = app.preview.markdown.table_picker.as_mut()
    {
        p.select = (r, cl);
    }
    let picker = app.preview.markdown.table_picker.unwrap_or(picker);
    let c = app.ui_tokens.colors;
    let cell = 16.0;
    let grid_w = COLUMNS as f32 * (cell + 1.0) - 1.0;
    let grid_h = ROWS as f32 * (cell + 1.0);
    let w = 153.0_f32.max(grid_w + 20.0);
    let footer_h = 10.0 + 20.0;
    let h = 10.0 + grid_h + 5.0 + footer_h + 10.0;
    let placed = crate::ui::place_below_or_above(
        picker.anchor,
        app.layout.editor,
        (w, h),
        crate::ui::PopoverOptions {
            margin: 8.0,
            gap: 6.0,
            offset_x: 0.0,
            prefer_larger_side: false,
            min_height: None,
        },
    );
    let card = Rect::new(placed.x.round(), placed.y.round(), w, h);
    float_card(app, frame, card);
    let clip = card;
    let mut parts = Vec::new();
    let (sr, sc) = picker.select;
    let current = (sr, sc);
    for r in 0..ROWS {
        for col in 0..COLUMNS {
            let rect = Rect::new(
                card.x + 10.0 + col as f32 * (cell + 1.0),
                card.y + 10.0 + r as f32 * (cell + 1.0),
                cell,
                cell,
            );
            let header = r == 0;
            let selected = r <= current.0 && col <= current.1;
            let fill = if selected {
                Some(mix_alpha(c.accent, 0.30))
            } else if header {
                Some(c.line)
            } else {
                None
            };
            if let Some(fill) = fill {
                frame.rect_clipped(rect, fill, 0.0, clip);
            }
            let o = crate::icons::rounded_outline(
                rect.x + 0.5,
                rect.y + 0.5,
                cell - 1.0,
                cell - 1.0,
                0.0,
            );
            frame.stroke(&o, 1.0, c.line, clip);
            parts.push((rect, PickerPart::Cell(r, col)));
        }
    }
    // 底部：行 x 列 OK，上方 1px 分隔线。
    let fy = card.y + 10.0 + grid_h + 5.0;
    frame.rect_clipped(
        Rect::new(card.x + 10.0, fy, card.w - 20.0, 1.0),
        c.line,
        0.0,
        clip,
    );
    let row = Rect::new(card.x + 10.0, fy + 10.0, card.w - 20.0, 20.0);
    let ok_w = frame.measure(FontKind::Ui, 12.0, "OK") + 12.0;
    let items_w = 30.0 + 8.0 + frame.measure(FontKind::Ui, 12.0, "x") + 8.0 + 30.0 + 8.0 + ok_w;
    let gap = ((row.w - items_w) / 4.0).max(0.0);
    let mut x = row.x + gap;
    let field = |frame: &mut Frame<'_>, x: f32, n: usize| {
        let r = Rect::new(x, row.y, 30.0, 20.0);
        frame.rect_clipped(r, c.line, 3.0, clip);
        let s = n.to_string();
        let tw = frame.measure(FontKind::Ui, 12.0, &s);
        let baseline = ui_baseline(app, r, 12.0);
        frame.text(
            FontKind::Ui,
            12.0,
            r.x + (r.w - tw) / 2.0,
            baseline,
            &s,
            c.ink,
            clip,
        );
    };
    field(frame, x, sr + 1);
    x += 30.0 + 4.0 + gap / 2.0;
    let baseline = ui_baseline(app, row, 12.0);
    x = frame.text(FontKind::Ui, 12.0, x, baseline, "x", c.ink, clip) + 4.0 + gap / 2.0;
    field(frame, x, sc + 1);
    x += 30.0 + gap;
    let ok = Rect::new(x, row.y, ok_w, 20.0);
    frame.rect_clipped(ok, c.accent, 3.0, clip);
    let tw = frame.measure(FontKind::Ui, 12.0, "OK");
    frame.text(
        FontKind::Ui,
        12.0,
        ok.x + (ok.w - tw) / 2.0,
        ui_baseline(app, ok, 12.0),
        "OK",
        Color::hex(0xFFFFFF),
        clip,
    );
    parts.insert(0, (ok, PickerPart::Ok));
    app.hits.table_picker = Some((card, parts));
}

fn mix_alpha(c: Color, k: f32) -> Color {
    c.alpha(c.a * k)
}

/// emoji 选择器（1.x `.mu-emoji-picker`）：宽 348、最高 350；分类标题 12px、600、字距 1px；
/// 每格 36 的圆，24px emoji；选中与悬停为浮层悬停底色。
pub(super) fn draw_emoji_picker(app: &mut App, frame: &mut Frame<'_>) {
    use crate::app::preview::markdown::emoji_picker::{CATEGORIES, PER_ROW, emojis};
    app.track_emoji_picker();
    let Some(picker) = app.preview.markdown.emoji_picker.clone() else {
        return;
    };
    let Some(caret) = app.ime.cursor else {
        return;
    };
    let c = app.ui_tokens.colors;
    const W: f32 = 348.0;
    const TITLE: f32 = 10.0 + 12.0 * 1.15 + 12.0;
    const CELL: f32 = 36.0;
    // 排版：每组标题后接若干行。
    // (位置, 分类标题, [(结果序号, emoji 下标)])。
    type Row = (f32, Option<usize>, Vec<(usize, usize)>);
    let mut rows: Vec<Row> = Vec::new();
    let mut y = 0.0;
    let mut flat = 0usize;
    for (cat, list) in &picker.groups {
        rows.push((y, Some(*cat), Vec::new()));
        y += TITLE;
        for chunk in list.chunks(PER_ROW) {
            let cells = chunk
                .iter()
                .map(|&i| {
                    let k = flat;
                    flat += 1;
                    (k, i)
                })
                .collect();
            rows.push((y, None, cells));
            y += CELL;
        }
    }
    let content = y;
    let h = content.min(350.0);
    let placed = crate::ui::place_below_or_above(
        caret,
        app.layout.editor,
        (W, h),
        crate::ui::PopoverOptions {
            margin: 8.0,
            gap: 6.0,
            offset_x: 0.0,
            prefer_larger_side: false,
            min_height: None,
        },
    );
    let card = Rect::new(placed.x.round(), placed.y.round(), W, placed.h.round());
    // 选中项保持可见。
    let sel_row_y = rows
        .iter()
        .find(|(_, _, cells)| cells.iter().any(|(k, _)| *k == picker.selected))
        .map_or(0.0, |(y, _, _)| *y);
    let mut scroll = picker.scroll;
    if sel_row_y < scroll + TITLE {
        scroll = (sel_row_y - TITLE).max(0.0);
    }
    if sel_row_y + CELL > scroll + card.h {
        scroll = sel_row_y + CELL - card.h;
    }
    scroll = scroll.clamp(0.0, (content - card.h).max(0.0));
    if let Some(p) = app.preview.markdown.emoji_picker.as_mut() {
        p.scroll = scroll;
    }
    float_card(app, frame, card);
    let clip = card;
    let hovered = match app.pointer.hover {
        Hover::EmojiPicker(i) => Some(i),
        _ => None,
    };
    let faux = Faux {
        bold: false,
        italic: false,
        weight: Some(600),
    };
    let mut hits = Vec::new();
    let mut sticky = None;
    for (ry, title, cells) in &rows {
        let top = card.y + ry - scroll;
        if let Some(cat) = title {
            if top < card.y {
                sticky = Some(*cat);
            }
            let row = Rect::new(card.x, top + 10.0, card.w, 12.0 * 1.15);
            spaced(
                frame,
                (12.0, faux),
                (card.x + 12.0, ui_baseline(app, row, 12.0)),
                CATEGORIES[*cat].1,
                1.0,
                c.ink,
                clip,
            );
            continue;
        }
        if top + CELL < card.y || top > card.bottom() {
            continue;
        }
        for (col, (k, i)) in cells.iter().enumerate() {
            let cell = Rect::new(card.x + 12.0 + col as f32 * CELL, top, CELL, CELL);
            if *k == picker.selected || hovered == Some(*k) {
                frame.rect_clipped(cell, c.hover, CELL / 2.0, clip);
            }
            let e = emojis()[*i].emoji;
            let w = frame.measure(FontKind::Ui, 24.0, e);
            frame.text(
                FontKind::Ui,
                24.0,
                cell.x + (CELL - w) / 2.0,
                ui_baseline(app, cell, 24.0),
                e,
                c.ink,
                clip,
            );
            hits.push((cell.intersect(card), *k));
        }
    }
    if let Some(cat) = sticky {
        let row = Rect::new(card.x, card.y, card.w, TITLE);
        frame.rect_clipped(row, c.surface_2, 0.0, clip);
        let line = Rect::new(card.x, card.y + 10.0, card.w, 12.0 * 1.15);
        spaced(
            frame,
            (12.0, faux),
            (card.x + 12.0, ui_baseline(app, line, 12.0)),
            CATEGORIES[cat].1,
            1.0,
            c.ink,
            clip,
        );
        hits.retain(|(r, _)| r.bottom() > row.bottom() + 4.0);
    }
    app.hits.emoji_picker = Some((card, hits));
}

/// 脚注浮条（1.x `.mu-footnote-tool`）：宽 300、高 35、圆角 5；12px 脚注内容，右侧强调色加粗
/// 「Go to」（悬停加下划线）。
pub(super) fn draw_footnote_tool(app: &mut App, frame: &mut Frame<'_>) {
    let Some((anchor, _, text)) = app.preview.markdown.footnote_tool.clone() else {
        return;
    };
    let c = app.ui_tokens.colors;
    let placed = crate::ui::place_below_or_above(
        anchor,
        app.layout.editor,
        (300.0, 35.0),
        crate::ui::PopoverOptions {
            margin: 8.0,
            gap: 6.0,
            offset_x: ((anchor.w - 300.0) / 2.0).round(),
            prefer_larger_side: false,
            min_height: None,
        },
    );
    let card = Rect::new(placed.x.round(), placed.y.round(), 300.0, 35.0);
    let t = app.ui_tokens;
    super::primitives::draw_card_with_shadow(frame, card, 5.0, c.surface_2, t.shadows.win);
    let label = "Go to";
    let faux = Faux {
        bold: false,
        italic: false,
        weight: Some(600),
    };
    let bw = frame.measure_faux(FontKind::Ui, faux, 12.0, label);
    let button = Rect::new(card.right() - 10.0 - 40.0, card.y, 40.0, card.h);
    let text_w = button.x - card.x - 10.0;
    let one_line = text.replace('\n', " ");
    let shown = super::text::ellipsize(frame, &one_line, 12.0, text_w).into_owned();
    let baseline = ui_baseline(app, card, 12.0);
    frame.text(
        FontKind::Ui,
        12.0,
        card.x + 10.0,
        baseline,
        &shown,
        c.ink,
        card,
    );
    let bx = button.right() - bw;
    frame.text_faux(
        FontKind::Ui,
        faux,
        12.0,
        bx,
        baseline,
        label,
        c.accent,
        card,
    );
    if app.pointer.hover == Hover::FootnoteGoto {
        frame.rect_clipped(Rect::new(bx, baseline + 2.0, bw, 1.0), c.accent, 0.0, card);
    }
    app.hits.footnote_tool = Some((card, button));
}

/// 虚线圆角框（1.5px，虚线 4、间隔 3；圆角处不画）。
fn dashed_round(frame: &mut Frame<'_>, r: Rect, radius: f32, color: Color, clip: Rect) {
    const DASH: f32 = 4.0;
    const GAP: f32 = 3.0;
    const W: f32 = 1.5;
    let mut x = r.x + radius;
    while x < r.right() - radius {
        let len = DASH.min(r.right() - radius - x);
        frame.rect_clipped(Rect::new(x, r.y, len, W), color, 0.0, clip);
        frame.rect_clipped(Rect::new(x, r.bottom() - W, len, W), color, 0.0, clip);
        x += DASH + GAP;
    }
    let mut y = r.y + radius;
    while y < r.bottom() - radius {
        let len = DASH.min(r.bottom() - radius - y);
        frame.rect_clipped(Rect::new(r.x, y, W, len), color, 0.0, clip);
        frame.rect_clipped(Rect::new(r.right() - W, y, W, len), color, 0.0, clip);
        y += DASH + GAP;
    }
}

/// 拖标签进右侧分屏的投放区（1.x `.rp-dropov` 与 `.split-drop-zone`）。
pub(super) fn draw_split_drop(app: &App, frame: &mut Frame<'_>) {
    let Some((zone, path)) = app.right_split_drop() else {
        return;
    };
    let c = app.ui_tokens.colors;
    let (mx, my) = app.mouse();
    let over = zone.contains(mx, my);
    let clip = app.layout.window;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if app.right_panel.open {
        // 面板开着：只在拖到面板上时出现虚线投放框。
        if !over {
            return;
        }
        frame.rect_clipped(zone, c.accent.alpha(c.accent.a * 0.08), 12.0, clip);
        dashed_round(frame, zone, 12.0, c.accent, clip);
        let title = format!("松手在右侧打开「{name}」");
        let sub = "左边继续编辑当前文档";
        let faux = Faux {
            bold: false,
            italic: false,
            weight: Some(600),
        };
        let tw = frame.measure_faux(FontKind::Ui, faux, 12.0, &title);
        let sw = frame.measure(FontKind::Ui, 12.0, sub);
        let lh = 16.0;
        let top = zone.y + (zone.h - (lh * 2.0 + 4.0)) / 2.0;
        let r1 = Rect::new(zone.x, top, zone.w, lh);
        let r2 = Rect::new(zone.x, top + lh + 4.0, zone.w, lh);
        frame.text_faux(
            FontKind::Ui,
            faux,
            12.0,
            (zone.x + (zone.w - tw) / 2.0).round(),
            ui_baseline(app, r1, 12.0),
            &title,
            c.ink,
            clip,
        );
        frame.text(
            FontKind::Ui,
            12.0,
            (zone.x + (zone.w - sw) / 2.0).round(),
            ui_baseline(app, r2, 12.0),
            sub,
            c.muted,
            clip,
        );
        return;
    }
    // 面板收起：窗口右缘的投放条。
    let (fill, border, ink) = if over {
        (c.accent.alpha(c.accent.a * 0.10), c.accent, c.ink)
    } else {
        (c.surface_0, c.line_strong, c.muted)
    };
    frame.rect_clipped(zone, fill, 12.0, clip);
    dashed_round(frame, zone, 12.0, border, clip);
    let lines = ["拖到这里", "右侧分屏"];
    let lh = 11.5 * 1.5;
    let top = zone.y + (zone.h - lh * 2.0) / 2.0;
    for (i, line) in lines.iter().enumerate() {
        let row = Rect::new(zone.x, top + lh * i as f32, zone.w, lh);
        let w = frame.measure(FontKind::Ui, 11.5, line);
        frame.text(
            FontKind::Ui,
            11.5,
            (zone.x + (zone.w - w) / 2.0).round(),
            ui_baseline(app, row, 11.5),
            line,
            ink,
            clip,
        );
    }
}
