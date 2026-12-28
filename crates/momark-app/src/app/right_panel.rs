//! 墨记右栏：贴窗口右缘的一栏，分「网页 / 标注」两档（与墨记 1.x 的 `.bpanel` 一致）。
//!
//! - 网页档由内置官方插件「浏览器面板」（`momark.browser`）提供：多页标签、后退 / 前进 / 刷新、
//!   地址栏、缩放；网页本身是系统网页视图（`macos::browser`），叠在面板内容区上。
//! - 标注档由「标注」插件（`momark.annotations`）提供。
//! - 宽度规则同 1.x（`panelGeometry.ts`）：默认占可用宽 30%，最小 280px，最大
//!   `min(60% × 可用宽, 可用宽 − 480)`，永远给正文留出至少 480px；拖动分隔条改宽度，双击恢复默认。
//! - 开合：打开 360ms、收起 260ms；内容钉在面板右缘，开合时只有列宽变化。
#![allow(
    clippy::disallowed_methods,
    reason = "右栏会话记录在本机配置目录，不经远端后端"
)]

use std::time::Duration;

use momark_render::Rect;

use super::App;
use crate::app::Drag;
use crate::app::animation::Clock;

/// 打开动画时长（1.x：360ms）。
const OPEN: Duration = Duration::from_millis(360);
/// 收起动画时长（1.x：260ms）。
const CLOSE: Duration = Duration::from_millis(260);
/// 切换档位的总时长：新档位延迟 60ms 后 300ms 滑入（旧档位 130ms 滑出）。
pub(crate) const TAB_SWITCH: Duration = Duration::from_millis(360);
/// 打开时正文淡入的总时长：延迟 50ms 后 240ms。
pub(crate) const OPEN_FADE: Duration = Duration::from_millis(290);
/// 默认宽度占可用宽的比例。
pub(crate) const DEFAULT_RATIO: f32 = 0.3;
/// 最小宽度。
pub(crate) const MIN_WIDTH: f32 = 280.0;
/// 给正文至少留出的宽度。
pub(crate) const EDITOR_MIN: f32 = 480.0;
/// 头部（与标签栏同一行）高度。
pub(crate) const HEAD_H: f32 = 40.0;
/// 网页档第二行：导航与地址栏高度。
pub(crate) const NAV_H: f32 = 36.0;
/// 网页档第三行：多页标签条高度（24px 页签 + 上下 5px）。
pub(crate) const PAGES_H: f32 = 34.0;
/// 左上角圆角。
pub(crate) const RADIUS: f32 = 12.0;
/// 新页默认打开的地址。
pub(crate) const HOME_URL: &str = "https://www.bing.com/";

/// 右栏的档位。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum PanelTab {
    /// 网页。
    #[default]
    Web,
    /// 文档：在编辑区右侧分屏打开另一篇文档（同 1.x 的「文档」档）。
    Doc,
    /// 标注。
    Annotations,
}

/// 右栏里可点的部件。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PanelHit {
    /// 头部分段：切到某一档。
    Segment(PanelTab),
    /// 文档档：打开文件…（在右侧分屏打开）。
    DocOpen,
    /// 文档档：新建文件（在右侧分屏新建）。
    DocNew,
    /// 文档档：最近打开的第几个文件。
    DocRecent(usize),
    /// 文档档：关闭右栏分屏 / 合并分屏（界面已不再单独绘制，保留命中兼容旧入口）。
    #[allow(dead_code)]
    DocUnsplit,
    Back,
    Forward,
    Reload,
    /// 地址栏：点击进入编辑。
    Address,
    /// 页签（下标）。
    Page(usize),
    /// 页签上的关闭钮。
    PageClose(usize),
    /// 新开一页。
    NewPage,
    /// 在系统浏览器中打开当前页。
    OpenExternal,
    /// 「⋯」菜单。
    Menu,
    /// 标注档：输入卡片的输入框、保存、取消。
    AnnotationNote,
    AnnotationSave,
    AnnotationCancel,
    /// 标注档：「当前 / 历史」。
    AnnView(crate::app::annotations::AnnView),
    /// 标注档：第几张卡片（下标进 `annotations.ui.ids`）：单击定位、双击编辑。
    AnnCard(u16),
    /// 标注档：卡片上悬停出现的动作。
    AnnTool(u16, AnnTool),
    /// 就地编辑的输入框、保存、取消。
    AnnEditField,
    AnnEditSave,
    AnnEditCancel,
    /// 「失效（n）」组的展开 / 收起。
    AnnOrphanToggle,
    /// 「上一轮的 n 条可归档」提示条：归档、关闭。
    AnnHintArchive,
    AnnHintClose,
    /// 底条：全局备注、复制未复制的标注、「⋯」菜单与菜单项。
    AnnGlobalOpen,
    AnnCopy,
    AnnMenu,
    AnnMenuArchive(crate::app::annotations::ArchiveWhich),
    /// 全局备注输入区：输入框、保存、取消。
    AnnGlobalField,
    AnnGlobalSave,
    AnnGlobalCancel,
    /// 历史：某一轮的展开 / 收起、整组删除。
    AnnRound(u32),
    AnnRoundDelete(u32),
    /// 历史条目（下标进 `annotations.ui.ids`）：单击定位、定位、恢复、删除。
    AnnHistory(u16),
    AnnHistoryLocate(u16),
    AnnHistoryRestore(u16),
    AnnHistoryDelete(u16),
    /// 历史底条：清空历史。
    AnnClearHistory,
    /// 历史：「只看有变化」开关（隐藏未改动的条目，删除/改写/待比对仍留着）。
    AnnOnlyChanged,
    /// 「⋯」菜单里的「已复制文本」：打开查看抽屉（仅 `copied_text` 非空时有这一项）。
    AnnCopiedTextOpen,
    /// 外部批量修改后自动切到历史的横幅：「返回」「不再自动切换」。
    AnnAutoHistoryRestore,
    AnnAutoHistoryDisable,
}

