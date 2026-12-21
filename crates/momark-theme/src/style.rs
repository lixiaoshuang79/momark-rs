//! 排版参数及主题的已解析变体。

use std::path::PathBuf;

use crate::{Palette, Rgba, ThemeEntry, is_signature_id};

/// 主题面向的系统外观。
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Scheme {
    /// 浅色。
    Light,
    /// 深色。
    Dark,
    /// 根据系统外观使用同一主题的对应变体。
    Auto,
}

/// 主题的展示与标识数据。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThemeMeta {
    /// 稳定标识。
    pub id: String,
    /// 展示名称。
    pub name: String,
    /// 主题版本。
    pub version: String,
    /// 作者名。
    pub author: Option<String>,
    /// 主题简介。
    pub description: Option<String>,
    /// 支持的系统外观。
    pub scheme: Scheme,
}

/// 一份已通过路径检查的随包字体声明。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FontAsset {
    /// 可在排版配置中引用的字族。
    pub family: String,
    /// 字体文件的绝对路径。
    pub path: PathBuf,
    /// 字重。
    pub weight: u16,
    /// 是否为斜体字面。
    pub italic: bool,
}

/// 各排版槽位的首选字体列表及随包字体。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ThemeFonts {
    /// 正文字体（含西文与通用回退）。
    pub body: Vec<String>,
    /// 正文中日韩文字优先字体。
    pub body_cjk: Vec<String>,
    /// 标题字体（含西文与通用回退）。
    pub heading: Vec<String>,
    /// 标题中日韩文字优先字体。
    pub heading_cjk: Vec<String>,
    /// 等宽字体（含西文与通用回退）。
    pub mono: Vec<String>,
    /// 等宽中日韩文字优先字体。
    pub mono_cjk: Vec<String>,
    /// 强调字体。
    pub emphasis: Vec<String>,
    /// 随包提供的字体。
    pub assets: Vec<FontAsset>,
}

/// 标题对齐方式。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HeadingAlign {
    /// 左对齐。
    #[default]
    Left,
    /// 居中对齐。
    Center,
}

/// 标题横线或装饰。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeadingRule {
    /// 无横线。
    None,
    /// 标题下方画一条线。
    Below,
    /// 标题下方画两条线。
    Double,
    /// 左对齐时在标题左侧画竖色条；居中时在下方画短装饰条。
    LeftBar,
}

/// 引用块的样式。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum QuoteStyle {
    /// 仅使用侧边线。
    #[default]
    Bar,
    /// 仅缩进内容。
    Plain,
    /// 添加底色和侧边线。
    Tinted,
}

/// 代码块的样式。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CodeStyle {
    /// 使用填充背景。
    #[default]
    Flat,
    /// 给背景增加边框。
    Outline,
}

/// 表格的样式。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TableStyle {
    /// 横竖线与圆角外框。
    #[default]
    Grid,
    /// 仅使用横线。
    Horizontal,
    /// 交替行底色。
    Striped,
    /// 网格线框同时保留交替行底色。
    GridStriped,
    /// 每格独立灰底、格间留缝、无线（墨记 1.x 的「灰格圆角」表格）。
    Cells,
}

/// 无序列表首层项目符号样式。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ListBullet {
    /// 实心圆点。
    #[default]
    Disc,
    /// 短横线。
    Dash,
    /// 实心方块。
    Square,
}

/// 链接下划线的显示时机。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LinkUnderline {
    /// 保留内置链接的默认绘制方式。
    #[default]
    Default,
    /// 始终绘制。
    Always,
    /// 悬停时绘制。
    Hover,
    /// 隐藏下划线。
    None,
}

