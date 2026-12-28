//! 可编辑的预览中用鼠标选中文字后显示的格式工具栏（`markdown.selectionToolbar`）：选区不变时
//! 显示，按钮执行对应的写作命令。

use super::*;
use crate::keymap::Action;

/// 工具栏中的按钮。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tool {
    Bold,
    Italic,
    Strike,
    Code,
    InlineMath,
    Highlight,
    Link,
    ClearFormat,
    /// 墨记：给选中的文字加标注（「标注」插件启用时出现）。
    Annotate,
}

impl Tool {
    /// 工具栏中的按钮，按显示顺序排列。
    pub(crate) const ALL: [Tool; 8] = [
        Tool::Bold,
        Tool::Italic,
        Tool::Strike,
        Tool::Highlight,
        Tool::Code,
        Tool::InlineMath,
        Tool::Link,
        Tool::ClearFormat,
    ];

    /// 返回按钮对应的写作命令。
    pub(crate) fn action(self) -> Action {
        match self {
            Tool::Bold => Action::MarkdownBold,
            Tool::Italic => Action::MarkdownItalic,
            Tool::Strike => Action::MarkdownStrikethrough,
            Tool::Code => Action::MarkdownCode,
            Tool::InlineMath => Action::MarkdownInlineMath,
            Tool::Highlight => Action::MarkdownHighlight,
            Tool::Link => Action::MarkdownLink,
            Tool::ClearFormat => Action::MarkdownClearFormat,
            Tool::Annotate => Action::RightPanelAnnotations,
        }
    }

    /// 返回按钮的图标。
    pub(crate) fn glyph(self) -> crate::icons::WritingGlyph {
        use crate::icons::WritingGlyph as G;
        match self {
            Tool::Bold => G::Bold,
            Tool::Italic => G::Italic,
            Tool::Strike => G::Strike,
            Tool::Code => G::Code,
            Tool::InlineMath => G::Math,
            Tool::Highlight => G::Highlight,
            Tool::Link | Tool::Annotate => G::Link,
            Tool::ClearFormat => G::ClearFormat,
        }
    }

    /// 按钮之前是否有分隔线：粗体/斜体/删除线/高亮一组，代码/行内公式一组，链接一组，清除格式一组。
    pub(crate) fn starts_group(self) -> bool {
        matches!(
            self,
            Tool::Code | Tool::Link | Tool::ClearFormat | Tool::Annotate
        )
    }

    /// 返回按钮切换的标记；链接、清除格式与标注没有单一标记，为 `None`。
    fn mark(self) -> Option<&'static str> {
        Some(match self {
            Tool::Bold => "**",
            Tool::Italic => "*",
            Tool::Strike => "~~",
            Tool::Code => "`",
            Tool::InlineMath => "$",
            Tool::Highlight => "==",
            Tool::Link | Tool::ClearFormat | Tool::Annotate => return None,
        })
    }

    /// 返回悬停提示中的名字。
    pub(crate) fn label(self) -> &'static str {
        match self {
            Tool::Bold => t!("preview-tool-bold"),
            Tool::Italic => t!("preview-tool-italic"),
            Tool::Strike => t!("preview-tool-strike"),
            Tool::Code => t!("preview-tool-code"),
            Tool::InlineMath => t!("preview-tool-inline-math"),
            Tool::Highlight => t!("preview-tool-highlight"),
            Tool::Link => t!("preview-tool-link"),
            Tool::ClearFormat => t!("preview-tool-clear-format"),
            Tool::Annotate => "标注",
        }
    }
}

impl App {
    /// 鼠标选中文字后记录选区，之后选区不变且能应用格式时显示工具栏。
    pub(in crate::app) fn offer_selection_toolbar(&mut self) {
        let picked = self
            .editor
            .active()
            .filter(|d| !d.selection.is_empty())
            .map(|d| (d.id, d.selection));
        let next = picked.filter(|_| self.toolbar_supported());
        // 从无到有时播放出现动画；工具栏已经显示时（改选区、点了格式按钮）不重播。
        let appearing = next.is_some() && self.preview.markdown.toolbar.is_none();
        self.preview.markdown.toolbar = next;
        self.preview.markdown.toolbar_left = None;
        if next.is_none() {
            self.preview.markdown.toolbar_motion = None;
        } else if appearing {
            self.preview.markdown.toolbar_motion = self.clock(crate::app::animation::TOOLBAR_IN);
        }
        self.request_redraw();
    }

