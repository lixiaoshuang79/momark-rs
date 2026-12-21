//! Markdown 中输入 `/` 呼出的命令列表（见 `paragraph::slash`）：插入标题、列表、媒体附件、
//! 引用、代码块、表格、提示块、图表等，写入的都是 Markdown 原文。

use momark_richtext::commands::ParagraphKind as Kind;

use super::writing::line_text;
use super::*;
use crate::keymap::Action;

/// 一条 `/` 斜杠命令。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Slash {
    Heading(u8),
    Bullet,
    Ordered,
    Task,
    Image,
    AttachFile,
    Quote,
    Callout,
    Details,
    Code,
    Table,
    Divider,
    Date,
    Diagram,
    Math,
    /// 墨记 1.x 快速插入：普通段落、顶部信息块、HTML 块与各类图表。
    Paragraph,
    FrontMatter,
    Html,
    /// 图表：0 Vega、1 Mermaid、2 PlantUML、3 Flowchart、4 Sequence。
    Chart(u8),
}

/// 墨记 1.x `paragraphQuickInsertMenu` 的条目，按分组与显示顺序。
const MOMARK: [Slash; 22] = [
    Slash::Paragraph,
    Slash::Divider,
    Slash::FrontMatter,
    Slash::Heading(1),
    Slash::Heading(2),
    Slash::Heading(3),
    Slash::Heading(4),
    Slash::Heading(5),
    Slash::Heading(6),
    Slash::Table,
    Slash::Math,
    Slash::Html,
    Slash::Code,
    Slash::Quote,
    Slash::Ordered,
    Slash::Bullet,
    Slash::Task,
    Slash::Chart(0),
    Slash::Chart(1),
    Slash::Chart(2),
    Slash::Chart(3),
    Slash::Chart(4),
];

/// 墨记 1.x 的分组标题。
pub(crate) const MOMARK_GROUPS: [&str; 5] = ["基础块", "标题", "高级块", "列表", "图表"];

/// 列表中的命令，按分组与显示顺序排列。
const ALL: [Slash; 17] = [
    Slash::Heading(1),
    Slash::Heading(2),
    Slash::Heading(3),
    Slash::Bullet,
    Slash::Ordered,
    Slash::Task,
    Slash::Image,
    Slash::AttachFile,
    Slash::Quote,
    Slash::Callout,
    Slash::Details,
    Slash::Code,
    Slash::Table,
    Slash::Divider,
    Slash::Date,
    Slash::Diagram,
    Slash::Math,
];

