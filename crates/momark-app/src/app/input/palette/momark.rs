//! 墨记主题的命令面板（1.x `commandPalette`）：命令分「墨记 / 文件 / 编辑 / 视图 / 格式」五组，
//! 「更改主题」「缩放」下钻到二级列表；执行后右上角提示命令名（2 秒）。
//!
//! 1.x 只列这五组里的命令。原生版命令更多：输入关键词时，五组之外命中的命令排在「更多命令」组；
//! 插件命令始终排在最后的「插件」组。

use momark_i18n::t;

use crate::app::App;
use crate::icons::{SvgIcon, momark as ic};
use crate::keymap::Action;

/// 命令所在的分组。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Group {
    Momark,
    File,
    Edit,
    View,
    Format,
    /// 五组之外、按关键词命中的原生命令。
    More,
    /// 插件提供的命令。
    Plugins,
}

impl Group {
    /// 分组标题（1.x `commandPalette.groups.*`）。
    pub(crate) fn label(self) -> &'static str {
        match self {
            Group::Momark => t!("momark-palette-group-momark"),
            Group::File => t!("momark-palette-group-file"),
            Group::Edit => t!("momark-palette-group-edit"),
            Group::View => t!("momark-palette-group-view"),
            Group::Format => t!("momark-palette-group-format"),
            Group::More => t!("momark-palette-group-more"),
            Group::Plugins => t!("momark-palette-group-plugins"),
        }
    }
}

/// 五组中的一条命令执行什么。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Command {
    Run(Action),
    /// 切换常驻显示完整标题（标题轨常驻）。
    HeadingRail,
    /// 同目录文件（浮动文件抽屉）。
    FolderDrawer,
    /// 下钻到二级列表。
    Drill(Drill),
}

/// 可下钻的命令。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Drill {
    Theme,
    Zoom,
}

/// 五组中的一条命令。
#[derive(Debug, Clone, Copy)]
pub(crate) struct Entry {
    pub group: Group,
    pub command: Command,
    /// 显示名（1.x `commands.*` 的文案）。
    label: fn() -> &'static str,
    /// 1.x 原型图标；没有时为 `None`。
    pub icon: Option<&'static SvgIcon>,
}

impl Entry {
    pub(crate) fn label(&self) -> &'static str {
        (self.label)()
    }
}

macro_rules! entry {
    ($group:ident, $command:expr, $label:expr, $icon:expr) => {
        Entry {
            group: Group::$group,
            command: $command,
            label: $label,
            icon: $icon,
        }
    };
}

