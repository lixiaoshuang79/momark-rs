//! Markdown 预览中图片的悬停控制（编辑 / 替换 / 预览底部胶囊、右上角删除按钮、
//! 右侧宽度把手）与拖动调整宽度时的实时尺寸提示。

use momark_render::{Color, FontKind, Frame, Rect};

use crate::app::preview::markdown::MarkdownPreview;
use crate::app::preview::markdown::resize::{ImageAction, ImageAt, OUTLINE_GAP};
use crate::icons;
use crate::theme::Palette;

/// 绘制悬停图片的边框、操作浮条、宽度把手或拖动中的新大小；`images` 是本帧绘制的图片，
/// `size` 是尺寸文字的字号。
pub(super) fn draw_image_resize(
    md: &MarkdownPreview,
    images: &[ImageAt],
    hovered_action: Option<ImageAction>,
    p: &Palette,
    size: f32,
    frame: &mut Frame<'_>,
    area: Rect,
) {
    if let Some(r) = md.resizing {
        let image = r.image.rect;
        let h = (image.h * r.width / image.w.max(1.0)).round();
        let w = r.width.round();
        let x = if r.centered {
            (image.x + (image.w - w) / 2.0).round()
        } else {
            image.x
        };
        let shape = Rect::new(x, image.y, w, h);
        frame.rect_clipped(shape, p.accent.alpha(p.accent.a * 0.06), 0.0, area);
        draw_outline(frame, p.accent, shape, area);
        let label = format!("{} × {}", w as u32, h as u32);
        let text_w = frame.measure(FontKind::Ui, size, &label) + 12.0;
        let m = frame.metrics(FontKind::Ui, size);
        let pill_h = (m.ascent + m.descent + 6.0).round();
        // 尺寸位于框底部正中，避开右侧的把手。
        let pill = Rect::new(
            (shape.x + (shape.w - text_w) / 2.0).round(),
            shape.bottom() - pill_h - 6.0,
            text_w,
            pill_h,
        );
        frame.rect_clipped(pill, p.accent, pill_h / 2.0, area);
        let baseline = pill.y + (pill_h + m.ascent - m.descent) / 2.0;
        let x = pill.x + 6.0;
        frame.text(
            FontKind::Ui,
            size,
            x,
            baseline,
            &label,
            p.text_on_accent,
            area,
        );
        let moved = ImageAt {
            rect: shape,
            ..r.image
        };
        if let Some(handle) = moved.handle() {
            draw_handle(frame, p, handle, area);
        }
        return;
    }
    let Some(image) = active_chrome_image(md, images) else {
        return;
    };
    draw_outline(frame, p.accent.alpha(p.accent.a * 0.35), image.rect, area);
    if let Some(handle) = image.handle() {
        draw_handle(frame, p, handle, area);
    }
    if image.momark && image.editable {
        // 墨记 1.x 的顶部工具条由 [`draw_momark_image_toolbar`] 画。
        return;
    }
    let Some(overlay) = image.overlay_layout(area) else {
        return;
    };

    // 底部居中操作胶囊（编辑 / 替换 / 预览）。
    draw_capsule(frame, p, overlay.pill, overlay.pill.h / 2.0, area);
    for (btn, action) in overlay.pill_buttons {
        let active = hovered_action == Some(action);
        if active {
            frame.rect_clipped(btn, p.hover, btn.h / 2.0, area);
        }
        let center = (btn.x + btn.w / 2.0, btn.y + btn.h / 2.0);
        let color = if active { p.text } else { p.text_muted };
        match action {
            ImageAction::Edit => icons::pencil(frame, center, color, area),
            ImageAction::Replace => icons::swap(frame, center, color, area),
            ImageAction::Preview => icons::eye(frame, center, 0.85, color, area),
            _ => {}
        }
    }

    // 右上角删除按钮（仅可编辑图片显示）。
    if let Some(del) = overlay.delete {
        let radius = 6.0;
        draw_capsule(frame, p, del, radius, area);
        let active = hovered_action == Some(ImageAction::Delete);
        if active {
            frame.rect_clipped(del.inset(1.0, 1.0), p.error.alpha(0.16), radius - 1.0, area);
        }
        let center = (del.x + del.w / 2.0, del.y + del.h / 2.0);
        let color = if active { p.error } else { p.text_muted };
        icons::trash(frame, center, color, area);
    }
}

/// 绘制带阴影、1px 边框与半透实底的圆角胶囊或按钮基底。
fn draw_capsule(frame: &mut Frame<'_>, p: &Palette, rect: Rect, radius: f32, clip: Rect) {
    frame.within(clip, |frame| {
        let covered = frame.covered(rect, radius);
        frame.shadow(rect, radius, 10.0, 3.0, p.shadow, Some(covered));
        frame.rect_clipped(rect, p.popup_bg, radius, clip);
        frame.rect_clipped(rect, p.popup_border, radius, clip);
        let inner = rect.inset(1.0, 1.0);
        frame.rect_clipped(inner, p.popup_bg, (radius - 1.0).max(0.0), clip);
    });
}