/// 标注卡片上的行内动作。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AnnTool {
    Edit,
    Locate,
    Recopy,
    Archive,
    Delete,
}

/// 一个网页页签的状态（由网页视图回报）。
#[derive(Debug, Clone, Default)]
pub(crate) struct WebPage {
    /// 页签的稳定编号（网页视图以它为键）。
    pub(crate) id: u64,
    /// 当前地址。
    pub(crate) url: String,
    /// 页面标题（为空时显示域名）。
    pub(crate) title: String,
    /// 是否正在加载。
    pub(crate) loading: bool,
    /// 能否后退、前进。
    pub(crate) can_back: bool,
    pub(crate) can_forward: bool,
    /// 缩放（0.25–3）。
    pub(crate) zoom: f32,
    /// 适应宽度：开启时宿主按视口与内容的实际宽度比例换算 `zoom`，面板宽度变化时重新换算；
    /// 手动缩放（⋯ 菜单或快捷键）会关闭它，同 1.x「手动缩放自动取消适应宽度」。
    pub(crate) fit_width: bool,
    /// 移动端样式：开启时网页视图改用移动端 User-Agent 并重新加载（同 1.x round16），
    /// 关闭时改回桌面端 User-Agent 并重新加载。
    pub(crate) mobile: bool,
    /// 待执行的导航指令（宿主在下一次同步网页视图时执行）。
    pub(crate) pending: Option<WebCommand>,
}

/// 对网页视图的指令。
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum WebCommand {
    Load(String),
    Back,
    Forward,
    Reload,
}

/// 开合动画。
#[derive(Debug, Clone, Copy)]
pub(crate) struct PanelMotion {
    pub(crate) from: f32,
    pub(crate) clock: Clock,
}

/// 右栏状态。
#[derive(Default)]
pub(crate) struct RightPanel {
    /// 是否打开（动画终点）。
    pub(crate) open: bool,
    pub(crate) motion: Option<PanelMotion>,
    /// 切换档位的共享 X 轴过渡（1.x `browserPanel/index.vue`）：（原档位，方向，时钟）。
    pub(crate) tab_switch: Option<(PanelTab, f32, Clock)>,
    /// 打开时正文淡入（1.x `playOpen`：240ms，延迟 50ms）。
    pub(crate) open_fade: Option<Clock>,
    /// 用户拖出的宽度占可用宽的比例；`None` 为默认。
    pub(crate) ratio: Option<f32>,
    pub(crate) tab: PanelTab,
    pub(crate) pages: Vec<WebPage>,
    pub(crate) active: usize,
    next_id: u64,
    /// 地址栏正在编辑时的输入框。
    pub(crate) address: Option<crate::field::TextField>,
    /// 正在拖动分隔条：按下时的鼠标横坐标与面板宽度。
    pub(crate) drag: Option<(f32, f32)>,
    /// 窄窗浮层态（1.x `.overlay`）：可用宽不足以同时放下面板与 480px 正文时，面板浮在正文
    /// 上方，正文宽度不变；按 Esc 收起。每次排布时更新。
    pub(crate) overlay: bool,
    /// 「打开文件…」选中的文件在右侧分屏打开（选择框关闭时用一次）。
    pub(crate) open_into_split: bool,
}

impl RightPanel {
    /// 新开一页并设为当前页。
    pub(crate) fn new_page(&mut self, url: &str) {
        self.next_id += 1;
        self.pages.push(WebPage {
            id: self.next_id,
            url: url.to_owned(),
            zoom: 1.0,
            loading: true,
            pending: Some(WebCommand::Load(url.to_owned())),
            ..WebPage::default()
        });
        self.active = self.pages.len() - 1;
    }

    /// 关闭第 `index` 页。
    pub(crate) fn close_page(&mut self, index: usize) {
        if index >= self.pages.len() {
            return;
        }
        self.pages.remove(index);
        if self.active >= self.pages.len() {
            self.active = self.pages.len().saturating_sub(1);
        } else if index < self.active {
            self.active -= 1;
        }
    }

    /// 当前页。
    pub(crate) fn page(&self) -> Option<&WebPage> {
        self.pages.get(self.active)
    }

    pub(crate) fn page_mut(&mut self) -> Option<&mut WebPage> {
        self.pages.get_mut(self.active)
    }
}

/// 按 1.x 规则计算面板宽度：`avail` 为可用宽。
/// 浮层态面板宽：同停靠态按比例，最窄 280px，左侧至少露出 56px 正文便于点回。
pub(crate) fn overlay_width(avail: f32, ratio: Option<f32>) -> f32 {
    let want = avail * ratio.unwrap_or(DEFAULT_RATIO);
    want.max(MIN_WIDTH).min(avail - 56.0).max(0.0).round()
}

pub(crate) fn panel_width(avail: f32, ratio: Option<f32>) -> f32 {
    let max = (avail * 0.6).min(avail - EDITOR_MIN);
    let want = avail * ratio.unwrap_or(DEFAULT_RATIO);
    want.min(max).max(MIN_WIDTH).round()
}

