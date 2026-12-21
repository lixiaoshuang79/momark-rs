//! 设置中「插件」页的几何计算：概览工具条、插件卡片（徽章、权限、开关与操作按钮）。
//!
//! 数据来自插件管理器（`momark-plugins`）的列表快照 `app.plugins.infos`：内置官方插件在前，
//! 外部安装的插件随后。

use momark_ext::permissions::RiskLevel;
use momark_i18n::t;
use momark_render::{FontKind, Rect};

use super::agent::{CARD_GAP, CARD_PAD_X, CARD_PAD_Y};
use super::{
    SETTINGS_BOTTOM, SETTINGS_DESC_LINE, SETTINGS_PAD, SETTINGS_SWITCH_H, SETTINGS_SWITCH_W,
    Setting, SettingsPart, wrap_text,
};
use crate::app::App;
use crate::app::plugins::PluginOp;

const PILL_H: f32 = 20.0;
const ACTION_BTN_H: f32 = 26.0;
const BTN_GAP: f32 = 8.0;
const PILL_GAP: f32 = 6.0;

/// 徽章的配色。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PillTone {
    /// 中性：灰底。
    Plain,
    /// 强调：官方认证（主题强调色）。
    Accent,
    /// 警示：高风险。
    Warn,
}

pub(crate) struct ExtActionButton {
    pub(crate) rect: Rect,
    pub(crate) label: String,
    pub(crate) part: SettingsPart,
    /// 主要操作（实心强调色）。
    pub(crate) primary: bool,
}

pub(crate) struct ExtOverviewCard {
    pub(crate) rect: Rect,
    pub(crate) title: &'static str,
    pub(crate) desc_lines: Vec<String>,
    pub(crate) desc_top: f32,
    pub(crate) buttons: Vec<ExtActionButton>,
}

pub(crate) struct ExtItemCard {
    pub(crate) rect: Rect,
    pub(crate) title: String,
    pub(crate) meta: String,
    pub(crate) pills: Vec<(String, Rect, PillTone)>,
    pub(crate) desc_lines: Vec<String>,
    pub(crate) desc_top: f32,
    pub(crate) toggle: Option<(Rect, bool)>,
    /// 说明文字之后的提示行（如「需要授权」），用强调色。
    pub(crate) notice_line: Option<usize>,
    /// 从这一行起是加载错误（主题、语言包等资源载入失败），用错误色。
    pub(crate) error_from: Option<usize>,
    pub(crate) buttons: Vec<ExtActionButton>,
}

/// 「插件」页完整几何，供绘制、滚动范围与鼠标点击共用。
pub(crate) struct ExtensionsLayout {
    pub(crate) overview: ExtOverviewCard,
    pub(crate) items: Vec<ExtItemCard>,
    pub(crate) empty_card: Option<(Rect, Vec<String>, f32)>,
    pub(crate) content_h: f32,
    pub(crate) body: Rect,
    pub(crate) parts: Vec<(Rect, SettingsPart)>,
}

impl ExtensionsLayout {
    /// 返回正文的最大滚动量（逻辑像素）。
    pub(crate) fn max_scroll(&self) -> f32 {
        (self.content_h - self.body.h).max(0.0)
    }

    /// 返回窗口坐标 `(x, y)` 处的可交互部件。
    pub(crate) fn part_at(&self, x: f32, y: f32) -> Option<SettingsPart> {
        if !self.body.contains(x, y) {
            return None;
        }
        self.parts
            .iter()
            .find(|(rect, _)| rect.contains(x, y))
            .map(|&(_, part)| part)
    }
}

fn risk_label(risk: RiskLevel) -> (&'static str, PillTone) {
    match risk {
        RiskLevel::Low => (t!("settings-plugins-risk-low"), PillTone::Plain),
        RiskLevel::Medium => (t!("settings-plugins-risk-medium"), PillTone::Plain),
        RiskLevel::High => (t!("settings-plugins-risk-high"), PillTone::Warn),
        RiskLevel::Critical => (t!("settings-plugins-risk-critical"), PillTone::Warn),
    }
}