/// 1.x `PALETTE_GROUP_DEFS` 的五组命令（顺序同 1.x）。原生没有的「打印」「切换标签栏」「文本方向」
/// 不列。
pub(crate) fn entries() -> &'static [Entry] {
    use Action::*;
    use Command::Run;
    static LIST: std::sync::OnceLock<Vec<Entry>> = std::sync::OnceLock::new();
    LIST.get_or_init(|| {
        vec![
            entry!(
                Momark,
                Run(Settings),
                || t!("momark-palette-preferences"),
                Some(&ic::GEAR)
            ),
            entry!(
                File,
                Run(NewFile),
                || t!("momark-palette-new-tab"),
                Some(&ic::PLUS)
            ),
            entry!(
                File,
                Run(OpenFile),
                || t!("momark-palette-open-file"),
                Some(&ic::FOLDER)
            ),
            entry!(
                File,
                Run(OpenFolder),
                || t!("momark-palette-open-folder"),
                Some(&ic::FOLDER)
            ),
            entry!(
                File,
                Run(Save),
                || t!("momark-palette-save"),
                Some(&ic::SAVE)
            ),
            entry!(
                File,
                Run(SaveAs),
                || t!("momark-palette-save-as"),
                Some(&ic::SAVE)
            ),
            entry!(
                File,
                Run(ExportHtml),
                || t!("momark-palette-export-html"),
                Some(&ic::EXPORT)
            ),
            entry!(
                File,
                Run(ExportPdf),
                || t!("momark-palette-export-pdf"),
                Some(&ic::EXPORT)
            ),
            entry!(
                File,
                Run(ExportDocx),
                || t!("momark-palette-export-docx"),
                Some(&ic::EXPORT)
            ),
            entry!(
                File,
                Run(ImportAuto),
                || t!("momark-palette-import-file"),
                Some(&ic::EXPORT)
            ),
            entry!(
                File,
                Run(CloseTab),
                || t!("momark-palette-close-tab"),
                Some(&ic::X)
            ),
            entry!(
                File,
                Run(CloseWindow),
                || t!("momark-palette-close-window"),
                Some(&ic::X)
            ),
            entry!(
                Edit,
                Run(Undo),
                || t!("momark-palette-undo"),
                Some(&ic::UNDO)
            ),
            entry!(
                Edit,
                Run(Redo),
                || t!("momark-palette-redo"),
                Some(&ic::REDO)
            ),
            entry!(
                Edit,
                Run(Find),
                || t!("momark-palette-find"),
                Some(&ic::SEARCH)
            ),
            entry!(
                Edit,
                Run(Replace),
                || t!("momark-palette-replace"),
                Some(&ic::SEARCH)
            ),
            entry!(
                Edit,
                Run(FindInFiles),
                || t!("momark-palette-find-in-folder"),
                Some(&ic::SEARCH)
            ),
            entry!(
                View,
                Run(MarkdownFocusMode),
                || t!("momark-palette-focus-mode"),
                Some(&ic::FOCUS)
            ),
            entry!(
                View,
                Command::HeadingRail,
                || t!("momark-palette-heading-labels"),
                Some(&ic::HASH)
            ),
            entry!(
                View,
                Command::FolderDrawer,
                || t!("momark-palette-folder-drawer"),
                Some(&ic::FOLDER)
            ),
            entry!(
                View,
                Command::Drill(Drill::Theme),
                || t!("momark-palette-change-theme"),
                Some(&ic::SUN)
            ),
            entry!(
                View,
                Command::Drill(Drill::Zoom),
                || t!("momark-palette-zoom"),
                Some(&ic::PLUS)
            ),
            entry!(
                Format,
                Run(MarkdownHeading1),
                || t!("momark-palette-heading-1"),
                Some(&ic::HASH)
            ),
            entry!(
                Format,
                Run(MarkdownBold),
                || t!("momark-palette-bold"),
                Some(&ic::BOLD)
            ),
            entry!(
                Format,
                Run(MarkdownItalic),
                || t!("momark-palette-italic"),
                Some(&ic::ITALIC)
            ),
            entry!(
                Format,
                Run(MarkdownStrikethrough),
                || t!("momark-palette-strike"),
                Some(&ic::ABC)
            ),
            entry!(
                Format,
                Run(MarkdownQuote),
                || t!("momark-palette-quote"),
                Some(&ic::QUOTE)
            ),
            entry!(
                Format,
                Run(MarkdownLink),
                || t!("momark-palette-hyperlink"),
                Some(&ic::LINK)
            ),
            entry!(
                Format,
                Run(MarkdownTable),
                || t!("momark-palette-table"),
                Some(&ic::TABLE)
            ),
            entry!(
                Format,
                Run(MarkdownCodeBlock),
                || t!("momark-palette-code-fence"),
                Some(&ic::CODE)
            ),
            entry!(
                Format,
                Run(MarkdownImage),
                || t!("momark-palette-image"),
                Some(&ic::IMAGE)
            ),
            entry!(
                Format,
                Run(MarkdownMathBlock),
                || t!("momark-palette-math"),
                Some(&ic::GRAPH)
            ),
        ]
    })
}

/// 二级列表中的一项。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DrillItem {
    Run(Action),
    Zoom(u16),
}

impl DrillItem {
    pub(crate) fn label(self) -> String {
        match self {
            DrillItem::Run(action) => action.title().to_owned(),
            DrillItem::Zoom(z) => format!("{z}%"),
        }
    }
}

impl Drill {
    /// 二级列表的标题（即下钻前那条命令的名字）。
    pub(crate) fn label(self) -> &'static str {
        match self {
            Drill::Theme => t!("momark-palette-change-theme"),
            Drill::Zoom => t!("momark-palette-zoom"),
        }
    }

    /// 二级列表的全部项。
    pub(crate) fn items(self) -> Vec<DrillItem> {
        match self {
            Drill::Theme => vec![
                DrillItem::Run(Action::ThemeAuto),
                DrillItem::Run(Action::ThemeLight),
                DrillItem::Run(Action::ThemeDark),
            ],
            Drill::Zoom => crate::app::settings::ZOOM_STEPS
                .iter()
                .map(|&z| DrillItem::Zoom(z))
                .collect(),
        }
    }
}

