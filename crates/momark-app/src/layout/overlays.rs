//! 浮在编辑区上的几样东西的几何：查找条、跳转条、快速打开面板。

use super::*;
use momark_i18n::t;

/// 查找条中的按钮。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchButton {
    /// 展开或收起替换。
    Expand,
    /// 区分大小写。
    Case,
    /// 全字匹配。
    Word,
    /// 使用正则表达式。
    Regex,
    /// 跳到上一个匹配。
    Prev,
    /// 跳到下一个匹配。
    Next,
    /// 只显示有匹配的行。
    Filter,
    /// 关闭查找条。
    Close,
    /// 替换当前匹配。
    ReplaceOne,
    /// 替换全部匹配。
    ReplaceAll,
}

/// 悬停提示里名字和快捷键之间的分隔符：提示画成「名字 … 快捷键」两栏，快捷键是右边的淡色字，
/// 不加括号。
pub const TIP_KEY: char = '\t';

/// 返回悬停提示文字：名字，后面隔着 [`TIP_KEY`] 是快捷键（取自键位表）；没有快捷键时只返回
/// 名字。
pub fn with_key(name: &str, action: Option<Action>) -> String {
    match action.and_then(keymap::shortcut) {
        Some(key) => format!("{name}{TIP_KEY}{key}"),
        None => name.to_owned(),
    }
}

impl SearchButton {
    /// 返回悬停提示文字（含快捷键），查找条和全局搜索面板共用。
    ///
    /// 「上一个」「下一个」显示输入框中的 `⇧↩` 和 `↩`，而不是 `⌘G`：焦点在查找输入框时可
    /// 直接使用这两个键，用户更容易发现。
    pub fn label(self) -> String {
        let enter = |shift: bool| {
            let mods = if shift { Mods::SHIFT } else { Mods::NONE };
            Stroke {
                key: KeyCode::Enter,
                mods,
            }
            .label(Os::CURRENT)
        };
        match self {
            SearchButton::Expand => t!("workspace-find-toggle-replace").to_owned(),
            SearchButton::Case => {
                with_key(t!("workspace-find-match-case"), Some(Action::ToggleCase))
            }
            SearchButton::Word => {
                with_key(t!("workspace-find-whole-word"), Some(Action::ToggleWord))
            }
            SearchButton::Regex => {
                with_key(t!("workspace-find-use-regex"), Some(Action::ToggleRegex))
            }
            SearchButton::Prev => {
                format!("{}{TIP_KEY}{}", t!("workspace-find-previous"), enter(true))
            }
            SearchButton::Next => format!("{}{TIP_KEY}{}", t!("workspace-find-next"), enter(false)),
            SearchButton::Filter => {
                with_key(t!("workspace-find-filter-lines"), Some(Action::FilterLines))
            }
            SearchButton::Close => format!(
                "{}{TIP_KEY}{}",
                t!("workspace-find-close"),
                Stroke {
                    key: KeyCode::Escape,
                    mods: Mods::NONE
                }
                .label(Os::CURRENT)
            ),
            SearchButton::ReplaceOne => {
                with_key(t!("workspace-find-replace"), Some(Action::ReplaceOne))
            }
            SearchButton::ReplaceAll => {
                with_key(t!("workspace-find-replace-all"), Some(Action::ReplaceAll))
            }
        }
    }
}

/// 分支、位置选择器顶部一行的高度（逻辑像素）：`BUTTON_SMALL` 高的搜索框，上面留 6、下面留 4。
pub const MENU_PICKER_BAR: f32 = 34.0;
/// 分支、位置选择器列表下方的留白（逻辑像素）：和搜索框下面留的一样。
pub const MENU_PICKER_PAD: f32 = 4.0;

