//! 主题化界面令牌：随当前主题切换的圆角、间距、阴影、表面色与动效曲线。
//!
//! 墨记主题（`momark-light` / `momark-dark`）直接对应墨记 1.x `tokens.css` 的精确数值；
//! Momark 原有主题按各自配色派生对应的表面、阴影与语义色，并沿用一致的外壳几何与动效令牌。

use std::time::Duration;

use momark_render::Color;

use super::{BUTTON, DIALOG_BUTTON_W, Palette, SETTINGS_CONTROL_H};

/// 三次贝塞尔缓动曲线 `cubic-bezier(x1, y1, x2, y2)`。
///
/// 起点固定 `(0, 0)`、终点固定 `(1, 1)`，用于与 CSS 过渡曲线精确对齐。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CubicBezier {
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
}

impl CubicBezier {
    /// 构造三次贝塞尔曲线。
    pub const fn new(x1: f32, y1: f32, x2: f32, y2: f32) -> Self {
        Self { x1, y1, x2, y2 }
    }

    /// 墨记标准缓动：`cubic-bezier(0.2, 0, 0, 1)`。
    pub const STANDARD: Self = Self::new(0.2, 0.0, 0.0, 1.0);
    /// 标签栏蓝色滑轨与标签字号过渡的 S 型零过冲缓动：`cubic-bezier(0.4, 0, 0.2, 1)`。
    pub const TAB_INDICATOR: Self = Self::new(0.4, 0.0, 0.2, 1.0);
    /// 面板、标题轨形态切换缓动：`cubic-bezier(0.22, 1, 0.36, 1)`。
    pub const PANEL: Self = Self::new(0.22, 1.0, 0.36, 1.0);
    /// 退场加速缓动：`cubic-bezier(0.4, 0, 1, 1)`。
    pub const EXIT: Self = Self::new(0.4, 0.0, 1.0, 1.0);
    /// CSS 的 `ease`：`cubic-bezier(0.25, 0.1, 0.25, 1)`。
    pub const EASE: Self = Self::new(0.25, 0.1, 0.25, 1.0);
    /// CSS 的 `ease-out`：`cubic-bezier(0, 0, 0.58, 1)`。
    pub const EASE_OUT: Self = Self::new(0.0, 0.0, 0.58, 1.0);

    #[inline]
    fn sample_axis(p1: f32, p2: f32, u: f32) -> f32 {
        let a = 3.0 * p1 - 3.0 * p2 + 1.0;
        let b = 3.0 * p2 - 6.0 * p1;
        let c = 3.0 * p1;
        ((a * u + b) * u + c) * u
    }

    #[inline]
    fn sample_derivative(p1: f32, p2: f32, u: f32) -> f32 {
        let a = 3.0 * p1 - 3.0 * p2 + 1.0;
        let b = 3.0 * p2 - 6.0 * p1;
        let c = 3.0 * p1;
        (3.0 * a * u + 2.0 * b) * u + c
    }

    /// 计算时间比例 `t ∈ [0, 1]` 对应的曲线输出值。
    ///
    /// 先以牛顿迭代求解 `x(u) = t`，斜率过小时退回二分法，确保任意单调曲线稳定收敛。
    #[allow(dead_code)]
    pub fn sample(self, t: f32) -> f32 {
        if t <= 0.0 {
            return 0.0;
        }
        if t >= 1.0 {
            return 1.0;
        }
        let mut u = t;
        for _ in 0..6 {
            let err = Self::sample_axis(self.x1, self.x2, u) - t;
            if err.abs() < 1e-5 {
                return Self::sample_axis(self.y1, self.y2, u);
            }
            let d = Self::sample_derivative(self.x1, self.x2, u);
            if d.abs() < 1e-6 {
                break;
            }
            u = (u - err / d).clamp(0.0, 1.0);
        }
        let (mut lo, mut hi) = (0.0_f32, 1.0_f32);
        u = t;
        for _ in 0..16 {
            let x = Self::sample_axis(self.x1, self.x2, u);
            if (x - t).abs() < 1e-5 {
                break;
            }
            if x < t {
                lo = u;
            } else {
                hi = u;
            }
            u = 0.5 * (lo + hi);
        }
        Self::sample_axis(self.y1, self.y2, u)
    }
}

