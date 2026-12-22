//! 本帧绘制的输出：各区域在绘制时记录的可点击范围与位置，供点击、悬停和滚动的命中测试使用。
//!
//! 这些数据每帧重建，不属于持久状态；没有绘制的区域在该帧没有命中范围。

use super::*;

/// 本帧绘制的可编辑表格几何信息，供边缘悬停控件与弹出菜单使用。
pub(crate) use momark_richtext::table::TableHit;

/// 本帧绘制时记录的可点击范围与位置。
#[derive(Default)]
pub struct Hits {
    /// 开始页上可点击的区域，绘制时记录。
    ///
    /// 同一位置有两个区域时（最近列表的一行及其 ✕），✕ 排在前面。
    pub(crate) start: Vec<(Rect, StartAction)>,
    /// 笔记库主页上当前可见的卡片和按钮。
    pub(crate) library: Vec<(Rect, workspace::library::LibraryTarget)>,
    /// 无法打开的文件的占位页上，各按钮的位置。
    pub(crate) placeholder: Vec<(Rect, PlaceholderAction)>,
    /// 已折叠行末尾 `⋯` 的可点击区域和行号，绘制时记录，点击后展开。
    pub(crate) folded: Vec<(Rect, usize)>,
    /// 超长行截断说明中「显示整行」的可点击区域和行号，绘制时记录。
    pub(crate) long_lines: Vec<(Rect, usize)>,
    /// 冲突卡片及其按钮的位置，绘制时记录；当前文档没有冲突时为 `None`。
    pub(crate) conflict_card: Option<(Rect, Vec<(Rect, ConflictAction)>)>,
    /// 磁盘已删除提示卡片及其按钮的位置，绘制时记录；未显示时为 `None`。
    pub(crate) deleted_card: Option<(Rect, Vec<(Rect, DeletedAction)>)>,
    /// 侧栏标题行项目名的可点击区域，绘制时填入。
    pub(crate) project: Rect,
    /// 差异标签中的可点击区域（标题栏按钮、折叠的行），绘制时更新。
    pub(crate) diff: Vec<(Rect, DiffTarget)>,
    /// 状态栏右侧各可点击项的区域。
    pub(crate) status: Vec<(Rect, StatusItem)>,
    /// 状态栏路径中各段的可点击区域，以及段序号。
    pub(crate) crumbs: Vec<(Rect, usize)>,
    pub(crate) workspace_history: [Rect; 2],
    pub(crate) document_title: Rect,
    /// 标题栏文件名右侧「在访达中显示」按钮的命中区域。
    pub(crate) title_reveal: Rect,
    /// 标题栏分屏标题中间的竖线（悬停变 ⇄，点击交换左右）的命中区域。
    pub(crate) split_swap: Rect,
    /// 标题栏分屏右侧文档名后的关闭按钮命中区域。
    pub(crate) split_close: Rect,
    /// 标题栏分屏标题右侧文档名文字本身的命中区域：从这里按下可拖回主标签栏。
    pub(crate) title_right_doc: Rect,
    /// 标题栏右侧字数统计按钮的命中区域。
    pub(crate) title_word_count: Rect,
    pub(crate) focus_mode: Rect,
    /// 文件树工具栏各按钮的位置，绘制时填入，点击时使用。
    pub(crate) tree_tools: Vec<(Rect, TreeTool)>,
    /// 工具栏收起后「⋯」按钮的位置；所有按钮都放得下时为 `None`。
    pub(crate) tree_more: Option<Rect>,
    /// 合并显示的目录在屏幕上的横向范围，绘制时测量。
    ///
    /// 各项依次为所在行的下标、左右边界（逻辑像素）和目录路径。
    pub(crate) tree_segments: Vec<(usize, f32, f32, PathBuf)>,
    pub(crate) cloud_badges: Vec<(Rect, workspace::cloud::CloudStatus)>,
    /// 选择面板本帧绘制的按钮区域，点击和悬停据此判定目标。
    pub(crate) picker_parts: Vec<(Rect, PickerPart)>,
    /// 各标签的位置，按绘制顺序排列。
    pub(crate) tabs: Vec<TabHit>,
    /// 绘制时记下的可点击位置。
    pub(crate) outline: Vec<(Rect, OutlineTarget)>,
    /// 墨记左侧标题轨各行的命中区域与对应标题下标。
    pub(crate) heading_rail: Vec<(Rect, usize)>,
    /// 标签栏上各个按钮的位置，绘制时记下。
    pub(crate) terminal: Vec<(Rect, crate::app::terminal::HeaderHit)>,
    /// 提示条的位置，绘制时记录；提示条浮在编辑区上方，点击、悬停和右键都不穿透到下方的文字。
    pub(crate) notice_card: Option<Rect>,
    /// 提示条上按钮的位置，绘制时记录。
    pub(crate) notice_button: Option<Rect>,
    /// 上一帧绘制的链接（区域和地址），点击时据此查找。
    pub(crate) markdown_controls:
        std::collections::HashMap<usize, momark_richtext::overlay::ControlHandle>,
    pub(crate) markdown_links: Vec<(momark_render::Rect, String)>,
    /// Indices in [`Self::markdown_links`] generated from `[TOC]` that jump directly on plain click.
    pub(crate) markdown_direct_links: Vec<usize>,
    /// 上一帧在可编辑的预览中绘制的、原文可以改写的图片。
    pub(crate) markdown_images: Vec<crate::app::preview::markdown::resize::ImageAt>,
    /// 墨记：上一帧绘制的嵌入块（内嵌 HTML 等）：键、窗口内范围、可见裁剪区、是否重量块。
    /// 绘制完成后交给原生视图宿主，按它摆放网页视图。
    pub(crate) markdown_embeds: Vec<EmbedAt>,
    /// 墨记右栏里可点的部件（本帧绘制时记录）。
    pub(crate) right_panel: Vec<(momark_render::Rect, crate::app::right_panel::PanelHit)>,
    /// 墨记右栏网页内容区（本帧）：网页视图叠在这里。
    pub(crate) right_panel_web: Option<momark_render::Rect>,
    /// 上一帧绘制的本地图片及其文件。
    pub(crate) markdown_pictures: Vec<(momark_render::Rect, std::path::PathBuf)>,
    /// 上一帧绘制的代码块（屏幕坐标）：鼠标移入、移出时重绘，以显示或隐藏复制按钮。
    pub(crate) markdown_codes: Vec<momark_render::Rect>,
    /// 上一帧由 `momark-cpui` 绘制的块级装饰挂件操作按钮命中区域：`(按钮矩形, (装饰标识, 动作标识))`。
    pub(crate) markdown_widget_actions: Vec<(
        momark_render::Rect,
        (momark_richtext::DecorationId, std::sync::Arc<str>),
    )>,
    /// 编辑区顶部钉住的各行，绘制时记录，点击和悬停时使用。
    pub(crate) sticky: Vec<StickyRow>,
    /// 上一帧绘制了复制按钮的代码块的内容；按钮在 `links` 中只记录 `COPY`，点击时才取这里的
    /// 文字。
    ///
    /// 与排版结果共用同一段文字：鼠标停在代码块上时每帧都要绘制按钮，无需每帧复制整块。
    pub(crate) markdown_copy: Option<std::sync::Arc<str>>,
    /// 上一帧绘制了全屏按钮的图的源码。
    ///
    /// `links` 中的按钮只记录 `EXPAND`，点击时从这里取源码，绘制时不必复制源码。
    pub(crate) markdown_expand: Option<std::sync::Arc<str>>,
    /// 上一帧绘制了滚动条的可横向滚动的表格；没有时为 `None`。
    ///
    /// 同一时刻只显示一个表格的滚动条：鼠标所在的表格，或最近一次横向滚动的表格。
    pub(crate) markdown_table_bar: Option<crate::app::preview::markdown::TableBar>,
    /// 上一帧绘制的可编辑表格命中区。
    pub(crate) markdown_tables: Vec<TableHit>,
    /// 上一帧绘制的格式工具栏；没有显示时为 `None`。
    pub(crate) selection_card: Option<Rect>,
    /// 上一帧绘制的格式工具栏中各按钮的位置。
    pub(crate) selection_tools: Vec<(Rect, crate::app::preview::markdown::toolbar::Tool)>,
    /// 上一帧绘制的链接地址补全列表的卡片；没有画出列表时为 `None`。
    pub(crate) suggest_token: Option<(
        momark_richtext::overlay::OverlayEpoch,
        momark_richtext::overlay::TriggerId,
    )>,
    pub(crate) suggest_card: Option<Rect>,
    /// 上一帧绘制的表格棋盘：卡片与各部分。
    /// 上一帧绘制的 emoji 选择器：卡片与各格（结果序号）。
    pub(crate) emoji_picker: Option<(Rect, Vec<(Rect, usize)>)>,
    /// 上一帧绘制的脚注浮条：卡片与「Go to」。
    pub(crate) footnote_tool: Option<(Rect, Rect)>,
    /// 上一帧绘制的标注卡片：卡片与各部分。
    pub(crate) annotation_card: Option<(Rect, Vec<(Rect, crate::app::AnnCardPart)>)>,
    /// 可见的正文标注片段，只判断悬停，不拦截选字。
    pub(crate) annotation_marks: Vec<Rect>,
    /// 常用语设置弹窗：卡片与各部分。
    pub(crate) phrase_sheet: Option<(Rect, Vec<(Rect, crate::app::annotations::PhrasePart)>)>,
    pub(crate) table_picker: Option<(
        Rect,
        Vec<(
            Rect,
            crate::app::preview::markdown::table_picker::PickerPart,
        )>,
    )>,
    /// 上一帧绘制的链接地址补全列表的各行：位置和行号。
    pub(crate) suggest: Vec<(Rect, usize)>,
    /// PDF 预览缩略图栏中各页的位置，以及点击后正文滚动到的位置（逻辑像素）。
    pub(crate) pdf_thumbs: Vec<(Rect, f32)>,
    /// PDF 预览右下角工具栏上各按钮的位置。
    pub(crate) pdf_tools: Vec<(Rect, crate::app::preview::pdf::PdfTool)>,
    /// 当前帧绘制出的「安装方法…」链接的位置，以及链接所属的设置项。
    ///
    /// 文字宽度要到绘制时才知道，悬停和点击使用这里记录的位置。
    pub(crate) install_links: Vec<(crate::layout::Setting, Rect)>,
    /// 当前帧「快捷键」页中绘制出的按钮、链接和键帽上的 ×；位置随文字宽度而定，悬停和点击用
    /// 这里的。
    pub(crate) keys_parts: Vec<(Rect, crate::layout::SettingsPart)>,
    /// 当前帧「连接 Agent」卡片页中绘制出的按钮、开关、链接和复制卡片区；悬停和点击用这里的。
    pub(crate) agent_parts: Vec<(Rect, crate::layout::SettingsPart)>,
    /// 当前帧「扩展 (Beta)」卡片页中绘制出的按钮与开关；悬停和点击用这里的。
    pub(crate) extensions_parts: Vec<(Rect, crate::layout::SettingsPart)>,
}