/// 墨记命令面板的宽度（1.x `.palette-panel { width: 540px }`）。
pub const MOMARK_PALETTE_W: f32 = 540.0;
/// 墨记命令面板的最大高度（1.x `max-height: 480px`）。
pub const MOMARK_PALETTE_MAX_H: f32 = 480.0;
/// 墨记命令面板输入行的高度：上下内距各 13、14px 输入框一行 17，加 1px 底线。
pub const MOMARK_PALETTE_BAR: f32 = 44.0;
/// 墨记命令面板列表四周的内距（1.x `.list { padding: 6px }`）。
pub const MOMARK_PALETTE_PAD: f32 = 6.0;
/// 墨记命令面板的行高（1.x `.item { height: 36px }`）。
pub const MOMARK_PALETTE_ROW: f32 = 36.0;
/// 墨记命令面板分组标题的高度：上内距 12、11px 一行 13、下内距 4。
pub const MOMARK_PALETTE_HEAD: f32 = 29.0;
/// 墨记命令面板「没有匹配」区块的高度：上下内距各 44，两行 14px×1.7。
pub const MOMARK_PALETTE_EMPTY: f32 = 136.0;

/// 快速打开面板（⌘P）的几何：上方是输入框所在的一行，下方是结果列表。
///
/// 绘制、点击和滚动都用这份几何，保证绘制位置与点击位置一致。列表上下各留 [`PICKER_PAD`] 的留白，
/// 滚动的行裁剪在留白以内。
#[derive(Debug, Clone, Copy)]
pub struct PickerParts {
    /// 输入框所在的一行；位置浮窗中是标题行。
    pub bar: Rect,
    /// 分支选择器输入框下面拉取、推送、获取的一行；其他面板没有，高度为 0。
    pub actions: Rect,
    /// 结果列表区域，不含上下留白。
    pub list: Rect,
    /// Height of each result row.
    pub row_height: f32,
    /// 位置浮窗底部显示完整路径的一栏；快速打开面板没有，高度为 0。
    pub footer: Rect,
    /// 列表中的分组标题（墨记命令面板）；其他面板没有。
    pub heads: PickerHeads,
}

/// 结果列表中的分组标题：每个标题占 `height` 高，排在所在分组第一行的上方。最多 8 组。
#[derive(Debug, Clone, Copy, Default)]
pub struct PickerHeads {
    starts: [u32; 8],
    n: u8,
    /// 每个标题的高度（逻辑像素）。
    pub height: f32,
}

impl PickerHeads {
    /// 各分组第一行的序号 `starts`（升序）与标题高度 `height`。
    pub fn new(starts: impl IntoIterator<Item = usize>, height: f32) -> Self {
        let mut heads = PickerHeads {
            height,
            ..Default::default()
        };
        for start in starts.into_iter().take(8) {
            heads.starts[heads.n as usize] = start as u32;
            heads.n += 1;
        }
        heads
    }

    /// 各分组第一行的序号。
    pub fn starts(&self) -> impl Iterator<Item = usize> + '_ {
        self.starts[..self.n as usize].iter().map(|&s| s as usize)
    }

    /// 第 `index` 行之上（含它自己所在分组）有几个标题。
    fn before(&self, index: usize) -> usize {
        self.starts().filter(|&s| s <= index).count()
    }

    /// 第 `index` 行是否是某个分组的第一行。
    pub fn starts_group(&self, index: usize) -> bool {
        self.starts().any(|s| s == index)
    }
}

impl PickerParts {
    /// 根据面板卡片的矩形 `card` 计算各部件的位置。
    pub fn new(card: Rect) -> PickerParts {
        Self::with_footer(card, 0.0)
    }

    /// 根据位置浮窗（定义、用法、书签）的矩形 `card` 计算各部件的位置：比快速打开面板多一条
    /// 高 [`PLACES_FOOTER`] 的底栏。
    pub fn places(card: Rect) -> PickerParts {
        Self::with_footer(card, PLACES_FOOTER)
    }