/// 浮动层阴影与描边规格（逻辑像素）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShadowSpec {
    /// SDF 柔边模糊半径（逻辑像素）。
    pub blur: f32,
    /// 向下偏移（逻辑像素）。
    pub offset_y: f32,
    /// 投影色（含透明度）。
    pub color: Color,
    /// 外圈细描边色（`0 0 0 1px` 环）。
    pub ring: Color,
}

impl ShadowSpec {
    /// 转换为 `momark-cpui` 的 [`momark_cpui::CardFrame`]。
    pub const fn card_frame(self, surface: Color) -> momark_cpui::CardFrame {
        momark_cpui::CardFrame::with_shadow(
            self.color,
            surface,
            self.ring,
            self.blur,
            self.offset_y,
        )
    }
}

/// 界面圆角令牌（逻辑像素）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UiRadii {
    /// 列表行、常规按钮、输入框（`--radius-sm`：8px）。
    pub row: f32,
    /// 标签顶部圆角（8px）。
    pub tab: f32,
    /// 应用内弹出菜单容器（`.rp-pop`：11px）。
    pub popup: f32,
    /// 应用内弹出菜单单行（`.rp-pop` item：7px）。
    pub menu_item: f32,
    /// 悬停提示气泡（`.mu-tooltip`：5px）。
    pub tooltip: f32,
    /// 浮动条、Toast、命令面板（`--radius-md`：12px）。
    pub bar: f32,
    /// 较大浮动卡片与模态框（`--radius-md`：12px）。
    pub card: f32,
    /// 通用确认/表单对话框（`.el-dialog`：8px）。
    pub dialog: f32,
    /// 文件抽屉浮层（`FolderDrawer`：13px）。
    pub drawer: f32,
    /// 卡片/右栏外角圆角（12px）。
    pub island: f32,
    /// 文本选区圆角（2px）。
    pub selection: f32,
    /// 胶囊圆角（9999px）。
    pub pill: f32,
}

/// 界面间距与外壳几何令牌（逻辑像素）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UiSpacing {
    /// 顶部标题栏高度（40px）。
    pub title_bar_h: f32,
    /// 标签栏行高（40px）。
    pub tab_bar_h: f32,
    /// 单个标签高度（36px）。
    pub tab_h: f32,
    /// 单个标签左右对称内边距（22px）。
    pub tab_pad_x: f32,
    /// 相邻标签间距（2px）。
    pub tab_gap: f32,
    /// 标签最大宽度（420px）。
    pub tab_max_w: f32,
    /// 标签栏溢出两端渐隐宽度（24px）。
    pub tab_fade: f32,
    /// 顶栏/标签栏图标开关按钮尺寸（32×32px）。
    pub toggle_btn: f32,
    /// 左侧横线标题轨默认宽度（48px）。
    pub heading_rail_w: f32,
    /// 文件抽屉浮层宽度（348px）。
    pub drawer_w: f32,
    /// Toast 通知距窗口右上角偏移（14px）。
    pub toast_offset: f32,
    /// 弹出菜单容器内边距（5px）。
    pub menu_pad: f32,
    /// 弹出菜单单行高度（30px）。
    pub menu_row_h: f32,
    /// 设置与对话框内容内边距（24px）。
    pub panel_pad: f32,
}

/// 界面阴影与焦点环令牌。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UiShadows {
    /// 轻抬升（主按钮、小控件：`--elev-raised`）。
    pub raised: ShadowSpec,
    /// 贴内容浮层（命令面板、悬停标签气泡：`--shadow-pop`）。
    pub pop: ShadowSpec,
    /// 独立浮窗与 Toast（`--shadow-win`）。
    pub win: ShadowSpec,
    /// 应用内弹出/下拉菜单（`.rp-pop`）。
    pub menu: ShadowSpec,
    /// 文件抽屉浮层（`FolderDrawer`）。
    pub drawer: ShadowSpec,
    /// 键盘焦点环色（`--focus-ring`：`rgba(61,90,128,0.30)`）。
    pub focus_ring: Color,
}