/// 用给定测量函数计算「插件」页几何。
pub(crate) fn compute(
    app: &App,
    body: Rect,
    measure: &mut dyn FnMut(FontKind, f32, &str) -> f32,
) -> ExtensionsLayout {
    let x = body.x + SETTINGS_PAD;
    let card_w = (body.w - SETTINGS_PAD * 2.0).max(0.0);
    let inner_w = (card_w - CARD_PAD_X * 2.0).max(0.0);
    let ui_size = app.fonts.ui;
    let small_size = app.fonts.ui_small;
    let scroll = crate::layout::drawn_scroll(app.settings.scroll).max(0.0);
    let start_y = body.y + 4.0 - scroll;

    let mut y = start_y;
    let mut parts = Vec::new();

    // 1. 顶部概览与工具条：安装插件…、打开目录、重新加载（从右往左排）。
    let ov_title = t!("settings-page-extensions");
    let mut buttons = Vec::new();
    let mut btn_right = x + card_w - CARD_PAD_X;
    let mut push_button = |label: &str,
                           part: SettingsPart,
                           primary: bool,
                           right: &mut f32,
                           parts: &mut Vec<(Rect, SettingsPart)>| {
        let w = measure(FontKind::Ui, small_size, label) + 20.0;
        let rect = Rect::new(*right - w, y + CARD_PAD_Y - 2.0, w, ACTION_BTN_H);
        parts.push((rect, part));
        *right = rect.x - BTN_GAP;
        ExtActionButton {
            rect,
            label: label.to_owned(),
            part,
            primary,
        }
    };
    buttons.push(push_button(
        t!("settings-extensions-reload"),
        SettingsPart::Action(Setting::ExtensionsReload),
        false,
        &mut btn_right,
        &mut parts,
    ));
    #[cfg(not(target_arch = "wasm32"))]
    {
        buttons.push(push_button(
            t!("settings-extensions-open-dir"),
            SettingsPart::Action(Setting::ExtensionsDirectory),
            false,
            &mut btn_right,
            &mut parts,
        ));
        buttons.push(push_button(
            t!("settings-plugins-install"),
            SettingsPart::PluginInstall,
            true,
            &mut btn_right,
            &mut parts,
        ));
    }

    let desc_top = y + CARD_PAD_Y + 34.0;
    let desc_lines: Vec<String> = wrap_text(t!("settings-extensions-beta-notice"), inner_w, |s| {
        measure(FontKind::Ui, small_size, s)
    })
    .into_iter()
    .map(str::to_owned)
    .collect();
    let desc_h = (desc_lines.len().max(1) as f32) * SETTINGS_DESC_LINE;
    let ov_h = (desc_top + desc_h - y) + CARD_PAD_Y;
    let overview = ExtOverviewCard {
        rect: Rect::new(x, y, card_w, ov_h),
        title: ov_title,
        desc_lines,
        desc_top,
        buttons,
    };
    y = overview.rect.bottom() + CARD_GAP;

    // 2. 插件卡片或空状态卡片。
    let infos = &app.plugins.infos;
    let mut items = Vec::with_capacity(infos.len());
    let mut empty_card = None;

    if infos.is_empty() {
        let edesc_top = y + CARD_PAD_Y + 26.0;
        let edesc_lines: Vec<String> =
            wrap_text(t!("settings-extensions-empty-desc"), inner_w, |s| {
                measure(FontKind::Ui, small_size, s)
            })
            .into_iter()
            .map(str::to_owned)
            .collect();
        let edesc_h = (edesc_lines.len().max(1) as f32) * SETTINGS_DESC_LINE;
        let eh = (edesc_top + edesc_h - y) + CARD_PAD_Y;
        empty_card = Some((Rect::new(x, y, card_w, eh), edesc_lines, edesc_top));
        y += eh;
    } else {
        for (idx, info) in infos.iter().enumerate() {
            let title = if info.name.is_empty() {
                info.id.clone()
            } else {
                info.name.clone()
            };
            let title_w = measure(FontKind::Ui, ui_size, &title);

            // 徽章：认证、来源（内置）、风险。
            let mut pill_specs: Vec<(String, PillTone)> = Vec::new();
            if info.official {
                pill_specs.push((t!("settings-plugins-official").to_owned(), PillTone::Accent));
            } else {
                pill_specs.push((
                    t!("settings-plugins-third-party").to_owned(),
                    PillTone::Plain,
                ));
            }
            if matches!(info.source, momark_plugins::Source::Builtin) {
                pill_specs.push((t!("settings-plugins-builtin").to_owned(), PillTone::Plain));
            }
            // 内置官方插件随程序审核发布，不标风险；外部插件标出风险等级。
            if !matches!(info.source, momark_plugins::Source::Builtin) {
                let (label, tone) = risk_label(info.risk);
                pill_specs.push((label.to_owned(), tone));
            }
            let pill_limit = x + card_w - CARD_PAD_X - SETTINGS_SWITCH_W - 10.0;
            let mut pill_x = x + CARD_PAD_X + title_w + 8.0;
            let mut pills = Vec::new();
            for (label, tone) in pill_specs {
                let w = measure(FontKind::Ui, small_size, &label) + 14.0;
                if pill_x + w > pill_limit {
                    break;
                }
                pills.push((
                    label,
                    Rect::new(pill_x, y + CARD_PAD_Y + 1.0, w, PILL_H),
                    tone,
                ));
                pill_x += w + PILL_GAP;
            }

            let mut meta = format!("{} · v{}", info.id, info.version);
            if !info.author.is_empty() {
                meta.push_str(" · ");
                meta.push_str(&info.author);
            }

            let toggle = if info.needs_grant {
                None
            } else {
                let track = Rect::new(
                    x + card_w - CARD_PAD_X - SETTINGS_SWITCH_W,
                    y + CARD_PAD_Y + (22.0 - SETTINGS_SWITCH_H) / 2.0,
                    SETTINGS_SWITCH_W,
                    SETTINGS_SWITCH_H,
                );
                parts.push((track, SettingsPart::ExtensionToggle(idx)));
                Some((track, info.enabled))
            };

            // 说明、权限与提示。
            let idesc_top = y + CARD_PAD_Y + 46.0;
            let mut idesc_lines = Vec::new();
            let mut wrap_into = |text: &str, out: &mut Vec<String>| {
                for line in wrap_text(text, inner_w, |s| measure(FontKind::Ui, small_size, s)) {
                    out.push(line.to_owned());
                }
            };
            if !info.description.is_empty() {
                wrap_into(&info.description, &mut idesc_lines);
            }
            let mut notice_line = None;
            if info.needs_grant {
                notice_line = Some(idesc_lines.len());
                idesc_lines.push(t!("settings-plugins-needs-grant").to_owned());
            }
            let perms = momark_plugins::cli::permission_lines(&info.manifest);
            if !perms.is_empty() && !matches!(info.source, momark_plugins::Source::Builtin) {
                let list = perms.join("；");
                wrap_into(
                    &t!("settings-plugins-permissions", list = list),
                    &mut idesc_lines,
                );
            }
            let mut error_from = None;
            if let Some(entry) = app
                .extensions
                .entries
                .iter()
                .find(|e| e.id == info.id && !e.errors.is_empty())
            {
                error_from = Some(idesc_lines.len());
                wrap_into(&entry.errors.join("；"), &mut idesc_lines);
            }
            if idesc_lines.is_empty() {
                idesc_lines.push(String::new());
            }
            let idesc_h = idesc_lines.len() as f32 * SETTINGS_DESC_LINE;

            // 操作按钮：授权、回退、卸载（从左往右）。
            let mut ops: Vec<(String, PluginOp, bool)> = Vec::new();
            if info.needs_grant {
                ops.push((
                    t!("settings-plugins-grant").to_owned(),
                    PluginOp::Grant,
                    true,
                ));
            }
            if let Some(prev) = &info.previous {
                ops.push((
                    t!("settings-plugins-rollback", version = prev.as_str()),
                    PluginOp::Rollback,
                    false,
                ));
            }
            if !matches!(info.source, momark_plugins::Source::Builtin) {
                ops.push((
                    t!("settings-plugins-uninstall").to_owned(),
                    PluginOp::Uninstall,
                    false,
                ));
            }
            let mut buttons = Vec::new();
            let mut card_h = (idesc_top + idesc_h - y) + CARD_PAD_Y;
            if !ops.is_empty() {
                let row_y = idesc_top + idesc_h + 8.0;
                let mut bx = x + CARD_PAD_X;
                for (label, op, primary) in ops {
                    let w = measure(FontKind::Ui, small_size, &label) + 20.0;
                    let rect = Rect::new(bx, row_y, w, ACTION_BTN_H);
                    let part = SettingsPart::PluginOp(idx, op);
                    parts.push((rect, part));
                    buttons.push(ExtActionButton {
                        rect,
                        label,
                        part,
                        primary,
                    });
                    bx += w + BTN_GAP;
                }
                card_h = (row_y + ACTION_BTN_H - y) + CARD_PAD_Y;
            }

            items.push(ExtItemCard {
                rect: Rect::new(x, y, card_w, card_h),
                title,
                meta,
                pills,
                desc_lines: idesc_lines,
                desc_top: idesc_top,
                toggle,
                notice_line,
                error_from,
                buttons,
            });
            y += card_h + CARD_GAP;
        }
        y -= CARD_GAP;
    }

    let content_h = (y - start_y) + 4.0 + SETTINGS_BOTTOM;
    ExtensionsLayout {
        overview,
        items,
        empty_card,
        content_h,
        body,
        parts,
    }
}