impl Slash {
    /// 墨记 1.x 的显示名（`muya/src/locales/zh-CN.ts`）。
    pub(crate) fn momark_label(self) -> &'static str {
        match self {
            Slash::Paragraph => "普通段落",
            Slash::Divider => "水平分割线",
            Slash::FrontMatter => "顶部信息块",
            Slash::Heading(1) => "标题 1",
            Slash::Heading(2) => "标题 2",
            Slash::Heading(3) => "标题 3",
            Slash::Heading(4) => "标题 4",
            Slash::Heading(5) => "标题 5",
            Slash::Heading(_) => "标题 6",
            Slash::Table => "表格",
            Slash::Math => "数学公式",
            Slash::Html => "HTML块",
            Slash::Code => "代码块",
            Slash::Quote => "引用",
            Slash::Ordered => "有序列表",
            Slash::Bullet => "无序列表",
            Slash::Task => "任务列表",
            Slash::Chart(0) => "Vega 图",
            Slash::Chart(1) => "Mermaid",
            Slash::Chart(2) => "Plantuml",
            Slash::Chart(3) => "Flowchart",
            Slash::Chart(_) => "Sequence",
            other => other.label(),
        }
    }

    /// 墨记 1.x 的分组（[`MOMARK_GROUPS`] 的下标）。
    pub(crate) fn momark_group(self) -> u8 {
        match self {
            Slash::Paragraph | Slash::Divider | Slash::FrontMatter => 0,
            Slash::Heading(_) => 1,
            Slash::Table | Slash::Math | Slash::Html | Slash::Code | Slash::Quote => 2,
            Slash::Ordered | Slash::Bullet | Slash::Task => 3,
            _ => 4,
        }
    }

    /// 墨记 1.x 列表右侧的快捷键文字（`config.ts` 的 `shortCut`）。
    pub(crate) fn momark_shortcut(self) -> &'static str {
        match self {
            Slash::Paragraph => "⌘+0",
            Slash::Divider => "⌥+⌘+-",
            Slash::FrontMatter => "⌥+⌘+Y",
            Slash::Heading(1) => "⌘+1",
            Slash::Heading(2) => "⌘+2",
            Slash::Heading(3) => "⌘+3",
            Slash::Heading(4) => "⌘+4",
            Slash::Heading(5) => "⌘+5",
            Slash::Heading(6) => "⌘+6",
            Slash::Table => "⇧+⌘+T",
            Slash::Math => "⌥+⌘+M",
            Slash::Html => "⌥+⌘+J",
            Slash::Code => "⌥+⌘+C",
            Slash::Quote => "⌥+⌘+Q",
            Slash::Ordered => "⌥+⌘+O",
            Slash::Bullet => "⌥+⌘+U",
            Slash::Task => "⌥+⌘+X",
            _ => "",
        }
    }

    /// 墨记 1.x 的图标（`muya/src/assets/icons/*/2.png`）。
    pub(crate) fn momark_icon(self) -> &'static [u8] {
        macro_rules! png {
            ($name:literal) => {
                include_bytes!(concat!("../../../../assets/quick-insert/", $name, ".png"))
            };
        }
        match self {
            Slash::Paragraph => png!("paragraph"),
            Slash::Divider => png!("horizontal_line"),
            Slash::FrontMatter => png!("front_matter"),
            Slash::Heading(1) => png!("heading_1"),
            Slash::Heading(2) => png!("heading_2"),
            Slash::Heading(3) => png!("heading_3"),
            Slash::Heading(4) => png!("heading_4"),
            Slash::Heading(5) => png!("heading_5"),
            Slash::Heading(_) => png!("heading_6"),
            Slash::Table => png!("new_table"),
            Slash::Math => png!("math"),
            Slash::Html => png!("html"),
            Slash::Code => png!("code"),
            Slash::Quote => png!("quote_block"),
            Slash::Ordered => png!("order_list"),
            Slash::Bullet => png!("bullet_list"),
            Slash::Task => png!("todolist"),
            Slash::Chart(0) => png!("chart"),
            Slash::Chart(1) => png!("mermaid"),
            Slash::Chart(2) => png!("plantuml"),
            Slash::Chart(3) => png!("flowchart"),
            _ => png!("sequence"),
        }
    }

    /// 返回列表中显示的名字。
    pub(crate) fn label(self) -> &'static str {
        match self {
            Slash::Heading(1) => t!("preview-slash-heading-1"),
            Slash::Heading(2) => t!("preview-slash-heading-2"),
            Slash::Heading(_) => t!("preview-slash-heading-3"),
            Slash::Bullet => t!("preview-slash-bullet"),
            Slash::Ordered => t!("preview-slash-ordered"),
            Slash::Task => t!("preview-slash-task"),
            Slash::Image => t!("preview-slash-image"),
            Slash::AttachFile => t!("preview-slash-file"),
            Slash::Quote => t!("preview-slash-quote"),
            Slash::Callout => t!("preview-slash-callout"),
            Slash::Details => t!("preview-slash-details"),
            Slash::Code => t!("preview-slash-code"),
            Slash::Table => t!("preview-slash-table"),
            Slash::Divider => t!("preview-slash-divider"),
            Slash::Date => t!("preview-slash-date"),
            Slash::Diagram => t!("preview-slash-diagram"),
            Slash::Math => t!("preview-slash-math"),
            Slash::Paragraph | Slash::FrontMatter | Slash::Html | Slash::Chart(_) => {
                self.momark_label()
            }
        }
    }

    /// 返回命令所属的分组（标题 / 列表 / 媒体与文件 / 块级元素），不同分组之间绘制分隔线。
    pub(crate) fn group(self) -> u8 {
        match self {
            Slash::Heading(_) => 0,
            Slash::Bullet | Slash::Ordered | Slash::Task => 1,
            Slash::Image | Slash::AttachFile => 2,
            Slash::Quote
            | Slash::Callout
            | Slash::Details
            | Slash::Code
            | Slash::Table
            | Slash::Divider
            | Slash::Date
            | Slash::Diagram
            | Slash::Math
            | Slash::Paragraph
            | Slash::FrontMatter
            | Slash::Html
            | Slash::Chart(_) => 3,
        }
    }

    /// 返回列表中的图标。
    pub(crate) fn glyph(self) -> crate::icons::WritingGlyph {
        use crate::icons::WritingGlyph as G;
        match self {
            Slash::Heading(n) => G::Heading(n),
            Slash::Bullet => G::Bullet,
            Slash::Ordered => G::Ordered,
            Slash::Task => G::Task,
            Slash::Image => G::Image,
            Slash::AttachFile => G::AttachFile,
            Slash::Quote => G::Quote,
            Slash::Callout => G::Callout,
            Slash::Details => G::Details,
            Slash::Code => G::CodeBlock,
            Slash::Table => G::Table,
            Slash::Divider => G::Divider,
            Slash::Date => G::Date,
            Slash::Diagram | Slash::Chart(_) => G::Diagram,
            Slash::Math => G::Math,
            Slash::Paragraph | Slash::FrontMatter | Slash::Html => G::CodeBlock,
        }
    }

    /// 返回筛选用的别名（英文、拼音和拼音首字母），以空格分隔。
    fn words(self) -> &'static str {
        match self {
            Slash::Heading(1) => "1 h1 heading title biaoti bt",
            Slash::Heading(2) => "2 h2 heading title biaoti bt",
            Slash::Heading(_) => "3 h3 heading title biaoti bt",
            Slash::Bullet => "ul bullet list liebiao lb",
            Slash::Ordered => "ol ordered numbered list liebiao lb",
            Slash::Task => "todo task checklist renwu rw",
            Slash::Image => "image media picture photo tupian meiti tp mt",
            Slash::AttachFile => "file attach attachment link url fujian wenjian fj wj",
            Slash::Quote => "quote blockquote yinyong yy",
            Slash::Callout => "callout note alert tishi shuoming ts",
            Slash::Details => "details toggle collapsible fold zhedie zd",
            Slash::Code => "code block daima dm",
            Slash::Table => "table biaoge bg",
            Slash::Divider => "hr divider line rule fengexian fgx",
            Slash::Date => "date today time riqi rq",
            Slash::Diagram => "mermaid flowchart diagram chart tubiao tu tb",
            Slash::Math => "math latex formula block gongshi gs display",
            Slash::Paragraph => "paragraph text p duanluo dl",
            Slash::FrontMatter => "front matter yaml meta xinxi xx",
            Slash::Html => "html block div",
            Slash::Chart(0) => "vega chart tubiao tb",
            Slash::Chart(1) => "mermaid diagram tubiao tb",
            Slash::Chart(2) => "plantuml uml diagram tubiao tb",
            Slash::Chart(3) => "flowchart flow diagram liuchengtu lct",
            Slash::Chart(_) => "sequence diagram shixutu sxt",
        }
    }

    /// 返回对应的写作命令，列表中显示其快捷键。
    pub(crate) fn action(self) -> Option<Action> {
        Some(match self {
            Slash::Heading(1) => Action::MarkdownHeading1,
            Slash::Heading(2) => Action::MarkdownHeading2,
            Slash::Heading(_) => Action::MarkdownHeading3,
            Slash::Bullet => Action::MarkdownBulletList,
            Slash::Ordered => Action::MarkdownOrderedList,
            Slash::Quote => Action::MarkdownQuote,
            Slash::Code => Action::MarkdownCodeBlock,
            Slash::Math => Action::MarkdownMathBlock,
            Slash::Table => Action::MarkdownTable,
            Slash::Image => Action::MarkdownImage,
            _ => return None,
        })
    }

    /// 返回整行改成这一种时的记号和对应的段落种类；不是这类命令时为 `None`。
    fn line(self) -> Option<(String, Kind)> {
        Some(match self {
            Slash::Heading(n) => (format!("{} ", "#".repeat(n.into())), Kind::Heading(n)),
            Slash::Paragraph => (String::new(), Kind::Heading(0)),
            Slash::Bullet => ("- ".into(), Kind::Bullet),
            Slash::Ordered => ("1. ".into(), Kind::Ordered),
            Slash::Quote => ("> ".into(), Kind::Quote),
            Slash::Task => ("- [ ] ".into(), Kind::Task),
            _ => return None,
        })
    }

    /// 返回插入的块，其中 [`CARET`] 是插入后光标的位置；不是这类命令时为 `None`。
    fn block(self) -> Option<String> {
        Some(match self {
            Slash::Callout => "> [!NOTE]\n> \u{1}".into(),
            Slash::Details => "<details>\n<summary>\u{1}</summary>\n\n</details>".into(),
            Slash::Diagram => "```mermaid\nflowchart TD\n    A --> B\u{1}\n```".into(),
            Slash::Divider => "---\n\n\u{1}".into(),
            Slash::Html => "<div>\n\u{1}\n</div>".into(),
            Slash::Chart(n) => {
                let lang = ["vega-lite", "mermaid", "plantuml", "flowchart", "sequence"]
                    [usize::from(n).min(4)];
                format!("```{lang}\n\u{1}\n```")
            }
            _ => return None,
        })
    }

    /// 返回在光标处插入的文字，其中 [`CARET`] 是插入后光标的位置；不是这类命令时为 `None`。
    fn inline(self) -> Option<String> {
        match self {
            Slash::Date => Some(format!("{}\u{1}", today())),
            _ => None,
        }
    }
}