/// 墨记命令面板的状态（只在墨记主题下打开 `⇧⌘P` 时存在）。
#[derive(Debug, Clone, Default)]
pub(crate) struct MomarkPalette {
    /// 已下钻到的二级列表；在分组列表时为 `None`。
    pub drill: Option<Drill>,
    /// 各分组的起始结果序号与分组（按顺序）；二级列表时为空。
    pub groups: Vec<(usize, Group)>,
}

/// 面板中的一条结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Hit {
    Entry(usize),
    /// 五组之外的原生命令（[`super::palette`] 中的下标）。
    Native(usize),
    /// 插件命令（`plugins.commands()` 中的下标）。
    Plugin(usize),
    /// 二级列表中的一项（[`Drill::items`] 中的下标）。
    DrillItem(usize),
}

/// 把结果序号（`picker.hits` 中存的值）解码成 [`Hit`]。
pub(crate) fn decode(drill: bool, hit: usize) -> Hit {
    if drill {
        return Hit::DrillItem(hit);
    }
    let n = entries().len();
    let p = super::palette().len();
    if hit < n {
        Hit::Entry(hit)
    } else if hit < n + p {
        Hit::Native(hit - n)
    } else {
        Hit::Plugin(hit - n - p)
    }
}

/// 不区分大小写的连续子串匹配（同 1.x `segmentize` 的 `indexOf`）。
pub(crate) fn contains(text: &str, query: &str) -> bool {
    query.is_empty() || text.to_lowercase().contains(&query.to_lowercase())
}

/// 返回 `query` 在 `text` 中每处命中的字符下标（同 1.x 的 `<mark>` 分段）。
pub(crate) fn marks(text: &str, query: &str) -> Vec<usize> {
    let q: Vec<char> = query.trim().to_lowercase().chars().collect();
    if q.is_empty() {
        return Vec::new();
    }
    let lower: Vec<char> = text.chars().flat_map(char::to_lowercase).collect();
    if lower.len() != text.chars().count() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut i = 0;
    while i + q.len() <= lower.len() {
        if lower[i..i + q.len()] == q[..] {
            out.extend(i..i + q.len());
            i += q.len();
        } else {
            i += 1;
        }
    }
    out
}

/// 选中项要执行的操作。
type Run = Box<dyn FnOnce(&mut App)>;

impl App {
    /// 墨记命令面板当前的查询。
    pub(crate) fn momark_palette_query(&self) -> String {
        self.overlays.picker.input.text().trim().to_owned()
    }

    /// 按查询重建墨记命令面板的结果与分组。
    pub(in crate::app) fn momark_palette_refresh(&mut self) {
        let Some(state) = self.overlays.picker.momark.clone() else {
            return;
        };
        let query = self.momark_palette_query();
        self.overlays.picker.recent = 0;
        if let Some(drill) = state.drill {
            self.overlays.picker.hits = drill
                .items()
                .iter()
                .enumerate()
                .filter(|(_, item)| contains(&item.label(), &query))
                .map(|(i, _)| i)
                .collect();
            if let Some(m) = self.overlays.picker.momark.as_mut() {
                m.groups.clear();
            }
            return;
        }
        let mut hits = Vec::new();
        let mut groups: Vec<(usize, Group)> = Vec::new();
        let mut covered: Vec<Action> = Vec::new();
        for (i, entry) in entries().iter().enumerate() {
            if let Command::Run(action) = entry.command {
                covered.push(action);
                if !self.action_available(action) {
                    continue;
                }
            }
            if !contains(entry.label(), &query) {
                continue;
            }
            if groups.last().is_none_or(|g| g.1 != entry.group) {
                groups.push((hits.len(), entry.group));
            }
            hits.push(i);
        }
        let n = entries().len();
        if !query.is_empty() {
            let more: Vec<usize> = super::search_palette(&query)
                .into_iter()
                .filter(|&i| {
                    let action = super::palette()[i];
                    !covered.contains(&action) && self.action_available(action)
                })
                .collect();
            if !more.is_empty() {
                groups.push((hits.len(), Group::More));
                hits.extend(more.into_iter().map(|i| n + i));
            }
        }
        let base = n + super::palette().len();
        let plugins: Vec<usize> = self
            .plugins
            .commands()
            .iter()
            .enumerate()
            .filter(|(_, c)| contains(&c.title, &query) || contains(&c.plugin_name, &query))
            .map(|(i, _)| base + i)
            .collect();
        if !plugins.is_empty() {
            groups.push((hits.len(), Group::Plugins));
            hits.extend(plugins);
        }
        self.overlays.picker.hits = hits;
        if let Some(m) = self.overlays.picker.momark.as_mut() {
            m.groups = groups;
        }
    }