    /// 根据分支、位置选择器的矩形 `card` 计算各部件的位置：顶部是内嵌搜索框的一行，下面是高
    /// `actions` 的一行操作（没有时为 0），列表紧接在下面，再往下是高 `footer` 的底栏。
    pub fn menu(card: Rect, actions: f32, footer: f32) -> PickerParts {
        let bar = MENU_PICKER_BAR.min(card.h);
        let actions = actions.min((card.h - bar).max(0.0));
        let top = bar + actions;
        let footer = footer.min((card.h - top).max(0.0));
        let list = (card.h - top - MENU_PICKER_PAD - footer).max(0.0);
        PickerParts {
            bar: Rect::new(card.x, card.y, card.w, bar),
            actions: Rect::new(card.x, card.y + bar, card.w, actions),
            list: Rect::new(card.x, card.y + top, card.w, list),
            row_height: PICKER_ROW,
            footer: Rect::new(card.x, card.bottom() - footer, card.w, footer),
            heads: PickerHeads::default(),
        }
    }

    /// 墨记主题的命令面板（1.x `.palette-panel`）：输入行高 [`MOMARK_PALETTE_BAR`]（含底线），
    /// 列表四周留 [`MOMARK_PALETTE_PAD`]，行高 [`MOMARK_PALETTE_ROW`]，分组标题见 `heads`。
    pub fn momark(card: Rect, heads: PickerHeads) -> PickerParts {
        let bar = MOMARK_PALETTE_BAR.min(card.h);
        let pad = MOMARK_PALETTE_PAD;
        PickerParts {
            bar: Rect::new(card.x, card.y, card.w, bar),
            actions: Rect::new(card.x, card.y + bar, card.w, 0.0),
            list: Rect::new(
                card.x + pad,
                card.y + bar + pad,
                (card.w - 2.0 * pad).max(0.0),
                (card.h - bar - 2.0 * pad).max(0.0),
            ),
            row_height: MOMARK_PALETTE_ROW,
            footer: Rect::new(card.x, card.bottom(), card.w, 0.0),
            heads,
        }
    }

    /// 第 `index` 行顶边相对列表内容顶端的位置（逻辑像素，未减滚动量）。
    pub fn top_of(&self, index: usize) -> f32 {
        index as f32 * self.row_height + self.heads.before(index) as f32 * self.heads.height
    }

    /// `count` 行结果（连同分组标题）的总高度。
    pub fn content(&self, count: usize) -> f32 {
        if count == 0 {
            return 0.0;
        }
        self.top_of(count - 1) + self.row_height
    }

    fn with_footer(card: Rect, footer: f32) -> PickerParts {
        let footer = footer.min((card.h - BAR_HEIGHT).max(0.0));
        PickerParts {
            bar: Rect::new(card.x, card.y, card.w, BAR_HEIGHT.min(card.h)),
            actions: Rect::new(card.x, card.y + BAR_HEIGHT.min(card.h), card.w, 0.0),
            row_height: PICKER_ROW,
            list: Rect::new(
                card.x,
                card.y + BAR_HEIGHT + PICKER_PAD,
                card.w,
                (card.h - BAR_HEIGHT - 2.0 * PICKER_PAD - footer).max(0.0),
            ),
            footer: Rect::new(card.x, card.bottom() - footer, card.w, footer),
            heads: PickerHeads::default(),
        }
    }

    /// 返回第 `index` 条结果（从 0 起）所在行的矩形，`scroll` 是列表的滚动量（像素）。
    ///
    /// 矩形可能只有一部分在列表内，或完全在列表之外；绘制时需要裁剪到 `list`。
    pub fn row(&self, index: usize, scroll: f32) -> Rect {
        let y = self.list.y + self.top_of(index) - scroll;
        Rect::new(self.list.x, y, self.list.w, self.row_height)
    }

