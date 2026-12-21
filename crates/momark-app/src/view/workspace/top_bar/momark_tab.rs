//! 墨记主题的单个标签（同 1.x `tabs.vue` 的 `.tab`）。

use super::*;

/// 绘制单个墨记标签，返回命中区以及文件名 `.tn` 盒子的 `(x, w)`（用于底部 2px 墨蓝滑轨对齐）。
pub(super) fn draw_momark_tab(
    app: &App,
    frame: &mut Frame<'_>,
    index: usize,
    tab: Rect,
    info: &MomarkTabLabel,
    multi_tab: bool,
    view: Rect,
) -> (TabHit, (f32, f32)) {
    let t = &app.ui_tokens;
    let doc = &app.editor.documents[index];
    let active = app.editor.active == Some(index);
    let hovered = matches!(app.pointer.hover, Hover::Tab(i, _) if i == index);
    let close_hovered = app.pointer.hover == Hover::Tab(index, true);
    let marked = !active && app.tabs_multi_selected() && app.tab_selection().contains(&doc.id);
    let behind = active && app.panes.drawing_background;
    let top_radii = [t.radii.tab, t.radii.tab, 0.0, 0.0];

    // 1.x `.tab`：`background 0.22s ease`（悬停与成为当前标签时都渐变）。
    let fill = if active {
        t.colors.surface_2
    } else if marked {
        t.colors.accent_soft
    } else if hovered {
        t.colors.hover
    } else {
        t.colors.hover.alpha(0.0)
    };
    let fill = app.motion.tweens.color(
        crate::app::animation::tween::key("tab-bg", doc.id),
        fill,
        t.motion.tab_bg,
        crate::theme::CubicBezier::EASE,
    );
    if fill.a > 0.0 {
        frame.rect_corners(tab, fill, top_radii, view);
    }

    // 字号在活动 (16px) 与非活动 (14.67px) 之间平滑插值（300ms S 型缓动）
    let scale = app.fonts.ui / crate::theme::UI_FONT;
    let active_size = MOMARK_TAB_ACTIVE_FONT * scale;
    let inactive_size = MOMARK_TAB_INACTIVE_FONT * scale;
    let size = if let Some((new_id, old_id, clock)) = app.tabs.active_transition {
        let k = clock.progress_with(t.motion.ease_tab_indicator);
        if doc.id == new_id {
            inactive_size + (active_size - inactive_size) * k
        } else if Some(doc.id) == old_id {
            active_size + (inactive_size - active_size) * k
        } else if active {
            active_size
        } else {
            inactive_size
        }
    } else if active {
        active_size
    } else {
        inactive_size
    };

    let deleted = doc.is_deleted_on_disk();
    // 1.x `.tname`：静息 `muted`，当前标签 `ink`；悬停不变色。
    let color = if deleted {
        t.colors.warn
    } else if (active && !behind) || marked {
        t.colors.ink
    } else {
        t.colors.muted
    };

    // 1.x 的文件名盒宽恒为当前标签字号下的宽度，较小的字号在盒内居中，切换时标签宽度不变。
    let faux = Faux {
        italic: app.preview_index() == Some(index),
        ..MOMARK_TAB_FAUX
    };
    let drawn_w = frame.measure_faux(FontKind::Ui, faux, size, &info.name);
    let text_x = tab.x + MOMARK_TAB_PAD_X + ((info.active_name_w - drawn_w) * 0.5).max(0.0);
    let baseline = ui_baseline(app, tab, size);
    let text_right = if faux.bold || faux.italic || faux.weight.is_some() {
        frame.text_faux(
            FontKind::Ui,
            faux,
            size,
            text_x,
            baseline,
            &info.name,
            color,
            view,
        )
    } else {
        frame.text(
            FontKind::Ui,
            size,
            text_x,
            baseline,
            &info.name,
            color,
            view,
        )
    };
    let name_w = (text_right - text_x).max(0.0);

    if deleted && name_w > 0.0 {
        let strike_y = (tab.y + tab.h * 0.5).round();
        frame.rect_clipped(
            Rect::new(text_x, strike_y, name_w, 1.0),
            color.alpha(0.75),
            0.0,
            view,
        );
    }

    let mut cursor_x = text_right;
    if let Some(folder) = &info.folder {
        cursor_x = ui_text_small(
            frame,
            app,
            cursor_x + 6.0,
            tab,
            folder,
            t.colors.faint,
            view,
        );
    }

    // 未保存圆点：7×7 墨蓝圆点，位于文件名右侧 6px
    if doc.is_dirty() {
        let dot_x = cursor_x + 6.0;
        let dot_y = tab.y + (tab.h - 7.0) * 0.5;
        frame.rect_clipped(
            Rect::new(dot_x, dot_y, 7.0, 7.0),
            t.colors.accent,
            3.5,
            view,
        );
    }

    // 关闭按钮 `.tclose`：仅多标签时提供命中，且仅在该标签悬停时绘制
    let close = if multi_tab {
        Rect::new(
            tab.right() - MOMARK_CLOSE_RIGHT - MOMARK_CLOSE_BTN,
            tab.y + (tab.h - MOMARK_CLOSE_BTN) * 0.5,
            MOMARK_CLOSE_BTN,
            MOMARK_CLOSE_BTN,
        )
    } else {
        Rect::default()
    };
    if multi_tab {
        // 1.x `.tclose`：悬停标签时显现，`all 0.15s ease`。
        let tweens = &app.motion.tweens;
        let d = std::time::Duration::from_millis(150);
        let ease = crate::theme::CubicBezier::EASE;
        let key = |part: &str| crate::app::animation::tween::key(part, doc.id);
        let shown = tweens.value(key("tclose-op"), if hovered { 1.0 } else { 0.0 }, d, ease);
        let fill = if close_hovered {
            t.colors.selected
        } else {
            t.colors.selected.alpha(0.0)
        };
        let fill = tweens.color(key("tclose-bg"), fill, d, ease);
        let close_color = if close_hovered {
            t.colors.ink
        } else {
            t.colors.faint
        };
        let close_color = tweens.color(key("tclose-fg"), close_color, d, ease);
        if shown > 0.0 {
            frame.with_opacity(shown, |frame| {
                if fill.a > 0.0 {
                    frame.rect_clipped(close, fill, MOMARK_CLOSE_BTN * 0.5, view);
                }
                icons::close(frame, center(close), 6.5, close_color, view);
            });
        }
    }

    (
        TabHit {
            index,
            tab,
            close,
            elided: info.elided,
        },
        (text_x, name_w),
    )
}
