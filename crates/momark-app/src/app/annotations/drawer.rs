//! 「已复制文本」查看抽屉（1.x `annotationMode.vue` 的 `.ann-sheet-mask`/`.ann-sheet`）。
//!
//! 「复制全部」把标注文本投给剪贴板后，`⋯` 归档菜单顶部多出一项「已复制文本」；点开看最近一次
//! 复制的全文：窗口模态、居中覆盖整个窗口，没有入场/退场动效（1.x 该 sheet 没有过渡包裹）。点
//! 遮罩、点关闭图标或底部「关闭」都收起；内容区点击不做任何事（纯只读展示）。

use momark_render::Rect;

use crate::app::App;

/// 抽屉卡片宽度上限（1.x `min(660px, 78vw)`）。
const W_MAX: f32 = 660.0;
const W_VW: f32 = 0.78;
/// 卡片高度占窗口高度的上限（1.x `max-height: 70vh`）；窗口很矮时再退让，留出上下各 24px。
const H_VH: f32 = 0.70;
const HEADER_H: f32 = 42.0;
const FOOTER_H: f32 = 46.0;
pub(crate) const PAD: f32 = 15.0;
const CLOSE_ICON: f32 = 21.0;
const FOOTER_BTN_W: f32 = 64.0;
const FOOTER_BTN_H: f32 = 24.0;

/// 抽屉各部分在窗口坐标系下的矩形。
pub(crate) struct DrawerLayout {
    pub(crate) sheet: Rect,
    pub(crate) header: Rect,
    pub(crate) close_icon: Rect,
    pub(crate) content: Rect,
    pub(crate) footer: Rect,
    pub(crate) footer_close: Rect,
}

/// 按窗口矩形 `window` 算出抽屉各部分的位置；绘制与命中测试共用这一份几何，不会算出两套不同
/// 的矩形。
pub(crate) fn copied_drawer_layout(window: Rect) -> DrawerLayout {
    let w = (window.w * W_VW).min(W_MAX);
    let h = (window.h * H_VH).min((window.h - 48.0).max(200.0));
    let sheet = Rect::new(
        window.x + (window.w - w) / 2.0,
        window.y + (window.h - h) / 2.0,
        w,
        h,
    );
    let header = Rect::new(sheet.x, sheet.y, sheet.w, HEADER_H);
    let footer = Rect::new(sheet.x, sheet.bottom() - FOOTER_H, sheet.w, FOOTER_H);
    let close_icon = Rect::new(
        header.right() - PAD - CLOSE_ICON,
        header.y + (HEADER_H - CLOSE_ICON) / 2.0,
        CLOSE_ICON,
        CLOSE_ICON,
    );
    let footer_close = Rect::new(
        footer.right() - PAD - FOOTER_BTN_W,
        footer.y + (FOOTER_H - FOOTER_BTN_H) / 2.0,
        FOOTER_BTN_W,
        FOOTER_BTN_H,
    );
    let content = Rect::new(
        sheet.x,
        header.bottom(),
        sheet.w,
        (footer.y - header.bottom()).max(0.0),
    );
    DrawerLayout {
        sheet,
        header,
        close_icon,
        content,
        footer,
        footer_close,
    }
}

/// 点在抽屉的哪一部分。
enum Hit {
    /// 遮罩或任意关闭控件：收起。
    Close,
    /// 卡片内其余地方：不做任何事（纯展示，不是遮罩也不收起）。
    Inside,
}

fn hit_at(window: Rect, x: f32, y: f32) -> Hit {
    let l = copied_drawer_layout(window);
    if l.close_icon.contains(x, y) || l.footer_close.contains(x, y) || !l.sheet.contains(x, y) {
        Hit::Close
    } else {
        Hit::Inside
    }
}

impl App {
    pub(crate) fn copied_drawer_open(&self) -> bool {
        self.annotations.copied_drawer_open
    }

    /// 打开抽屉（归档菜单里点「已复制文本」）；同时收起该菜单。没有复制过文本时这一项在菜单里
    /// 本就不存在（1.x `v-if="store.copiedText"`），这里再挡一道防御。
    pub(in crate::app) fn open_copied_drawer(&mut self) {
        if self.annotations.copied_text.is_none() {
            return;
        }
        self.annotations.ui.menu_open = false;
        self.annotations.copied_drawer_open = true;
        self.annotations.copied_drawer_scroll = 0.0;
        self.request_redraw();
    }

    pub(in crate::app) fn close_copied_drawer(&mut self) {
        if std::mem::take(&mut self.annotations.copied_drawer_open) {
            self.request_redraw();
        }
    }

    /// 抽屉模态时的鼠标移动：悬停只判断弹窗内的关闭控件（绘制时直接按鼠标位置取色，这里只管
    /// 「挡住下层悬停」+ 让下一帧重绘，不单独存悬停状态）。
    pub(in crate::app) fn copied_drawer_mouse_move(&mut self, _x: f32, _y: f32) -> bool {
        if self.annotations.copied_drawer_open {
            self.request_redraw();
        }
        self.annotations.copied_drawer_open
    }

    /// 抽屉模态时的鼠标按下：点遮罩或关闭控件收起，点卡片内其余地方不做任何事。
    pub(in crate::app) fn copied_drawer_mouse_down(&mut self, x: f32, y: f32) {
        if !self.annotations.copied_drawer_open {
            return;
        }
        if let Hit::Close = hit_at(self.layout.window, x, y) {
            self.close_copied_drawer();
        }
    }

    /// 抽屉模态时的按键：`Esc` 收起，其余按键吞掉不往下传。
    pub(in crate::app) fn copied_drawer_key(&mut self, key: &winit::keyboard::Key) {
        if !self.annotations.copied_drawer_open {
            return;
        }
        if matches!(
            key,
            winit::keyboard::Key::Named(winit::keyboard::NamedKey::Escape)
        ) {
            self.close_copied_drawer();
        }
    }

    /// 抽屉模态时的滚轮：鼠标在卡片内就滚内容，不在就什么也不做；始终挡住下层滚动。
    pub(in crate::app) fn scroll_copied_drawer(&mut self, origin: (f32, f32), dy: f32) -> bool {
        if !self.annotations.copied_drawer_open {
            return false;
        }
        let layout = copied_drawer_layout(self.layout.window);
        if layout.content.contains(origin.0, origin.1) {
            let max = self.annotations.copied_drawer_scroll_max;
            let next = (self.annotations.copied_drawer_scroll - dy).clamp(0.0, max);
            if next != self.annotations.copied_drawer_scroll {
                self.annotations.copied_drawer_scroll = next;
                self.request_redraw();
            }
        }
        true
    }
}