/// 把地址栏的输入变成地址：带协议的原样用；像域名的补 `https://`；否则当作搜索词。
pub(crate) fn address_to_url(input: &str) -> String {
    let text = input.trim();
    if text.is_empty() {
        return HOME_URL.to_owned();
    }
    let lower = text.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("about:")
    {
        return text.to_owned();
    }
    let looks_like_host = !text.contains(char::is_whitespace)
        && (text.contains('.') || text.starts_with("localhost"))
        && !text.starts_with('.');
    if looks_like_host {
        return format!("https://{text}");
    }
    let mut query = String::new();
    for b in text.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                query.push(*b as char)
            }
            b' ' => query.push('+'),
            _ => query.push_str(&format!("%{b:02X}")),
        }
    }
    format!("https://www.bing.com/search?q={query}")
}

/// 地址的展示：域名与路径分开（展示态域名用正文色、路径用浅色）。
pub(crate) fn split_display(url: &str) -> (String, String) {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    match rest.find('/') {
        Some(i) => {
            let path = &rest[i..];
            let path = if path == "/" { "" } else { path };
            (
                rest[..i].trim_start_matches("www.").to_owned(),
                path.to_owned(),
            )
        }
        None => (rest.trim_start_matches("www.").to_owned(), String::new()),
    }
}

impl App {
    /// 浏览器面板插件是否启用。
    pub(crate) fn browser_plugin_on(&self) -> bool {
        self.plugins.enabled(crate::app::plugins::BROWSER)
    }

    /// 右栏可以打开：至少一档有插件提供。
    pub(crate) fn right_panel_available(&self) -> bool {
        self.browser_plugin_on() || self.plugins.enabled(crate::app::plugins::ANNOTATIONS)
    }

    /// 右栏展开的程度：0 收起，1 完全展开。
    pub(crate) fn right_panel_shown(&self) -> f32 {
        if !self.right_panel_available() {
            return 0.0;
        }
        let target = if self.right_panel.open { 1.0 } else { 0.0 };
        // 1.x `.bpanel` 宽度过渡：打开 360ms `cubic-bezier(0.2, 0, 0, 1)`，
        // 收起 260ms `cubic-bezier(0.4, 0, 0.2, 1)`。
        let curve = if self.right_panel.open {
            crate::theme::CubicBezier::STANDARD
        } else {
            crate::theme::CubicBezier::TAB_INDICATOR
        };
        match self.right_panel.motion {
            Some(m) => m.clock.between_with(m.from, target, curve),
            None => target,
        }
    }

    /// 开合右栏（右上角开关、⌘⌥B）。
    pub(in crate::app) fn toggle_right_panel(&mut self) {
        if !self.right_panel_available() {
            return;
        }
        let from = self.right_panel_shown();
        self.right_panel.open = !self.right_panel.open;
        if self.right_panel.open
            && self.right_panel.tab == PanelTab::Web
            && self.right_panel.pages.is_empty()
        {
            if self.browser_plugin_on() {
                self.right_panel.new_page(HOME_URL);
            } else {
                self.right_panel.tab = PanelTab::Annotations;
            }
        }
        let duration = if self.right_panel.open { OPEN } else { CLOSE };
        self.right_panel.open_fade = if self.right_panel.open {
            self.clock(OPEN_FADE)
        } else {
            None
        };
        self.right_panel.motion = self
            .clock(duration)
            .map(|clock| PanelMotion { from, clock });
        // 收起右栏时，停靠窗格里的编辑器不再可见：焦点退回编辑窗格。
        self.release_docked_focus_for_layout();
        self.relayout();
        self.request_redraw();
    }

    /// 布局：从编辑区一栏右边切出右栏，顶栏、标签栏、编辑区随之变窄。
    pub(super) fn place_right_panel(&mut self) {
        let shown = self.right_panel_shown();
        let available = self.right_panel_available();
        let l = &mut self.layout;
        l.right_panel = Rect::default();
        l.right_panel_visible = Rect::default();
        l.right_panel_divider = Rect::default();
        l.panel_toggle = Rect::default();
        // 右上角开关：钉在编辑区一栏的右上角（开合全程不动），标签栏让出 44px。
        if available && l.tabs.w > 0.0 {
            const TOGGLE: f32 = 32.0;
            l.panel_toggle = Rect::new(
                l.top_bar.right() - 6.0 - TOGGLE,
                l.tabs.y + (l.tabs.h - TOGGLE) / 2.0,
                TOGGLE,
                TOGGLE,
            );
            l.tabs.w = (l.tabs.w - 44.0).max(0.0);
        }
        if shown <= 0.0 {
            return;
        }
        let top = l.top_bar.y;
        let bottom = l.editor.bottom();
        let avail = l.top_bar.right() - l.editor.x.min(l.top_bar.x);
        self.right_panel.overlay = avail - MIN_WIDTH < EDITOR_MIN;
        if self.right_panel.overlay {
            // 窄窗浮层：贴右缘浮在正文上方，正文不让位；左缘随动画揭开。没有分隔条。
            let w = overlay_width(avail, self.right_panel.ratio);
            let right = l.top_bar.right();
            let shown_w = (w * shown).round();
            l.right_panel = Rect::new(right - w, top, w, bottom - top);
            l.right_panel_visible = Rect::new(right - shown_w, top, shown_w, bottom - top);
            return;
        }
        let w = panel_width(avail, self.right_panel.ratio);
        let shrink = (w * shown).round();
        for rect in [&mut l.top_bar, &mut l.tabs, &mut l.editor, &mut l.text] {
            rect.w = (rect.w - shrink).max(0.0);
        }
        l.search.x -= shrink;
        if l.picker.w > 0.0 {
            l.picker.w = l.picker.w.min(l.editor.w - 48.0).max(0.0);
            l.picker.x = (l.editor.x + (l.editor.w - l.picker.w) / 2.0).round();
        }
        // 内容钉在右缘：面板矩形按全宽给出，左边随动画揭开（绘制时裁到可见部分）。
        let right = l.top_bar.right() + shrink;
        l.right_panel = Rect::new(right - w, top, w, bottom - top);
        l.right_panel_visible = Rect::new(right - shrink, top, shrink, bottom - top);
        if shown >= 1.0 {
            // 拖动热区跨在面板左缘两侧：正文一侧 8px、面板一侧 4px。网页档面板内侧被原生
            // 网页视图盖住，那一段由 `macos::browser` 的透明隔板把鼠标事件交还给编辑器。
            const LEFT: f32 = 8.0;
            const RIGHT: f32 = 4.0;
            l.right_panel_divider = Rect::new(
                right - shrink - LEFT,
                top + 12.0,
                LEFT + RIGHT,
                bottom - top - 12.0,
            );
        }
    }

