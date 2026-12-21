//! 墨记 1.x 的 emoji 选择器（`muya/src/ui/emojiSelector`）：光标在 `:名字:` 里时，在光标下方
//! 列出按分类分组、名字或标签相符的 emoji；点击或回车把短码换成选中项的第一个别名。
//!
//! 数据取自 1.x 的 `config/emojis.ts`（导出为 `assets/emoji-1x.tsv`：emoji、分类、别名、标签、
//! 说明，以制表符分隔）。

use std::sync::OnceLock;

use winit::keyboard::{Key, NamedKey};

use super::*;

/// 1.x 的分类与中文名（`muya/src/locales/zh-CN.ts`）。
pub(crate) const CATEGORIES: [(&str, &str); 9] = [
    ("Smileys & Emotion", "笑脸 & 情绪"),
    ("People & Body", "人物 & 身体"),
    ("Animals & Nature", "动物 & 自然"),
    ("Food & Drink", "食物 & 饮料"),
    ("Travel & Places", "旅游 & 胜地"),
    ("Activities", "活动"),
    ("Objects", "物体"),
    ("Symbols", "抽象"),
    ("Flags", "国旗"),
];

/// 每行放几个（宽 348，左右内距 12，每格 36）。
pub(crate) const PER_ROW: usize = 9;

/// 一个 emoji。
pub(crate) struct Emoji {
    pub(crate) emoji: &'static str,
    pub(crate) category: usize,
    pub(crate) aliases: Vec<&'static str>,
    tags: Vec<&'static str>,
}

pub(crate) fn emojis() -> &'static [Emoji] {
    static LIST: OnceLock<Vec<Emoji>> = OnceLock::new();
    LIST.get_or_init(|| {
        include_str!("../../../../assets/emoji-1x.tsv")
            .lines()
            .filter_map(|line| {
                let mut parts = line.split('\t');
                let emoji = parts.next()?;
                let category = parts.next()?;
                let aliases = parts.next()?.split(',').filter(|s| !s.is_empty()).collect();
                let tags = parts
                    .next()
                    .unwrap_or_default()
                    .split(',')
                    .filter(|s| !s.is_empty())
                    .collect();
                let category = CATEGORIES.iter().position(|(c, _)| *c == category)?;
                Some(Emoji {
                    emoji,
                    category,
                    aliases,
                    tags,
                })
            })
            .collect()
    })
}

/// `query` 的字符是否按顺序（可不连续）出现在 `w` 里；命中时返回跨度（首尾命中位置之差 + 1，
/// 越小越贴近连续）。用于兜底：`query` 不是任何别名/标签子串时，近似 1.x Fuse.js 的模糊匹配
/// 还能把断续敲出的字符（如 `simle`）跳着对上 `smile`。
fn subsequence_span(q: &str, w: &str) -> Option<usize> {
    let mut wanted = q.chars();
    let mut want = wanted.next()?;
    let mut first = None;
    for (i, c) in w.chars().enumerate() {
        if c != want {
            continue;
        }
        let first = *first.get_or_insert(i);
        want = match wanted.next() {
            Some(next) => next,
            None => return Some(i - first + 1),
        };
    }
    None
}

/// 分类分组里一项的排序键：`(档位：完全/前缀/包含/子序列，子序列时的跨度，下标)`。
/// 跨度在非子序列档位恒为 0，不影响那几档内部仍按下标稳定排序。
type RankedHit = (u8, usize, usize);

/// 与 `query` 相符的 emoji，按分类分组：`(分类, [下标])`。别名或标签以 `query` 开头的排前，
/// 包含 `query` 的其次，都不中时退而按子序列模糊匹配、跨度越紧凑排越前（近似 1.x 用 Fuse.js
/// 对别名与标签的模糊查找：敲岔了的字符也能命中）。
pub(crate) fn search(query: &str) -> Vec<(usize, Vec<usize>)> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    let mut groups: Vec<(usize, Vec<RankedHit>)> = Vec::new();
    for (i, e) in emojis().iter().enumerate() {
        // 别名优先于标签：完全相同 < 开头相同 < 包含 < 子序列。
        let words = (e.aliases.iter().map(|w| (w, 0u8))).chain(e.tags.iter().map(|w| (w, 1u8)));
        let mut best: Option<(u8, usize)> = None;
        for (w, kind) in words {
            let (r, span) = if *w == q {
                (kind, 0)
            } else if w.starts_with(&q) {
                (2 + kind, 0)
            } else if w.contains(&q) {
                (4 + kind, 0)
            } else if let Some(span) = subsequence_span(&q, w) {
                (6 + kind, span)
            } else {
                continue;
            };
            best = Some(best.map_or((r, span), |old| old.min((r, span))));
        }
        let Some((rank, span)) = best else { continue };
        match groups.iter_mut().find(|(c, _)| *c == e.category) {
            Some((_, list)) => list.push((rank, span, i)),
            None => groups.push((e.category, vec![(rank, span, i)])),
        }
    }
    groups.sort_by_key(|(c, _)| *c);
    groups
        .into_iter()
        .map(|(c, mut list)| {
            list.sort_by_key(|&(rank, span, i)| (rank, span, i));
            (c, list.into_iter().map(|(_, _, i)| i).collect())
        })
        .collect()
}

