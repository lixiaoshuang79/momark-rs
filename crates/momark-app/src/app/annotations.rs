//! 墨记「标注」插件（`momark.annotations`）的宿主接线。
//!
//! - 数据与锚定由 `momark-annotations` 负责（与 1.x 的 JSON 格式、四段式重定位一致）；
//! - 当前文档的标注在切换文档时载入，正文改动后（下一次需要时）重定位；
//! - 正文高亮走 Momark 的批注装饰层（`DecorationLayer::Annotation`），编辑时锚点随文字移动；
//! - 新建：选区工具栏「标注」→ 右栏「标注」档顶部的输入卡片 → 回车保存；
//! - 右栏列表：点击条目跳到正文，× 删除；「复制全部」按 1.x 模板生成交给 agent 的文本。
//!
//! 标注文件放在插件私有数据目录（`…/momark/plugin-data/momark.annotations/`），文件名规则同
//! 1.x（`<sha1(绝对路径)>.json`）。是否直接读写 1.x 的目录待用户确认。

use std::collections::HashMap;
use std::path::PathBuf;

use momark_annotations::{AnnotationEngine, AnnotationSavePayload, AnnotationStore};

mod auto_history;
mod card;
mod drawer;
mod highlight;
mod panel;
mod phrases;
mod snapshot_snippet;
pub(crate) use auto_history::AutoHistoryShown;
pub(crate) use card::{CardFx, CardGhost};
pub(crate) use drawer::copied_drawer_layout;
pub(crate) use highlight::{AnnotationPaint, Locate};
pub(crate) use panel::{
    AnnView, ArchiveWhich, CardStatus, ENTER_GLOW, ENTER_IN, HistoryItem, HistoryStatus, PanelUi,
    card_status,
};
pub(crate) use phrases::{
    ERROR as PHRASE_ERROR, OPEN as PHRASE_OPEN, PhraseKey, PhrasePart, PhraseSheet,
    ROW_H as PHRASE_ROW_H, SHAKE as PHRASE_SHAKE, SHIFT as PHRASE_SHIFT, UNDO as PHRASE_UNDO,
    len_hint as phrase_len_hint,
};
pub(crate) use snapshot_snippet::HistorySnippet;

use super::App;
use crate::field::TextField;

/// 正在写的新标注。
pub(crate) struct Composer {
    /// 选区在原文中的字节区间。
    pub(crate) start: usize,
    pub(crate) end: usize,
    /// 选中的文字（展示用）。
    pub(crate) quote: String,
    pub(crate) field: TextField,
    /// 墨记 1.x：卡片浮在选区下方（选区末尾的光标位置）；为 `None` 时在右栏顶部写。
    pub(crate) anchor: Option<momark_render::Rect>,
    /// 卡片的动效与临时状态。
    pub(crate) fx: CardFx,
}

/// 墨记 1.x 默认的常用语（`DEFAULT_QUICK_PHRASES`）。
pub(crate) const DEFAULT_QUICK_PHRASES: [&str; 4] = ["看不懂，优化表达", "删掉", "写详细", "待定"];

/// 插件宿主状态。
#[derive(Default)]
pub(crate) struct AnnotationsHost {
    store: Option<AnnotationStore>,
    /// 当前载入的文档路径。
    pub(crate) path: Option<PathBuf>,
    pub(crate) engine: Option<AnnotationEngine>,
    round: u32,
    /// 引擎内容对应的文档版本。
    synced_rev: Option<u64>,
    /// 标注列表或锚点变化的计数（装饰层据此重建）。
    pub(crate) generation: u64,
    pub(crate) composer: Option<Composer>,
    pub(crate) deco_key: Option<(u64, u64)>,
    /// 本插件放进批注装饰层的装饰编号（更新时只删这些）。
    pub(crate) deco_ids: Vec<momark_richtext::DecorationId>,
    /// 与正文和面板共用同一份顺序；只在标注变化时更新。
    order: HashMap<String, usize>,
    pub(crate) locate: Option<Locate>,
    /// 标注档的界面状态。
    pub(crate) ui: PanelUi,
    /// 最近一次复制到剪贴板的全文。
    pub(crate) copied_text: Option<String>,
    /// 「已复制文本」查看抽屉是否打开（1.x `drawerOpen`）。
    pub(crate) copied_drawer_open: bool,
    /// 抽屉内容区的竖直滚动位置（逻辑像素）。
    pub(crate) copied_drawer_scroll: f32,
    /// 抽屉内容区的最大竖直滚动位置（逻辑像素），由绘制时按实际换行高度回填。
    pub(crate) copied_drawer_scroll_max: f32,
    /// 常用语设置弹窗。
    pub(crate) phrase_sheet: Option<PhraseSheet>,
    /// 正在退场的标注卡片。
    pub(crate) card_ghost: Option<CardGhost>,
    /// 保存后正文高亮接力：刚落下的标注与时刻。
    pub(crate) relay: Option<(String, std::time::Instant)>,
    /// 外部重载后待评估的基线指纹（按文档路径）：正文被替换之前记下候选条目的「样子」，
    /// 内容同步换上新文本后与之比对，判定要不要自动切到历史（见 [`auto_history`]）。
    pending_auto_history: HashMap<PathBuf, HashMap<String, String>>,
    /// 已切换显示的横幅：面板渲染横幅、提供「返回」「不再自动切换」。
    pub(crate) auto_history: Option<AutoHistoryShown>,
}

