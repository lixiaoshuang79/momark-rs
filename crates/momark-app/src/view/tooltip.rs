//! 悬停提示绘制。

use momark_i18n::t;
use momark_render::{FontKind, Frame, Rect};

use super::{
    App, Hover, RADIUS_ROW, TOOLTIP_DELAY, TOOLTIP_MAX_WIDTH, draw_card, ui_text_small, workspace,
};
use crate::app::animation::LinkTooltip;
use crate::keymap::Action;
use crate::layout::SearchParts;

/// 鼠标在按钮上停留满 `TOOLTIP_DELAY`（500 毫秒）才显示，避免鼠标扫过时闪现。提示位于按钮
/// 下方并水平居中；下方放不下时（状态栏上的按钮）改在上方；概览标尺上的提示位于标尺左侧。
pub(super) fn draw_tooltip(app: &App, frame: &mut Frame<'_>) {
    let previous_link = app.overlays.tooltip.link.take();
    // 鼠标刚离开的提示在原处淡出。
    if let Some((button, label, beside, clock)) = &app.overlays.tooltip.leaving {
        draw_tip(app, frame, (*button, label, *beside), clock.fade_out());
    }
    // 停留时间不足时直接返回，不拼接提示文字，也不查找命中框。
    let rested = app
        .overlays
        .tooltip
        .since
        .is_some_and(|since| since.elapsed() >= TOOLTIP_DELAY);
    if !rested {
        return;
    }
    let mut link_target = None;
    let (button, label): (Rect, String) = match workspace::panel::tooltip(app) {
        Some(tip) => tip,
        None => match app.pointer.hover {
            Hover::Search(button) => (
                SearchParts::new(app.layout.search).rect(button),
                button.label(),
            ),
            Hover::TreeTool(tool) => match app.hits.tree_tools.iter().find(|(_, t)| *t == tool) {
                Some(&(button, _)) => (button, tool.label().to_owned()),
                None => return,
            },
            Hover::TreeMore => match app.hits.tree_more {
                Some(button) => (button, t!("workspace-tip-more-actions").to_owned()),
                None => return,
            },
            Hover::CloudBadge(_) => {
                let (x, y) = app.mouse();
                let Some(&(badge, status)) =
                    app.hits.cloud_badges.iter().find(|(r, _)| r.contains(x, y))
                else {
                    return;
                };
                (badge, status.label().to_owned())
            }
            Hover::TitleReveal => (
                app.hits.title_reveal,
                t!("common-reveal-in-finder").to_owned(),
            ),
            Hover::TitleWordCount => match workspace::title_bar::title_word_count_tooltip(app) {
                Some(tip) => (app.hits.title_word_count, tip),
                None => return,
            },
            Hover::TitleSwap => (app.hits.split_swap, "与左侧交换".to_owned()),
            Hover::TitleClose => (app.hits.split_close, "关闭右侧文档".to_owned()),
            Hover::TitleRightDrag => (app.hits.title_right_doc, "拖到标签栏中打开".to_owned()),
            Hover::AppMenuButton => (
                app.layout.app_menu_button,
                format!("{}{}Alt", t!("menu-app-menu"), crate::layout::TIP_KEY),
            ),
            Hover::HeadingRailButton => (
                app.layout.heading_rail_button,
                if app.panels.sidebar.heading_rail_pinned {
                    "收起常驻大纲  ⌘\\".to_owned()
                } else {
                    "常驻标题大纲  ⌘\\".to_owned()
                },
            ),
            Hover::SidebarButton => (
                app.layout.sidebar_button,
                if app.writing_workspace() {
                    "文件抽屉  ⇧⌘E".to_owned()
                } else {
                    crate::layout::with_key(t!("cmd-toggle-sidebar"), Some(Action::ToggleSidebar))
                },
            ),
            Hover::WorkspaceHistory(forward) => (
                app.hits.workspace_history[usize::from(forward)],
                if forward {
                    t!("cmd-go-forward")
                } else {
                    t!("cmd-go-back")
                }
                .to_owned(),
            ),
            Hover::FocusMode => (
                app.hits.focus_mode,
                crate::layout::with_key(
                    t!("cmd-markdown-focus-mode"),
                    Some(Action::MarkdownFocusMode),
                ),
            ),
            Hover::Browser => (app.layout.browser, t!("preview-browser-open").to_owned()),
            Hover::TerminalButton => {
                let label = if app.terminal.open {
                    t!("terminal-hide-panel")
                } else {
                    t!("terminal-show-panel")
                };
                (
                    app.layout.terminal_button,
                    crate::layout::with_key(label, Some(Action::ToggleTerminalPanel)),
                )
            }
            Hover::Preview(mode) => {
                use momark_editor::PreviewMode::*;
                let [source, split, preview] = crate::layout::preview_segments(app.layout.preview);
                // 「预览」对应 ⇧⌘V（在源代码与预览之间切换）。
                match mode {
                    Source => (source, t!("preview-mode-source").to_owned()),
                    Split => (split, t!("preview-mode-split").to_owned()),
                    Preview => (
                        preview,
                        crate::layout::with_key(
                            t!("preview-mode-preview"),
                            Some(Action::TogglePreview),
                        ),
                    ),
                }
            }
            // 格式工具栏的按钮：名字和快捷键。
            Hover::SelectionTool(tool) => {
                let Some(&(rect, _)) = app.hits.selection_tools.iter().find(|(_, t)| *t == tool)
                else {
                    return;
                };
                let label = if tool == crate::app::preview::markdown::toolbar::Tool::ClearFormat
                    && !app.selection_tool_enabled(tool)
                {
                    t!("preview-tool-clear-format-disabled").to_owned()
                } else {
                    tool.label().to_owned()
                };
                (rect, crate::layout::with_key(&label, Some(tool.action())))
            }
            // Markdown 预览中的链接：提示地址，脚注的编号提示脚注的内容；可编辑的预览中另起一行
            // 说明怎样打开。
            Hover::MarkdownLink(i) | Hover::MarkdownLinkText(i)
                if !app.markdown_link_is_control(i) =>
            {
                let Some((rect, url)) = app.hits.markdown_links.get(i) else {
                    return;
                };
                let source = app.editor.active().map(|doc| (doc.id, doc.revision));
                let (x, y) = app.mouse();
                if !rect.contains(x, y)
                    && !previous_link.is_some_and(|tip| {
                        Some(tip.source) == source
                            && tip.anchor == *rect
                            && tip.target == *url
                            && tip.contains(x, y)
                    })
                {
                    return;
                }
                let can_unlink = app.markdown_live()
                    && !url.starts_with("#fn-")
                    && !url.starts_with("#fnref-")
                    && app
                        .editor
                        .active()
                        .is_some_and(|d| d.readonly_reason().is_none());
                let hint_byte = can_unlink
                    .then(|| {
                        app.preview
                            .markdown
                            .source_at(rect.x + rect.w / 2.0, rect.y + rect.h / 2.0)
                    })
                    .flatten();
                link_target = source.map(|source| (source, url, hint_byte));
                let note = (url.strip_prefix("#fn-")).and_then(|n| {
                    app.preview
                        .markdown
                        .session
                        .parsed
                        .as_ref()?
                        .footnote_text(n)
                });
                let text = match note {
                    Some(note) => note,
                    None if url.starts_with("#fnref-") => return,
                    None => url.clone(),
                };
                // 无法打开的链接另起一行显示原因。
                let text = match app.preview.markdown.links.get(url) {
                    Some(broken) => format!("{text}\n{}", broken.reason()),
                    None => text,
                };
                let key = if cfg!(target_os = "macos") {
                    "⌘"
                } else {
                    "Ctrl"
                };
                match app.pointer.hover {
                    Hover::MarkdownLinkText(_) => {
                        let hint = t!("preview-markdown-link-hint", key = key);
                        (*rect, format!("{text}\n{hint}"))
                    }
                    _ => (*rect, text),
                }
            }
            Hover::MarkdownLink(i) => {
                use momark_preview::markdown::properties::control::{
                    NestedAction, PropertyControl, RowAction,
                };
                let (Some((rect, _)), Some(control)) =
                    (app.hits.markdown_links.get(i), app.hits.property_control(i))
                else {
                    return;
                };
                let (x, y) = app.mouse();
                if !rect.contains(x, y) {
                    return;
                }
                let label = match control {
                    PropertyControl::Add => t!("properties-add"),
                    PropertyControl::Fields => t!("properties-source-done"),
                    PropertyControl::Cancel => t!("properties-source-cancel"),
                    PropertyControl::Source => t!("properties-view-source"),
                    PropertyControl::Row(_, RowAction::Type)
                    | PropertyControl::Nested(_, NestedAction::Type) => t!("properties-type"),
                    PropertyControl::Row(_, RowAction::AddItem)
                    | PropertyControl::Nested(_, NestedAction::AddItem) => {
                        t!("properties-add-item")
                    }
                    PropertyControl::Nested(_, NestedAction::AddKey) => t!("properties-add"),
                    PropertyControl::Row(_, RowAction::RemoveItem(_))
                    | PropertyControl::Nested(_, NestedAction::Delete) => {
                        t!("properties-remove-item")
                    }
                    PropertyControl::Row(_, RowAction::Delete) => t!("properties-delete-field"),
                    _ => return,
                };
                (*rect, label.to_owned())
            }
            Hover::ImageAction(action) => {
                let Some(hovered) = app.preview.markdown.image_hover else {
                    return;
                };
                let Some(image) = app.hits.markdown_images.iter().find(|i| i.rect == hovered)
                else {
                    return;
                };
                let Some(overlay) = image.overlay_layout(app.preview.markdown.area) else {
                    return;
                };
                let rect = if action == crate::app::preview::markdown::resize::ImageAction::Delete {
                    let Some(del) = overlay.delete else {
                        return;
                    };
                    del
                } else {
                    let Some((rect, _)) = overlay.pill_buttons.iter().find(|(_, a)| *a == action)
                    else {
                        return;
                    };
                    *rect
                };
                (rect, action.label().to_owned())
            }
            _ => return,
        },
    };
    let opacity = app.tooltip_opacity();
    let unlink_label = link_target
        .as_ref()
        .and_then(|(_, _, hint)| hint.map(|_| t!("preview-link-unlink")));
    let (card, unlink) = frame.with_opacity(opacity, |frame| {
        draw_tip_card(app, frame, button, &label, false, unlink_label)
    });
    if let Some((source, target, hint_byte)) = link_target.filter(|_| opacity > 0.0) {
        *app.overlays.tooltip.link.borrow_mut() = Some(LinkTooltip {
            card,
            anchor: button,
            source,
            pane: app.editor.panes.focused,
            target: target.clone(),
            unlink,
            hint_byte,
        });
    }
    *app.overlays.tooltip.last.borrow_mut() = Some((button, label, false));
}