/// 打开着的选择器。
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct EmojiPicker {
    pub(crate) doc: DocumentId,
    /// `:名字:` 在文档中的字符范围（含两边的冒号）。
    pub(crate) range: std::ops::Range<usize>,
    pub(crate) query: String,
    /// 分组后的结果。
    pub(crate) groups: Vec<(usize, Vec<usize>)>,
    /// 选中的一项（在全部结果里的序号）。
    pub(crate) selected: usize,
    /// 滚动位置（逻辑像素）。
    pub(crate) scroll: f32,
}

impl EmojiPicker {
    pub(crate) fn flat(&self) -> Vec<usize> {
        self.groups
            .iter()
            .flat_map(|(_, l)| l.iter().copied())
            .collect()
    }
}

/// 光标所在的 `:名字:`（`line` 是这一行的文字，`col` 是光标在行内的字符位置）：返回在行内的
/// 字符范围与名字。名字只含小写字母、数字、`_`、`+`、`-`（1.x `rules.emoji`），开头的冒号前
/// 不能紧贴字母或数字。
pub(crate) fn token_at(line: &str, col: usize) -> Option<(std::ops::Range<usize>, String)> {
    let chars: Vec<char> = line.chars().collect();
    let is_name =
        |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '_' | '+' | '-');
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == ':' && (i == 0 || !chars[i - 1].is_ascii_alphanumeric()) {
            let mut j = i + 1;
            while j < chars.len() && is_name(chars[j]) {
                j += 1;
            }
            if j > i + 1 && j < chars.len() && chars[j] == ':' {
                let range = i..j + 1;
                if col > range.start && col <= range.end {
                    return Some((range, chars[i + 1..j].iter().collect()));
                }
                i = j + 1;
                continue;
            }
        }
        i += 1;
    }
    None
}

impl App {
    /// 让选择器跟上光标：光标在 `:名字:` 里且有相符的 emoji 时打开，否则关掉。
    pub(crate) fn track_emoji_picker(&mut self) {
        let found = self.emoji_token_at_caret();
        let revision = self.editor.active().map(|d| (d.id, d.revision));
        let typed = revision != self.preview.markdown.emoji_seen;
        self.preview.markdown.emoji_seen = revision;
        let md = &mut self.preview.markdown;
        match found {
            Some((doc, range, query)) => {
                if md.emoji_dismissed.as_ref() == Some(&(doc, range.clone(), query.clone())) {
                    md.emoji_picker = None;
                    return;
                }
                if md
                    .emoji_picker
                    .as_ref()
                    .is_some_and(|p| p.doc == doc && p.range == range && p.query == query)
                {
                    return;
                }
                // 同 1.x：只在输入时打开，光标移进已有的短码不打开。
                if !typed && md.emoji_picker.is_none() {
                    return;
                }
                let groups = search(&query);
                md.emoji_picker = (!groups.is_empty()).then_some(EmojiPicker {
                    doc,
                    range,
                    query,
                    groups,
                    selected: 0,
                    scroll: 0.0,
                });
            }
            None => {
                md.emoji_picker = None;
                md.emoji_dismissed = None;
            }
        }
    }

    fn emoji_token_at_caret(&self) -> Option<(DocumentId, std::ops::Range<usize>, String)> {
        if !self.ui_tokens.is_momark || self.focus != Focus::Editor {
            return None;
        }
        if !self.active_is_markdown() {
            return None;
        }
        let doc = self.editor.active()?;
        if !doc.selection.is_empty() || !doc.extra_selections().is_empty() {
            return None;
        }
        let rope = doc.text().rope()?;
        let caret = doc.selection.head.min(rope.len_chars());
        let line = rope.char_to_line(caret);
        let start = rope.line_to_char(line);
        let text = rope.line(line).to_string();
        let (range, name) = token_at(text.trim_end_matches(['\n', '\r']), caret - start)?;
        Some((doc.id, start + range.start..start + range.end, name))
    }

