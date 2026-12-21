//! 墨记：嵌入块（内嵌 HTML 等）的排版。
//!
//! 排版只负责占位：宽度取尺寸注释的 `w`（不超过行宽）或整行，高度依次取尺寸注释的 `h`、
//! 宿主测得的内容高度、默认值，夹在 60–1200 之间（与墨记 1.x 一致）。「重量」块排成固定高度的
//! 降级卡片。块下方留一行标签位，点击标签进入源码编辑。

use momark_markdown::embed::{FrameMeta, Weight, key};
use momark_render::Rect;

use super::{Cx, Flow, Item, Out};

/// 嵌入块的最小、最大、默认高度（逻辑像素）。
pub const MIN_HEIGHT: f32 = 60.0;
/// 最大高度。
pub const MAX_HEIGHT: f32 = 1200.0;
/// 尚未测得内容高度、也没有尺寸注释时的高度。
pub const DEFAULT_HEIGHT: f32 = 240.0;
/// 「重量」降级卡片的高度。
pub const HEAVY_HEIGHT: f32 = 96.0;

impl Cx<'_, '_> {
    /// 墨记：插件认领的代码块渲染成图片（SVG）显示，下方留一行可点回源码的标签。
    /// 插件没有给出结果时返回 `None`，由调用方按普通代码块排版。
    pub(crate) fn plugin_fence(
        &mut self,
        lang: &str,
        source: &str,
        x: f32,
        y: f32,
        width: f32,
        out: &mut Out,
    ) -> Option<Flow> {
        let path = momark_markdown::fence_plugins::render(lang, source, self.dark)?;
        let image = momark_markdown::Image {
            url: path.to_string_lossy().into_owned(),
            ..Default::default()
        };
        let (path, w, h) = self.image(&image, width)?;
        let h = if h <= 0.0 { DEFAULT_HEIGHT } else { h };
        let w = if w <= 0.0 { width } else { w };
        let left = x + ((width - w) / 2.0).max(0.0);
        out.items.push(Item::Image {
            rect: Rect::new(left, y, w, h),
            path,
            at: Some((self.chars, 0)),
        });
        let label = self.line_height.max(self.base * 1.4);
        out.items.push(Item::Spot {
            rect: Rect::new(x, y + h, width, label),
            at: (self.chars, 0),
        });
        self.text.push_str(source);
        self.chars += source.chars().count();
        self.end_paragraph();
        Some(Flow {
            height: h + label,
            first_baseline: None,
            first_marker_baseline: None,
        })
    }

    pub(crate) fn embed(
        &mut self,
        source: &str,
        x: f32,
        y: f32,
        width: f32,
        out: &mut Out,
    ) -> Flow {
        let (meta, html) = FrameMeta::split(source);
        let meta = meta.unwrap_or_default();
        let weight = Weight::of(html);
        // 键只按 HTML 正文算：改尺寸注释不换键，网页视图不重载。
        let k = key(html);
        momark_markdown::embed::remember(k, source);
        let dragging = momark_markdown::embed::dragging(k);
        let w = dragging
            .map(|(w, _)| w)
            .or(meta.w.map(|w| w as f32))
            .map_or(width, |w| w.min(width))
            .max(80.0);
        let h = if let Some((_, h)) = dragging.filter(|_| !weight.heavy) {
            h.clamp(MIN_HEIGHT, MAX_HEIGHT)
        } else if weight.heavy {
            HEAVY_HEIGHT
        } else {
            // 用户拖过的尺寸（尺寸注释）优先，其次是网页测得的内容高度（与 1.x 一致）。
            meta.h
                .map(|h| h as f32)
                .or_else(|| self.images.embed_height(k))
                .unwrap_or(DEFAULT_HEIGHT)
                .clamp(MIN_HEIGHT, MAX_HEIGHT)
        };
        out.items.push(Item::Embed {
            rect: Rect::new(x, y, w, h),
            key: k,
            heavy: weight.heavy,
        });
        // 块下方的标签行：点击回到原文编辑（网页视图本身吃掉鼠标）。
        let label = self.line_height.max(self.base * 1.4);
        out.items.push(Item::Spot {
            rect: Rect::new(x, y + h, w, label),
            at: (self.chars, 0),
        });
        // 复制、查找时是块的原文。
        self.text.push_str(source);
        self.chars += source.chars().count();
        self.end_paragraph();
        Flow {
            height: h + label,
            first_baseline: None,
            first_marker_baseline: None,
        }
    }
}