/// 返回今天的本地日期，写成 `2026-11-19`。
fn today() -> String {
    let (y, m, d, ..) = crate::system::local_time();
    format!("{y:04}-{m:02}-{d:02}")
}

/// 返回与 `query` 相符的命令：名字含有 `query`（不区分大小写），或名字、别名中有以 `query`
/// 开头的词；英文、拼音的 `query` 只按词首匹配。开头相符的排在前面。
pub(super) fn command_hits(query: &str, momark: bool) -> Vec<Slash> {
    let query: String = query
        .chars()
        .flat_map(|c| {
            match c {
                '０'..='９' => char::from(b'0' + (c as u32 - '０' as u32) as u8),
                _ => c,
            }
            .to_lowercase()
        })
        .collect();
    let name = |c: &Slash| if momark { c.momark_label() } else { c.label() };
    let starts = |c: &Slash| {
        let label = name(c).to_lowercase();
        let words = label.split(' ').chain(c.words().split(' '));
        label.starts_with(&query) || words.clone().any(|w| w.starts_with(&query))
    };
    let matches =
        |c: &Slash| starts(c) || (!query.is_ascii() && name(c).to_lowercase().contains(&query));
    let list: &[Slash] = if momark { &MOMARK } else { &ALL };
    let mut hits: Vec<Slash> = list.iter().copied().filter(matches).collect();
    // 墨记 1.x 按分组列出，组内保持原顺序。
    if !query.is_empty() && !momark {
        hits.sort_by_key(|c| !starts(c));
    }
    hits
}