    /// 开始拖动分隔条。
    pub(in crate::app) fn start_right_panel_drag(&mut self, x: f32) {
        self.right_panel.drag = Some((x, self.layout.right_panel.w));
    }

    /// 拖动分隔条：向左拖变宽。
    pub(in crate::app) fn drag_right_panel(&mut self, x: f32) {
        let Some((start_x, start_w)) = self.right_panel.drag else {
            return;
        };
        let l = &self.layout;
        let avail = l.top_bar.right() + l.right_panel_visible.w - l.editor.x.min(l.top_bar.x);
        if avail <= 0.0 {
            return;
        }
        let max = (avail * 0.6).min(avail - EDITOR_MIN);
        let mut w = (start_w + (start_x - x)).clamp(MIN_WIDTH, max.max(MIN_WIDTH));
        // 吸附：⅓、½、默认 30% 三档 ±10px。
        for snap in [1.0 / 3.0, 0.5, DEFAULT_RATIO] {
            let px = avail * snap;
            if (w - px).abs() <= 10.0 && px >= MIN_WIDTH && px <= max {
                w = px;
            }
        }
        self.right_panel.ratio = Some(w / avail);
        self.relayout();
        self.request_redraw();
    }

    /// 双击分隔条：恢复默认宽度。
    pub(in crate::app) fn reset_right_panel_width(&mut self) {
        self.right_panel.ratio = None;
        self.relayout();
        self.request_redraw();
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn narrow_windows_float_the_panel_and_keep_56px_of_text() {
        // 1.x：可用宽 < 760 时浮层，最窄 280，左侧至少露出 56px。
        assert_eq!(super::overlay_width(700.0, None), 280.0);
        assert_eq!(super::overlay_width(320.0, None), 264.0);
        assert_eq!(super::overlay_width(700.0, Some(0.9)), 630.0);
        assert_eq!(super::overlay_width(700.0, Some(0.99)), 644.0);
        assert!(700.0 - super::MIN_WIDTH < super::EDITOR_MIN);
    }

    use super::*;

    #[test]
    fn width_follows_the_1x_rules() {
        // 默认 30%，但不小于 280、不超过 min(60%, 可用宽 − 480)。
        assert_eq!(panel_width(1600.0, None), 480.0);
        assert_eq!(panel_width(800.0, None), 280.0);
        assert_eq!(
            panel_width(1600.0, Some(0.9)),
            960.0_f32.min(1600.0 - 480.0)
        );
        assert_eq!(panel_width(2000.0, Some(0.9)), 1200.0);
    }

    #[test]
    fn address_input_becomes_a_url() {
        assert_eq!(address_to_url("example.com"), "https://example.com");
        assert_eq!(address_to_url("https://a.b/c"), "https://a.b/c");
        assert_eq!(
            address_to_url("rust 教程"),
            "https://www.bing.com/search?q=rust+%E6%95%99%E7%A8%8B"
        );
        assert_eq!(address_to_url("  "), HOME_URL);
        assert_eq!(
            split_display("https://www.example.com/a/b?q"),
            ("example.com".to_owned(), "/a/b?q".to_owned())
        );
        assert_eq!(
            split_display("https://example.com/"),
            ("example.com".to_owned(), String::new())
        );
    }

    #[test]
    fn closing_pages_keeps_a_valid_active_index() {
        let mut p = RightPanel::default();
        p.new_page("https://a");
        p.new_page("https://b");
        p.new_page("https://c");
        p.active = 1;
        p.close_page(0);
        assert_eq!(p.active, 0);
        assert_eq!(p.page().map(|x| x.url.as_str()), Some("https://b"));
        p.close_page(0);
        p.close_page(0);
        assert!(p.page().is_none());
        assert_eq!(p.active, 0);
    }
}

impl App {
    /// 点在右栏里的部件上。
    pub(in crate::app) fn click_right_panel(&mut self, part: PanelHit) {
        let p = &mut self.right_panel;
        match part {
            PanelHit::Segment(tab) => {
                if tab != p.tab {
                    let order = |t: PanelTab| match t {
                        PanelTab::Web => 0,
                        PanelTab::Doc => 1,
                        PanelTab::Annotations => 2,
                    };
                    let dir = if order(tab) > order(p.tab) { 1.0 } else { -1.0 };
                    let from = p.tab;
                    p.tab = tab;
                    self.right_panel.tab_switch =
                        self.clock(TAB_SWITCH).map(|clock| (from, dir, clock));
                }
            }
            PanelHit::DocOpen => {
                p.open_into_split = true;
                self.pick(crate::app::workspace::files::Pick::Open);
            }
            PanelHit::DocNew => {
                self.new_in_right_split();
            }
            PanelHit::DocRecent(i) => {
                if let Some(path) = self.state.recent_files.get(i).cloned() {
                    self.open_in_right_split(&path);
                }
            }
            PanelHit::DocUnsplit => self.unsplit_editor(),
            PanelHit::Back => {
                if let Some(page) = p.page_mut() {
                    page.pending = Some(WebCommand::Back);
                }
            }
            PanelHit::Forward => {
                if let Some(page) = p.page_mut() {
                    page.pending = Some(WebCommand::Forward);
                }
            }
            PanelHit::Reload => {
                if let Some(page) = p.page_mut() {
                    page.pending = Some(WebCommand::Reload);
                }
            }
            PanelHit::Address => {
                let url = p.page().map(|pg| pg.url.clone()).unwrap_or_default();
                self.start_address_edit(&url);
            }
            PanelHit::Page(i) => p.active = i.min(p.pages.len().saturating_sub(1)),
            PanelHit::PageClose(i) => p.close_page(i),
            PanelHit::NewPage => {
                p.new_page(HOME_URL);
                self.start_address_edit("");
            }
            PanelHit::Menu => {
                let at = self
                    .hits
                    .right_panel
                    .iter()
                    .find(|(_, h)| *h == PanelHit::Menu)
                    .map(|(r, _)| (r.right(), r.y + 34.0));
                if let Some(at) = at {
                    self.open_context_menu(
                        crate::app::input::context_menu::MenuTarget::WebPage,
                        at,
                    );
                }
                return;
            }
            PanelHit::AnnotationNote => {
                if self.annotations.composer.is_some() {
                    self.focus = crate::app::Focus::AnnotationNote;
                    let (x, y) = self.pointer.mouse;
                    self.click_field(x, y);
                }
            }
            PanelHit::AnnotationSave => self.commit_annotation(),
            PanelHit::AnnotationCancel => self.cancel_annotation(),
            PanelHit::AnnView(_)
            | PanelHit::AnnCard(_)
            | PanelHit::AnnTool(..)
            | PanelHit::AnnEditField
            | PanelHit::AnnEditSave
            | PanelHit::AnnEditCancel
            | PanelHit::AnnOrphanToggle
            | PanelHit::AnnHintArchive
            | PanelHit::AnnHintClose
            | PanelHit::AnnGlobalOpen
            | PanelHit::AnnCopy
            | PanelHit::AnnMenu
            | PanelHit::AnnMenuArchive(_)
            | PanelHit::AnnGlobalField
            | PanelHit::AnnGlobalSave
            | PanelHit::AnnGlobalCancel
            | PanelHit::AnnRound(_)
            | PanelHit::AnnRoundDelete(_)
            | PanelHit::AnnHistory(_)
            | PanelHit::AnnHistoryLocate(_)
            | PanelHit::AnnHistoryRestore(_)
            | PanelHit::AnnHistoryDelete(_)
            | PanelHit::AnnClearHistory
            | PanelHit::AnnOnlyChanged
            | PanelHit::AnnCopiedTextOpen
            | PanelHit::AnnAutoHistoryRestore
            | PanelHit::AnnAutoHistoryDisable => {
                self.click_annotation_panel(part);
                return;
            }
            PanelHit::OpenExternal => {
                if let Some(url) = p.page().map(|pg| pg.url.clone())
                    && let Err(error) = crate::system::open_url(&url)
                {
                    self.flash(error.to_string());
                }
            }
        }
        // 切离「文档」档：停靠窗格不再显示，键盘焦点退回编辑窗格。
        if matches!(part, PanelHit::Segment(tab) if tab != PanelTab::Doc) {
            self.leave_docked_focus();
        }
        // 右栏停靠文档的占位随档位出现 / 消失，重新排布窗格矩形。
        if matches!(part, PanelHit::Segment(_)) && self.editor.panes.docked().is_some() {
            self.relayout();
        }
        self.request_redraw();
    }