/// 界面动效时长与缓动曲线令牌。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UiMotion {
    /// 快速微交互（150ms）。
    pub fast: Duration,
    /// 基础过渡（200ms）。
    pub base: Duration,
    /// 标签栏蓝色滑轨过渡（300ms）。
    pub tab_indicator: Duration,
    /// 标签字号过渡（300ms）。
    pub tab_font: Duration,
    /// 标签底色过渡（220ms）。
    pub tab_bg: Duration,
    /// 标题轨横线/常驻形态切换（420ms）。
    pub heading_rail_morph: Duration,
    /// 标题轨常规行距调整（260ms）。
    pub heading_rail_regular: Duration,
    /// 标题轨悬停浮层行间滑移（160ms）。
    pub heading_label_slide: Duration,
    /// 文件抽屉入场（180ms）。
    pub drawer_in: Duration,
    /// 文件抽屉退场（120ms）。
    pub drawer_out: Duration,
    /// Toast 入场（220ms）。
    pub toast_in: Duration,
    /// Toast 退场（180ms）。
    pub toast_out: Duration,
    /// 弹出菜单入场（140ms）。
    pub popup_in: Duration,
    /// 弹出菜单退场（100ms）。
    pub popup_out: Duration,
    /// 标准缓动 `cubic-bezier(0.2, 0, 0, 1)`。
    pub ease_standard: CubicBezier,
    /// 标签滑轨与字号缓动 `cubic-bezier(0.4, 0, 0.2, 1)`。
    pub ease_tab_indicator: CubicBezier,
    /// 面板与标题轨缓动 `cubic-bezier(0.22, 1, 0.36, 1)`。
    pub ease_panel: CubicBezier,
    /// 退场缓动 `cubic-bezier(0.4, 0, 1, 1)`。
    pub ease_exit: CubicBezier,
}

/// 界面表面、文字、分隔线与语义色令牌。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UiColors {
    /// 主画布底色（`--bg`）。
    pub bg: Color,
    /// 面板底色（`--surface-0`）。
    pub surface_0: Color,
    /// 抬升面底色（`--surface-1`）。
    pub surface_1: Color,
    /// 卡片、活动标签、弹窗与菜单底色（`--surface-2`）。
    pub surface_2: Color,
    /// 主文字色（`--ink`）。
    pub ink: Color,
    /// 次级文字与默认图标色（`--muted`）。
    pub muted: Color,
    /// 弱化文字与辅助计数色（`--faint`）。
    pub faint: Color,
    /// hairline 分隔线色（`--line`）。
    pub line: Color,
    /// 强调描边与按钮边框色（`--line-strong`）。
    pub line_strong: Color,
    /// 通用悬停底色（`--hover`）。
    pub hover: Color,
    /// 选中与按下底色（`--selected`）。
    pub selected: Color,
    /// 弹出菜单条目悬停底色（`--mi-hover`）。
    pub menu_item_hover: Color,
    /// 模态遮罩色（`--backdrop`）。
    pub backdrop: Color,
    /// 主强调色（`--accent`）。
    pub accent: Color,
    /// 强调色底上的文字色（`--accent-on`）。
    pub accent_on: Color,
    /// 主按钮悬停底色（`--accent-hover`）。
    pub accent_hover: Color,
    /// 主按钮按下底色（`--accent-active`）。
    pub accent_active: Color,
    /// 强调色 10% 浅底（开关开启态、选中底）。
    pub accent_soft: Color,
    /// 成功语义色（`--success`）。
    pub success: Color,
    /// 警告语义色（`--warn`）。
    pub warn: Color,
    /// 警告横幅文字色（深浅统一 `#242422`）。
    pub warn_on: Color,
    /// 危险/错误语义色（`--danger`）。
    pub danger: Color,
    /// HUD 气泡与撤销条底色（`--hudbg`）。
    pub hud_bg: Color,
    /// HUD 前景字色（`--hudfg`）。
    pub hud_fg: Color,
    /// 标题轨顶层横线色（`--hr-dash`）。
    pub heading_dash: Color,
    /// 标题轨深层横线色（`--hr-dash-deep`）。
    pub heading_dash_deep: Color,
    /// 标题轨悬停横线色（`--hr-dash-hover`）。
    pub heading_dash_hover: Color,
    /// Toast Primary 圆形图标底色。
    pub toast_primary_bg: Color,
    /// Toast Error 圆形图标底色。
    pub toast_error_bg: Color,
    /// Toast Warning 圆形图标底色。
    pub toast_warn_bg: Color,
    /// Toast Warning 图标前景色。
    pub toast_warn_fg: Color,
    /// Toast Info 圆形图标底色。
    pub toast_info_bg: Color,
}