impl App {
    /// 打开系统文件选择器插入图片或文件附件；无法弹出本地对话框的构建退回为链接模板。
    fn pick_markdown_attachment(&mut self, image: bool) {
        let Some(id) = self.editor.active().map(|d| d.id) else {
            return;
        };
        #[cfg(not(target_arch = "wasm32"))]
        {
            if self.link.proxy.is_some() {
                let kind = if image {
                    crate::app::Pick::InsertImage(id)
                } else {
                    crate::app::Pick::AttachFile(id)
                };
                self.pick(kind);
                return;
            }
        }
        let _ = id;
        self.markdown_link(image);
    }

    /// 执行命令 `command`：先删去已输入的 `/命令名`（从字符位置 `start` 到光标）；执行成功时
    /// 返回真。
    pub(super) fn run_slash(&mut self, command: Slash, start: usize) -> bool {
        let Some(doc) = self.editor.active_mut() else {
            return false;
        };
        let id = doc.id;
        doc.begin_undo_group();
        let applied = self.apply_slash(command, start);
        if let Some(doc) = self.editor.document_mut(id) {
            doc.end_undo_group();
        }
        applied
    }

    /// 插入扩展 `/` 片段 `body`（支持 `$0` 或 `\u{1}` 光标占位），作为单步撤销事务执行。
    pub(in crate::app) fn apply_snippet(&mut self, body: &str, inline: bool, start: usize) -> bool {
        let Some(doc) = self.editor.active_mut() else {
            return false;
        };
        let id = doc.id;
        doc.begin_undo_group();
        let caret = doc.selection.head;
        doc.selection = momark_core::Selection::new(start, caret);
        self.run_source_edit(momark_editor::Command::Insert(String::new()));

        let expanded = momark_richtext::expand_snippet(body);
        let applied = if inline {
            let cur = self.editor.active().map_or(0, |d| d.selection.head);
            self.run(momark_editor::Command::Insert(expanded.text));
            if let Some(doc) = self.editor.active_mut() {
                doc.selection = momark_core::Selection::point(cur + expanded.caret_chars);
            }
            true
        } else if let Some((line, _, _)) = self.selected_lines()
            && let Some(rope) = self.editor.active().and_then(|d| d.text().rope())
        {
            let content = line_text(rope, line);
            let at = expanded.caret_byte;
            match content.trim().is_empty() {
                true => self.replace_lines(line, line, &expanded.text, at..at),
                false => self.insert_below(line, &expanded.text, at),
            }
            true
        } else {
            false
        };

        if let Some(doc) = self.editor.document_mut(id) {
            doc.end_undo_group();
        }
        applied
    }