    /// 地址栏进入编辑：全选现有地址。
    pub(in crate::app) fn start_address_edit(&mut self, url: &str) {
        let mut field = crate::field::TextField::default();
        field.insert(url);
        field.select_all();
        self.right_panel.address = Some(field);
        self.focus = crate::app::Focus::Address;
        self.request_redraw();
    }

    /// 地址栏回车：在当前页打开（没有页时新开一页）。
    pub(in crate::app) fn commit_address(&mut self) {
        let Some(field) = self.right_panel.address.take() else {
            return;
        };
        let url = address_to_url(field.text());
        match self.right_panel.page_mut() {
            Some(page) => {
                page.url = url.clone();
                page.loading = true;
                page.pending = Some(WebCommand::Load(url));
            }
            None => self.right_panel.new_page(&url),
        }
        self.focus = crate::app::Focus::Editor;
        self.request_redraw();
    }

    /// 地址栏 Esc 或失焦：放弃编辑。
    pub(in crate::app) fn cancel_address_edit(&mut self) {
        if self.right_panel.address.take().is_some() && self.focus == crate::app::Focus::Address {
            self.focus = crate::app::Focus::Editor;
        }
        self.request_redraw();
    }
}

impl App {
    /// 打开右栏并切到 `tab`（⌘⌥1 / ⌘⌥3）；已在这一档且打开时收起。
    pub(in crate::app) fn show_right_panel_tab(&mut self, tab: PanelTab) {
        let provided = match tab {
            PanelTab::Web => self.browser_plugin_on(),
            PanelTab::Doc => true,
            PanelTab::Annotations => self.plugins.enabled(crate::app::plugins::ANNOTATIONS),
        };
        if !provided {
            return;
        }
        if self.right_panel.open && self.right_panel.tab == tab {
            self.toggle_right_panel();
            return;
        }
        self.right_panel.tab = tab;
        if tab != PanelTab::Doc {
            self.leave_docked_focus();
        }
        if !self.right_panel.open {
            self.toggle_right_panel();
        } else if self.editor.panes.docked().is_some() {
            self.relayout();
        }
        self.request_redraw();
    }