/// 画一条提示：对着 `button`，内容 `label`；`beside` 时放在按钮左侧（概览标尺紧靠窗口右边缘），
/// 否则放在按钮下方。整条按 `opacity` 变淡，用于淡入淡出。
pub(super) fn draw_tip(
    app: &App,
    frame: &mut Frame<'_>,
    tip: (Rect, &str, bool),
    opacity: f32,
) -> Rect {
    let (button, label, beside) = tip;
    frame.with_opacity(opacity, |frame| {
        draw_tip_card(app, frame, button, label, beside, None).0
    })
}

fn draw_tip_card(
    app: &App,
    frame: &mut Frame<'_>,
    button: Rect,
    label: &str,
    beside: bool,
    action_label: Option<&str>,
) -> (Rect, Option<Rect>) {
    let p = &app.palette;
    // 提示分「名称   快捷键」两栏，快捷键以淡色显示在右侧，两栏间距至少 16 逻辑像素。含 `\n` 时
    // 第一段为正文，其余各段为淡色说明（如标签的文件名和所在目录）。
    let (name, key) = match label.split_once(crate::layout::TIP_KEY) {
        Some((name, key)) => (name, Some(key)),
        None => (label, None),
    };
    let size = app.fonts.ui_small;
    let key_w = key.map_or(0.0, |k| 16.0 + frame.measure(FontKind::Ui, size, k));
    let action_text_w = action_label.map_or(0.0, |a| frame.measure(FontKind::Ui, size, a));
    let action_btn_w = if action_label.is_some() {
        action_text_w + 12.0
    } else {
        0.0
    };
    // 右侧动作区：分隔线前 8px + 1px 线 + 8px 间隔 + 按钮宽。
    let action_extra = if action_label.is_some() {
        17.0 + action_btn_w
    } else {
        0.0
    };
    // 提示宽度不超过 `TOOLTIP_MAX_WIDTH`（带右侧按钮时放宽以便展示完整地址与按钮），也不超出窗口；
    // 文字区再减去左右各 10 逻辑像素的内边距。
    let max_width = (TOOLTIP_MAX_WIDTH + action_extra).min(app.layout.window.w - 8.0);
    let room = (max_width - 20.0 - action_extra).max(40.0);
    let lines = tip_lines(name, room, key_w, |piece| {
        frame.measure(FontKind::Ui, size, piece)
    });
    let name_w = lines
        .iter()
        .map(|(line, _)| frame.measure(FontKind::Ui, size, line))
        .fold(0.0, f32::max);
    let width = (name_w + key_w + 20.0 + action_extra).min(max_width);
    // 单行高 26 逻辑像素，每多一行增加 18。
    const LINE: f32 = 18.0;
    let height = 8.0 + LINE * lines.len() as f32;
    let rect = if beside {
        // 概览标尺紧靠窗口右边缘：提示放在标尺左侧、与鼠标同高，不遮挡鼠标所指的标记。
        Rect::new(
            button.x - 8.0 - width,
            button.y + button.h / 2.0 - height / 2.0,
            width,
            height,
        )
    } else {
        let below = button.bottom() + 6.0;
        let y = if below + height > app.layout.window.bottom() {
            button.y - 6.0 - height
        } else {
            below
        };
        Rect::new(
            (button.x + (button.w - width) / 2.0)
                .clamp(4.0, (app.layout.window.right() - width - 4.0).max(4.0)),
            y,
            width,
            height,
        )
    };
    let tokens = app.ui_tokens;
    if tokens.is_momark {
        // 同 1.x 的 `.mu-tooltip`：圆角 5、`surface-2` 底、1px 细边，`0 4px 8px` 的线色投影。
        let shadow = crate::theme::ShadowSpec {
            blur: 8.0,
            offset_y: 4.0,
            color: tokens.colors.line,
            ring: tokens.colors.line,
        };
        super::primitives::draw_card_with_shadow(
            frame,
            rect,
            tokens.radii.tooltip,
            tokens.colors.surface_2,
            shadow,
        );
    } else {
        draw_card(frame, p, rect, RADIUS_ROW, p.popup_bg);
    }
    for (i, &(line, body)) in lines.iter().enumerate() {
        let row = Rect::new(rect.x, rect.y + 4.0 + LINE * i as f32, rect.w, LINE);
        let color = if body { p.text } else { p.text_dim };
        ui_text_small(frame, app, rect.x + 10.0, row, line, color, rect);
    }
    if let Some(key) = key {
        let w = frame.measure(FontKind::Ui, size, key);
        let row = Rect::new(rect.x, rect.y + 4.0, rect.w, LINE);
        ui_text_small(
            frame,
            app,
            rect.right() - 10.0 - action_extra - w,
            row,
            key,
            p.text_dim,
            rect,
        );
    }
    let action_rect = action_label.map(|text| {
        let btn_h = 20.0_f32.min((rect.h - 6.0).max(16.0));
        let btn = Rect::new(
            (rect.right() - 8.0 - action_btn_w).round(),
            (rect.y + (rect.h - btn_h) / 2.0).round(),
            action_btn_w.round(),
            btn_h.round(),
        );
        let sep_x = (btn.x - 8.5).round();
        frame.rect_clipped(
            Rect::new(sep_x, rect.y + 6.0, 1.0, (rect.h - 12.0).max(8.0)),
            p.separator,
            0.0,
            rect,
        );
        let (mx, my) = app.mouse();
        let hovered = btn.contains(mx, my);
        let bg = if hovered {
            p.hover
        } else {
            p.accent.alpha(p.accent.a * 0.08)
        };
        frame.rect_clipped(btn, bg, 4.0, rect);
        let color = if hovered { p.text } else { p.text_muted };
        ui_text_small(frame, app, btn.x + 6.0, btn, text, color, btn);
        btn
    });
    (rect, action_rect)
}

/// 把提示正文 `name` 按宽度 `room`（逻辑像素）折行，返回各行及其是否属于正文段。
///
/// `name` 以 `\n` 分段，第一段为正文，其余为说明；正文折出的各行都属于正文段。快捷键只占
/// 第一行，因此第一段的宽度再减去 `key_w`。`measure` 返回一段文字的宽度（逻辑像素）。
pub(super) fn tip_lines(
    name: &str,
    room: f32,
    key_w: f32,
    mut measure: impl FnMut(&str) -> f32,
) -> Vec<(&str, bool)> {
    let mut lines = Vec::new();
    for (i, part) in name.split('\n').enumerate() {
        let width = (room - if i == 0 { key_w } else { 0.0 }).max(1.0);
        let wrapped = crate::layout::wrap_text(part, width, &mut measure);
        lines.extend(wrapped.into_iter().map(|line| (line, i == 0)));
    }
    lines
}
