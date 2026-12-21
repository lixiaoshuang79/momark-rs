//! 状态栏上 Markdown 文档的字数：整篇的字数，有选区时另有选中部分的字数。
//!
//! 在后台数（`momark_preview::markdown::words`），按文档、版本和选区缓存：打字时不在界面线程上
//! 读整篇，结果出来之前显示上一次的数。

use std::sync::mpsc;

use super::*;

/// 标题栏和状态栏共用的文档字数、段落数与字符数统计结果。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct DocStats {
    /// 整篇词数（中文按字、西文按词）。
    pub(crate) words: usize,
    /// 当前选区词数。
    pub(crate) selected_words: usize,
    /// 非空段落数（以空行分隔的非空白块）。
    pub(crate) paragraphs: usize,
    /// 总字符数（不含 `\r` 与 `\n`）。
    pub(crate) chars: usize,
}

/// 数字数的依据：文档、版本和选区（字符位置，没有选区时为 0..0）。
type Key = (DocumentId, u64, usize, usize);
/// 数完的结果：依据与文档三项统计。
type Counted = (Key, DocStats);

/// 统计一段文本的非空段落数与非换行字符数。
pub(crate) fn count_paragraphs_and_chars(rope: &ropey::Rope) -> (usize, usize) {
    let mut paragraphs = 0usize;
    let mut in_paragraph = false;
    let mut chars = 0usize;
    for line in rope.lines() {
        let mut has_non_ws = false;
        for ch in line.chars() {
            if !matches!(ch, '\n' | '\r') {
                chars += 1;
                if !ch.is_whitespace() {
                    has_non_ws = true;
                }
            }
        }
        if has_non_ws {
            if !in_paragraph {
                paragraphs += 1;
                in_paragraph = true;
            }
        } else {
            in_paragraph = false;
        }
    }
    (paragraphs, chars)
}

/// 字数的缓存和正在进行的计数。
pub(crate) struct Words {
    /// 最近一次数完的结果。
    pub(in crate::app) done: Option<Counted>,
    /// 正在数的依据。
    running: Option<Key>,
    results: (mpsc::Sender<Counted>, mpsc::Receiver<Counted>),
}

impl Default for Words {
    fn default() -> Self {
        Self {
            done: None,
            running: None,
            results: mpsc::channel(),
        }
    }
}

impl App {
    /// 当前文档要数字数时的依据：文本类文档，不是按需读取的大文件。
    fn stats_key(&self) -> Option<Key> {
        let doc = self.editor.active()?;
        if !doc.holds_file_text() || doc.is_large() {
            return None;
        }
        let (from, to) = match doc.selection.is_empty() {
            true => (0, 0),
            false => (doc.selection.from(), doc.selection.to()),
        };
        Some((doc.id, doc.revision, from, to))
    }

    /// 当前文档是否为 Markdown（供 `word_count()` 保持既有契约）。
    fn markdown_words_key(&self) -> Option<Key> {
        let doc = self.editor.active()?;
        if doc.preview_kind() != Some(momark_editor::PreviewKind::Markdown) {
            return None;
        }
        self.stats_key()
    }

    /// 每帧绘制之前调用：当前文档的字数过期、又没有在数时交给后台数。
    pub(in crate::app) fn track_words(&mut self) {
        let Some(key) = self.stats_key() else {
            return;
        };
        let words = &self.status.words;
        if words.done.is_some_and(|(k, ..)| k == key) || words.running.is_some() {
            return;
        }
        let Some(rope) = self.editor.active().and_then(|d| d.text().rope()).cloned() else {
            return;
        };
        // 同一版本只换了选区时沿用整篇的统计结果。
        let known = (words.done)
            .filter(|((id, revision, ..), ..)| (*id, *revision) == (key.0, key.1))
            .map(|(_, stats)| stats);
        self.status.words.running = Some(key);
        let sender = self.status.words.results.0.clone();
        self.spawn_then(UserEvent::Counted, move || {
            let (_, _, from, to) = key;
            let len = rope.len_chars();
            let (total, paragraphs, chars) = match known {
                Some(prev) => (prev.words, prev.paragraphs, prev.chars),
                None => {
                    let total = momark_preview::markdown::words::count(rope.chunks());
                    let (paragraphs, chars) = count_paragraphs_and_chars(&rope);
                    (total, paragraphs, chars)
                }
            };
            let selected = match (from.min(len), to.min(len)) {
                (a, b) if a < b => {
                    momark_preview::markdown::words::count(rope.slice(a..b).chunks())
                }
                _ => 0,
            };
            let _ = sender.send((
                key,
                DocStats {
                    words: total,
                    selected_words: selected,
                    paragraphs,
                    chars,
                },
            ));
        });
    }

    /// 收下后台数好的字数；当前文档又变了时接着数。
    pub(in crate::app) fn poll_words(&mut self) {
        while let Ok(result) = self.status.words.results.1.try_recv() {
            if self.status.words.running == Some(result.0) {
                self.status.words.running = None;
            }
            self.status.words.done = Some(result);
        }
        self.track_words();
        self.request_redraw();
    }

    /// 状态栏上的字数：当前 Markdown 文档数过时为 `Some`，内容是（整篇，选中部分）。
    ///
    /// 新的结果出来之前显示这个文档上一次的结果。
    pub(crate) fn word_count(&self) -> Option<(usize, usize)> {
        let (id, ..) = self.markdown_words_key()?;
        let ((done, ..), stats) = self.status.words.done?;
        (done == id).then_some((stats.words, stats.selected_words))
    }

    /// 标题栏右侧统计区的三项计数（词数、段落数、字符数）。
    pub(crate) fn doc_stats(&self) -> Option<DocStats> {
        let (id, ..) = self.stats_key()?;
        let ((done, ..), stats) = self.status.words.done?;
        (done == id).then_some(stats)
    }
}