    /// 把右栏切到 `tab` 并确保展开，不判断「已在这一档且打开」——那是
    /// [`App::show_right_panel_tab`] 专属的按钮收起语义。1.x `annotationStore.REVEAL()`：
    /// 工具条「标注」按钮哪怕卡片浮在选区下方创建（不借道右栏输入），也要让右栏背后对齐
    /// 标注档，卡片收起时面板已经候在那；若用 `show_right_panel_tab` 替代，右栏已开在标注
    /// 档时会被当成「再点一次」收起，适得其反。
    pub(in crate::app) fn reveal_right_panel_tab(&mut self, tab: PanelTab) {
        let provided = match tab {
            PanelTab::Web => self.browser_plugin_on(),
            PanelTab::Doc => true,
            PanelTab::Annotations => self.plugins.enabled(crate::app::plugins::ANNOTATIONS),
        };
        if !provided {
            return;
        }
        self.right_panel.tab = tab;
        if tab != PanelTab::Doc {
            self.leave_docked_focus();
        }
        if !self.right_panel.open {
            self.toggle_right_panel();
        } else if self.editor.panes.docked().is_some() {
            self.relayout();
        }
        self.request_redraw();
    }
}

impl App {
    /// 右栏网页「⋯」菜单的命令。
    pub(in crate::app) fn run_web_menu(
        &mut self,
        command: crate::app::input::context_menu::MenuCommand,
    ) {
        use crate::app::input::context_menu::MenuCommand as C;
        let active = self.right_panel.active;
        let url = self
            .right_panel
            .page()
            .map(|p| p.url.clone())
            .unwrap_or_default();
        match command {
            C::WebZoomIn | C::WebZoomOut | C::WebZoomReset => {
                // 菜单仍开着时缩放档位由菜单自身的百分比读数呈现，不再叠加提示条；菜单已关闭
                // （如快捷键触发）时才提示，同 1.x 只在菜单外操作才出 toast。
                let in_web_menu = self.popup().is_some_and(|p| p.web);
                if let Some(page) = self.right_panel.page_mut() {
                    page.zoom = match command {
                        C::WebZoomIn => (page.zoom * 1.1).min(3.0),
                        C::WebZoomOut => (page.zoom / 1.1).max(0.25),
                        _ => 1.0,
                    };
                    // 手动缩放代表用户不想要自动换算的比例，关掉适应宽度（同 1.x）。
                    page.fit_width = false;
                    if !in_web_menu {
                        let percent = (page.zoom * 100.0).round();
                        self.flash(format!("网页缩放 {percent}%"));
                    }
                }
            }
            C::WebOpenExternal => self.click_right_panel(PanelHit::OpenExternal),
            C::WebFitWidth => {
                let in_web_menu = self.popup().is_some_and(|p| p.web);
                if let Some(page) = self.right_panel.page_mut() {
                    page.fit_width = !page.fit_width;
                    if !in_web_menu {
                        let message = if page.fit_width {
                            "已开启适应宽度"
                        } else {
                            "已关闭适应宽度"
                        };
                        self.flash(message);
                    }
                }
            }
            C::WebMobileMode => {
                if let Some(page) = self.right_panel.page_mut() {
                    page.mobile = !page.mobile;
                    page.pending = Some(WebCommand::Reload);
                    let message = if page.mobile {
                        "已切换为移动端样式"
                    } else {
                        "已切换为桌面端样式"
                    };
                    self.flash(message);
                }
            }
            C::WebCopyLink => {
                if !url.is_empty() {
                    self.set_clipboard(url, false);
                    if !self.popup().is_some_and(|p| p.web) {
                        self.flash_done("已复制链接");
                    }
                }
            }
            C::WebClosePage => self.right_panel.close_page(active),
            _ => {}
        }
        self.request_redraw();
    }
}

/// 右栏现场：存在浏览器面板插件的数据目录（`plugin-data/momark.browser/panel.json`）。
#[derive(serde::Serialize, serde::Deserialize, Default)]
struct PanelSession {
    open: bool,
    ratio: Option<f32>,
    annotations_tab: bool,
    pages: Vec<String>,
    active: usize,
}

fn panel_session_path() -> Option<std::path::PathBuf> {
    Some(
        momark_config::files::plugin_data_dir()?
            .join(crate::app::plugins::BROWSER)
            .join("panel.json"),
    )
}

impl App {
    /// 退出或关闭窗口时记下右栏现场。没有状态文件（测试、测量）时不记。
    pub(in crate::app) fn save_right_panel(&self) {
        if self.store.state_path.is_none() {
            return;
        }
        let Some(path) = panel_session_path() else {
            return;
        };
        let p = &self.right_panel;
        let session = PanelSession {
            open: p.open,
            ratio: p.ratio,
            annotations_tab: p.tab == PanelTab::Annotations,
            pages: p
                .pages
                .iter()
                .map(|pg| pg.url.clone())
                .filter(|u| !u.is_empty())
                .collect(),
            active: p.active,
        };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(json) = serde_json::to_vec_pretty(&session) {
            let _ = momark_config::files::write_atomic_bytes(&path, &json);
        }
    }