impl Hits {
    pub(crate) fn push_control(
        &mut self,
        rect: Rect,
        handle: momark_richtext::overlay::ControlHandle,
    ) {
        if rect.w <= 0.0 || rect.h <= 0.0 {
            return;
        }
        #[cfg(test)]
        let label = legacy_control_label(&handle);
        #[cfg(not(test))]
        let label = String::new();
        self.markdown_controls
            .insert(self.markdown_links.len(), handle);
        self.markdown_links.push((rect, label));
    }

    pub(crate) fn property_control(
        &self,
        index: usize,
    ) -> Option<&momark_richtext::overlay::PropertyControl> {
        use momark_richtext::overlay::ControlHandle;
        match self.markdown_controls.get(&index)? {
            ControlHandle::Property(property) => Some(property),
            _ => None,
        }
    }

    /// 清空全部记录，保留各列表已分配的内存；每帧开始绘制前调用。
    ///
    /// 字段在此逐个列出：新增字段而未在此处理时无法通过编译。
    pub(crate) fn clear(&mut self) {
        let Hits {
            start,
            library,
            placeholder,
            folded,
            long_lines,
            conflict_card,
            deleted_card,
            project,
            diff,
            status,
            crumbs,
            workspace_history,
            document_title,
            title_reveal,
            split_swap,
            split_close,
            title_right_doc,
            title_word_count,
            focus_mode,
            tree_tools,
            tree_more,
            tree_segments,
            cloud_badges,
            picker_parts,
            tabs,
            outline,
            heading_rail,
            terminal,
            notice_card,
            notice_button,
            markdown_links,
            markdown_direct_links,
            markdown_controls,
            markdown_images,
            markdown_embeds,
            right_panel,
            right_panel_web,
            markdown_pictures,
            markdown_codes,
            markdown_widget_actions,
            sticky,
            markdown_copy,
            markdown_expand,
            markdown_table_bar,
            markdown_tables,
            suggest_card,
            table_picker,
            emoji_picker,
            footnote_tool,
            annotation_card,
            annotation_marks,
            phrase_sheet,
            suggest_token,
            suggest,
            selection_card,
            selection_tools,
            pdf_thumbs,
            pdf_tools,
            install_links,
            keys_parts,
            agent_parts,
            extensions_parts,
        } = self;
        start.clear();
        library.clear();
        *suggest_card = None;
        *table_picker = None;
        *emoji_picker = None;
        *footnote_tool = None;
        *annotation_card = None;
        annotation_marks.clear();
        *phrase_sheet = None;
        *suggest_token = None;
        *selection_card = None;
        selection_tools.clear();
        suggest.clear();
        placeholder.clear();
        folded.clear();
        long_lines.clear();
        *conflict_card = None;
        *deleted_card = None;
        *project = Rect::default();
        diff.clear();
        status.clear();
        crumbs.clear();
        *workspace_history = Default::default();
        *document_title = Rect::default();
        *title_reveal = Rect::default();
        *split_swap = Rect::default();
        *split_close = Rect::default();
        *title_right_doc = Rect::default();
        *title_word_count = Rect::default();
        *focus_mode = Rect::default();
        tree_tools.clear();
        *tree_more = None;
        tree_segments.clear();
        cloud_badges.clear();
        picker_parts.clear();
        tabs.clear();
        outline.clear();
        heading_rail.clear();
        terminal.clear();
        *notice_card = None;
        *notice_button = None;
        markdown_links.clear();
        markdown_direct_links.clear();
        markdown_controls.clear();
        markdown_images.clear();
        markdown_embeds.clear();
        right_panel.clear();
        *right_panel_web = None;
        markdown_pictures.clear();
        markdown_codes.clear();
        markdown_widget_actions.clear();
        sticky.clear();
        *markdown_copy = None;
        *markdown_expand = None;
        *markdown_table_bar = None;
        markdown_tables.clear();
        pdf_thumbs.clear();
        pdf_tools.clear();
        install_links.clear();
        keys_parts.clear();
        agent_parts.clear();
        extensions_parts.clear();
    }
}