impl AnnotationsHost {
    /// 测试用：把标注文件放到 `dir`。
    #[cfg(test)]
    pub(crate) fn use_store_dir(&mut self, dir: &std::path::Path) {
        self.store = AnnotationStore::new(dir).ok();
    }

    fn store(&mut self) -> Option<&AnnotationStore> {
        // 测试只用 `use_store_dir` 指定的目录，绝不碰用户真实的 1.x 标注。
        if cfg!(test) && self.store.is_none() {
            return None;
        }
        if self.store.is_none() {
            // 与墨记 1.x 共用同一目录与格式（`<1.x userData>/annotations/<sha1(绝对路径)>.json`），
            // 两个版本的标注互通，无需导入。
            let dir = momark_migrate::legacy_user_data_dir()?.join("annotations");
            self.store = AnnotationStore::new(dir).ok();
        }
        self.store.as_ref()
    }

    /// 当前文档的标注（不含已归档），按文档顺序。
    pub(crate) fn current(&self) -> Vec<momark_annotations::Annotation> {
        self.engine
            .as_ref()
            .map(|e| e.list().into_iter().filter(|a| !a.archived).collect())
            .unwrap_or_default()
    }
}

/// 在大栈线程里运行：标注引擎的 Markdown 解析是递归的，极深的嵌套会压爆主线程的栈。
fn with_big_stack<T: Send>(f: impl FnOnce() -> T + Send) -> T {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(64 << 20)
            .spawn_scoped(scope, f)
            .ok()
            .and_then(|h| h.join().ok())
    })
    .unwrap_or_else(|| panic!("标注引擎线程启动失败"))
}

impl App {
    /// 标注插件是否启用。
    pub(crate) fn annotations_on(&self) -> bool {
        self.plugins.enabled(crate::app::plugins::ANNOTATIONS)
    }

    /// 让标注跟上当前文档：换了文档就载入，正文改过就重定位。返回是否有变化。
    pub(crate) fn sync_annotations(&mut self) -> bool {
        let current = self.editor.active().filter(|_| self.annotations_on());
        let Some((doc, path)) = current.and_then(|doc| doc.path.clone().map(|path| (doc, path))) else {
            let had = self.annotations.engine.take().is_some();
            self.annotations.path = None;
            self.annotations.locate = None;
            self.annotations.relay = None;
            if had {
                self.annotations.generation += 1;
            }
            return had;
        };
        let rev = doc.revision;
        if self.annotations.path.as_ref() != Some(&path) {
            let pathname = path.to_string_lossy().into_owned();
            let loaded = self.annotations.store().map(|s| s.load(&pathname));
            // 没有标注的文档不建引擎（建引擎要解析全文）；写第一条时再建。
            let engine = match loaded {
                Some(loaded) if !loaded.annotations.is_empty() => {
                    let Some(text) = doc.text().rope().map(ToString::to_string) else {
                        return false;
                    };
                    self.annotations.round = loaded.round;
                    let annotations = loaded.annotations;
                    Some(with_big_stack(move || {
                        let mut engine = AnnotationEngine::new(&text);
                        engine.set_annotations(annotations);
                        engine.relocate();
                        engine
                    }))
                }
                Some(loaded) => {
                    self.annotations.round = loaded.round;
                    None
                }
                None => None,
            };
            self.annotations.locate = None;
            self.annotations.relay = None;
            self.annotations.engine = engine;
            self.annotations.path = Some(path);
            self.annotations.synced_rev = Some(rev);
            self.annotations.generation += 1;
            return true;
        }
        if self.annotations.synced_rev != Some(rev)
            && self
                .annotations
                .engine
                .as_ref()
                .is_some_and(|e| !e.raw_annotations().is_empty())
        {
            let Some(text) = self
                .editor
                .active()
                .and_then(|d| d.text().rope())
                .map(ToString::to_string)
            else {
                return false;
            };
            if let Some(engine) = self.annotations.engine.as_mut() {
                with_big_stack(|| {
                    engine.replace_content(&text);
                    engine.relocate();
                });
            }
            // 定位的字节范围只对点击时的原文有效。
            self.annotations.locate = None;
            self.annotations.synced_rev = Some(rev);
            self.annotations.generation += 1;
            if let Some(baseline) = self.annotations.pending_auto_history.remove(&path) {
                self.evaluate_auto_history(&baseline);
            }
            return true;
        }
        false
    }