    /// 启动时恢复右栏现场（不播开合动画）。
    pub(crate) fn restore_right_panel(&mut self) {
        // 启动参数（`MOMARK_OPEN_PANEL`）已经打开了右栏时以它为准。
        if self.store.state_path.is_none() || self.right_panel.open {
            return;
        }
        let Some(path) = panel_session_path() else {
            return;
        };
        let Ok(bytes) = std::fs::read(&path) else {
            return;
        };
        let Ok(session) = serde_json::from_slice::<PanelSession>(&bytes) else {
            return;
        };
        let p = &mut self.right_panel;
        p.ratio = session.ratio;
        p.tab = if session.annotations_tab {
            PanelTab::Annotations
        } else {
            PanelTab::Web
        };
        for url in &session.pages {
            p.new_page(url);
        }
        p.active = session.active.min(p.pages.len().saturating_sub(1));
        p.open = session.open;
    }
}

impl App {
    /// 右栏文档分屏正在显示：有停靠文档，且右栏展开在「文档」档。
    pub(crate) fn docked_panel_visible(&self) -> bool {
        self.editor.panes.docked().is_some()
            && self.right_panel.open
            && self.right_panel.tab == PanelTab::Doc
    }

    /// 当前停靠文档的编号。
    pub(crate) fn docked_doc_id(&self) -> Option<momark_editor::DocumentId> {
        self.editor.docked_doc()
    }

    /// 正在把右栏停靠文档的标题拖向主标签栏：被拖动的文档编号与按下时的鼠标位置。
    /// `Drag` 是 `app` 模块的私有类型，视图层画跟手卡片和投放高亮用这个方法读取，不直接
    /// 匹配该枚举。
    pub(crate) fn right_title_drag(&self) -> Option<(momark_editor::DocumentId, (f32, f32))> {
        match self.pointer.drag {
            Drag::RightDocTitle { doc, start } => Some((doc, start)),
            _ => None,
        }
    }

    /// 前台是右栏停靠窗格时，换回原来的编辑窗格（右栏隐藏、停靠文档关闭、开始打开其他文档等）。
    pub(in crate::app) fn leave_docked_focus(&mut self) {
        let Some(docked) = self.editor.panes.docked() else {
            return;
        };
        if self.editor.panes.focused != docked {
            return;
        }
        let Some(back) = self.editor.return_pane() else {
            return;
        };
        self.focus_pane(back);
    }

    /// 右栏不再显示「文档」档时让出焦点，交给紧随其后的 `relayout` 重新排版。
    pub(in crate::app) fn release_docked_focus_for_layout(&mut self) {
        if self.right_panel.open && self.right_panel.tab == PanelTab::Doc {
            return;
        }
        let Some(docked) = self.editor.panes.docked() else {
            return;
        };
        if self.editor.panes.focused != docked {
            return;
        }
        let Some(back) = self.editor.return_pane() else {
            return;
        };
        self.switch_pane(back);
        self.focus = crate::app::Focus::Editor;
    }

    /// 确保右栏展开并停在「文档」档（不收起）。
    fn ensure_right_panel_doc(&mut self) {
        if !self.right_panel.open {
            self.right_panel.tab = PanelTab::Doc;
            self.toggle_right_panel();
            return;
        }
        if self.right_panel.tab != PanelTab::Doc {
            let order = |t: PanelTab| match t {
                PanelTab::Web => 0,
                PanelTab::Doc => 1,
                PanelTab::Annotations => 2,
            };
            let dir = if order(PanelTab::Doc) > order(self.right_panel.tab) {
                1.0
            } else {
                -1.0
            };
            let from = self.right_panel.tab;
            self.right_panel.tab = PanelTab::Doc;
            self.right_panel.tab_switch = self.clock(TAB_SWITCH).map(|clock| (from, dir, clock));
            self.request_redraw();
        }
    }

    /// 在右栏「文档」档打开 `path`（同 1.x）：停靠在右栏里，单篇文档；左侧标签保持不变。
    pub(in crate::app) fn open_in_right_split(&mut self, path: &std::path::Path) {
        self.open_in_right_split_with(path, false);
    }

    /// 把标签栏里的标签拖进右栏：同 [`Self::open_in_right_split`]；拖出的是左侧当前标签时，
    /// 左侧落到相邻标签（同 1.x `DRAG_TO_SPLIT`）。
    pub(in crate::app) fn open_in_right_split_from_tab(&mut self, path: &std::path::Path) {
        self.open_in_right_split_with(path, true);
    }

