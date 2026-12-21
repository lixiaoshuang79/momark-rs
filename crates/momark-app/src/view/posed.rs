//! 浮层卡片的过渡姿态（同 1.x 的 CSS `opacity` + `transform: translateY() scale()`）。
//!
//! 逐个图形套不透明度（[`Frame::with_opacity`]）做不到整张卡片一起缩放，也会让重叠的图形各自透出
//! 下层。这里先把卡片照常画出来，截下卡片区域，恢复下方画面，再按姿态把截图整体缩放、平移、
//! 淡入淡出地叠回去；阴影单独按不透明度画在变换后的位置。

use momark_render::{Color, Frame, Rect};

/// 卡片的过渡姿态。
#[derive(Clone, Copy, Debug)]
pub(super) struct Pose {
    /// 整体不透明度（0–1）。
    pub opacity: f32,
    /// 平移（逻辑像素）。
    pub offset: (f32, f32),
    /// 缩放倍数，以 `origin` 为原点。
    pub scale: f32,
    /// 缩放原点在卡片内的相对位置（`(0,0)` 左上、`(0.5,0.5)` 中心，同 CSS `transform-origin`）。
    pub origin: (f32, f32),
}

impl Pose {
    /// 没有任何变换的姿态。
    pub const REST: Self = Self {
        opacity: 1.0,
        offset: (0.0, 0.0),
        scale: 1.0,
        origin: (0.5, 0.5),
    };

    /// 是否等于静止姿态（不必截图，直接画）。
    pub fn is_rest(&self) -> bool {
        self.opacity >= 1.0
            && self.offset.0.abs() < 0.01
            && self.offset.1.abs() < 0.01
            && (self.scale - 1.0).abs() < 0.0005
    }
}

/// 以姿态 `pose` 绘制一张卡片：`paint` 照常绘制卡片并返回卡片矩形与任意结果。
///
/// 静止姿态时直接绘制；否则截图后整体变换叠回，`radius` 是卡片圆角，`shadow` 为卡片自带的阴影
/// （截图只取卡片本身，阴影在变换后的位置按不透明度重画）。
pub(super) fn draw_posed<R>(
    frame: &mut Frame<'_>,
    window: Rect,
    radius: f32,
    shadow: Option<crate::theme::ShadowSpec>,
    pose: Pose,
    paint: impl FnOnce(&mut Frame<'_>) -> (Rect, R),
) -> R {
    if pose.is_rest() {
        return paint(frame).1;
    }
    let base = frame.snapshot(window);
    let (card, result) = paint(frame);
    let shot = frame.snapshot(card.inset(-1.0, -1.0));
    frame.restore_tinted(&base, Color::hex(0x000000).alpha(0.0));
    let pivot = (
        card.x + card.w * pose.origin.0,
        card.y + card.h * pose.origin.1,
    );
    let moved = Rect::new(
        pivot.0 + (card.x - pivot.0) * pose.scale + pose.offset.0,
        pivot.1 + (card.y - pivot.1) * pose.scale + pose.offset.1,
        card.w * pose.scale,
        card.h * pose.scale,
    );
    if let Some(s) = shadow {
        frame.with_opacity(pose.opacity, |frame| {
            frame.shadow(moved, radius, s.blur, s.offset_y, s.color, None);
        });
    }
    frame.blend_snapshot_transformed(
        &shot,
        pivot,
        pose.offset,
        pose.scale,
        radius + 1.0,
        pose.opacity,
        window,
    );
    result
}