    /// 文档在磁盘上被外部整篇重新载入（[`crate::app::workspace::watch`] 检测到
    /// `DiskChange::Reloaded`）：正文被替换之前调用，记下候选条目「现在的样子」做基线；
    /// 稍后 [`Self::sync_annotations`] 把引擎内容换成新文本时，与这份基线比对、判定是否
    /// 要自动切到标注历史（见 [`auto_history`]）。
    ///
    /// 范围缩减（相对 1.x）：只处理当前正在标注的文档；后台标签页重新切回前台时的评估
    /// 留给下一轮。
    pub(in crate::app) fn note_external_annotation_reload(&mut self, path: &std::path::Path) {
        if self.config.annotation_auto_history == Some(false) {
            return;
        }
        if self.annotations.path.as_deref() != Some(path) {
            return;
        }
        let Some(engine) = self.annotations.engine.as_ref() else {
            return;
        };
        if engine.raw_annotations().is_empty() {
            return;
        }
        let groups = self.annotation_history();
        let candidates = auto_history::candidate_rounds(&groups);
        if candidates.is_empty() {
            return;
        }
        let ids: Vec<&str> = candidates
            .iter()
            .flat_map(|(_, items)| items.iter().map(|(id, _)| id.as_str()))
            .collect();
        let inspections = engine.inspect(Some(&ids));
        let baseline = auto_history::fingerprint_map(&inspections);
        self.annotations
            .pending_auto_history
            .insert(path.to_path_buf(), baseline);
    }

    /// 与 [`Self::note_external_annotation_reload`] 记下的基线比对，判定达标就切到历史
    /// （1.x `evaluateExternal` + `decideAutoHistory`）。
    fn evaluate_auto_history(&mut self, baseline: &HashMap<String, String>) {
        if self.config.annotation_auto_history == Some(false) {
            return;
        }
        let groups = self.annotation_history();
        let candidates = auto_history::candidate_rounds(&groups);
        if candidates.is_empty() {
            return;
        }
        let ids: Vec<&str> = candidates
            .iter()
            .flat_map(|(_, items)| items.iter().map(|(id, _)| id.as_str()))
            .collect();
        let Some(engine) = self.annotations.engine.as_ref() else {
            return;
        };
        let inspections = engine.inspect(Some(&ids));
        let after = auto_history::fingerprint_map(&inspections);
        let Some((round, rounds, counts, affected_ids, _total)) =
            auto_history::decide(&candidates, baseline, &after)
        else {
            return;
        };
        let prev_view = self.annotations.ui.view;
        let prev_open_rounds = self.annotations.ui.open_rounds.clone();
        for &r in &rounds {
            self.annotations.ui.open_rounds.insert(r, true);
        }
        self.annotations.ui.view = AnnView::History;
        if let Some(clock) = self.clock(panel::SEG_SLIDE) {
            self.annotations.ui.seg_motion = Some((if prev_view == AnnView::History { 1.0 } else { 0.0 }, clock));
        }
        for id in &affected_ids {
            if let Some(clock) = self.clock(ENTER_GLOW) {
                self.annotations.ui.entering.push((id.clone(), clock));
            }
        }
        self.annotations.auto_history = Some(AutoHistoryShown {
            round,
            counts,
            restorable: true,
            prev_view,
            prev_open_rounds,
        });
        self.show_right_panel_tab(crate::app::right_panel::PanelTab::Annotations);
        if !self.right_panel.open {
            self.toggle_right_panel();
        }
        self.request_redraw();
    }

    /// 横幅「返回」：把右栏恢复到自动切换之前的子视图与展开状态。
    pub(in crate::app) fn restore_auto_history(&mut self) {
        let Some(shown) = self.annotations.auto_history.take() else {
            return;
        };
        self.annotations.ui.view = shown.prev_view;
        self.annotations.ui.open_rounds = shown.prev_open_rounds;
        self.request_redraw();
    }

