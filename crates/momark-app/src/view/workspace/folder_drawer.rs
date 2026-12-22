//! 墨记浮动文件抽屉绘制（规范 2.5）：
//!
//! 锚在标签栏 `.tb-folder` 按钮正下方 `top = btn.bottom() + 6px`、`left = max(8px, btn.x - 4px)`：
//! - 宽 `348px`（窄窗夹紧至 `window.w - 20px`），圆角 `13px`，`shadows.drawer` 阴影；
//! - 结构：目录头（名称 + 缩略路径）→ 过滤输入框 → Markdown/全部 胶囊 + 排序钮 → 32px 文件列表 →
//!   快捷键提示条 → 「打开文件夹… / 完整侧栏」双钮脚栏。

use std::path::PathBuf;

use super::*;
use crate::app::workspace::folder_drawer::DrawerHit;
use crate::view::workspace::title_bar::compact_path_label;

const ROW_H: f32 = 32.0;
const HEAD_H: f32 = 44.0;
const FILTER_H: f32 = 30.0;
const CHIPS_H: f32 = 34.0;
const KEYS_H: f32 = 24.0;
const FOOT_H: f32 = 48.0;

/// 若文件抽屉处于打开状态，将其绘制为浮动卡片并收集命中区域。
pub(in crate::view) fn draw_folder_drawer(app: &mut App, frame: &mut Frame<'_>) {
    let motion = app.panels.folder_drawer.motion.filter(|(_, c)| !c.done());
    let open = app.panels.folder_drawer.open;
    if !open && !motion.is_some_and(|(opening, _)| !opening) {
        return;
    }
    let Some((opening, clock)) = motion else {
        draw_card(app, frame);
        return;
    };
    // 1.x `.fd` 过渡（`transform-origin: 16px 0`）：进 180ms `(0.2,0,0,1)` 从上方 4px、0.96 倍
    // 淡入放大；出透明度 120ms、位移缩放 160ms `ease`。
    let t = clock.linear();
    let (opacity, dy, scale) = if opening {
        let k = crate::theme::CubicBezier::STANDARD.sample(t);
        (k, -4.0 * (1.0 - k), 0.96 + 0.04 * k)
    } else {
        let ease = crate::theme::CubicBezier::EASE;
        let fade = ease.sample((t * 160.0 / 120.0).min(1.0));
        let k = ease.sample(t);
        (1.0 - fade, -4.0 * k, 1.0 - 0.04 * k)
    };
    let window = app.layout.window;
    let base = frame.snapshot(window);
    let card = draw_card(app, frame);
    let shot = frame.snapshot(card.inset(-1.0, -1.0));
    frame.restore_tinted(&base, momark_render::Color::hex(0x000000).alpha(0.0));
    let t = app.ui_tokens;
    let pivot = (card.x + 16.0, card.y);
    let moved = Rect::new(
        pivot.0 + (card.x - pivot.0) * scale,
        pivot.1 + (card.y - pivot.1) * scale + dy,
        card.w * scale,
        card.h * scale,
    );
    frame.with_opacity(opacity, |frame| {
        frame.shadow(
            moved,
            t.radii.drawer,
            t.shadows.drawer.blur,
            t.shadows.drawer.offset_y,
            t.shadows.drawer.color,
            None,
        );
    });
    frame.blend_snapshot_transformed(
        &shot,
        pivot,
        (0.0, dy),
        scale,
        t.radii.drawer + 1.0,
        opacity,
        window,
    );
    if !opening {
        // 收起途中只是残影，不接受点击。
        app.panels.folder_drawer.hits.clear();
        app.panels.folder_drawer.card = Rect::default();
    }
}