    /// 墨记命令面板中按 `Esc`：二级列表回到分组列表，否则关闭面板。
    pub(in crate::app) fn momark_palette_escape(&mut self) -> bool {
        let Some(state) = self.overlays.picker.momark.as_mut() else {
            return false;
        };
        if state.drill.take().is_some() {
            self.overlays.picker.input.set_text("");
            self.picker_refresh();
            self.relayout();
            self.request_redraw();
            return true;
        }
        false
    }

    /// 执行墨记命令面板中选中的一项。
    pub(in crate::app) fn momark_palette_accept(&mut self) {
        let Some(state) = self.overlays.picker.momark.clone() else {
            return;
        };
        let Some(&hit) = self.overlays.picker.hits.get(self.overlays.picker.selected) else {
            return;
        };
        let (label, run): (String, Run) = match decode(state.drill.is_some(), hit) {
            Hit::DrillItem(i) => {
                let Some(item) = state.drill.and_then(|d| d.items().get(i).copied()) else {
                    return;
                };
                let run: Box<dyn FnOnce(&mut App)> = match item {
                    DrillItem::Run(action) => Box::new(move |app| {
                        app.run_action(action);
                    }),
                    DrillItem::Zoom(z) => Box::new(move |app| app.set_zoom(z)),
                };
                (item.label(), run)
            }
            Hit::Entry(i) => {
                let entry = entries()[i];
                let run: Box<dyn FnOnce(&mut App)> = match entry.command {
                    Command::Drill(drill) => {
                        if let Some(m) = self.overlays.picker.momark.as_mut() {
                            m.drill = Some(drill);
                        }
                        self.overlays.picker.input.set_text("");
                        self.picker_refresh();
                        self.relayout();
                        self.request_redraw();
                        return;
                    }
                    Command::Run(action) => Box::new(move |app| {
                        app.history.commands.retain(|&a| a != action);
                        app.history.commands.insert(0, action);
                        app.history.commands.truncate(5);
                        app.run_action(action);
                    }),
                    Command::HeadingRail => Box::new(|app| app.toggle_heading_rail_pinned()),
                    Command::FolderDrawer => Box::new(|app| app.toggle_folder_drawer()),
                };
                (entry.label().to_owned(), run)
            }
            Hit::Native(i) => {
                let Some(&action) = super::palette().get(i) else {
                    return;
                };
                (
                    action.title().to_owned(),
                    Box::new(move |app| {
                        app.run_action(action);
                    }),
                )
            }
            Hit::Plugin(i) => {
                let Some(command) = self.plugins.commands().get(i).cloned() else {
                    return;
                };
                let title = command.title.clone();
                (title, Box::new(move |app| app.run_plugin_command(&command)))
            }
        };
        self.close_picker();
        run(self);
        // 1.x `notifyExecuted`：右上角提示命令名，2 秒。
        if self.notice.text.is_none() {
            self.notify(crate::app::NoticeKind::Info, label);
            self.notice.until = Some(web_time::Instant::now() + std::time::Duration::from_secs(2));
        }
        self.request_redraw();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_every_occurrence() {
        assert_eq!(marks("Save As", "s"), vec![0, 6]);
        assert_eq!(marks("导出为 HTML", "html"), vec![4, 5, 6, 7]);
        assert!(marks("Save", "").is_empty());
    }

    #[test]
    fn hits_decode_by_range() {
        let n = entries().len();
        assert_eq!(decode(false, 0), Hit::Entry(0));
        assert_eq!(decode(false, n), Hit::Native(0));
        assert_eq!(
            decode(false, n + super::super::palette().len()),
            Hit::Plugin(0)
        );
        assert_eq!(decode(true, 3), Hit::DrillItem(3));
    }
}