    /// 返回列表中纵坐标 `y` 处的结果序号（从 0 起），不检查实际是否有这条结果；`y` 不在列表内
    /// 时返回 `None`。
    pub fn row_at(&self, y: f32, scroll: f32) -> Option<usize> {
        let list = self.list;
        if !(y >= list.y && y < list.bottom()) {
            return None;
        }
        let local = y - list.y + scroll;
        if self.heads.n == 0 {
            return Some((local / self.row_height).floor() as usize);
        }
        // 从最后一个分组往前找：落在某组第一行之下的，按该组起算；落在标题上的不算任何一行。
        let mut groups: Vec<usize> = self.heads.starts().collect();
        if groups.first() != Some(&0) {
            groups.insert(0, 0);
        }
        for &start in groups.iter().rev() {
            let top = self.top_of(start);
            if local >= top {
                return Some(start + ((local - top) / self.row_height).floor() as usize);
            }
        }
        None
    }

    /// 返回滚动量为 `scroll`、共 `count` 条结果时，列表中可见（包括只露出一部分）的结果序号范围，
    /// 不含末尾。
    pub fn visible(&self, scroll: f32, count: usize) -> std::ops::Range<usize> {
        if self.heads.n > 0 {
            let bottom = scroll + self.list.h;
            let first = (0..count)
                .find(|&i| self.top_of(i) + self.row_height > scroll)
                .unwrap_or(count);
            let last = (first..count)
                .find(|&i| self.top_of(i) >= bottom)
                .unwrap_or(count);
            return first..last;
        }
        let first = ((scroll / self.row_height).floor().max(0.0) as usize).min(count);
        let last = (((scroll + self.list.h) / self.row_height).ceil() as usize).min(count);
        first..last.max(first)
    }
}

/// 查找条的宽度（逻辑像素）。
///
/// 按 `SearchParts::new` 的排布，三个选项开关和四个按钮占用后，查找文字区域（含右端的匹配计数）
/// 宽 243 像素。
pub const SEARCH_WIDTH: f32 = 488.0;

/// 查找条中各部件的位置，绘制和点击判断共用。
///
/// 第一行依次是：展开按钮、查找文字（右端是匹配计数）、三个选项开关、竖线、上一个、下一个、
/// 「只显示匹配的行」、关闭。
///
/// 展开时有第二行：替换文字、「替换」「全部替换」两个按钮。收起时第二行的部件尺寸为 0。
#[derive(Debug, Clone, Copy)]
pub struct SearchParts {
    /// 展开或收起替换的按钮。
    pub expand: Rect,
    /// 查找文字和匹配计数所在的区域。
    pub field: Rect,
    /// 「区分大小写」开关。
    pub case_toggle: Rect,
    /// 「全字匹配」开关。
    pub word_toggle: Rect,
    /// 「使用正则表达式」开关。
    pub regex_toggle: Rect,
    /// 选项开关和翻页按钮之间的竖线。
    pub divider: Rect,
    /// 「上一个匹配」按钮。
    pub prev: Rect,
    /// 「下一个匹配」按钮。
    pub next: Rect,
    /// 「只显示匹配的行」按钮。
    pub filter: Rect,
    /// 关闭按钮。
    pub close: Rect,
    /// 替换文字所在的区域（第二行）。
    pub replace_field: Rect,
    /// 「替换」按钮（第二行）。
    pub replace_one: Rect,
    /// 「全部替换」按钮（第二行）。
    pub replace_all: Rect,
}