/// 一套完整的主题化界面设计令牌。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UiTokens {
    /// 当前是否属于墨记官方主题（`momark-light` / `momark-dark`）。
    pub is_momark: bool,
    /// 当前是否为深色外观。
    pub dark: bool,
    pub radii: UiRadii,
    pub spacing: UiSpacing,
    pub shadows: UiShadows,
    pub motion: UiMotion,
    pub colors: UiColors,
}

const fn rgba(hex: u32, a: f32) -> Color {
    Color::hex(hex).alpha(a)
}

impl UiRadii {
    /// 墨记 1.x 圆角令牌集合。
    pub const MOMARK: Self = Self {
        row: 8.0,
        tab: 8.0,
        popup: 11.0,
        menu_item: 7.0,
        tooltip: 5.0,
        bar: 12.0,
        card: 12.0,
        dialog: 8.0,
        drawer: 13.0,
        island: 12.0,
        selection: 2.0,
        pill: 9999.0,
    };
}

impl UiSpacing {
    /// 墨记 1.x 外壳间距与尺寸令牌集合。
    pub const MOMARK: Self = Self {
        title_bar_h: 40.0,
        tab_bar_h: 40.0,
        tab_h: 36.0,
        tab_pad_x: 22.0,
        tab_gap: 2.0,
        tab_max_w: 420.0,
        tab_fade: 24.0,
        toggle_btn: 32.0,
        heading_rail_w: 48.0,
        drawer_w: 348.0,
        toast_offset: 14.0,
        menu_pad: 5.0,
        menu_row_h: 30.0,
        panel_pad: 24.0,
    };
}

impl UiMotion {
    /// 墨记 1.x 动效时长与缓动曲线集合。
    pub const MOMARK: Self = Self {
        fast: Duration::from_millis(150),
        base: Duration::from_millis(200),
        tab_indicator: Duration::from_millis(300),
        tab_font: Duration::from_millis(300),
        tab_bg: Duration::from_millis(220),
        heading_rail_morph: Duration::from_millis(420),
        heading_rail_regular: Duration::from_millis(260),
        heading_label_slide: Duration::from_millis(160),
        drawer_in: Duration::from_millis(180),
        drawer_out: Duration::from_millis(120),
        toast_in: Duration::from_millis(220),
        toast_out: Duration::from_millis(180),
        popup_in: Duration::from_millis(140),
        popup_out: Duration::from_millis(100),
        ease_standard: CubicBezier::STANDARD,
        ease_tab_indicator: CubicBezier::TAB_INDICATOR,
        ease_panel: CubicBezier::PANEL,
        ease_exit: CubicBezier::EXIT,
    };
}