/// 绘制图片外 1 逻辑像素宽、颜色为 `color` 的外框。
fn draw_outline(frame: &mut Frame<'_>, color: Color, image: Rect, area: Rect) {
    let r = image.inset(-OUTLINE_GAP, -OUTLINE_GAP).inset(0.5, 0.5);
    let lines = icons::rounded_outline(r.x, r.y, r.w, r.h, 2.0);
    frame.stroke(&lines, 1.0, color, area);
}

/// 绘制把手。
fn draw_handle(frame: &mut Frame<'_>, p: &Palette, handle: Rect, area: Rect) {
    frame.rect_clipped(handle, p.text.alpha(p.text.a * 0.35), handle.w / 2.0, area);
}

/// 当前该显示边框/把手/工具条的图片：墨记可编辑图片靠点击选中
/// （[`crate::app::preview::markdown::MarkdownPreview::image_selected`]），其余（通用主题、
/// 或预览态不可编辑的图片）仍沿用悬停（`image_hover`）。
fn active_chrome_image(md: &MarkdownPreview, images: &[ImageAt]) -> Option<ImageAt> {
    if let Some(sel) = md.image_selected
        && let Some(image) = images
            .iter()
            .find(|i| i.rect == sel && i.momark && i.editable)
    {
        return Some(*image);
    }
    let hovered = md.image_hover?;
    images
        .iter()
        .find(|i| i.rect == hovered && !(i.momark && i.editable))
        .copied()
}

/// 墨记 1.x 图片工具条（`.mu-image-toolbar`）：图片上方 30px 高的浮条，编辑 | 行内 左 中 右 | 删除，
/// 两侧各一条 1px 竖线；当前对齐的图标为强调色。
pub(in crate::view) fn draw_momark_image_toolbar(
    app: &mut crate::app::App,
    frame: &mut Frame<'_>,
    area: Rect,
) {
    let md = &app.preview.markdown;
    if md.resizing.is_some() {
        return;
    }
    let Some(sel) = md.image_selected else {
        return;
    };
    let Some(image) = app
        .hits
        .markdown_images
        .iter()
        .find(|i| i.rect == sel && i.momark && i.editable)
        .copied()

    else {
        return;
    };
    let Some(overlay) = image.overlay_layout(area) else {
        return;
    };
    let align = app.image_alignment(image);
    let t = app.ui_tokens;
    let c = t.colors;
    let hovered_action = match app.pointer.hover {
        crate::app::Hover::ImageAction(action) => Some(action),
        _ => None,
    };
    super::super::super::primitives::draw_card_with_shadow(
        frame,
        overlay.pill,
        2.0,
        c.surface_2,
        t.shadows.win,
    );
    let clip = overlay.pill.intersect(area.inset(-40.0, -40.0));
    for (i, (btn, action)) in overlay.pill_buttons.iter().enumerate() {
        if hovered_action == Some(*action) {
            frame.rect_clipped(*btn, c.hover, 0.0, clip);
        }
        let active = match action {
            ImageAction::Inline => align.as_deref() == Some("inline"),
            ImageAction::AlignLeft => align.as_deref() == Some("left"),
            ImageAction::AlignCenter => align.as_deref() == Some("center"),
            ImageAction::AlignRight => align.as_deref() == Some("right"),
            _ => false,
        };
        let color = if active { c.accent } else { c.muted };
        let png = momark_tool_icon(*action);
        if let Some((w, h, rgba)) =
            super::super::super::quick_insert::icon_pixels_opaque(png, color)
        {
            let icon = Rect::new(btn.x + 6.0, btn.y + 7.0, 16.0, 16.0);
            frame.pixels_scaled(icon, w, h, &rgba, clip);
        }
        // 第一个按钮右侧、最后一个按钮左侧各 10px 处的竖线。
        if i == 0 {
            frame.rect_clipped(
                Rect::new(btn.right() + 10.0, btn.y + 7.0, 1.0, 16.0),
                c.line,
                0.0,
                clip,
            );
        }
        if i + 1 == overlay.pill_buttons.len() {
            frame.rect_clipped(
                Rect::new(btn.x - 10.0 - 1.0, btn.y + 7.0, 1.0, 16.0),
                c.line,
                0.0,
                clip,
            );
        }
    }
}

fn momark_tool_icon(action: ImageAction) -> &'static [u8] {
    macro_rules! png {
        ($name:literal) => {
            include_bytes!(concat!("../../../../assets/quick-insert/", $name, ".png"))
        };
    }
    match action {
        ImageAction::Edit | ImageAction::Replace | ImageAction::Preview => png!("imageEdit"),
        ImageAction::Inline => png!("inline_image"),
        ImageAction::AlignLeft => png!("align_left"),
        ImageAction::AlignCenter => png!("align_center"),
        ImageAction::AlignRight => png!("align_right"),
        ImageAction::Delete => png!("image_delete"),
    }
}
