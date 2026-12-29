//! 墨记右栏的绘制：外壳（仅左上角圆角、左上描边）、头部分段（网页 / 标注）、网页档的导航与
//! 地址栏、多页标签条；网页本体由系统网页视图叠在内容区（`macos::browser`）。
//!
//! 尺寸取自墨记 1.x（`rightPanel.css`、`browserPanel.css`）：头部 40px、分段 28px（圆角 8，
//! 滑块圆角 6）、导航行 36px（图标钮 28×28、地址栏 26px 圆角 7）、页签 24px（最宽 168px）。

use super::*;

mod annotations;
use crate::app::Focus;
use crate::app::right_panel::{HEAD_H, NAV_H, PAGES_H, PanelHit, PanelTab, RADIUS, split_display};

const SEG_H: f32 = 28.0;
const SEG_PAD: f32 = 2.0;
const ICON_BTN: f32 = 28.0;
const ADDR_H: f32 = 26.0;
const PAGE_H: f32 = 24.0;
const PAGE_MAX_W: f32 = 168.0;

/// 画右上角的右栏开关（32×32，圆角 8；展开时墨蓝底）。
pub(super) fn draw_panel_toggle(app: &mut App, frame: &mut Frame<'_>) {
    let rect = app.layout.panel_toggle;
    if rect.w <= 0.0 || !app.right_panel_available() {
        return;
    }
    let p = &app.palette;
    let on = app.right_panel.open;
    let hovered = app.pointer.hover == Hover::PanelToggle;
    if on {
        let mut bg = p.accent;
        bg.a = if hovered { 0.15 } else { 0.10 };
        frame.rounded(rect, bg, 8.0);
    } else if hovered {
        frame.rounded(rect, p.hover, 8.0);
    }
    let color = if on {
        p.accent
    } else if hovered {
        p.text
    } else {
        p.text_muted
    };
    let clip = rect;
    icons::panel(
        frame,
        (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0),
        true,
        color,
        clip,
    );
}

/// 画右栏，并记录本帧可点的部件与网页内容区。
pub(super) fn draw_right_panel(app: &mut App, frame: &mut Frame<'_>) {
    let panel = app.layout.right_panel;
    let visible = app.layout.right_panel_visible;
    if panel.w <= 0.0 || visible.w <= 0.0 {
        return;
    }
    let c = app.ui_tokens.colors;
    let dark = app.palette.dark;
    let surface = if dark { c.surface_1 } else { c.surface_2 };
    // 1.x `.bpanel`：阴影只跟随正在揭开的左缘，负扩散量先从投影轮廓内缩。
    let shell = Rect::new(visible.x, panel.y, panel.w + RADIUS, panel.h + RADIUS);
    let (dx, blur, inset, opacity) = match (app.right_panel.overlay, dark) {
        (false, false) => (-1., 10., 4., 0.07),
        (false, true) => (-1., 12., 4., 0.45),
        (true, false) => (-10., 36., 8., 0.20),
        (true, true) => (-10., 40., 8., 0.60),
    };
    let mut shadow = shell.inset(inset, inset);
    shadow.x += dx;
    let covered = frame.covered(shell, RADIUS);
    frame.shadow(shadow, RADIUS - inset, blur, 0., Color::hex(0).alpha(opacity), Some(covered));
    frame.rect_clipped(shell, surface, RADIUS, visible);
    draw_panel_contents(app, frame, panel, visible, surface);

    // 只画盒内左、上两条发丝线。网页的原生子视图也要让出左边这一物理像素。
    let edge = if dark { Color::hex(0xffffff).alpha(0.13) } else { Color::hex(0x0b0b0b).alpha(0.20) };
    let hair = (1. / frame.scale()).max(0.5);
    let r = shell.inset(hair / 2., hair / 2.);
    let outline = icons::rounded_outline(r.x, r.y, r.w, r.h, RADIUS - hair / 2.);
    frame.stroke(&outline, hair, edge, visible);
}