    /// 用选中的 emoji 换掉 `:名字:`（1.x `setEmoji(item.aliases[0])`）。
    pub(in crate::app) fn accept_emoji(&mut self, index: Option<usize>) {
        let Some(picker) = self.preview.markdown.emoji_picker.take() else {
            return;
        };
        let flat = picker.flat();
        let Some(&i) = flat.get(index.unwrap_or(picker.selected)) else {
            return;
        };
        let Some(alias) = emojis().get(i).and_then(|e| e.aliases.first()) else {
            return;
        };
        if self.editor.active().map(|d| d.id) != Some(picker.doc) {
            return;
        }
        let text = format!(":{alias}:");
        if let Some(doc) = self.editor.active_mut() {
            doc.selection = momark_core::Selection::new(picker.range.start, picker.range.end);
        }
        self.run_source_edit(momark_editor::Command::Insert(text.clone()));
        let end = picker.range.start + text.chars().count();
        if let Some(doc) = self.editor.active_mut() {
            doc.selection = momark_core::Selection::point(end);
        }
        // 选好后不再为这个短码打开。
        self.preview.markdown.emoji_dismissed =
            Some((picker.doc, picker.range.start..end, (*alias).to_owned()));
        if self.markdown_live() {
            self.finish_live_edit();
        }
        self.request_redraw();
    }

    /// 选择器开着时的按键。返回是否处理了。
    pub(in crate::app) fn emoji_picker_key(&mut self, key: &Key) -> bool {
        let Some(picker) = self.preview.markdown.emoji_picker.as_mut() else {
            return false;
        };
        let n = picker.flat().len();
        if n == 0 {
            return false;
        }
        let s = picker.selected;
        picker.selected = match key {
            Key::Named(NamedKey::ArrowRight) => (s + 1) % n,
            Key::Named(NamedKey::ArrowLeft) => (s + n - 1) % n,
            Key::Named(NamedKey::ArrowDown) => (s + PER_ROW).min(n - 1),
            Key::Named(NamedKey::ArrowUp) => s.saturating_sub(PER_ROW),
            Key::Named(NamedKey::Enter | NamedKey::Tab) => {
                self.accept_emoji(None);
                return true;
            }
            Key::Named(NamedKey::Escape) => {
                let p = self.preview.markdown.emoji_picker.take();
                if let Some(p) = p {
                    self.preview.markdown.emoji_dismissed = Some((p.doc, p.range, p.query));
                }
                self.request_redraw();
                return true;
            }
            _ => return false,
        };
        self.request_redraw();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{emojis, search, token_at};

    #[test]
    fn data_loads_and_search_groups_by_category() {
        assert_eq!(emojis().len(), 1812);
        let groups = search("smile");
        assert!(!groups.is_empty());
        let first = &emojis()[groups[0].1[0]];
        assert!(first.aliases.contains(&"smile"), "{:?}", first.aliases);
        assert!(search("").is_empty());
    }

    /// 没有任何别名/标签以查询开头或包含查询时，仍按子序列模糊匹配兜底
    /// （近似 1.x Fuse.js：敲岔了的字符也能跳着对上）。
    #[test]
    fn search_falls_back_to_subsequence_matching() {
        // "smile" 不是任何别名/标签的子串（跳过了中间的 "i"），但按顺序是 "smiley" 的子序列。
        let groups = search("smle");
        assert!(!groups.is_empty(), "子序列匹配应当兜底命中");
        let hit = groups
            .iter()
            .flat_map(|(_, list)| list.iter())
            .map(|&i| &emojis()[i])
            .find(|e| e.aliases.contains(&"smiley"));
        assert!(hit.is_some(), "应当命中别名 smiley");

        // 子序列匹配排在精确/前缀/包含之后：同时能包含匹配时，包含匹配的结果排在前面。
        let groups = search("fire");
        let first = &emojis()[groups[0].1[0]];
        assert!(
            first.aliases.iter().any(|a| a.contains("fire")) || first.tags.iter().any(|t| t.contains("fire")),
            "包含匹配应当排在子序列匹配之前，首位却是 {:?}",
            first.aliases
        );
    }

    #[test]
    fn tokens_need_both_colons_and_the_caret_inside() {
        assert_eq!(
            token_at("hi :smile: there", 6),
            Some((3..10, "smile".to_owned()))
        );
        assert_eq!(
            token_at("hi :smile: there", 10),
            Some((3..10, "smile".to_owned()))
        );
        assert_eq!(token_at("hi :smile there", 6), None);
        assert_eq!(token_at("a:smile:", 3), None);
        assert_eq!(token_at("hi :smile:", 2), None);
    }
}