impl UiTokens {
    /// 「墨记 · 浅色」完整界面令牌（对照 `momark-tokens.json` light 分支）。
    pub const fn momark_light() -> Self {
        Self {
            is_momark: true,
            dark: false,
            radii: UiRadii::MOMARK,
            spacing: UiSpacing::MOMARK,
            shadows: UiShadows {
                raised: ShadowSpec {
                    blur: 3.0,
                    offset_y: 1.0,
                    color: rgba(0x000000, 0.07),
                    ring: rgba(0x0B0B0B, 0.10),
                },
                pop: ShadowSpec {
                    blur: 4.0,
                    offset_y: 1.0,
                    color: rgba(0x000000, 0.07),
                    ring: rgba(0x0B0B0B, 0.08),
                },
                win: ShadowSpec {
                    blur: 10.0,
                    offset_y: 2.0,
                    color: rgba(0x000000, 0.08),
                    ring: rgba(0x0B0B0B, 0.10),
                },
                menu: ShadowSpec {
                    blur: 14.0,
                    offset_y: 4.0,
                    color: rgba(0x000000, 0.14),
                    ring: rgba(0x0B0B0B, 0.12),
                },
                drawer: ShadowSpec {
                    blur: 16.0,
                    offset_y: 6.0,
                    color: rgba(0x000000, 0.10),
                    ring: rgba(0x0B0B0B, 0.13),
                },
                focus_ring: rgba(0x3D5A80, 0.30),
            },
            motion: UiMotion::MOMARK,
            colors: UiColors {
                bg: Color::hex(0xFCFCFB),
                surface_0: Color::hex(0xF9F9F7),
                surface_1: Color::hex(0xFCFCFB),
                surface_2: Color::hex(0xFFFFFF),
                ink: Color::hex(0x242422),
                muted: Color::hex(0x65645F),
                faint: Color::hex(0x898781),
                line: rgba(0x0B0B0B, 0.10),
                line_strong: rgba(0x0B0B0B, 0.15),
                hover: rgba(0x0B0B0B, 0.05),
                selected: rgba(0x0B0B0B, 0.10),
                menu_item_hover: rgba(0x242422, 0.065),
                backdrop: rgba(0x181817, 0.35),
                accent: Color::hex(0x3D5A80),
                accent_on: Color::hex(0xFFFFFF),
                accent_hover: Color::hex(0x365072),
                accent_active: Color::hex(0x304868),
                accent_soft: rgba(0x3D5A80, 0.10),
                success: Color::hex(0x17A34A),
                warn: Color::hex(0xEAB308),
                warn_on: Color::hex(0x242422),
                danger: Color::hex(0xB53333),
                hud_bg: Color::hex(0x2E2D2A),
                hud_fg: Color::hex(0xFCFCFB),
                heading_dash: rgba(0x242422, 0.20),
                heading_dash_deep: rgba(0x242422, 0.14),
                heading_dash_hover: rgba(0x242422, 0.62),
                toast_primary_bg: rgba(0x3D5A80, 0.12),
                toast_error_bg: rgba(0xB53333, 0.12),
                toast_warn_bg: rgba(0xEAB308, 0.15),
                toast_warn_fg: Color::hex(0x8A6D00),
                toast_info_bg: rgba(0x65645F, 0.12),
            },
        }
    }

