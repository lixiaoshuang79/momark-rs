//! 「已复制文本」查看抽屉（1.x `annotationMode.vue` 的 `.ann-sheet-mask`/`.ann-sheet`）。
//!
//! 窗口模态、居中覆盖整个窗口，没有入场/退场动效（1.x 该 sheet 没有过渡包裹）。几何见
//! [`crate::app::annotations::copied_drawer_layout`]，绘制与命中测试共用同一份矩形。

use super::*;
use crate::app::annotations::copied_drawer_layout;
use crate::icons::{Shape, SvgIcon, svg_icon};

const I_CLOSE: SvgIcon = SvgIcon {
    stroke_width: 1.4,
    shapes: &[Shape::Path("M4 4l8 8M12 4l-8 8")],
};

const TITLE_WEIGHT: Faux = Faux {
    bold: false,
    italic: false,
    weight: Some(500),
};

fn outline(frame: &mut Frame<'_>, r: Rect, radius: f32, color: Color, clip: Rect) {
    let o = icons::rounded_outline(r.x + 0.5, r.y + 0.5, r.w - 1.0, r.h - 1.0, (radius - 0.5).max(0.0));
    frame.stroke(&o, 1.0, color, clip);
}

/// 一行文字：`(字体, 字号, 字重)` 画在 `row` 内垂直居中。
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

/// 把等宽文本 `text` 按像素宽 `width` 折行（逐字符贪心，等价于 CSS `word-break: break-word`
/// 在等宽字体下的效果）；源文本的 `\n` 换行原样保留为单独一行（含空行）。
fn wrap_mono_lines(frame: &mut Frame<'_>, text: &str, width: f32, size: f32) -> Vec<String> {
    let mut out = Vec::new();
    for raw in text.split('\n') {
        if raw.is_empty() {
            out.push(String::new());
            continue;
        }
        let mut cur = String::new();
        for ch in raw.chars() {
            let mut trial = cur.clone();
            trial.push(ch);
            if !cur.is_empty() && frame.measure(FontKind::Mono, size, &trial) > width {
                out.push(std::mem::take(&mut cur));
                cur.push(ch);
            } else {
                cur = trial;
            }
        }
        out.push(cur);
    }
    out
}

pub(super) fn draw_copied_drawer(app: &mut App, frame: &mut Frame<'_>) {
    if !app.annotations.copied_drawer_open {
        return;
    }
    let Some(text) = app.annotations.copied_text.clone() else {
        // 理论上不会发生：`copied_text` 一旦写入不会被清空，抽屉也只能从它非空时打开。
        app.annotations.copied_drawer_open = false;
        return;
    };
    let t = app.ui_tokens;
    let c = t.colors;
    let window = app.layout.window;
    let l = copied_drawer_layout(window);
    let clip = l.sheet;
    let mouse = app.mouse();

    frame.rect(window, c.backdrop);
    let shadow = crate::theme::ShadowSpec {
        ring: c.line_strong,
        ..t.shadows.win
    };
    super::primitives::draw_card_with_shadow(frame, l.sheet, t.radii.card, c.surface_2, shadow);

    // ── 头部：标题 + 行数 + 关闭图标 ──
    frame.rect_clipped(
        Rect::new(l.header.x, l.header.bottom() - 1.0, l.header.w, 1.0),
        c.line,
        0.0,
        clip,
    );
    let title = "已复制到剪贴板的文本";
    let tx = l.header.x + 15.0;
    let title_end = txt(
        frame,
        app,
        (FontKind::Ui, 13.0, Some(TITLE_WEIGHT)),
        tx,
        l.header,
        title,
        c.ink,
        clip,
    );
    let sub = format!("共 {} 行", text.lines().count().max(1));
    txt(
        frame,
        app,
        (FontKind::Ui, 11.5, None),
        title_end + 10.0,
        l.header,
        &sub,
        c.faint,
        clip,
    );
    let close_hov = l.close_icon.contains(mouse.0, mouse.1);
    if close_hov {
        frame.rect_clipped(l.close_icon, c.hover, 5.0, clip);
    }
    svg_icon(
        frame,
        &I_CLOSE,
        (
            l.close_icon.x + (l.close_icon.w - 14.0) / 2.0,
            l.close_icon.y + (l.close_icon.h - 14.0) / 2.0,
        ),
        14.0,
        if close_hov { c.ink } else { c.muted },
        clip,
    );

    // ── 内容：等宽字体按视口宽折行，竖直滚动 ──
    let content_clip = l.content.intersect(clip);
    const PAD_X: f32 = 15.0;
    const PAD_Y: f32 = 15.0;
    let line_h = (11.5_f32 * 1.75).round();
    let width = (l.content.w - PAD_X * 2.0).max(0.0);
    let lines = wrap_mono_lines(frame, &text, width, 11.5);
    let scroll = app
        .annotations
        .copied_drawer_scroll
        .clamp(0.0, app.annotations.copied_drawer_scroll_max);
    let mut y = l.content.y + PAD_Y - scroll;
    for line in &lines {
        if y + line_h >= l.content.y && y <= l.content.bottom() {
            txt(
                frame,
                app,
                (FontKind::Mono, 11.5, None),
                l.content.x + PAD_X,
                Rect::new(l.content.x + PAD_X, y, width, line_h),
                line,
                c.muted,
                content_clip,
            );
        }
        y += line_h;
    }
    let content_h = lines.len() as f32 * line_h + PAD_Y * 2.0;
    app.annotations.copied_drawer_scroll_max = (content_h - l.content.h).max(0.0);
    app.annotations.copied_drawer_scroll = scroll.min(app.annotations.copied_drawer_scroll_max);

    // ── 底部：关闭按钮 ──
    frame.rect_clipped(Rect::new(l.footer.x, l.footer.y, l.footer.w, 1.0), c.line, 0.0, clip);
    let btn = l.footer_close;
    let btn_hov = btn.contains(mouse.0, mouse.1);
    if btn_hov {
        frame.rect_clipped(btn, c.hover, 6.0, clip);
    }
    outline(frame, btn, 6.0, c.line_strong, clip);
    let label = "关闭";
    let w = frame.measure(FontKind::Ui, 12.0, label);
    txt(
        frame,
        app,
        (FontKind::Ui, 12.0, None),
        (btn.x + (btn.w - w) / 2.0).round(),
        btn,
        label,
        if btn_hov { c.ink } else { c.muted },
        clip,
    );
}