/// 绘制文件抽屉卡片并收集命中区域，返回卡片位置。
fn draw_card(app: &mut App, frame: &mut Frame<'_>) -> Rect {
    let t = app.ui_tokens;
    let window = app.layout.window;
    let btn = app.layout.sidebar_button;
    let scale = app.fonts.ui / crate::theme::UI_FONT;

    let card_w = t.spacing.drawer_w.min((window.w - 20.0).max(220.0));
    let max_h = (window.h - 120.0).clamp(240.0, 560.0);
    let visible = app.panels.folder_drawer.visible_indices();
    let list_wanted = (visible.len().max(1) as f32 * ROW_H + 10.0).max(64.0);
    let chrome_h = HEAD_H + FILTER_H + CHIPS_H + KEYS_H + FOOT_H;
    let card_h = (chrome_h + list_wanted).min(max_h);

    let left = (btn.x - 4.0)
        .max(8.0)
        .min((window.right() - card_w - 8.0).max(8.0));
    let top = (btn.bottom() + 6.0).min((window.bottom() - card_h - 8.0).max(8.0));
    let card = Rect::new(left.round(), top.round(), card_w.round(), card_h.round());

    let bg = if t.dark {
        t.colors.surface_1
    } else {
        t.colors.surface_2
    };
    draw_card_with_shadow(frame, card, t.radii.drawer, bg, t.shadows.drawer);

    let mut hits = Vec::new();
    let hover = app.panels.folder_drawer.hover;

    // 1) 头部：目录名 + 缩略路径
    let head = Rect::new(card.x, card.y, card.w, HEAD_H);
    let dir_name = app
        .panels
        .folder_drawer
        .dir
        .as_deref()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .unwrap_or("未打开目录");
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let dir_path = app
        .panels
        .folder_drawer
        .dir
        .as_deref()
        .map(|p| compact_path_label(p, home.as_deref()))
        .unwrap_or_default();

    let name_size = 14.5 * scale;
    let path_size = 11.5 * scale;
    let title_row = Rect::new(head.x + 14.0, head.y + 8.0, head.w - 28.0, 18.0);
    let shown_name = truncate_end(frame, dir_name, name_size, title_row.w);
    let bold = Faux {
        bold: true,
        ..Faux::default()
    };
    let name_base = ui_baseline(app, title_row, name_size);
    frame.text_faux(
        FontKind::Ui,
        bold,
        name_size,
        title_row.x,
        name_base,
        &shown_name,
        t.colors.ink,
        title_row,
    );
    if !dir_path.is_empty() {
        let sub_row = Rect::new(head.x + 14.0, head.y + 25.0, head.w - 28.0, 15.0);
        let shown_path = truncate_end(frame, &dir_path, path_size, sub_row.w);
        label(
            frame,
            app,
            path_size,
            (sub_row.x, sub_row),
            &shown_path,
            t.colors.faint,
            sub_row,
        );
    }

    // 2) 过滤输入框（30px 高，radius 8px）
    let filter_box = Rect::new(card.x + 10.0, head.bottom(), card.w - 20.0, FILTER_H);
    let query_non_empty = !app.panels.folder_drawer.query.is_empty();
    frame.rect_clipped(filter_box, t.colors.hover, t.radii.row, card);
    icons::search(
        frame,
        (filter_box.x + 15.0, filter_box.y + filter_box.h * 0.5),
        0.85,
        t.colors.faint,
        filter_box,
    );
    let clear_rect = Rect::new(filter_box.right() - 26.0, filter_box.y + 3.0, 24.0, 24.0);
    let text_right = if query_non_empty {
        clear_rect.x - 4.0
    } else {
        filter_box.right() - 10.0
    };
    let text_area = Rect::new(
        filter_box.x + 28.0,
        filter_box.y,
        (text_right - (filter_box.x + 28.0)).max(0.0),
        filter_box.h,
    );
    let input_size = 13.0 * scale;
    if query_non_empty {
        let q = truncate_end(
            frame,
            &app.panels.folder_drawer.query,
            input_size,
            text_area.w,
        );
        label(
            frame,
            app,
            input_size,
            (text_area.x, text_area),
            &q,
            t.colors.ink,
            text_area,
        );
        if hover == Some(DrawerHit::FilterClear) {
            frame.rect_clipped(clear_rect, t.colors.selected, 6.0, filter_box);
        }
        icons::close(
            frame,
            center(clear_rect),
            6.5,
            if hover == Some(DrawerHit::FilterClear) {
                t.colors.ink
            } else {
                t.colors.faint
            },
            filter_box,
        );
        hits.push((clear_rect, DrawerHit::FilterClear));
    } else {
        label(
            frame,
            app,
            input_size,
            (text_area.x, text_area),
            "筛选当前目录文件…",
            t.colors.faint,
            text_area,
        );
    }

    // 3) 类型筛选胶囊（Markdown / 全部）+ 右侧排序按钮
    let chips_row = Rect::new(card.x + 10.0, filter_box.bottom(), card.w - 20.0, CHIPS_H);
    let chip_size = 11.5 * scale;
    let md_only = app.panels.folder_drawer.markdown_only;
    let chip_y = chips_row.y + 8.0;
    let count_size = 10.0 * scale;
    let count_style = Faux { weight: Some(500), ..Default::default() };
    let mut cx = chips_row.x;
    for (text, count, active, hit_kind) in [
        ("Markdown", app.panels.folder_drawer.markdown_count(), md_only, DrawerHit::ChipMarkdown),
        ("全部", app.panels.folder_drawer.total_count(), !md_only, DrawerHit::ChipAll),
    ] {
        let count = count.to_string();
        let name_w = frame.measure(FontKind::Ui, chip_size, text);
        let count_w = frame.measure_faux(FontKind::Mono, count_style, count_size, &count);
        let w = (name_w + 5.0 + count_w + 16.0).ceil();
        let chip = Rect::new(cx, chip_y, w, 22.0);
        let hovered = hover == Some(hit_kind);
        if active {
            frame.rect_clipped(chip, t.colors.ink, 11.0, card);
        } else {
            if hovered {
                frame.rect_clipped(chip, t.colors.hover, 11.0, card);
            }
            // covered 只是跳过内部矩形的绘制优化，不能拿来挖空胶囊两端。
            inset_outline(frame, chip, 11.0, t.colors.line_strong, card);
        }
        let fg = if active { t.colors.bg } else if hovered { t.colors.ink } else { t.colors.muted };
        label(frame, app, chip_size, (chip.x + 8.0, chip), text, fg, chip);
        frame.text_faux(FontKind::Mono, count_style, count_size, chip.x + 8.0 + name_w + 5.0,
            ui_baseline(app, chip, count_size), &count, fg.alpha(fg.a * 0.7), chip);
        hits.push((chip, hit_kind));
        cx += w + 4.0;
    }

    let sort_btn = Rect::new(chips_row.right() - 22.0, chip_y, 22.0, 22.0);
    let sort_active = app.panels.folder_drawer.sort_by_modified;
    let sort_hover = hover == Some(DrawerHit::SortToggle);
    if sort_active {
        frame.rect_clipped(sort_btn, t.colors.accent_soft, 6.0, card);
    } else if sort_hover {
        frame.rect_clipped(sort_btn, t.colors.hover, 6.0, card);
    }
    icons::up_down(
        frame,
        center(sort_btn),
        if sort_active {
            t.colors.accent
        } else if sort_hover {
            t.colors.ink
        } else {
            t.colors.muted
        },
        sort_btn,
    );
    hits.push((sort_btn, DrawerHit::SortToggle));

    // 4) 文件列表（32px 行高，可滚动）
    let list_rect = Rect::new(
        card.x,
        chips_row.bottom(),
        card.w,
        (card.bottom() - KEYS_H - FOOT_H - chips_row.bottom()).max(0.0),
    );
    app.panels.folder_drawer.card = card;
    app.panels.folder_drawer.list_rect = list_rect;

    let max_scroll = app.folder_drawer_max_scroll();
    app.panels.folder_drawer.scroll = app.panels.folder_drawer.scroll.clamp(0.0, max_scroll);
    let scroll = app.panels.folder_drawer.scroll;

    let active_path = app
        .editor
        .active()
        .and_then(|d| d.path.as_deref())
        .map(PathBuf::from);
    let open_paths: Vec<PathBuf> = app
        .editor
        .tabs()
        .iter()
        .filter_map(|d| d.path.clone())
        .collect();

    let row_size = 13.5 * scale;
    let badge_size = 10.5 * scale;

    if visible.is_empty() {
        let msg = if app.panels.folder_drawer.dir.is_none() {
            "当前为未保存文档，请先打开文件夹"
        } else if query_non_empty {
            "无匹配文件"
        } else {
            "当前目录暂无文件"
        };
        let empty_row = Rect::new(
            list_rect.x + 14.0,
            list_rect.y + 12.0,
            list_rect.w - 28.0,
            28.0,
        );
        label(
            frame,
            app,
            12.5 * scale,
            (empty_row.x, empty_row),
            msg,
            t.colors.faint,
            list_rect,
        );
    } else {
        for (vis_idx, &entry_idx) in visible.iter().enumerate() {
            let row_y = list_rect.y + 4.0 + vis_idx as f32 * ROW_H - scroll;
            let row = Rect::new(list_rect.x + 6.0, row_y, list_rect.w - 12.0, ROW_H);
            if row.bottom() < list_rect.y || row.y > list_rect.bottom() {
                continue;
            }
            let entry = &app.panels.folder_drawer.entries[entry_idx];
            let is_current = active_path.as_deref() == Some(entry.path.as_path());
            let is_open = !is_current && open_paths.iter().any(|p| p == &entry.path);
            let is_selected = app.panels.folder_drawer.selected == vis_idx;
            let is_hovered = matches!(
                hover,
                Some(DrawerHit::Row(i) | DrawerHit::RowReveal(i)) if i == vis_idx
            );

            if is_hovered || is_selected {
                frame.rect_clipped(row, t.colors.hover, t.radii.menu_item, list_rect);
            }
            if is_current {
                let bar = Rect::new(row.x + 2.0, row.y + 8.0, 2.5, ROW_H - 16.0);
                frame.rect_clipped(bar, t.colors.accent, 1.25, list_rect);
            }

            let mut right_edge = row.right() - 8.0;
            // 悬停或选中行显示「在访达中显示」小钮（24×24）
            if is_hovered || is_selected {
                let reveal_btn = Rect::new(right_edge - 24.0, row.y + 4.0, 24.0, 24.0);
                let reveal_hover = hover == Some(DrawerHit::RowReveal(vis_idx));
                if reveal_hover {
                    frame.rect_clipped(reveal_btn, t.colors.selected, 6.0, list_rect);
                }
                icons::external(
                    frame,
                    center(reveal_btn),
                    if reveal_hover {
                        t.colors.accent
                    } else {
                        t.colors.faint
                    },
                    list_rect,
                );
                hits.push((
                    reveal_btn.intersect(list_rect),
                    DrawerHit::RowReveal(vis_idx),
                ));
                right_edge = reveal_btn.x - 4.0;
            }

            // 「当前」徽章或「已打开」5×5 圆点
            if is_current {
                let badge_w = (frame.measure(FontKind::Ui, badge_size, "当前") + 12.0).ceil();
                let badge = Rect::new(right_edge - badge_w, row.y + 7.0, badge_w, 18.0);
                frame.rect_clipped(badge, t.colors.accent_soft, 9.0, list_rect);
                label(
                    frame,
                    app,
                    badge_size,
                    (badge.x + 6.0, badge),
                    "当前",
                    t.colors.accent,
                    list_rect,
                );
                right_edge = badge.x - 6.0;
            } else if is_open {
                let dot = Rect::new(right_edge - 7.0, row.y + (ROW_H - 5.0) * 0.5, 5.0, 5.0);
                frame.rect_clipped(dot, t.colors.muted, 2.5, list_rect);
                right_edge = dot.x - 6.0;
            }

            let name_x = row.x + 12.0;
            let max_name_w = (right_edge - name_x).max(0.0);
            let shown = truncate_end(frame, &entry.name, row_size, max_name_w);
            let fg = if is_current {
                t.colors.accent
            } else {
                t.colors.ink
            };
            label(frame, app, row_size, (name_x, row), &shown, fg, list_rect);
            hits.push((row.intersect(list_rect), DrawerHit::Row(vis_idx)));
        }
    }

    // 5) 快捷键提示栏（`.fd-keys`）
    let keys_rect = Rect::new(card.x, list_rect.bottom(), card.w, KEYS_H);
    frame.rect(Rect::new(card.x, keys_rect.y, card.w, 1.0), t.colors.line);
    label(
        frame,
        app,
        10.5 * scale,
        (keys_rect.x + 14.0, keys_rect),
        "↑↓ 选择   ↵ 打开   Esc 关闭",
        t.colors.faint,
        keys_rect,
    );

    // 6) 底部双按钮栏（`.fd-foot`：打开文件夹… + 完整侧栏）
    let foot = Rect::new(card.x + 10.0, keys_rect.bottom() + 8.0, card.w - 20.0, 30.0);
    let gap = 6.0;
    let primary_w = ((foot.w - gap) * 1.25 / 2.25).round();
    let secondary_w = (foot.w - gap - primary_w).max(0.0);
    let open_btn = Rect::new(foot.x, foot.y, primary_w, foot.h);
    let sidebar_btn = Rect::new(open_btn.right() + gap, foot.y, secondary_w, foot.h);

    for (rect, text, hit_kind) in [
        (open_btn, "打开文件夹…", DrawerHit::OpenFolder),
        (sidebar_btn, "完整侧栏", DrawerHit::OpenSidebar),
    ] {
        let hovered = hover == Some(hit_kind);
        let fill = if hovered {
            t.colors.hover
        } else {
            t.colors.surface_2
        };
        frame.rect_clipped(rect, fill, t.radii.row, card);
        inset_outline(frame, rect, t.radii.row, t.colors.line_strong, card);
        let btn_size = 12.5 * scale;
        let tw = frame.measure(FontKind::Ui, btn_size, text);
        label(
            frame,
            app,
            btn_size,
            (rect.x + (rect.w - tw) * 0.5, rect),
            text,
            t.colors.ink,
            rect,
        );
        hits.push((rect, hit_kind));
    }

    app.panels.folder_drawer.hits = hits;
    card
}

fn inset_outline(frame: &mut Frame<'_>, rect: Rect, radius: f32, color: Color, clip: Rect) {
    let r = rect.inset(0.25, 0.25);
    let outline = icons::rounded_outline(r.x, r.y, r.w, r.h, radius - 0.25);
    frame.stroke(&outline, 0.5, color, clip);
}
