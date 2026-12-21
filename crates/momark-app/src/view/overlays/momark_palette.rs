//! 墨记主题的命令面板与快速打开（1.x `commandPalette/index.vue` 的 `.palette-panel`）。
//!
//! - 卡片：`surface-2` 底、1px `line` 细边、圆角 12、`shadow-pop`；
//! - 输入行：内距 13×14，16px 放大镜（`faint`）、14px 输入框，右侧 `Esc` 键帽，底下 1px 细线；
//! - 列表：内距 6；分组标题 11px、600、字距 0.05em、`faint`；条目高 36、圆角 8，15px 图标、14px
//!   名称，命中的字强调色加粗；选中项墨蓝实底反白；快捷键每个键一个键帽。

use super::*;
use crate::app::momark_palette::{self as mp, Hit};
use crate::icons::{Shape, SvgIcon, momark as ic, svg_icon};
use crate::theme::ShadowSpec;

/// 1.x 输入行的放大镜（`viewBox 0 0 24 24`、笔宽 2，按 16 的 `viewBox` 换算）。
const SEARCH_GLYPH: SvgIcon = SvgIcon {
    stroke_width: 2.0 * 16.0 / 24.0,
    shapes: &[
        Shape::Circle(11.0 * 16.0 / 24.0, 11.0 * 16.0 / 24.0, 8.0 * 16.0 / 24.0),
        Shape::Path("M14 14 11.1 11.1"),
    ],
};

/// 名称的字号（1.x `.item .name { font-size: 14px }`）。
const NAME_SIZE: f32 = 14.0;
/// 键帽与分组标题的字号（11px）。
const SMALL_SIZE: f32 = 11.0;
/// 命中字符的字重（1.x `mark { font-weight: 700 }`）。
const MARK_FAUX: Faux = Faux {
    bold: false,
    italic: false,
    weight: Some(700),
};
/// 分组标题的字重（600）。
const HEAD_FAUX: Faux = Faux {
    bold: false,
    italic: false,
    weight: Some(600),
};

/// 绘制墨记命令面板卡片（命令面板、二级列表或快速打开）。
pub(in crate::view) fn draw_momark_palette(app: &mut App, frame: &mut Frame<'_>) {
    let rect = app.layout.picker;
    if rect.w <= 0.0 || rect.h <= 0.0 {
        return;
    }
    let t = app.ui_tokens;
    let c = t.colors;
    let parts = app.momark_palette_parts(rect);
    let shadow = ShadowSpec {
        ring: c.line,
        ..t.shadows.pop
    };
    super::super::primitives::draw_card_with_shadow(frame, rect, t.radii.card, c.surface_2, shadow);
    app.hits.picker_parts.clear();

    // 输入行。
    let bar = Rect::new(parts.bar.x, parts.bar.y, parts.bar.w, parts.bar.h - 1.0);
    let cy = icon_center_y(app, bar, NAME_SIZE);
    svg_icon(
        frame,
        &SEARCH_GLYPH,
        (bar.x + 14.0, cy - 8.0),
        16.0,
        c.faint,
        rect,
    );
    let esc = "Esc";
    let esc_w = frame.measure(FontKind::Ui, SMALL_SIZE, esc) + 14.0;
    let esc_h = (SMALL_SIZE * 1.2 + 6.0 + 2.0).round();
    let kbd = Rect::new(
        bar.right() - 14.0 - esc_w,
        (bar.y + (bar.h - esc_h) / 2.0).round(),
        esc_w,
        esc_h,
    );
    key_cap(
        frame,
        app,
        kbd,
        esc,
        (c.muted, c.surface_0, c.line_strong),
        rect,
    );
    let text_x = bar.x + 14.0 + 16.0 + 10.0;
    let area = Rect::new(text_x, bar.y, (kbd.x - 10.0 - text_x).max(0.0), bar.h);
    let placeholder = if app.overlays.picker.momark.is_some() {
        t!("momark-palette-placeholder")
    } else {
        t!("momark-palette-search-file")
    };
    let caret = {
        let focused = app.focus == Focus::Picker;
        let mut field = std::mem::take(&mut app.overlays.picker.input);
        let baseline = ui_baseline(app, area, NAME_SIZE);
        let caret = super::super::fields::draw_bar_field_styled(
            app,
            frame,
            area,
            &mut field,
            placeholder,
            focused,
            FontKind::Ui,
            NAME_SIZE,
            baseline,
        );
        app.overlays.picker.input = field;
        caret
    };
    if caret.is_some() {
        app.ime.cursor = caret;
    }
    frame.rect_clipped(
        Rect::new(rect.x, parts.bar.bottom() - 1.0, rect.w, 1.0),
        c.line,
        0.0,
        rect,
    );

    let list = parts.list;
    let count = app.overlays.picker.hits.len();
    if count == 0 {
        draw_empty(app, frame, rect, &parts);
        return;
    }
    let scroll = drawn_scroll(app.overlays.picker.scroll);
    let clip = Rect::new(rect.x, list.y - 6.0, rect.w, list.h + 12.0).intersect(rect);
    // 分组标题。
    let drill = app.overlays.picker.momark.as_ref().and_then(|m| m.drill);
    let groups: Vec<(usize, String)> = match app.overlays.picker.momark.as_ref() {
        Some(m) if m.drill.is_none() => m
            .groups
            .iter()
            .map(|g| (g.0, g.1.label().to_owned()))
            .collect(),
        Some(_) => vec![(0, drill.map_or("", |d| d.label()).to_owned())],
        None => vec![(0, t!("momark-palette-quick-open").to_owned())],
    };
    for (start, label) in &groups {
        let top = list.y + parts.top_of(*start) - parts.heads.height - scroll;
        let head = Rect::new(list.x, top, list.w, parts.heads.height);
        if head.bottom() < clip.y || head.y > clip.bottom() {
            continue;
        }
        let line = Rect::new(head.x, head.y + 12.0, head.w, 13.0);
        let baseline = ui_baseline(app, line, SMALL_SIZE);
        spaced_text(frame, (head.x + 10.0, baseline), label, c.faint, clip);
    }
    for i in parts.visible(scroll, count) {
        let row = parts.row(i, scroll);
        draw_row(app, frame, row, i, drill.is_some(), clip);
    }
    if let Some((track, content)) = app.picker_scrollbar() {
        let scroll = app.overlays.picker.scroll;
        super::super::draw_scrollbar(
            app,
            frame,
            crate::app::ScrollArea::Picker,
            0,
            track,
            scroll,
            content,
        );
    }
}