    fn apply_slash(&mut self, command: Slash, start: usize) -> bool {
        let Some(doc) = self.editor.active_mut() else {
            return false;
        };
        let caret = doc.selection.head;
        doc.selection = momark_core::Selection::new(start, caret);
        self.run_source_edit(momark_editor::Command::Insert(String::new()));
        let Some((line, _, _)) = self.selected_lines() else {
            return false;
        };
        let Some(rope) = self.editor.active().and_then(|d| d.text().rope()) else {
            return false;
        };
        let content = line_text(rope, line);
        if let Some((mark, kind)) = command.line() {
            // 空行写入记号；有文字的行按段落命令改写。
            match content.trim().is_empty() {
                true => self.replace_lines(line, line, &mark, mark.len()..mark.len()),
                false => self.markdown_paragraph(kind),
            }
            return true;
        }
        if let Some(text) = command.inline() {
            let expanded = momark_richtext::expand_snippet(&text);
            let caret = self.editor.active().map_or(0, |d| d.selection.head);
            self.run(momark_editor::Command::Insert(expanded.text));
            if let Some(doc) = self.editor.active_mut() {
                doc.selection = momark_core::Selection::point(caret + expanded.caret_chars);
            }
            return true;
        }
        if let Some(block) = command.block() {
            let expanded = momark_richtext::expand_snippet(&block);
            let at = expanded.caret_byte;
            match content.trim().is_empty() {
                true => self.replace_lines(line, line, &expanded.text, at..at),
                false => self.insert_below(line, &expanded.text, at),
            }
            return true;
        }
        match command {
            Slash::Table if self.ui_tokens.is_momark => self.open_table_picker(line),
            Slash::FrontMatter => self.insert_front_matter(line),
            Slash::Code => self.markdown_fenced("```"),
            Slash::Math => self.markdown_fenced("$$"),
            Slash::Table => self.markdown_table(),
            Slash::Image => self.pick_markdown_attachment(true),
            Slash::AttachFile => self.pick_markdown_attachment(false),
            _ => {}
        }
        true
    }

    /// 可编辑预览中当前聚焦的空正文行是否应显示 `Type [/] for commands...` 占位提示。
    pub(crate) fn slash_hint_visible(&self) -> bool {
        if !self.window.focused
            || !self.markdown_live()
            || !self.live_caret_shown()
            || self.focus != Focus::Editor
            || !self.preview.markdown.session.overlays.is_none()
            || self.preview.markdown.suggest.at.is_some()
            || !self.preedit_at(Focus::Editor).is_empty()
        {
            return false;
        }
        let Some(doc) = self.editor.active() else {
            return false;
        };
        if doc.readonly_reason().is_some()
            || !doc.selection.is_empty()
            || !doc.extra_selections().is_empty()
        {
            return false;
        }
        let Some(rope) = doc.text().rope() else {
            return false;
        };
        let caret = doc.selection.head.min(rope.len_chars());
        if let Some(body_start) = self.property_body_start()
            && caret < body_start
        {
            return false;
        }
        let line = rope.char_to_line(caret);
        if rope.line(line).chars().any(|c| c != '\n' && c != '\r') {
            return false;
        }
        self.live_fenced().is_none()
            && self
                .live_leaf()
                .is_none_or(|leaf| leaf.prose && !leaf.table)
    }
}