    /// 横幅「不再自动切换」：本次保留当前视图，并关闭偏好开关。
    pub(in crate::app) fn disable_auto_history(&mut self) {
        self.annotations.auto_history = None;
        self.config.annotation_auto_history = Some(false);
        self.save_config();
        self.flash("已关闭自动切到历史。可在设置中重新打开");
    }

    fn save_annotations(&mut self) {
        let Some(path) = self.annotations.path.clone() else {
            return;
        };
        let annotations = self
            .annotations
            .engine
            .as_ref()
            .map(|e| e.raw_annotations().to_vec())
            .unwrap_or_default();
        let payload = AnnotationSavePayload {
            pathname: path.to_string_lossy().into_owned(),
            round: self.annotations.round,
            doc_hash: None,
            annotations,
        };
        let result = self.annotations.store().map(|s| s.save(&payload));
        if let Some(Err(error)) = result {
            self.notify(
                crate::app::NoticeKind::Error,
                format!("保存标注失败：{error}"),
            );
        }
    }

    /// 标注卡片的锚点：选区末尾字符的几何位置（窗口坐标）。
    ///
    /// 没有排版结果、预览不可见，或该字节已经滚出排版缓存时返回 `None`——此时调用方退回打开
    /// 右栏（见 [`Self::start_annotation`]）。
    pub(crate) fn annotation_anchor_rect(&self, end_byte: usize) -> Option<momark_render::Rect> {
        let laid = self.preview.markdown.session.layout.as_ref()?;
        let area = self.markdown_shown_area()?;
        let (x, y, h) = laid.caret_point(end_byte)?;
        let left = laid.column_bounds().0;
        let top = area.y - self.preview.markdown.scroll();
        Some(momark_render::Rect::new(left + x, top + y, 1.0, h))
    }

    /// 选区工具栏「标注」：取选中的文字；墨记主题下选区末尾能查到排版位置时，卡片浮在选区
    /// 下方（1.x 行为）；查不到位置，或非墨记主题，退回打开右栏「标注」档的输入卡片。
    pub(in crate::app) fn start_annotation(&mut self) {
        let Some(doc) = self.editor.active() else {
            return;
        };
        if doc.path.is_none() || doc.selection.is_empty() {
            return;
        }
        let Some(rope) = doc.text().rope() else {
            return;
        };
        let chars = rope.len_chars();
        let (from, to) = (
            doc.selection.from().min(chars),
            doc.selection.to().min(chars),
        );
        let (start, end) = (rope.char_to_byte(from), rope.char_to_byte(to));
        let quote: String = rope.slice(from..to).to_string();
        // 1.x：卡片浮在选区下方，锚点是选区末尾字符的几何位置。直接查当前排版结果（与格式工具栏
        // 同一套做法，见 `view/preview/markdown/toolbar.rs::draw_selection_toolbar`），不借道
        // `ime.cursor`——那只在光标折叠（没有选区）时才会被绘制填充，而标注恰好总是在有选区时
        // 触发，借用它会让锚点恒为空、每次都误退化成打开右栏。
        let anchor = self
            .ui_tokens
            .is_momark
            .then(|| self.annotation_anchor_rect(end))
            .flatten();
        // 1.x `findAtSnapshot`：选区完全落在某条已有标注内时进入「标注 · 编辑」态。
        let mut fx = CardFx {
            opened: Some(std::time::Instant::now()),
            ..CardFx::default()
        };
        let mut note = String::new();
        if anchor.is_some() {
            self.sync_annotations();
            if let Some(engine) = self.annotations.engine.as_ref()
                && let Some(id) = engine.find_at_byte_range(start, end)
            {
                note = engine.get(&id).map(|a| a.note.clone()).unwrap_or_default();
                fx.editing = Some(id);
            }
        }
        self.annotations.locate = None;
        self.annotations.card_ghost = None;
        self.annotations.composer = Some(Composer {
            start,
            end,
            quote,
            field: TextField::with_text(&note, anchor.is_some()),
            anchor,
            fx,
        });
        self.focus = crate::app::Focus::AnnotationNote;
        // 1.x `annotationStore.REVEAL()`：引擎一发出「标注请求」事件就让右栏背后对齐标注档
        // 并展开——跟卡片浮在选区下方同时发生，不是等保存后才切；卡片收起时面板已经候在那。
        self.reveal_right_panel_tab(crate::app::right_panel::PanelTab::Annotations);
        self.request_redraw();
    }