/// 列表为空时的提示：命令面板是 1.x `.noresult`（原因 + 修改关键词提示，居中），快速打开沿用
/// 原来的「正在整理文件」「没有匹配的文件」。
fn draw_empty(app: &App, frame: &mut Frame<'_>, rect: Rect, parts: &crate::layout::PickerParts) {
    let c = app.ui_tokens.colors;
    let area = Rect::new(
        rect.x,
        parts.bar.bottom(),
        rect.w,
        rect.bottom() - parts.bar.bottom(),
    );
    let center = |frame: &mut Frame<'_>, text: &str, size: f32, line: Rect, color: Color| {
        let w = frame.measure(FontKind::Ui, size, text);
        let x = (line.x + (line.w - w) / 2.0).round();
        let baseline = ui_baseline(app, line, size);
        frame.text(FontKind::Ui, size, x, baseline, text, color, rect);
    };
    if app.overlays.picker.momark.is_some() {
        let query = app.momark_palette_query();
        let reason = t!("momark-palette-no-result", query = query.as_str());
        let lh = 14.0 * 1.7;
        let top = area.y + (area.h - 2.0 * lh) / 2.0;
        center(
            frame,
            &reason,
            14.0,
            Rect::new(area.x, top, area.w, lh),
            c.muted,
        );
        let hint = t!("momark-palette-no-result-hint");
        center(
            frame,
            hint,
            13.0,
            Rect::new(area.x, top + lh, area.w, lh),
            c.faint,
        );
        return;
    }
    let message = if app.picker_indexing() {
        t!("workspace-picker-indexing").to_owned()
    } else if app.overlays.picker.index.is_empty() {
        t!("workspace-picker-folder-empty").to_owned()
    } else {
        t!("workspace-picker-no-matching-files").to_owned()
    };
    center(frame, &message, 14.0, area, c.muted);
}

/// 一行结果的内容：名称、命中的下标、图标、快捷键、名称后的淡色说明。
struct RowContent {
    name: String,
    marks: Vec<usize>,
    icon: Option<&'static SvgIcon>,
    keys: Option<String>,
    detail: Option<String>,
}