/// 单个标题级别的几何参数。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeadingStyle {
    /// 字号相对正文的比例。
    pub scale: f32,
    /// 字重；空值使用引擎的粗体。
    pub weight: Option<u16>,
    /// 行高倍数。
    pub line_height: f32,
    /// 上外边距（em）；空值取引擎的默认值。
    pub margin_top: Option<f32>,
    /// 下外边距（em）；空值取引擎的默认值。
    pub margin_bottom: Option<f32>,
    /// 标题下方横线。
    pub rule: HeadingRule,
    /// 标题对齐方式。
    pub align: HeadingAlign,
    /// 用正文字体而不是标题字体（墨记 1.x：只有 H1 用衬线，H2–H6 用正文无衬线）。
    pub body_font: bool,
    /// 字间距（em）；空值沿用正文字间距（墨记 1.x：H1 为 -0.01em）。
    pub letter_spacing: Option<f32>,
}

/// Markdown 元素的配色覆盖。空值使用解析后配色的派生色。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DocColors {
    /// H1–H6 前景色。
    pub headings: [Option<Rgba>; 6],
    /// H1–H6 横线色。
    pub heading_rules: [Option<Rgba>; 6],
    /// 引用边线色。
    pub quote_bar: Option<Rgba>,
    /// 引用背景。
    pub quote_bg: Option<Rgba>,
    /// 引用文字。
    pub quote_text: Option<Rgba>,
    /// 行内代码文字。
    pub inline_code_text: Option<Rgba>,
    /// 行内代码背景。
    pub inline_code_bg: Option<Rgba>,
    /// 行内代码边框。
    pub inline_code_border: Option<Rgba>,
    /// 代码块背景。
    pub code_bg: Option<Rgba>,
    /// 代码块边框。
    pub code_border: Option<Rgba>,
    /// 表头背景。
    pub table_head: Option<Rgba>,
    /// 表头文字。
    pub table_head_text: Option<Rgba>,
    /// 斑马纹交替行底色。
    pub table_stripe: Option<Rgba>,
    /// 表格外框。
    pub table_border: Option<Rgba>,
    /// 表格内部分隔线。
    pub table_line: Option<Rgba>,
    /// 列表项目符号与序号色。
    pub list_marker: Option<Rgba>,
    /// 分割线。
    pub hr: Option<Rgba>,
    /// 链接文字。
    pub link: Option<Rgba>,
    /// 加粗文字。
    pub strong: Option<Rgba>,
    /// 强调文字。
    pub em: Option<Rgba>,
    /// 高亮背景。
    pub mark_bg: Option<Rgba>,
    /// 高亮文字。
    pub mark_text: Option<Rgba>,
    /// Note、Tip、Important、Warning、Caution。
    pub alerts: [Option<Rgba>; 5],
}