fn draw_panel_contents(app: &mut App, frame: &mut Frame<'_>, panel: Rect, clip: Rect, surface: Color) {
    let p = app.palette;
    // 1. 头部：分段控件（只有一档时退化为标题）；右端给开关留 44px。
    let head = Rect::new(panel.x, panel.y, panel.w, HEAD_H);
    let mut tabs: Vec<(PanelTab, &str)> = Vec::new();
    if app.browser_plugin_on() {
        tabs.push((PanelTab::Web, "网页"));
    }
    tabs.push((PanelTab::Doc, "文档"));
    if app.plugins.enabled(crate::app::plugins::ANNOTATIONS) {
        tabs.push((PanelTab::Annotations, "标注"));
    }
    if !tabs.iter().any(|(t, _)| *t == app.right_panel.tab)
        && let Some((t, _)) = tabs.first()
    {
        app.right_panel.tab = *t;
    }
    let active_tab = app.right_panel.tab;
    let seg_w = 76.0 * tabs.len() as f32 + SEG_PAD * 2.0;
    let seg = Rect::new(head.x + 8.0, head.y + (HEAD_H - SEG_H) / 2.0, seg_w, SEG_H);
    if tabs.len() > 1 {
        frame.rect_clipped(seg, p.hover, 8.0, clip);
        // 1.x `.rp-seg-ind`：选中底块 340ms `(0.2,0,0,1)` 滑到新档位。
        if let Some(i) = tabs.iter().position(|(t, _)| *t == active_tab) {
            let target = seg.x + SEG_PAD + i as f32 * 76.0;
            let x = app.motion.tweens.value(
                crate::app::animation::tween::key("rp-seg", 0),
                target - seg.x,
                std::time::Duration::from_millis(340),
                crate::theme::CubicBezier::STANDARD,
            ) + seg.x;
            let cell = Rect::new(x, seg.y + SEG_PAD, 76.0, SEG_H - SEG_PAD * 2.0);
            frame.rect_clipped(cell, p.popup_bg, 6.0, clip);
            let o = icons::rounded_outline(cell.x, cell.y, cell.w, cell.h, 6.0);
            frame.stroke(&o, 0.5, p.border, clip);
        }
        for (i, (tab, label)) in tabs.iter().enumerate() {
            let cell = Rect::new(
                seg.x + SEG_PAD + i as f32 * 76.0,
                seg.y + SEG_PAD,
                76.0,
                SEG_H - SEG_PAD * 2.0,
            );
            let on = *tab == active_tab;
            let w = frame.measure(FontKind::Ui, app.fonts.ui_small, label);
            let color = if on { p.text } else { p.text_muted };
            ui_text_small(
                frame,
                app,
                cell.x + (cell.w - w) / 2.0,
                cell,
                label,
                color,
                clip,
            );
            app.hits.right_panel.push((cell, PanelHit::Segment(*tab)));
        }
    } else if let Some((_, label)) = tabs.first() {
        let row = Rect::new(head.x + 14.0, head.y, head.w, HEAD_H);
        ui_text(frame, app, row.x, row, label, p.text, clip);
    }

    let body_top = head.bottom();
    let pane = |app: &mut App, frame: &mut Frame<'_>, tab: PanelTab| match tab {
        PanelTab::Web => draw_web(app, frame, panel, body_top, clip, &p),
        PanelTab::Doc => draw_doc(app, frame, panel, body_top, clip, &p),
        PanelTab::Annotations => annotations::draw_annotations(app, frame, panel, body_top, clip),
    };
    let body = Rect::new(
        panel.x,
        body_top,
        panel.w,
        (panel.bottom() - body_top).max(0.0),
    )
    .intersect(clip);
    let switch = app.right_panel.tab_switch.filter(|(_, _, c)| !c.done());
    let opening = app.right_panel.open_fade.filter(|c| !c.done());
    if body.w <= 0.0 || body.h <= 0.0 || (switch.is_none() && opening.is_none()) {
        pane(app, frame, active_tab);
        return;
    }
    let bg = surface;
    frame.rect(body, bg);
    let mut layers: Vec<(momark_render::Snapshot, f32, f32)> = Vec::new();
    if let Some((from, dir, clock)) = switch {
        // 1.x 共享 X 轴：旧档 130ms `(0.4,0,1,1)` 左移 14px 淡出；新档延迟 60ms 后
        // 300ms `(0.2,0,0,1)` 从 28px 外滑入淡入。
        let ms = clock.linear() * crate::app::right_panel::TAB_SWITCH.as_millis() as f32;
        if ms < 130.0 && from != active_tab {
            let k = crate::theme::CubicBezier::EXIT.sample(ms / 130.0);
            let hits = app.hits.right_panel.len();
            pane(app, frame, from);
            app.hits.right_panel.truncate(hits);
            layers.push((frame.snapshot(body), -14.0 * dir * k, 1.0 - k));
            frame.rect(body, bg);
        }
        let k = crate::theme::CubicBezier::STANDARD.sample(((ms - 60.0) / 300.0).clamp(0.0, 1.0));
        pane(app, frame, active_tab);
        layers.push((frame.snapshot(body), 28.0 * dir * (1.0 - k), k));
    } else if let Some(clock) = opening {
        // 1.x `playOpen`：正文延迟 50ms 后 240ms 淡入（不位移），头部不动。
        let ms = clock.linear() * crate::app::right_panel::OPEN_FADE.as_millis() as f32;
        let k = crate::theme::CubicBezier::STANDARD.sample(((ms - 50.0) / 240.0).clamp(0.0, 1.0));
        pane(app, frame, active_tab);
        layers.push((frame.snapshot(body), 0.0, k));
    }
    frame.rect(body, bg);
    for (shot, dx, opacity) in &layers {
        frame.blend_snapshot_transformed(
            shot,
            (body.x, body.y),
            (*dx, 0.0),
            1.0,
            0.0,
            *opacity,
            body,
        );
    }
}