    /// 「墨记 · 深色」完整界面令牌（对照 `momark-tokens.json` dark 分支）。
    pub const fn momark_dark() -> Self {
        Self {
            is_momark: true,
            dark: true,
            radii: UiRadii::MOMARK,
            spacing: UiSpacing::MOMARK,
            shadows: UiShadows {
                raised: ShadowSpec {
                    blur: 3.0,
                    offset_y: 1.0,
                    color: rgba(0x000000, 0.07),
                    ring: rgba(0xFFFFFF, 0.08),
                },
                pop: ShadowSpec {
                    blur: 10.0,
                    offset_y: 2.0,
                    color: rgba(0x000000, 0.45),
                    ring: rgba(0xFFFFFF, 0.08),
                },
                win: ShadowSpec {
                    blur: 24.0,
                    offset_y: 6.0,
                    color: rgba(0x000000, 0.50),
                    ring: rgba(0xFFFFFF, 0.10),
                },
                menu: ShadowSpec {
                    blur: 20.0,
                    offset_y: 6.0,
                    color: rgba(0x000000, 0.50),
                    ring: rgba(0xFFFFFF, 0.10),
                },
                drawer: ShadowSpec {
                    blur: 24.0,
                    offset_y: 8.0,
                    color: rgba(0x000000, 0.45),
                    ring: rgba(0xFFFFFF, 0.08),
                },
                focus_ring: rgba(0x3D5A80, 0.30),
            },
            motion: UiMotion::MOMARK,
            colors: UiColors {
                bg: Color::hex(0x151515),
                surface_0: Color::hex(0x111111),
                surface_1: Color::hex(0x1A1A19),
                surface_2: Color::hex(0x262624),
                ink: Color::hex(0xFCFCFB),
                muted: Color::hex(0xC4C3B2),
                faint: Color::hex(0x96948A),
                line: rgba(0xFFFFFF, 0.08),
                line_strong: rgba(0xFFFFFF, 0.16),
                hover: rgba(0xFFFFFF, 0.06),
                selected: rgba(0x3D5A80, 0.40),
                menu_item_hover: rgba(0xFFFFFF, 0.07),
                backdrop: rgba(0x000000, 0.55),
                accent: Color::hex(0x7FA6CC),
                accent_on: Color::hex(0x12161B),
                accent_hover: Color::hex(0x89ADD0),
                accent_active: Color::hex(0x91B2D3),
                accent_soft: rgba(0x7FA6CC, 0.10),
                success: Color::hex(0x58A96E),
                warn: Color::hex(0xD9A441),
                warn_on: Color::hex(0x242422),
                danger: Color::hex(0xC75D4E),
                hud_bg: Color::hex(0x2E2D2A),
                hud_fg: Color::hex(0xFCFCFB),
                heading_dash: rgba(0xFCFCFB, 0.20),
                heading_dash_deep: rgba(0xFCFCFB, 0.14),
                heading_dash_hover: rgba(0xFCFCFB, 0.62),
                toast_primary_bg: rgba(0x7FA6CC, 0.12),
                toast_error_bg: rgba(0xC75D4E, 0.12),
                toast_warn_bg: rgba(0xD9A441, 0.15),
                toast_warn_fg: Color::hex(0xD9A441),
                toast_info_bg: rgba(0xC4C3B2, 0.12),
            },
        }
    }

    /// 按主题 id 与配色生成对应的界面令牌：墨记主题取精确规范值，其余主题从配色派生。
    ///
    /// `momark.light`/`momark.dark` 是精确命中的墨记招牌外观；其余预设主题（`momark.day`、
    /// `momark.ink` 等）如今共用同一个 `momark.` 前缀作为产品命名空间，不能再按前缀判断，
    /// 否则会被误判成墨记外观，`is_momark` 恒为 `true`。
    pub fn for_theme(theme_id: &str, palette: &Palette) -> Self {
        if momark_theme::is_signature_id(theme_id) {
            return if palette.dark {
                Self::momark_dark()
            } else {
                Self::momark_light()
            };
        }
        Self::derived(palette)
    }

    /// 仅由 [`Palette`] 推导界面令牌：识别内置墨记浅/深色配色，其余主题按配色派生。
    pub fn for_palette(palette: &Palette) -> Self {
        if !palette.dark
            && palette.editor_bg == Color::hex(0xFCFCFB)
            && palette.accent == Color::hex(0x3D5A80)
        {
            return Self::momark_light();
        }
        if palette.dark
            && palette.editor_bg == Color::hex(0x151515)
            && palette.accent == Color::hex(0x7FA6CC)
        {
            return Self::momark_dark();
        }
        Self::derived(palette)
    }