fn row_content(app: &App, i: usize, drill: bool) -> Option<RowContent> {
    let hit = *app.overlays.picker.hits.get(i)?;
    let query = app.momark_palette_query();
    if app.overlays.picker.momark.is_none() {
        // 快速打开：文件名 + 淡色的所在目录。
        let file = app.overlays.picker.index.file(hit)?;
        let (dir, name) = match file.path.rsplit_once('/') {
            Some((dir, name)) => (dir, name),
            None => ("", file.path),
        };
        let matched = app.picker_matched(i);
        let dir_len = file.path.chars().count() - name.chars().count();
        let marks = matched
            .iter()
            .filter_map(|&c| c.checked_sub(dir_len))
            .collect();
        return Some(RowContent {
            name: name.to_owned(),
            marks,
            icon: None,
            keys: None,
            detail: (!dir.is_empty()).then(|| dir.to_owned()),
        });
    }
    let content = match mp::decode(drill, hit) {
        Hit::DrillItem(index) => {
            let item = app
                .overlays
                .picker
                .momark
                .as_ref()?
                .drill?
                .items()
                .get(index)
                .copied()?;
            let name = item.label();
            RowContent {
                marks: mp::marks(&name, &query),
                name,
                icon: None,
                keys: None,
                detail: None,
            }
        }
        Hit::Entry(index) => {
            let entry = mp::entries().get(index)?;
            let name = entry.label().to_owned();
            let keys = match entry.command {
                mp::Command::Run(action) => keymap::shortcut(action),
                mp::Command::HeadingRail => Some("⌘\\".to_owned()),
                mp::Command::FolderDrawer => Some("⇧⌘E".to_owned()),
                mp::Command::Drill(_) => None,
            };
            RowContent {
                marks: mp::marks(&name, &query),
                name,
                icon: entry.icon,
                keys,
                detail: None,
            }
        }
        Hit::Native(index) => {
            let action = *crate::app::palette().get(index)?;
            let name = action.title().to_owned();
            RowContent {
                marks: mp::marks(&name, &query),
                name,
                icon: None,
                keys: keymap::shortcut(action),
                detail: None,
            }
        }
        Hit::Plugin(index) => {
            let command = app.plugins.commands().get(index)?.clone();
            RowContent {
                marks: mp::marks(&command.title, &query),
                name: command.title,
                icon: Some(&ic::PANEL),
                keys: None,
                detail: Some(command.plugin_name),
            }
        }
    };
    Some(content)
}

fn draw_row(app: &App, frame: &mut Frame<'_>, row: Rect, i: usize, drill: bool, clip: Rect) {
    let c = app.ui_tokens.colors;
    let Some(content) = row_content(app, i, drill) else {
        return;
    };
    let selected = i == app.overlays.picker.selected;
    let hovered = app.pointer.hover == Hover::PickerRow(i);
    if selected {
        frame.rect_clipped(row, c.accent, 8.0, clip);
    } else if hovered {
        frame.rect_clipped(row, c.hover, 8.0, clip);
    }
    let (ink, mark, muted) = if selected {
        (
            c.accent_on,
            c.accent_on,
            c.accent_on.alpha(c.accent_on.a * 0.75),
        )
    } else {
        (c.ink, c.accent, c.muted)
    };
    let mut x = row.x + 10.0;
    if let Some(icon) = content.icon {
        let color = if selected {
            c.accent_on.alpha(c.accent_on.a * 0.85)
        } else {
            c.muted
        };
        let cy = icon_center_y(app, row, NAME_SIZE);
        svg_icon(frame, icon, (x, cy - 7.5), 15.0, color, clip);
        x += 15.0 + 10.0;
    } else if !drill && app.overlays.picker.momark.is_some() {
        // 分组列表中没有图标的命令（「更多命令」）与有图标的行文字对齐。
        x += 15.0 + 10.0;
    }
    // 右侧快捷键键帽。
    let mut right = row.right() - 10.0;
    if let Some(keys) = &content.keys {
        let tokens = key_tokens(keys);
        let cap_h = (SMALL_SIZE * 1.3 + 5.0 + 2.0).round();
        let y = (row.y + (row.h - cap_h) / 2.0).round();
        let widths: Vec<f32> = tokens
            .iter()
            .map(|k| (frame.measure(FontKind::Ui, SMALL_SIZE, k).max(10.0) + 14.0 + 2.0).round())
            .collect();
        let total = widths.iter().sum::<f32>() + 4.0 * (tokens.len().saturating_sub(1)) as f32;
        let mut kx = right - total;
        let style = if selected {
            (
                c.accent_on,
                Color::hex(0).alpha(0.0),
                c.accent_on.alpha(c.accent_on.a * 0.2),
            )
        } else {
            (c.muted, c.surface_0, c.line)
        };
        for (token, w) in tokens.iter().zip(&widths) {
            key_cap(frame, app, Rect::new(kx, y, *w, cap_h), token, style, clip);
            kx += w + 4.0;
        }
        right -= total + 10.0;
    }
    let room = (right - x).max(0.0);
    let name = ellipsize(frame, &content.name, NAME_SIZE, room);
    let marks = if name.len() == content.name.len() {
        content.marks
    } else {
        Vec::new()
    };
    let end = marked_text(frame, app, (x, row), &name, &marks, (ink, mark), clip);
    if let Some(detail) = content.detail {
        let room = right - end - 8.0;
        if room > 20.0 {
            let shown = ellipsize(frame, &detail, app.fonts.ui_small, room);
            ui_text_small(frame, app, end + 8.0, row, &shown, muted, clip);
        }
    }
}