fn icon_button(
    app: &mut App,
    frame: &mut Frame<'_>,
    rect: Rect,
    part: PanelHit,
    enabled: bool,
    clip: Rect,
    draw: impl FnOnce(&mut Frame<'_>, (f32, f32), Color),
) {
    let p = &app.palette;
    let hovered = enabled && app.pointer.hover == Hover::RightPanel(part);
    if hovered {
        frame.rect_clipped(rect, p.hover, 7.0, clip);
    }
    let mut color = if hovered { p.text } else { p.text_muted };
    if !enabled {
        color.a *= 0.35;
    }
    draw(frame, (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0), color);
    if enabled {
        app.hits.right_panel.push((rect, part));
    }
}

fn draw_web(
    app: &mut App,
    frame: &mut Frame<'_>,
    panel: Rect,
    top: f32,
    clip: Rect,
    p: &crate::theme::Palette,
) {
    // 2. 导航行：后退、前进、刷新、地址栏、缩放、在浏览器中打开。
    let nav = Rect::new(panel.x, top, panel.w, NAV_H);
    let line = |frame: &mut Frame<'_>, y: f32| {
        let mut c = p.border;
        c.a *= 0.7;
        frame.rect_clipped(Rect::new(panel.x, y, panel.w, 0.5), c, 0.0, clip);
    };
    line(frame, nav.y);
    let (can_back, can_forward, loading, url) = app
        .right_panel
        .page()
        .map(|pg| (pg.can_back, pg.can_forward, pg.loading, pg.url.clone()))
        .unwrap_or((false, false, false, String::new()));
    let has_page = app.right_panel.page().is_some();
    let by = nav.y + (NAV_H - ICON_BTN) / 2.0;
    let mut x = nav.x + 6.0;
    let btn = |x: &mut f32| {
        let r = Rect::new(*x, by, ICON_BTN, ICON_BTN);
        *x += ICON_BTN + 2.0;
        r
    };
    let back = btn(&mut x);
    icon_button(
        app,
        frame,
        back,
        PanelHit::Back,
        can_back,
        clip,
        |f, c, col| {
            icons::chevron(f, c, 9.0, icons::Direction::Left, col, clip);
        },
    );
    let forward = btn(&mut x);
    icon_button(
        app,
        frame,
        forward,
        PanelHit::Forward,
        can_forward,
        clip,
        |f, c, col| {
            icons::chevron(f, c, 9.0, icons::Direction::Right, col, clip);
        },
    );
    let reload = btn(&mut x);
    icon_button(
        app,
        frame,
        reload,
        PanelHit::Reload,
        has_page,
        clip,
        |f, c, col| {
            icons::refresh(f, c, col, clip);
        },
    );
    // 右端：「⋯」菜单（缩放、在浏览器中打开、复制链接、关闭此页），同 1.x。
    let mut rx = nav.right() - 6.0;
    let rbtn = |rx: &mut f32| {
        *rx -= ICON_BTN;
        let r = Rect::new(*rx, by, ICON_BTN, ICON_BTN);
        *rx -= 2.0;
        r
    };
    let menu = rbtn(&mut rx);
    icon_button(
        app,
        frame,
        menu,
        PanelHit::Menu,
        has_page,
        clip,
        |f, c, col| {
            icons::more(f, c, col, clip);
        },
    );
    // 地址栏。
    let addr = Rect::new(
        x + 2.0,
        nav.y + (NAV_H - ADDR_H) / 2.0,
        (rx - x - 4.0).max(0.0),
        ADDR_H,
    );
    if addr.w > 40.0 {
        let editing = app.focus == Focus::Address && app.right_panel.address.is_some();
        let hovered = app.pointer.hover == Hover::RightPanel(PanelHit::Address);
        if editing {
            frame.rect_clipped(addr, p.popup_bg, 7.0, clip);
            let o = icons::rounded_outline(addr.x, addr.y, addr.w, addr.h, 7.0);
            frame.stroke(&o, 1.0, p.accent, clip);
            let inner = Rect::new(addr.x + 8.0, addr.y, addr.w - 16.0, addr.h);
            if let Some(mut field) = app.right_panel.address.take() {
                draw_bar_field(app, frame, inner, &mut field, "输入网址或搜索", true);
                app.right_panel.address = Some(field);
            }
            app.hits.right_panel.push((addr, PanelHit::Address));
        } else {
            frame.rect_clipped(addr, if hovered { p.selection } else { p.hover }, 7.0, clip);
            let (host, path) = split_display(&url);
            let row = Rect::new(addr.x + 8.0, addr.y, addr.w - 16.0, addr.h);
            let text_clip = row.intersect(clip);
            if host.is_empty() {
                ui_text_small(
                    frame,
                    app,
                    row.x,
                    row,
                    "输入网址或搜索",
                    p.text_dim,
                    text_clip,
                );
            } else {
                let host_max = row.w * 0.7;
                let host = truncate_end(frame, &host, app.fonts.ui_small, host_max).into_owned();
                let end = ui_text_small(frame, app, row.x, row, &host, p.text, text_clip);
                if row.w > 200.0 && !path.is_empty() {
                    ui_text_small(frame, app, end, row, &path, p.text_dim, text_clip);
                }
            }
            app.hits.right_panel.push((addr, PanelHit::Address));
        }
    }

    // 加载进度线（2px，墨蓝滑过）。
    if loading {
        let track = Rect::new(panel.x, nav.bottom() - 2.0, panel.w, 2.0);
        let t = (icons::spin_turn() / std::f32::consts::TAU).fract();
        let bar_w = panel.w * 0.38;
        let bx = panel.x - bar_w + (panel.w + bar_w) * t;
        frame.rect_clipped(
            Rect::new(bx, track.y, bar_w, 2.0),
            p.accent,
            1.0,
            track.intersect(clip),
        );
    }

    // 3. 多页标签条。
    let pages_row = Rect::new(panel.x, nav.bottom(), panel.w, PAGES_H);
    line(frame, pages_row.y);
    let mut px = pages_row.x + 8.0;
    let py = pages_row.y + (PAGES_H - PAGE_H) / 2.0;
    let titles: Vec<(String, bool)> = app
        .right_panel
        .pages
        .iter()
        .map(|pg| {
            let label = if pg.title.trim().is_empty() {
                split_display(&pg.url).0
            } else {
                pg.title.clone()
            };
            (label, pg.loading)
        })
        .collect();
    let active = app.right_panel.active;
    for (i, (label, _)) in titles.iter().enumerate() {
        let label = truncate_end(frame, label, app.fonts.ui_small, PAGE_MAX_W - 34.0).into_owned();
        let w = (frame.measure(FontKind::Ui, app.fonts.ui_small, &label) + 34.0).min(PAGE_MAX_W);
        let r = Rect::new(px, py, w, PAGE_H);
        if r.x > pages_row.right() - 30.0 {
            break;
        }
        let on = i == active;
        let hovered = matches!(app.pointer.hover, Hover::RightPanel(PanelHit::Page(j) | PanelHit::PageClose(j)) if j == i);
        if on {
            frame.rect_clipped(r, p.hover, 6.0, clip);
            let o = icons::rounded_outline(r.x, r.y, r.w, r.h, 6.0);
            frame.stroke(&o, 0.5, p.border, clip);
        } else if hovered {
            frame.rect_clipped(r, p.hover, 6.0, clip);
        }
        let text_row = Rect::new(r.x + 8.0, r.y, r.w - 30.0, r.h);
        ui_text_small(
            frame,
            app,
            text_row.x,
            text_row,
            &label,
            if on { p.text } else { p.text_muted },
            text_row.intersect(clip),
        );
        let close = Rect::new(r.right() - 21.0, r.y + 3.0, 18.0, 18.0);
        if on || hovered {
            let mut c = p.text_muted;
            c.a *= if on && !hovered { 0.75 } else { 1.0 };
            icons::close(frame, (close.x + 9.0, close.y + 9.0), 8.0, c, clip);
        }
        // 关闭钮先登记，优先于整个页签。
        app.hits.right_panel.push((close, PanelHit::PageClose(i)));
        app.hits.right_panel.push((r, PanelHit::Page(i)));
        px = r.right() + 4.0;
    }
    let plus = Rect::new(px, py, PAGE_H, PAGE_H);
    if plus.right() <= pages_row.right() {
        icon_button(
            app,
            frame,
            plus,
            PanelHit::NewPage,
            true,
            clip,
            |f, c, col| {
                icons::plus(f, c, 10.0, col, clip);
            },
        );
    }

    // 4. 内容区：网页视图叠在这里；没有页时显示空态。
    let content = Rect::new(
        panel.x,
        pages_row.bottom(),
        panel.w,
        (panel.bottom() - pages_row.bottom()).max(0.0),
    );
    line(frame, content.y);
    if app.right_panel.pages.is_empty() {
        let row = Rect::new(content.x, content.y + 40.0, content.w, 24.0);
        let text = "点击 + 打开网页";
        let w = frame.measure(FontKind::Ui, app.fonts.ui_small, text);
        ui_text_small(
            frame,
            app,
            content.x + (content.w - w) / 2.0,
            row,
            text,
            p.text_dim,
            clip,
        );
    } else {
        let hair = (1. / frame.scale()).max(0.5);
        app.hits.right_panel_web = Some(Rect::new(
            content.x + hair, content.y, (content.w - hair).max(0.), content.h,
        ));
    }
}