/// Markdown 排版参数。默认值复现内置主题。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TypesetStyle {
    /// 正文字号（逻辑像素）；空值保留跟随应用字号的行为。
    pub font_size: Option<f32>,
    /// 正文行高倍数。
    pub line_height: f32,
    /// 字间距（em）。
    pub letter_spacing: f32,
    /// 段落间距（em）。
    pub paragraph_gap: f32,
    /// 正文最大宽度（逻辑像素）。
    pub content_width: Option<u16>,
    /// H1 到 H6 的排版样式。
    pub headings: [HeadingStyle; 6],
    /// 引用块样式。
    pub quote: QuoteStyle,
    /// 引用边线宽（逻辑像素）；空值按正文比例。
    pub quote_bar_width: Option<f32>,
    /// 引用全文缩进（逻辑像素）；空值按正文比例。
    pub quote_indent: Option<f32>,
    /// 引用背景圆角。
    pub quote_radius: f32,
    /// 行内代码字号比例。
    pub inline_code_scale: f32,
    /// 行内代码圆角。
    pub inline_code_radius: f32,
    /// 代码块种类。
    pub code: CodeStyle,
    /// 代码块字号比例。
    pub code_scale: f32,
    /// 代码块行高倍数。
    pub code_line_height: f32,
    /// 代码块圆角。
    pub code_radius: f32,
    /// 表格种类。
    pub table: TableStyle,
    /// 表格字号比例。
    pub table_scale: f32,
    /// 表格圆角。
    pub table_radius: f32,
    /// 列表首层项目符号样式。
    pub list_bullet: ListBullet,
    /// 列表缩进倍数（em）；空值使用引擎默认值 2.0。
    pub list_indent: Option<f32>,
    /// 列表项间距（em）；空值使用引擎默认值。
    pub list_gap: Option<f32>,
    /// 分割线厚度。
    pub hr_height: f32,
    /// 分割线上下空白（em）；空值使用引擎默认值。
    pub hr_margin: Option<f32>,
    /// 链接下划线显示时机。
    pub link_underline: LinkUnderline,
    /// 加粗文字的字重。
    pub strong_weight: Option<u16>,
    /// 使用专用字体表现强调。
    pub em_font: bool,
    /// 网页链接后面显示可点击的外链小图标（墨记 1.x 没有）。
    pub link_icon: bool,
    /// 任务复选框边长（逻辑像素）；`None` 时按正文字号的 0.85 倍。墨记 1.x 为 18px。
    pub task_box: Option<f32>,
    /// 已完成任务的文字加删除线（墨记 1.x 只变淡，不加删除线）。
    pub task_done_strike: bool,
    /// 引用竖线距引用左缘的距离（逻辑像素）；`None` 时贴左缘。墨记 1.x 为 15px。
    pub quote_bar_offset: Option<f32>,
    /// 代码块描边线宽（逻辑像素）。墨记 1.x 为 0.5px。
    pub code_border_width: f32,
    /// 未编辑的代码块右上角常驻显示语言名（墨记 1.x 只在编辑时显示）。
    pub code_lang_badge: bool,
    /// 引用块上下外边距（逻辑像素）；`None` 时同段落。墨记 1.x 为 16px。
    pub quote_margin: Option<f32>,
    /// 代码块上下外边距（逻辑像素）；`None` 时同段落。墨记 1.x 为 8px。
    pub code_margin: Option<f32>,
    /// 表格上、下外边距（逻辑像素）；`None` 时同段落。墨记 1.x 为 `.mu-table` 的
    /// `margin: .5em 0 0; padding: .5em 0` 加 2px 格缝。
    pub table_margin: Option<(f32, f32)>,
}

impl TypesetStyle {
    /// 内置主题的排版参数。
    pub const BUILTIN: Self = Self {
        font_size: None,
        line_height: 1.5,
        letter_spacing: 0.0,
        paragraph_gap: 0.5,
        content_width: None,
        headings: [
            heading(2.0, HeadingRule::None),
            heading(1.5, HeadingRule::None),
            heading(1.25, HeadingRule::None),
            heading(1.0, HeadingRule::None),
            heading(0.875, HeadingRule::None),
            heading(0.85, HeadingRule::None),
        ],
        quote: QuoteStyle::Bar,
        quote_bar_width: None,
        quote_indent: None,
        quote_radius: 4.0,
        inline_code_scale: 0.85,
        inline_code_radius: 4.0,
        code: CodeStyle::Flat,
        code_scale: 0.85,
        code_line_height: 1.45,
        code_radius: 6.0,
        table: TableStyle::Grid,
        table_scale: 0.875,
        table_radius: 6.0,
        list_bullet: ListBullet::Disc,
        list_indent: None,
        list_gap: None,
        hr_height: 2.0,
        hr_margin: None,
        link_underline: LinkUnderline::Default,
        strong_weight: None,
        em_font: false,
        link_icon: true,
        task_box: None,
        task_done_strike: true,
        quote_bar_offset: None,
        code_border_width: 1.0,
        code_lang_badge: true,
        quote_margin: None,
        code_margin: None,
        table_margin: None,
    };
}