#[cfg(test)]
fn legacy_control_label(handle: &momark_richtext::overlay::ControlHandle) -> String {
    use crate::app::preview::markdown::laid::{CALLOUT, CODE_LANG, TABLE};
    use momark_richtext::overlay::{ControlHandle, TableControl};
    match handle {
        ControlHandle::Property(property) => legacy_property_label(property),
        ControlHandle::CodeLanguageBadge(fence) => format!("{CODE_LANG}{}", fence.start.0),
        ControlHandle::CalloutKindBadge(block) => format!("{CALLOUT}{}", block.start.0),
        ControlHandle::Table { block, action } => match action {
            TableControl::Menu => format!("{TABLE}menu-table:{block}"),
            TableControl::Column(index) => format!("{TABLE}menu-col:{block}:{index}"),
            TableControl::Row(index) => format!("{TABLE}menu-row:{block}:{index}"),
            TableControl::InsertColumn(at) => format!("{TABLE}insert-col:{block}:{at}"),
            TableControl::InsertRow(at) => format!("{TABLE}insert-row:{block}:{at}"),
        },
        ControlHandle::BlockGutter(_) => String::new(),
    }
}

#[cfg(test)]
fn legacy_property_label(handle: &momark_richtext::overlay::PropertyControl) -> String {
    use momark_preview::markdown::properties::{
        self,
        control::{NestedAction, PropertyControl, RowAction},
    };
    match handle {
        PropertyControl::Add => properties::ADD.into(),
        PropertyControl::Toggle => properties::COLLAPSE.into(),
        PropertyControl::Source => properties::SOURCE.into(),
        PropertyControl::Fields => properties::FIELDS.into(),
        PropertyControl::Raw => properties::RAW.into(),
        PropertyControl::Cancel => properties::CANCEL.into(),
        PropertyControl::Row(index, action) => {
            let action = match action {
                RowAction::Highlight => "row:",
                RowAction::Name => "name:",
                RowAction::Type => "type:",
                RowAction::Value => "",
                RowAction::Delete => "delete:",
                RowAction::AddItem => "list:",
                RowAction::RemoveItem(item) => {
                    return format!("{}item:{index}:{item}", properties::PROPERTY);
                }
            };
            format!("{}{action}{index}", properties::PROPERTY)
        }
        PropertyControl::Nested(path, action) => {
            let prefix = match action {
                NestedAction::Bool => properties::NESTED_BOOL,
                NestedAction::Key => properties::NESTED_KEY,
                NestedAction::Type => properties::NESTED_TYPE,
                NestedAction::Value => properties::NESTED_VAL,
                NestedAction::Delete => properties::NESTED_DEL,
                NestedAction::AddKey => properties::NESTED_ADD_KEY,
                NestedAction::AddItem => properties::NESTED_ADD_ITEM,
            };
            format!("{prefix}{}", properties::path::encode_path(path))
        }
    }
}

/// 墨记：一帧里绘制的一个嵌入块。
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct EmbedAt {
    /// 嵌入块的稳定键（源码哈希）。
    pub(crate) key: u64,
    /// 在窗口中的范围（逻辑像素）。
    pub(crate) rect: momark_render::Rect,
    /// 可见区域（正文区），网页视图只显示其中的部分。
    pub(crate) clip: momark_render::Rect,
    /// 重量块：只画降级卡片。
    pub(crate) heavy: bool,
}