/// 选区新建标注的输入卡片（在标注列表顶部）。返回卡片下方的 y。
fn draw_annotation_composer(
    app: &mut App,
    frame: &mut Frame<'_>,
    panel: Rect,
    top: f32,
    clip: Rect,
) -> f32 {
    let p = app.palette;
    let p = &p;
    let pad = 12.0;
    let inner_w = (panel.w - pad * 2.0).max(0.0);
    let x = panel.x + pad;
    let mut y = top + 10.0;
    let small = app.fonts.ui_small;
    let line_h = 20.0;

    // 1. 输入卡片（新建标注）；墨记主题的卡片浮在正文里，不在这里画。
    if let Some(mut composer) = app.annotations.composer.take_if(|c| c.anchor.is_none()) {
        let quote_lines: Vec<String> =
            crate::layout::wrap_text(&composer.quote.replace('\n', " "), inner_w - 26.0, |s| {
                frame.measure(FontKind::Ui, small, s)
            })
            .into_iter()
            .take(2)
            .map(str::to_owned)
            .collect();
        let card_h = 12.0 + quote_lines.len() as f32 * line_h + 8.0 + 30.0 + 10.0 + 28.0 + 12.0;
        let card = Rect::new(x, y, inner_w, card_h);
        frame.rect_clipped(card, p.editor_bg, 10.0, clip);
        let o = icons::rounded_outline(card.x, card.y, card.w, card.h, 10.0);
        frame.stroke(&o, 1.0, p.accent, clip);
        let mut cy = card.y + 12.0;
        frame.rect_clipped(
            Rect::new(
                card.x + 12.0,
                cy + 2.0,
                2.0,
                quote_lines.len() as f32 * line_h - 4.0,
            ),
            p.accent,
            1.0,
            clip,
        );
        for l in &quote_lines {
            let row = Rect::new(card.x + 22.0, cy, card.w - 34.0, line_h);
            ui_text_small(frame, app, row.x, row, l, p.text_muted, row.intersect(clip));
            cy += line_h;
        }
        cy += 8.0;
        let field_rect = Rect::new(card.x + 12.0, cy, card.w - 24.0, 30.0);
        let focused = app.focus == Focus::AnnotationNote;
        frame.rect_clipped(field_rect, p.popup_bg, 7.0, clip);
        let fo =
            icons::rounded_outline(field_rect.x, field_rect.y, field_rect.w, field_rect.h, 7.0);
        frame.stroke(&fo, 1.0, if focused { p.accent } else { p.border }, clip);
        let text_area = Rect::new(
            field_rect.x + 8.0,
            field_rect.y,
            field_rect.w - 16.0,
            field_rect.h,
        );
        draw_bar_field(
            app,
            frame,
            text_area,
            &mut composer.field,
            "写下修改要求，回车保存",
            focused,
        );
        app.hits
            .right_panel
            .push((field_rect, PanelHit::AnnotationNote));
        cy += 30.0 + 10.0;
        // 按钮：保存（主）、取消。
        let save_w = frame.measure(FontKind::Ui, small, "保存") + 24.0;
        let cancel_w = frame.measure(FontKind::Ui, small, "取消") + 24.0;
        let save = Rect::new(card.right() - 12.0 - save_w, cy, save_w, 28.0);
        let cancel = Rect::new(save.x - 8.0 - cancel_w, cy, cancel_w, 28.0);
        frame.rect_clipped(save, p.accent, 7.0, clip);
        ui_text_small(
            frame,
            app,
            save.x + 12.0,
            save,
            "保存",
            p.text_on_accent,
            clip,
        );
        let hov = app.pointer.hover == Hover::RightPanel(PanelHit::AnnotationCancel);
        frame.rect_clipped(cancel, if hov { p.hover } else { p.editor_bg }, 7.0, clip);
        let co = icons::rounded_outline(cancel.x, cancel.y, cancel.w, cancel.h, 7.0);
        frame.stroke(&co, 1.0, p.border, clip);
        ui_text_small(frame, app, cancel.x + 12.0, cancel, "取消", p.text, clip);
        app.hits.right_panel.push((save, PanelHit::AnnotationSave));
        app.hits
            .right_panel
            .push((cancel, PanelHit::AnnotationCancel));
        app.annotations.composer = Some(composer);
        y = card.bottom() + 12.0;
    }
    if app
        .annotations
        .composer
        .as_ref()
        .is_some_and(|c| c.anchor.is_none())
    {
        y
    } else {
        top
    }
}