impl TypesetStyle {
    /// 墨记 1.x 的正文排版（`claude-editor.css` 与 `tokens.css` 的最终生效值，正文 15px 为基准）：
    /// 正文 15px / 行高 1.58，段距 8px；H1 衬线 30px，H2–H6 无衬线 17→13px；
    /// 引用 3px 竖线缩进 30px；行内代码 13px；代码块 13.6px、描边、圆角 10px；
    /// 灰格表格；列表缩进 30px、项距 5px；分隔线 1px；链接常驻下划线；加粗 650。
    pub const MOMARK: Self = Self {
        font_size: Some(15.0),
        line_height: 1.58,
        letter_spacing: 0.0,
        paragraph_gap: 8.0 / 15.0,
        content_width: Some(656),
        headings: [
            momark_heading(2.0, 500, 1.3, 20.0, 8.0),
            momark_heading(17.0 / 15.0, 680, 1.4, 25.0, 7.0),
            momark_heading(16.0 / 15.0, 670, 1.4, 23.0, 6.0),
            momark_heading(1.0, 660, 1.4, 21.0, 6.0),
            momark_heading(14.0 / 15.0, 655, 1.4, 19.0, 5.0),
            momark_heading(13.0 / 15.0, 650, 1.4, 17.0, 5.0),
        ],
        quote: QuoteStyle::Bar,
        quote_bar_width: Some(3.0),
        quote_indent: Some(30.0),
        quote_radius: 0.0,
        inline_code_scale: 13.0 / 15.0,
        inline_code_radius: 4.0,
        code: CodeStyle::Outline,
        code_scale: 13.6 / 15.0,
        code_line_height: 1.5,
        code_radius: 10.0,
        table: TableStyle::Cells,
        table_scale: 1.0,
        table_radius: 7.0,
        list_bullet: ListBullet::Disc,
        list_indent: Some(2.0),
        list_gap: Some(5.0 / 15.0),
        hr_height: 1.0,
        // 1.x 的分隔线是一行高的段落（`p.mu-thematic-break`，8px 外边距），线画在行中间。
        hr_margin: Some((8.0 + 15.0 * 1.58 / 2.0) / 15.0),
        link_underline: LinkUnderline::Always,
        strong_weight: Some(650),
        em_font: false,
        link_icon: false,
        task_box: Some(18.0),
        task_done_strike: false,
        quote_bar_offset: Some(15.0),
        code_border_width: 0.5,
        code_lang_badge: false,
        quote_margin: Some(16.0),
        code_margin: Some(8.0),
        table_margin: Some((7.5 + 7.5 + 2.0, 7.5 + 2.0)),
    };
}

/// 墨记标题：字号比例、字重、行高与上下外边距（1.x 的像素值，按 15px 正文换算成 em）。
const fn momark_heading(
    scale: f32,
    weight: u16,
    line_height: f32,
    top: f32,
    bottom: f32,
) -> HeadingStyle {
    HeadingStyle {
        scale,
        weight: Some(weight),
        line_height,
        margin_top: Some(top / 15.0),
        margin_bottom: Some(bottom / 15.0),
        rule: HeadingRule::None,
        align: HeadingAlign::Left,
        body_font: scale < 1.9,
        letter_spacing: if scale < 1.9 { None } else { Some(-0.01) },
    }
}