    /// 输入卡片回车：保存标注。
    pub(in crate::app) fn commit_annotation(&mut self) {
        let Some(composer) = self.annotations.composer.take() else {
            return;
        };
        self.focus = crate::app::Focus::Editor;
        let note = composer.field.text().trim().to_owned();
        if note.is_empty() {
            self.request_redraw();
            return;
        }
        self.sync_annotations();
        self.ensure_annotation_engine();
        let added = self.annotations.engine.as_mut().and_then(|e| {
            e.add_from_byte_range(composer.start, composer.end, &note)
                .map(|a| a.id.clone())
        });
        if let Some(id) = added {
            self.finish_annotation(Some(id));
        } else {
            self.notify(
                crate::app::NoticeKind::Warning,
                "选中的文字无法定位，标注没有保存",
            );
        }
    }

    /// 新建前让引擎内容跟上当前正文（没有标注时同步会被跳过）。
    fn ensure_annotation_engine(&mut self) {
        if let Some(text) = self
            .editor
            .active()
            .and_then(|d| d.text().rope())
            .map(ToString::to_string)
        {
            match self.annotations.engine.as_mut() {
                Some(engine) => with_big_stack(|| engine.replace_content(&text)),
                None => {
                    self.annotations.engine = Some(with_big_stack(|| AnnotationEngine::new(&text)))
                }
            }
        }
    }

    fn finish_annotation(&mut self, new_id: Option<String>) {
        if let Some(id) = new_id {
            self.set_annotation_view(AnnView::Current);
            self.mark_entering(&id);
            self.annotations.relay = self
                .animations_on()
                .then(|| (id, std::time::Instant::now()));
        }
        // 保存后由标注高亮接替临时选区，避免两层底色叠加，下一次输入也不会替换引文。
        if let Some(doc) = self.editor.active_mut() {
            let head = doc.selection.head;
            doc.selection = momark_core::Selection::new(head, head);
        }
        self.annotations.synced_rev = self.editor.active().map(|d| d.revision);
        self.annotations.generation += 1;
        self.save_annotations();
        self.request_redraw();
    }

    /// 输入卡片 Esc：放弃。
    pub(in crate::app) fn cancel_annotation(&mut self) {
        if self.annotation_card_open() {
            self.leave_annotation_card(true);
            return;
        }
        if self.annotations.composer.take().is_some()
            && self.focus == crate::app::Focus::AnnotationNote
        {
            self.focus = crate::app::Focus::Editor;
        }
        self.request_redraw();
    }

    /// 删除一条标注。
    pub(in crate::app) fn delete_annotation(&mut self, id: &str) {
        let removed = self
            .annotations
            .engine
            .as_mut()
            .is_some_and(|e| e.remove(id));
        if removed {
            self.annotations.generation += 1;
            self.save_annotations();
            self.request_redraw();
        }
    }

    /// 点击列表里的标注：滚到首段，同时点亮整条标注。
    pub(in crate::app) fn reveal_annotation(&mut self, id: &str) {
        let Some(engine) = self.annotations.engine.as_ref() else {
            return;
        };
        let Some(annotation) = engine.get(id) else {
            return;
        };
        let ranges = momark_annotations::resolve_to_markdown_bytes(engine.doc(), annotation);
        let Some(range) = ranges.first().cloned() else {
            self.flash("这条标注的原文已不存在");
            return;
        };
        self.annotations.locate = Some(Locate::current(id, self.animations_on()));
        self.jump_to_annotation_bytes(range);
    }

    /// 装饰层：当前文档标注的正文高亮。
    pub(in crate::app) fn annotation_decorations(
        &mut self,
        doc_rev: u64,
    ) -> Option<Vec<momark_richtext::Decoration>> {
        let key = Some((doc_rev, self.annotations.generation));
        if self.annotations.deco_key == key {
            return None;
        }
        self.annotations.deco_key = key;
        const BASE: u64 = 0x2000_0000_0000_0000;
        self.annotations.order.clear();
        let mut built = Vec::new();
        if let Some(engine) = self.annotations.engine.as_ref() {
            for (i, annotation) in engine
                .list()
                .into_iter()
                .filter(|a| !a.archived)
                .enumerate()
            {
                let index = i + 1;
                let ranges =
                    momark_annotations::resolve_to_markdown_bytes(engine.doc(), &annotation);
                self.annotations.order.insert(annotation.id, index);
                for (j, range) in ranges.into_iter().enumerate() {
                    // 连续编号，跨 64 个以上段落的长标注也不与下一条冲突。
                    built.push(momark_richtext::Decoration::mark(
                        momark_richtext::DecorationId(BASE + built.len() as u64),
                        momark_richtext::DecorationLayer::Annotation,
                        momark_richtext::ByteOffset::range(range),
                        momark_richtext::MarkStyle::Annotation {
                            index,
                            first: j == 0,
                            copied: annotation.copied,
                        },
                    ));
                }
            }
        }
        Some(built)
    }
}