/// 虚线圆角框（只画四条直边的虚线，圆角处留空）。
fn dashed_box(frame: &mut Frame<'_>, rect: Rect, radius: f32, color: Color, clip: Rect) {
    const DASH: f32 = 4.0;
    const GAP: f32 = 3.0;
    const W: f32 = 1.5;
    let mut x = rect.x + radius;
    while x < rect.right() - radius {
        let len = DASH.min(rect.right() - radius - x);
        frame.rect_clipped(Rect::new(x, rect.y, len, W), color, 0.0, clip);
        frame.rect_clipped(Rect::new(x, rect.bottom() - W, len, W), color, 0.0, clip);
        x += DASH + GAP;
    }
    let mut y = rect.y + radius;
    while y < rect.bottom() - radius {
        let len = DASH.min(rect.bottom() - radius - y);
        frame.rect_clipped(Rect::new(rect.x, y, W, len), color, 0.0, clip);
        frame.rect_clipped(Rect::new(rect.right() - W, y, W, len), color, 0.0, clip);
        y += DASH + GAP;
    }
}

/// 文档档（同 1.x `docMode.vue`）：有停靠文档时是右栏里的单篇编辑器（无标签栏、不显示文档名，
/// 文档名只在顶栏「文件A | 文件B」）；没有时是空态：虚线框里「打开文件… / 新建」，下面最近打开
/// 的文件（最多 8 个）。
fn draw_doc(
    app: &mut App,
    frame: &mut Frame<'_>,
    panel: Rect,
    top: f32,
    clip: Rect,
    p: &crate::theme::Palette,
) {
    let Some(docked) = app.editor.panes.docked() else {
        draw_doc_empty(app, frame, panel, top, clip, p);
        return;
    };
    let body = Rect::new(panel.x, top, panel.w, (panel.bottom() - top).max(0.0));
    let visible = body.intersect(clip);
    if visible.w <= 0.0 || visible.h <= 0.0 {
        return;
    }
    let focused = app.editor.panes.focused == docked;
    let saved_focus = app.focus;
    let saved_drawing = app.panes.drawing_background;
    let saved_hover = app.pointer.hover;
    if !focused {
        app.focus = Focus::Tree;
        app.panes.drawing_background = true;
    }
    frame.within(visible, |frame| {
        app.with_pane(docked, |app| {
            if !focused {
                let (mx, my) = app.mouse();
                app.pointer.hover = if visible.contains(mx, my) {
                    app.hover_at(mx, my)
                } else {
                    Hover::None
                };
            }
            crate::view::draw_docked_pane(app, frame);
        });
    });
    app.focus = saved_focus;
    app.panes.drawing_background = saved_drawing;
    app.pointer.hover = saved_hover;
    // 头部与正文之间的分隔线（同 1.x `.rp-panes` 的 border-top）。
    let mut c = p.border;
    c.a *= 0.7;
    frame.rect_clipped(Rect::new(panel.x, top, panel.w, 0.5), c, 0.0, clip);
}