impl SearchParts {
    /// 根据查找条的矩形 `bar` 计算各部件的位置；`bar` 高度超过一行时才有第二行的部件。
    pub fn new(bar: Rect) -> SearchParts {
        const B: f32 = BUTTON_SMALL;

        let y = bar.y + (BAR_HEIGHT - B) / 2.0;
        let expand = Rect::new(bar.x + 6.0, y, B, B);
        let close = Rect::new(bar.right() - 6.0 - B, y, B, B);
        let filter = Rect::new(close.x - BUTTON_GAP - B, y, B, B);
        let next = Rect::new(filter.x - BUTTON_GAP - B, y, B, B);
        let prev = Rect::new(next.x - BUTTON_GAP - B, y, B, B);
        let divider = Rect::new(prev.x - 6.0, bar.y + 10.0, 1.0, BAR_HEIGHT - 20.0);
        let regex_toggle = Rect::new(divider.x - 5.0 - TOGGLE_W, y, TOGGLE_W, B);
        let word_toggle = Rect::new(regex_toggle.x - BUTTON_GAP - TOGGLE_W, y, TOGGLE_W, B);
        let case_toggle = Rect::new(word_toggle.x - BUTTON_GAP - TOGGLE_W, y, TOGGLE_W, B);
        let field_x = expand.right() + 6.0;
        let field = Rect::new(
            field_x,
            bar.y,
            (case_toggle.x - 8.0 - field_x).max(0.0),
            BAR_HEIGHT,
        );

        // 第二行的两个图标按钮在「只显示匹配的行」「关闭」正下方。
        let (replace_field, replace_one, replace_all) = if bar.h > BAR_HEIGHT + 1.0 {
            let y = bar.y + BAR_HEIGHT + (BAR_HEIGHT - B) / 2.0;
            let all = Rect::new(close.x, y, B, B);
            let one = Rect::new(filter.x, y, B, B);
            let y = bar.y + BAR_HEIGHT;
            let field = Rect::new(field_x, y, (one.x - 8.0 - field_x).max(0.0), BAR_HEIGHT);
            (field, one, all)
        } else {
            Default::default()
        };

        SearchParts {
            expand,
            field,
            case_toggle,
            word_toggle,
            regex_toggle,
            divider,
            prev,
            next,
            filter,
            close,
            replace_field,
            replace_one,
            replace_all,
        }
    }

    /// 返回 `button` 的位置；收起替换时第二行按钮的尺寸为 0。
    pub fn rect(&self, button: SearchButton) -> Rect {
        match button {
            SearchButton::Expand => self.expand,
            SearchButton::Case => self.case_toggle,
            SearchButton::Word => self.word_toggle,
            SearchButton::Regex => self.regex_toggle,
            SearchButton::Prev => self.prev,
            SearchButton::Next => self.next,
            SearchButton::Filter => self.filter,
            SearchButton::Close => self.close,
            SearchButton::ReplaceOne => self.replace_one,
            SearchButton::ReplaceAll => self.replace_all,
        }
    }

    /// 返回 `(x, y)` 处的按钮；没有按钮时返回 `None`。
    pub fn button_at(&self, x: f32, y: f32) -> Option<SearchButton> {
        [
            (self.expand, SearchButton::Expand),
            (self.case_toggle, SearchButton::Case),
            (self.word_toggle, SearchButton::Word),
            (self.regex_toggle, SearchButton::Regex),
            (self.prev, SearchButton::Prev),
            (self.next, SearchButton::Next),
            (self.filter, SearchButton::Filter),
            (self.close, SearchButton::Close),
            (self.replace_one, SearchButton::ReplaceOne),
            (self.replace_all, SearchButton::ReplaceAll),
        ]
        .into_iter()
        .find(|(rect, _)| rect.contains(x, y))
        .map(|(_, button)| button)
    }
}

/// 返回「跳转到行」输入条（⌃G）的位置：位于编辑区顶部居中，绘制和点击判断共用。
///
/// 宽度最多 320 像素，编辑区较窄时随它收窄；顶边距编辑区 8 像素。
pub fn goto_bar(editor: Rect) -> Rect {
    let width = 320.0_f32.min(editor.w - 40.0).max(0.0);
    let x = (editor.x + (editor.w - width) / 2.0).round();
    Rect::new(x, editor.y + 8.0, width, BAR_HEIGHT)
}
