//! 墨记主题的命令面板卡片（1.x `.palette-panel`）：`⇧⌘P` 命令面板与 `⌘P` 快速打开共用。
//!
//! 卡片宽 540、最高 480，水平居中在窗口里，顶边在窗口高度的 10% 处；列表行高 36，分组标题高 29。

use momark_render::Rect;

use crate::app::App;
use crate::layout::{
    MOMARK_PALETTE_BAR, MOMARK_PALETTE_EMPTY, MOMARK_PALETTE_HEAD, MOMARK_PALETTE_MAX_H,
    MOMARK_PALETTE_PAD, MOMARK_PALETTE_W, PickerHeads, PickerParts,
};

use super::PickerFilter;

impl App {
    /// 面板是否按墨记命令面板的样子摆放和绘制：墨记主题下的命令面板，以及普通的文件快速打开
    /// （符号、标题、文件夹等其他列表仍用原来的面板）。
    pub(crate) fn momark_palette_card(&self) -> bool {
        let p = &self.overlays.picker;
        if !self.ui_tokens.is_momark
            || !p.open
            || p.notebook.is_some()
            || p.property.is_some()
            || p.places.is_some()
            || p.folders
            || p.languages
            || p.local_history
        {
            return false;
        }
        if p.momark.is_some() {
            return true;
        }
        !self.picker_lists_commands()
            && !self.picker_lists_symbols()
            && !self.picker_lists_headings()
            && p.filter == PickerFilter::All
            && self.editor.root().is_some()
    }

    /// 墨记命令面板列表中各分组标题的位置：命令面板按五组（及「更多」「插件」）分组，二级列表与
    /// 快速打开只在最上面有一个标题；没有结果时没有标题。
    pub(crate) fn momark_palette_heads(&self) -> PickerHeads {
        let p = &self.overlays.picker;
        if p.hits.is_empty() {
            return PickerHeads::default();
        }
        match &p.momark {
            Some(m) if m.drill.is_none() => {
                PickerHeads::new(m.groups.iter().map(|g| g.0), MOMARK_PALETTE_HEAD)
            }
            _ => PickerHeads::new([0], MOMARK_PALETTE_HEAD),
        }
    }

    /// 墨记命令面板卡片 `card` 的各部件。
    pub(crate) fn momark_palette_parts(&self, card: Rect) -> PickerParts {
        PickerParts::momark(card, self.momark_palette_heads())
    }

    /// 墨记命令面板卡片的位置：宽 540（窄窗夹紧），水平居中，顶边在窗口高度 10% 处，高度随内容，
    /// 最高 480 且不超出窗口底部。
    pub(in crate::app) fn place_momark_palette(&mut self) {
        let window = self.layout.window;
        let w = MOMARK_PALETTE_W.min(window.w - 24.0).max(0.0);
        let top = window.y + (window.h * 0.10).round();
        let parts = PickerParts::momark(Rect::new(0.0, 0.0, w, 0.0), self.momark_palette_heads());
        let count = self.overlays.picker.hits.len();
        let content = if count == 0 {
            MOMARK_PALETTE_EMPTY - 2.0 * MOMARK_PALETTE_PAD
        } else {
            parts.content(count)
        };
        let h = (MOMARK_PALETTE_BAR + 2.0 * MOMARK_PALETTE_PAD + content)
            .min(MOMARK_PALETTE_MAX_H)
            .min((window.bottom() - 16.0 - top).max(MOMARK_PALETTE_BAR));
        let x = (window.x + (window.w - w) / 2.0).round();
        self.layout.picker = Rect::new(x, top, w, h.round());
    }
}