    /// 从任意非墨记主题的 [`Palette`] 派生一套兼容新外壳的界面令牌。
    pub fn derived(p: &Palette) -> Self {
        let base = if p.dark {
            Self::momark_dark()
        } else {
            Self::momark_light()
        };
        let accent_hover = if p.dark {
            Color::hex(0xFFFFFF).mix(p.accent, 0.08)
        } else {
            Color::hex(0x000000).mix(p.accent, 0.08)
        };
        let accent_active = if p.dark {
            Color::hex(0xFFFFFF).mix(p.accent, 0.14)
        } else {
            Color::hex(0x000000).mix(p.accent, 0.14)
        };
        Self {
            is_momark: false,
            dark: p.dark,
            radii: base.radii,
            spacing: base.spacing,
            shadows: UiShadows {
                focus_ring: p.accent.alpha(0.30),
                ..base.shadows
            },
            motion: base.motion,
            colors: UiColors {
                bg: p.editor_bg,
                surface_0: p.frame_bg,
                surface_1: if p.dark { p.editor_bg } else { p.frame_bg },
                surface_2: p.popup_bg,
                ink: p.text,
                muted: p.text_muted,
                faint: p.text_dim,
                line: base.colors.line,
                line_strong: base.colors.line_strong,
                hover: p.hover,
                selected: if p.dark {
                    p.accent.alpha(0.30)
                } else {
                    p.selected_inactive
                },
                menu_item_hover: base.colors.menu_item_hover,
                backdrop: p.scrim,
                accent: p.accent,
                accent_on: p.text_on_accent,
                accent_hover,
                accent_active,
                accent_soft: p.accent.alpha(0.10),
                success: p.git_added,
                warn: p.warning,
                warn_on: Color::hex(0x242422),
                danger: p.error,
                hud_bg: base.colors.hud_bg,
                hud_fg: base.colors.hud_fg,
                heading_dash: p.text.alpha(0.20),
                heading_dash_deep: p.text.alpha(0.14),
                heading_dash_hover: p.text.alpha(0.62),
                toast_primary_bg: p.accent.alpha(0.12),
                toast_error_bg: p.error.alpha(0.12),
                toast_warn_bg: p.warning.alpha(0.15),
                toast_warn_fg: p.warning,
                toast_info_bg: p.text_muted.alpha(0.12),
            },
        }
    }

    /// 独立浮窗/Toast 卡片外框（`--shadow-win`）。
    pub const fn card_frame_win(&self) -> momark_cpui::CardFrame {
        self.shadows.win.card_frame(self.colors.surface_2)
    }

    /// 贴内容浮层外框（`--shadow-pop`）。
    #[allow(dead_code)]
    pub const fn card_frame_pop(&self) -> momark_cpui::CardFrame {
        self.shadows.pop.card_frame(self.colors.surface_2)
    }

    /// 应用内弹出菜单外框（`.rp-pop`）。
    #[allow(dead_code)]
    pub const fn card_frame_menu(&self) -> momark_cpui::CardFrame {
        self.shadows.menu.card_frame(self.colors.surface_2)
    }

    /// 文件抽屉浮层外框（浅色 `surface_2`，深色 `surface_1`）。
    #[allow(dead_code)]
    pub const fn card_frame_drawer(&self) -> momark_cpui::CardFrame {
        let surface = if self.dark {
            self.colors.surface_1
        } else {
            self.colors.surface_2
        };
        self.shadows.drawer.card_frame(surface)
    }

    /// 导出供 `momark-cpui` 通用组件层使用的主题设计变量。
    pub fn cpui_theme(&self, palette: &Palette) -> momark_cpui::Theme {
        momark_cpui::Theme {
            text: self.colors.ink,
            text_muted: self.colors.muted,
            text_dim: self.colors.faint,
            accent: self.colors.accent,
            accent_fill: palette.accent_fill,
            text_on_accent: self.colors.accent_on,
            error: self.colors.danger,
            hover: self.colors.hover,
            selected_inactive: self.colors.selected,
            control_height: SETTINGS_CONTROL_H,
            icon_button_size: BUTTON,
            dialog_button_width: DIALOG_BUTTON_W,
            row_radius: self.radii.row,
            panel_pad: self.spacing.panel_pad,
        }
    }
}