    /// 工具栏按钮当前是否可用：「清除格式」只在选区里确实有可清除的格式时可用。
    pub(crate) fn selection_tool_enabled(&self, tool: Tool) -> bool {
        tool != Tool::ClearFormat || !self.active_tools().is_empty()
    }

    /// 返回显示工具栏的选区；选区已改变时为 `None`。
    pub(crate) fn selection_toolbar(&self) -> Option<momark_core::Selection> {
        let (id, selection) = self.preview.markdown.toolbar?;
        let doc = self.editor.active().filter(|d| d.id == id)?;
        (doc.selection == selection && self.toolbar_supported()).then_some(selection)
    }

    fn toolbar_supported(&self) -> bool {
        self.config.markdown_selection_toolbar != Some(false)
            && self.markdown_live()
            && self.preview.markdown.session.overlays.is_none()
            // 表格单元格里的文字同样支持行内格式（由 `inline_format_available` 按单格与分隔行判断）。
            && self.live_leaf().is_none_or(|leaf| leaf.prose || leaf.table)
            && self.inline_format_available()
    }

    /// 返回选区已有的格式：选区两侧或内部两端已有标记，或选区是链接文字。
    pub(crate) fn active_tools(&self) -> Vec<Tool> {
        let Some(selection) = self.selection_toolbar() else {
            return Vec::new();
        };
        let Some(doc) = self.editor.active() else {
            return Vec::new();
        };
        let Some(rope) = doc.text().rope() else {
            return Vec::new();
        };
        let leaf = self.markdown_live().then(|| self.live_leaf()).flatten();
        let parsed = self
            .preview
            .markdown
            .doc
            .filter(|&id| id == doc.id)
            .and(self.preview.markdown.session.parsed.as_deref());
        let Some(segments) = momark_richtext::commands::inline_format_segments(
            rope,
            selection,
            parsed,
            leaf.as_ref(),
        ) else {
            return Vec::new();
        };
        let link = momark_richtext::inline_link_active(&segments);
        (Tool::ALL.into_iter())
            .filter(|tool| match tool.mark() {
                Some(mark) => momark_richtext::inline_mark_active(&segments, mark),
                None => *tool == Tool::Link && link,
            })
            .collect()
    }

    /// 工具栏中显示的按钮：格式按钮，以及「标注」插件启用时的「标注」。
    pub(crate) fn toolbar_tools(&self) -> Vec<Tool> {
        let mut tools = Tool::ALL.to_vec();
        if self.plugins.enabled(crate::app::plugins::ANNOTATIONS)
            && self.editor.active().is_some_and(|d| d.path.is_some())
        {
            tools.push(Tool::Annotate);
        }
        tools
    }

    /// 执行工具栏中的按钮 `tool`；之后的选区上仍显示工具栏。
    pub(in crate::app) fn run_selection_tool(&mut self, tool: Tool) {
        if tool == Tool::Annotate {
            self.start_annotation();
            self.preview.markdown.toolbar = None;
            self.preview.markdown.toolbar_motion = None;
            return;
        }
        if tool == Tool::ClearFormat {
            if !self.selection_tool_enabled(tool) {
                return;
            }
            let left = self.hits.selection_card.map(|card| card.x);
            self.markdown_clear_format();
            self.offer_selection_toolbar();
            self.preview.markdown.toolbar_left = left;
            return;
        }
        match tool.mark() {
            Some(mark) => {
                let left = self.hits.selection_card.map(|card| card.x);
                self.live_format(mark);
                self.offer_selection_toolbar();
                self.preview.markdown.toolbar_left = left;
            }
            None => {
                self.markdown_link(false);
                self.preview.markdown.toolbar = None;
                self.preview.markdown.toolbar_motion = None;
            }
        }
    }
}