    fn open_in_right_split_with(&mut self, path: &std::path::Path, from_tab: bool) {
        self.leave_docked_focus();
        let prev = self.editor.active().map(|d| d.id);
        let canonical = momark_editor::canonical_path(path);
        let existing = self
            .editor
            .documents
            .iter()
            .find(|d| d.path.as_deref() == Some(canonical.as_path()))
            .map(|d| d.id);
        // 同一篇已经在右栏里：只保证右栏显示「文档」档并聚焦右栏编辑区。
        if existing.is_some() && existing == self.editor.docked_doc() {
            self.ensure_right_panel_doc();
            if let Some(docked) = self.editor.panes.docked()
                && self.editor.panes.focused != docked
            {
                self.switch_pane(docked);
                self.focus = crate::app::Focus::Editor;
                self.load_active_in_background();
                self.relayout();
                self.request_redraw();
            }
            return;
        }
        let doc_id = match existing {
            Some(id) => id,
            None => {
                let index = self.editor.open_pending(path);
                let id = self.editor.documents[index].id;
                self.load_in_background(index);
                self.load_document_attribution(id);
                self.note_opened_file(path);
                id
            }
        };
        // 同 1.x keepCurrent：左侧保持原来的当前文档；左侧原本没有文档时新文档成为其当前标签。
        if let Some(prev) = prev {
            if let Some(index) = self
                .editor
                .index_of(prev)
                .filter(|&i| i < self.editor.tab_count())
            {
                self.editor.active = Some(index);
            }
        } else if let Some(index) = self.editor.index_of(doc_id) {
            let index = self.editor.bring(index);
            self.editor.active = Some(index);
        }
        // 文档必须在编辑窗格的标签里（停靠文档同时保留一个编辑窗格标签，关闭分屏即回到标签栏）。
        let in_main = self
            .editor
            .index_of(doc_id)
            .is_some_and(|i| i < self.editor.tab_count());
        if !in_main && let Some(index) = self.editor.index_of(doc_id) {
            self.editor.bring(index);
        }
        // 拖进右栏的是左侧当前标签：左侧切到相邻标签（没有别的标签时左右同开同一篇）。
        if from_tab
            && Some(doc_id) == prev
            && self.editor.tab_count() > 1
            && let Some(at) = self
                .editor
                .index_of(doc_id)
                .filter(|&i| i < self.editor.tab_count())
        {
            let next = if at + 1 < self.editor.tab_count() {
                Some(at + 1)
            } else {
                at.checked_sub(1)
            };
            if let Some(index) = next {
                self.editor.active = Some(index);
            }
        }
        self.dock_doc(doc_id);
    }

    /// 在右栏「文档」档新建未命名文档（同 1.x 新建：只进右侧分屏，左侧保持原文档）。
    pub(in crate::app) fn new_in_right_split(&mut self) {
        self.leave_docked_focus();
        let prev = self.editor.active().map(|d| d.id);
        let index = self.editor.new_untitled_note();
        let doc_id = self.editor.documents[index].id;
        if let Some(prev) = prev
            && let Some(index) = self
                .editor
                .index_of(prev)
                .filter(|&i| i < self.editor.tab_count())
        {
            self.editor.active = Some(index);
        }
        self.dock_doc(doc_id);
    }

    /// 把文档停靠进右栏并聚焦右栏编辑区；旧停靠文档回到编辑窗格标签（不丢未保存内容）。
    fn dock_doc(&mut self, doc_id: momark_editor::DocumentId) {
        if let Some(old) = self.editor.docked_doc() {
            let in_main = self
                .editor
                .index_of(old)
                .is_some_and(|i| i < self.editor.tab_count());
            if !in_main && let Some(index) = self.editor.index_of(old) {
                self.editor.bring(index);
            }
            self.editor.undock();
        }
        let from = self.editor.panes.focused;
        let pane = self.editor.dock(doc_id, from);
        self.ensure_right_panel_doc();
        if let Some(docked) = pane
            && self.editor.panes.focused != docked
        {
            self.switch_pane(docked);
        }
        self.focus = crate::app::Focus::Editor;
        self.load_active_in_background();
        self.relayout();
        self.request_redraw();
    }

    /// 关闭右栏分屏文档（同 1.x 顶栏右侧 × / 拖回）：文档回到编辑窗格标签并成为当前标签。
    pub(in crate::app) fn close_right_doc(&mut self) {
        let Some(docked) = self.editor.panes.docked() else {
            return;
        };
        let doc = self.editor.docked_doc();
        if self.editor.panes.focused == docked
            && let Some(back) = self.editor.return_pane()
        {
            self.switch_pane(back);
        }
        self.editor.undock();
        self.forget_closed_panes();
        if let Some(doc) = doc
            && let Some(index) = self.editor.index_of(doc)
        {
            self.activate_tab(index);
        } else {
            self.relayout();
            self.request_redraw();
        }
    }

    /// 与左侧交换（同 1.x 顶栏竖线 ⇄）：右侧文档到左侧当前，左侧当前文档进右侧分屏。
    pub(in crate::app) fn swap_split_docs(&mut self) {
        let Some(docked) = self.editor.panes.docked() else {
            return;
        };
        let main = if self.editor.panes.focused == docked {
            let Some(back) = self.editor.return_pane() else {
                return;
            };
            back
        } else {
            self.editor.panes.focused
        };
        if self.editor.swap_docked(main) {
            self.focus = crate::app::Focus::Editor;
            self.relayout();
            self.request_redraw();
        }
    }
}