impl DocColors {
    /// 墨记 1.x 内容区专用色（`tokens.css` 的 `--c-*`）。
    pub fn momark(dark: bool) -> Self {
        let (muted, quote_bar, code_text, code_bg, block_bg, block_border, hr, cell, accent) =
            if dark {
                (
                    Rgba::hex(0xC4C3B2),
                    Rgba::hex(0xFFFFFF).alpha(0.20),
                    Rgba::hex(0xE8E6DC),
                    Rgba::hex(0xFFFFFF).alpha(0.08),
                    Rgba::hex(0x1A1A19),
                    Rgba::hex(0xFFFFFF).alpha(0.12),
                    Rgba::hex(0xFFFFFF).alpha(0.10),
                    Rgba::hex(0xFFFFFF).alpha(0.06),
                    Rgba::hex(0x7FA6CC),
                )
            } else {
                (
                    Rgba::hex(0x65645F),
                    Rgba::hex(0xC9C7C0),
                    Rgba::hex(0x242422),
                    Rgba::hex(0xF0EFEC),
                    Rgba::hex(0xF9F9F7),
                    Rgba::hex(0x0B0B0B).alpha(0.15),
                    Rgba::hex(0x0B0B0B).alpha(0.10),
                    Rgba::hex(0xEFEFED),
                    Rgba::hex(0x3D5A80),
                )
            };
        Self {
            quote_bar: Some(quote_bar),
            quote_text: Some(muted),
            inline_code_text: Some(code_text),
            inline_code_bg: Some(code_bg),
            code_bg: Some(block_bg),
            code_border: Some(block_border),
            table_head: Some(cell),
            table_stripe: Some(cell),
            list_marker: Some(muted),
            hr: Some(hr),
            link: Some(accent),
            // 1.x 的 H6 与其他标题同为正文色（Momark 默认把 H6 降为次要色）。
            headings: [
                None,
                None,
                None,
                None,
                None,
                Some(if dark {
                    Rgba::hex(0xFCFCFB)
                } else {
                    Rgba::hex(0x242422)
                }),
            ],
            ..Self::default()
        }
    }
}

const fn heading(scale: f32, rule: HeadingRule) -> HeadingStyle {
    HeadingStyle {
        scale,
        weight: None,
        line_height: 1.25,
        margin_top: None,
        margin_bottom: None,
        rule,
        align: HeadingAlign::Left,
        body_font: false,
        letter_spacing: None,
    }
}

impl Default for TypesetStyle {
    fn default() -> Self {
        Self::BUILTIN
    }
}

/// 单个明暗变体解析后的颜色与排版参数。
#[derive(Clone, Debug, PartialEq)]
pub struct ThemeVariant {
    /// 窗口配色。
    pub palette: Palette,
    /// Markdown 配色覆盖。
    pub colors: DocColors,
    /// Markdown 几何参数。
    pub style: TypesetStyle,
}

/// 可供多种渲染器消费的已解析主题。
#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    /// 主题元信息。
    pub meta: ThemeMeta,
    /// 浅色变体。
    pub light: Option<ThemeVariant>,
    /// 深色变体。
    pub dark: Option<ThemeVariant>,
    /// 变体共用的字体。
    pub fonts: ThemeFonts,
}

impl Theme {
    /// 将既有内置配色放入主题模型。
    pub fn builtin(entry: &ThemeEntry) -> Self {
        let dark = entry.palette.dark;
        let momark = is_signature_id(entry.canonical_id);
        let variant = ThemeVariant {
            palette: *entry.palette,
            colors: if momark {
                DocColors::momark(dark)
            } else {
                DocColors::default()
            },
            style: if momark {
                TypesetStyle::MOMARK
            } else {
                TypesetStyle::BUILTIN
            },
        };
        let (light, night) = if dark {
            (None, Some(variant))
        } else {
            (Some(variant), None)
        };
        Self {
            meta: ThemeMeta {
                id: entry.canonical_id.to_owned(),
                name: entry.name.to_owned(),
                version: "1.0.0".to_owned(),
                author: Some("Momark".to_owned()),
                description: None,
                scheme: if dark { Scheme::Dark } else { Scheme::Light },
            },
            light,
            dark: night,
            fonts: ThemeFonts::default(),
        }
    }

    /// 返回与外观对应的变体。
    pub fn variant(&self, dark: bool) -> Option<&ThemeVariant> {
        if dark {
            self.dark.as_ref()
        } else {
            self.light.as_ref()
        }
    }
}