/// 文档档空态（同 1.x `docMode.vue`）：虚线投放框、打开文件… / 新建、最近打开。
fn draw_doc_empty(
    app: &mut App,
    frame: &mut Frame<'_>,
    panel: Rect,
    top: f32,
    clip: Rect,
    p: &crate::theme::Palette,
) {
    let t = app.ui_tokens;
    let mut c = p.border;
    c.a *= 0.7;
    frame.rect_clipped(Rect::new(panel.x, top, panel.w, 0.5), c, 0.0, clip);
    let pad = 12.0;
    let inner = Rect::new(panel.x + pad, top + pad, panel.w - pad * 2.0, 0.0);
    let button = |app: &mut App,
                  frame: &mut Frame<'_>,
                  rect: Rect,
                  label: &str,
                  primary: bool,
                  part: PanelHit| {
        let hovered = app.pointer.hover == Hover::RightPanel(part);
        let (bg, ink) = if primary {
            (
                if hovered {
                    t.colors.accent_hover
                } else {
                    t.colors.accent
                },
                t.colors.accent_on,
            )
        } else {
            (
                if hovered {
                    t.colors.selected
                } else {
                    t.colors.hover
                },
                t.colors.ink,
            )
        };
        frame.rect_clipped(rect, bg, 7.0, clip);
        let w = frame.measure(FontKind::Ui, app.fonts.ui_small, label);
        ui_text_small(
            frame,
            app,
            rect.x + (rect.w - w) / 2.0,
            rect,
            label,
            ink,
            clip,
        );
        app.hits.right_panel.push((rect, part));
    };

    let mut y = inner.y;
    // 虚线投放框（同 1.x `.rp-dropbox`：内距 22×12、圆角 12、1.5px 虚线）。
    let box_h = 22.0 * 2.0 + 20.0 + 6.0 + 18.0 + 10.0 + 30.0;
    let dropbox = Rect::new(inner.x, y, inner.w, box_h);
    dashed_box(frame, dropbox, 12.0, t.colors.line_strong, clip);
    let hint = "把标签拖到这里";
    let hw = frame.measure(FontKind::Ui, app.fonts.ui_small, hint);
    let hint_row = Rect::new(dropbox.x, dropbox.y + 22.0, dropbox.w, 20.0);
    ui_text_small(
        frame,
        app,
        dropbox.x + (dropbox.w - hw) / 2.0,
        hint_row,
        hint,
        t.colors.ink,
        clip,
    );
    let sub = "左右分屏对照阅读、编辑";
    let sw = frame.measure(FontKind::Ui, app.fonts.ui_small, sub);
    let sub_row = Rect::new(dropbox.x, hint_row.bottom() + 4.0, dropbox.w, 18.0);
    ui_text_small(
        frame,
        app,
        dropbox.x + (dropbox.w - sw) / 2.0,
        sub_row,
        sub,
        t.colors.faint,
        clip,
    );
    let bw = ((dropbox.w - 12.0 * 2.0 - 8.0) / 2.0).clamp(60.0, 120.0);
    let bx = dropbox.x + (dropbox.w - bw * 2.0 - 8.0) / 2.0;
    let by = sub_row.bottom() + 10.0;
    button(
        app,
        frame,
        Rect::new(bx, by, bw, 30.0),
        "打开文件…",
        true,
        PanelHit::DocOpen,
    );
    button(
        app,
        frame,
        Rect::new(bx + bw + 8.0, by, bw, 30.0),
        "新建",
        false,
        PanelHit::DocNew,
    );
    y = dropbox.bottom() + 18.0;

    // 最近打开（最多 8 个）。
    let recent: Vec<std::path::PathBuf> = app.state.recent_files.iter().take(8).cloned().collect();
    if recent.is_empty() {
        return;
    }
    let head = Rect::new(inner.x, y, inner.w, 20.0);
    ui_text_small(
        frame,
        app,
        head.x + 4.0,
        head,
        "最近打开",
        t.colors.faint,
        clip,
    );
    y += 24.0;
    for (i, path) in recent.iter().enumerate() {
        let row = Rect::new(inner.x, y, inner.w, 30.0);
        let part = PanelHit::DocRecent(i);
        if app.pointer.hover == Hover::RightPanel(part) {
            frame.rect_clipped(row, t.colors.hover, 7.0, clip);
        }
        let name = path.file_name().map_or_else(
            || path.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        );
        let name = ellipsize(frame, &name, app.fonts.ui_small, row.w - 16.0);
        ui_text_small(frame, app, row.x + 8.0, row, &name, t.colors.ink, clip);
        app.hits.right_panel.push((row, part));
        y += 30.0;
    }
}