/// 绘制 14px 名称，`marks` 中的字符用 `colors.1` 并加粗（1.x `<mark>`）。返回末尾的 x。
fn marked_text(
    frame: &mut Frame<'_>,
    app: &App,
    (x, row): (f32, Rect),
    text: &str,
    marks: &[usize],
    (color, mark): (Color, Color),
    clip: Rect,
) -> f32 {
    let baseline = ui_baseline(app, row, NAME_SIZE);
    let (mut x, mut start, mut on) = (x, 0, false);
    let flush = |frame: &mut Frame<'_>, x: f32, seg: &str, on: bool| {
        if on {
            frame.text_faux(
                FontKind::Ui,
                MARK_FAUX,
                NAME_SIZE,
                x,
                baseline,
                seg,
                mark,
                clip,
            )
        } else {
            frame.text(FontKind::Ui, NAME_SIZE, x, baseline, seg, color, clip)
        }
    };
    for (i, (at, _)) in text.char_indices().enumerate() {
        let hit = marks.binary_search(&i).is_ok();
        if hit != on {
            if at > start {
                x = flush(frame, x, &text[start..at], on);
            }
            (start, on) = (at, hit);
        }
    }
    flush(frame, x, &text[start..], on)
}

/// 绘制分组标题：11px、600、字距 0.05em（逐字加 0.55px）。
fn spaced_text(
    frame: &mut Frame<'_>,
    (x, baseline): (f32, f32),
    text: &str,
    color: Color,
    clip: Rect,
) {
    let spacing = SMALL_SIZE * 0.05;
    let mut pen = x;
    let mut buf = [0u8; 4];
    for ch in text.chars() {
        let s = ch.encode_utf8(&mut buf);
        pen = frame.text_faux(
            FontKind::Ui,
            HEAD_FAUX,
            SMALL_SIZE,
            pen,
            baseline,
            s,
            color,
            clip,
        ) + spacing;
    }
}

/// 绘制一个键帽（1.x `kbd`）：`(文字色, 底色, 描边色)`，圆角 6、1px 描边、11px 字居中。
fn key_cap(
    frame: &mut Frame<'_>,
    app: &App,
    rect: Rect,
    text: &str,
    (fg, bg, border): (Color, Color, Color),
    clip: Rect,
) {
    frame.rect_clipped(rect, border, 6.0, clip);
    let inner = rect.inset(1.0, 1.0);
    if bg.a > 0.0 {
        frame.rect_clipped(inner, bg, 5.0, clip);
    } else {
        // 透明底：挖空描边以内，露出行的底色。
        frame.rect_clipped(inner, app.ui_tokens.colors.accent, 5.0, clip);
    }
    let w = frame.measure(FontKind::Ui, SMALL_SIZE, text);
    let baseline = ui_baseline(app, rect, SMALL_SIZE);
    frame.text(
        FontKind::Ui,
        SMALL_SIZE,
        (rect.x + (rect.w - w) / 2.0).round(),
        baseline,
        text,
        fg,
        clip,
    );
}

/// 把快捷键标签（如 `⇧⌘P`、`⌘K ⌘S`）拆成 1.x 的逐键键帽：修饰键按 ⌘ ⇧ ⌥ ⌃ 的顺序各占一个，
/// 其余为一个。
fn key_tokens(label: &str) -> Vec<String> {
    let mut out = Vec::new();
    for stroke in label.split_whitespace() {
        let mods: Vec<char> = ['⌘', '⇧', '⌥', '⌃']
            .into_iter()
            .filter(|m| stroke.contains(*m))
            .collect();
        out.extend(mods.iter().map(|m| m.to_string()));
        let rest: String = stroke.chars().filter(|c| !mods.contains(c)).collect();
        if !rest.is_empty() {
            out.push(rest);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn shortcut_labels_split_into_key_caps() {
        assert_eq!(super::key_tokens("⇧⌘P"), vec!["⌘", "⇧", "P"]);
        assert_eq!(super::key_tokens("⌘K ⌘S"), vec!["⌘", "K", "⌘", "S"]);
        assert_eq!(super::key_tokens("F1"), vec!["F1"]);
    }
}
