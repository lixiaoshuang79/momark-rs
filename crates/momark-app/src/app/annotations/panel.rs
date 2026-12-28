//! 右栏「标注」档的界面状态与操作（同 1.x `annotationMode.vue` / `store/annotation.ts`）。
//!
//! - 「当前 / 历史」二级分段；当前列表只列未归档条目，失效的收在可折叠的「失效」组里；
//! - 「复制 N 条未复制的标注」只复制未复制、未失效的条目，复制后标为第 N 轮并移入历史；
//! - 历史按轮次分组（新的在前），默认只展开最新一轮；条目可定位、恢复、删除；
//! - 底条「＋ 全局备注」在底条上方就地展开输入区；卡片双击就地编辑备注。

use std::collections::HashMap;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use momark_annotations::{
    AnchorState, Annotation, CompareStatus, InspectMatch, SnapshotComparison, compare_snapshots,
    origin_snapshot_of,
};

use super::super::App;
use crate::app::animation::Clock;
use crate::field::TextField;

/// 新条目入场：位移淡入 280ms。
pub(crate) const ENTER_IN: Duration = Duration::from_millis(280);
/// 新条目入场：底色从强调色 8% 退到透明 1200ms。
pub(crate) const ENTER_GLOW: Duration = Duration::from_millis(1200);
/// 二级分段下划线滑动 260ms。
pub(crate) const SEG_SLIDE: Duration = Duration::from_millis(260);
/// 「已复制 ✓」停留时长。
const COPY_DONE: Duration = Duration::from_millis(1500);

/// 「当前 / 历史」。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum AnnView {
    #[default]
    Current,
    History,
}

/// 历史条目的比对状态（1.x `THistoryStatus`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum HistoryStatus {
    Unchanged,
    Changed,
    Rewritten,
    Deleted,
    Pending,
    Global,
}

impl HistoryStatus {
    pub(crate) fn label(self) -> &'static str {
        match self {
            HistoryStatus::Unchanged => "未改动",
            HistoryStatus::Changed => "已修改",
            HistoryStatus::Rewritten => "整句改写",
            HistoryStatus::Deleted => "原文已删除",
            HistoryStatus::Pending => "待比对",
            HistoryStatus::Global => "全局备注",
        }
    }
}

/// 一条历史标注与它的比对结果。
#[derive(Debug, Clone)]
pub(crate) struct HistoryItem {
    pub(crate) annotation: Annotation,
    pub(crate) status: HistoryStatus,
    pub(crate) comparison: Option<SnapshotComparison>,
    /// 「标注时」与「现在」的带格式片段（加粗、行内代码等，标注段本身高亮）。
    pub(crate) before: Option<super::HistorySnippet>,
    pub(crate) now: Option<super::HistorySnippet>,
    /// 现在只能对应到原段落（整句改写）。
    pub(crate) block_match: bool,
}

/// 一轮历史。
#[derive(Debug, Clone)]
pub(crate) struct HistoryGroup {
    pub(crate) round: u32,
    pub(crate) at: u64,
    pub(crate) items: Vec<HistoryItem>,
}

/// 标注档的界面状态。
#[derive(Default)]
pub(crate) struct PanelUi {
    pub(crate) view: AnnView,
    /// 二级分段下划线：起点（0 当前 / 1 历史）与动画。
    pub(crate) seg_motion: Option<(f32, Clock)>,
    pub(crate) orphan_open: bool,
    /// 用户展开 / 收起过的轮次；没有记录的只有最新一轮展开。
    pub(crate) open_rounds: HashMap<u32, bool>,
    pub(crate) menu_open: bool,
    /// 全局备注输入区。
    pub(crate) global: Option<TextField>,
    /// 就地编辑：条目 id 与输入框。
    pub(crate) editing: Option<(String, TextField)>,
    /// 刚保存的条目（入场动画）。
    pub(crate) entering: Vec<(String, Clock)>,
    pub(crate) copy_done: Option<Instant>,
    pub(crate) archive_hint: bool,
    /// 历史「只看有变化」开关（1.x `onlyChanged`）：隐藏未改动的条目，删除/改写/
    /// 待比对仍留着。
    pub(crate) only_changed: bool,
    /// 列表的滚动位置与最大值（绘制时更新）。
    pub(crate) scroll: f32,
    pub(crate) scroll_max: f32,
    /// 本帧画出的卡片 / 历史条目的 id（命中区里的下标指向它）。
    pub(crate) ids: Vec<String>,
}

impl PanelUi {
    pub(crate) fn animating(&self) -> bool {
        self.seg_motion.as_ref().is_some_and(|(_, c)| !c.done())
            || self.entering.iter().any(|(_, c)| !c.done())
            || self.copy_done.is_some()
    }

    /// 分段下划线的位置（0 当前 → 1 历史）。
    pub(crate) fn seg_position(&self) -> f32 {
        let to = if self.view == AnnView::History {
            1.0
        } else {
            0.0
        };
        match &self.seg_motion {
            Some((from, clock)) if !clock.done() => {
                let k = clock.progress_with(crate::theme::CubicBezier::STANDARD);
                from + (to - from) * k
            }
            _ => to,
        }
    }

    pub(crate) fn copy_done_now(&mut self) -> bool {
        match self.copy_done {
            Some(at) if at.elapsed() < COPY_DONE => true,
            Some(_) => {
                self.copy_done = None;
                false
            }
            None => false,
        }
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// 条目的三种状态（1.x `status`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CardStatus {
    Pending,
    Copied,
    Orphan,
}

pub(crate) fn card_status(a: &Annotation) -> CardStatus {
    if a.anchor_state == AnchorState::Orphaned {
        CardStatus::Orphan
    } else if a.copied {
        CardStatus::Copied
    } else {
        CardStatus::Pending
    }
}

/// 块类型说明（1.x `compare.kind.*`）。
pub(crate) fn kind_label(s: &momark_annotations::AnnotationSnapshot) -> String {
    use momark_annotations::SnapshotKind as K;
    let base = match s.kind {
        K::Paragraph => "段落".to_owned(),
        K::Heading => format!("标题 H{}", s.level.unwrap_or(1)),
        K::List => {
            if s.trail
                .iter()
                .any(|t| t == "order-list" || t == "ordered-list")
            {
                "有序列表".to_owned()
            } else {
                "列表".to_owned()
            }
        }
        K::Task => {
            if s.checked == Some(true) {
                "任务项 · 已完成".to_owned()
            } else {
                "任务项".to_owned()
            }
        }
        K::Table => match s.cell {
            Some(c) if c.row == 0 => "表格 · 表头".to_owned(),
            Some(c) => format!("表格 · 第 {} 行", c.row),
            None => "表格".to_owned(),
        },
        K::Quote => "引用".to_owned(),
        K::Code => match &s.lang {
            Some(lang) if !lang.is_empty() => format!("代码块 · {lang}"),
            _ => "代码块".to_owned(),
        },
        K::Math => "公式".to_owned(),
        K::Html => "HTML".to_owned(),
        K::Diagram => "图表".to_owned(),
        K::Frontmatter => "文档属性".to_owned(),
        K::Footnote => "脚注".to_owned(),
        K::Other => "其他".to_owned(),
    };
    if s.kind != K::Quote && s.trail.first().is_some_and(|t| t == "block-quote") {
        format!("引用 › {base}")
    } else {
        base
    }
}

impl App {
    /// 当前列表（未归档），按文档顺序。
    pub(crate) fn annotation_lists(&self) -> (Vec<Annotation>, Vec<Annotation>) {
        let current = self.annotations.current();
        current
            .into_iter()
            .partition(|a| a.anchor_state != AnchorState::Orphaned)
    }

    /// 计数：未复制、已复制、失效。
    pub(crate) fn annotation_counts(&self) -> (usize, usize, usize) {
        let mut counts = (0, 0, 0);
        for a in self.annotations.current() {
            match card_status(&a) {
                CardStatus::Pending => counts.0 += 1,
                CardStatus::Copied => counts.1 += 1,
                CardStatus::Orphan => counts.2 += 1,
            }
        }
        counts
    }

    /// 条目序号（1 起，按未归档条目的文档顺序）。
    pub(crate) fn annotation_order(&self, id: &str) -> usize {
        self.annotations
            .current()
            .iter()
            .position(|a| a.id == id)
            .map_or(0, |i| i + 1)
    }

    /// 历史分组（新的一轮在前），条目带比对结果。
    pub(crate) fn annotation_history(&self) -> Vec<HistoryGroup> {
        let Some(engine) = self.annotations.engine.as_ref() else {
            return Vec::new();
        };
        let mut archived: Vec<Annotation> =
            engine.list().into_iter().filter(|a| a.archived).collect();
        archived.sort_by_key(|a| std::cmp::Reverse(a.archived_at.unwrap_or(0)));
        let ids: Vec<&str> = archived.iter().map(|a| a.id.as_str()).collect();
        let inspections = engine.inspect(Some(&ids));
        let mut groups: Vec<HistoryGroup> = Vec::new();
        for annotation in archived {
            let round = annotation.round.unwrap_or(0);
            let inspection = inspections.iter().find(|i| i.id == annotation.id);
            let item = history_item(annotation, inspection);
            match groups.iter_mut().find(|g| g.round == round) {
                Some(g) => {
                    g.at = g.at.max(item.annotation.archived_at.unwrap_or(0));
                    g.items.push(item);
                }
                None => groups.push(HistoryGroup {
                    round,
                    at: item.annotation.archived_at.unwrap_or(0),
                    items: vec![item],
                }),
            }
        }
        for g in &mut groups {
            g.items.sort_by_key(|i| {
                (
                    i.annotation.sent_index.unwrap_or(u32::MAX),
                    i.annotation.created_at,
                )
            });
        }
        groups.sort_by_key(|g| std::cmp::Reverse(g.round));
        groups
    }

    /// 某一轮是否展开：默认只展开最新一轮。
    pub(crate) fn history_round_open(&self, round: u32, latest: Option<u32>) -> bool {
        self.annotations
            .ui
            .open_rounds
            .get(&round)
            .copied()
            .unwrap_or(Some(round) == latest)
    }

    pub(in crate::app) fn set_annotation_view(&mut self, view: AnnView) {
        let ui = &mut self.annotations.ui;
        if ui.view == view {
            return;
        }
        let from = ui.seg_position();
        ui.view = view;
        ui.menu_open = false;
        ui.scroll = 0.0;
        let clock = self.clock(SEG_SLIDE);
        self.annotations.ui.seg_motion = clock.map(|c| (from, c));
        self.request_redraw();
    }

    fn annotations_changed(&mut self) {
        self.annotations.locate = None;
        self.annotations.generation += 1;
        self.save_annotations();
        self.request_redraw();
    }

    fn with_annotation(&mut self, id: &str, f: impl FnOnce(&mut Annotation)) -> bool {
        let Some(engine) = self.annotations.engine.as_mut() else {
            return false;
        };
        let Some(a) = engine.get_mut(id) else {
            return false;
        };
        f(a);
        a.updated_at = now_ms();
        true
    }

    /// ↺ 重新标记为未复制。
    pub(in crate::app) fn recopy_annotation(&mut self, id: &str) {
        if self.with_annotation(id, |a| a.copied = false) {
            self.annotations_changed();
        }
    }

    /// 归档（单条或多条）：移入历史。
    pub(in crate::app) fn archive_annotations(&mut self, ids: &[String]) -> usize {
        let at = now_ms();
        let mut changed = 0;
        for id in ids {
            if self.with_annotation(id, |a| {
                if !a.archived {
                    a.archived = true;
                    a.archived_at = Some(at);
                }
            }) {
                changed += 1;
            }
        }
        if changed > 0 {
            self.annotations_changed();
        }
        changed
    }

    /// 底条「⋯」菜单里的三种归档。
    pub(in crate::app) fn archive_annotations_by(&mut self, which: ArchiveWhich) {
        self.annotations.ui.menu_open = false;
        let ids: Vec<String> = self
            .annotations
            .current()
            .into_iter()
            .filter(|a| match which {
                ArchiveWhich::Copied => card_status(a) == CardStatus::Copied,
                ArchiveWhich::Orphan => card_status(a) == CardStatus::Orphan,
                ArchiveWhich::All => true,
            })
            .map(|a| a.id)
            .collect();
        let n = self.archive_annotations(&ids);
        if n > 0 {
            self.flash_done(format!("已归档 {n} 条，可在「历史」里找到"));
        }
        self.request_redraw();
    }

    /// 历史里的「恢复」：回到当前列表，仍为已复制。
    pub(in crate::app) fn restore_annotation(&mut self, id: &str) {
        if self.with_annotation(id, |a| {
            a.archived = false;
            a.archived_at = None;
        }) {
            self.annotations_changed();
        }
    }

    /// 从历史里永久删除。
    pub(in crate::app) fn delete_archived_annotations(&mut self, ids: &[String]) {
        let mut removed = false;
        if let Some(engine) = self.annotations.engine.as_mut() {
            for id in ids {
                if engine.get(id).is_some_and(|a| a.archived) {
                    removed |= engine.remove(id);
                }
            }
        }
        if removed {
            self.annotations_changed();
        }
    }

    /// 「整组删除」：确认后删除一轮历史。
    pub(in crate::app) fn delete_history_round(&mut self, round: u32) {
        let n = self
            .annotation_history()
            .into_iter()
            .find(|g| g.round == round)
            .map_or(0, |g| g.items.len());
        if n == 0 {
            return;
        }
        if self.window.handle.is_none() {
            self.confirmed_delete_history_round(round);
            return;
        }
        let detail = format!("删除第 {round} 轮的 {n} 条历史标注？此操作不可撤销。");
        self.show_confirm("删除本轮历史", &detail, "删除", move |ok| {
            ok.then_some(crate::app::UserEvent::AnnotationsDeleteRound(round))
        });
    }

    pub(crate) fn confirmed_delete_history_round(&mut self, round: u32) {
        let ids: Vec<String> = self
            .annotation_history()
            .into_iter()
            .find(|g| g.round == round)
            .map(|g| g.items.into_iter().map(|i| i.annotation.id).collect())
            .unwrap_or_default();
        let n = ids.len();
        self.delete_archived_annotations(&ids);
        if n > 0 {
            self.flash(format!("已删除第 {round} 轮共 {n} 条"));
        }
    }

    /// 「清空历史」：确认后删除全部历史。
    pub(in crate::app) fn clear_annotation_history(&mut self) {
        let n: usize = self
            .annotation_history()
            .iter()
            .map(|g| g.items.len())
            .sum();
        if n == 0 {
            return;
        }
        if self.window.handle.is_none() {
            self.confirmed_clear_annotation_history();
            return;
        }
        let detail = format!("清空全部 {n} 条历史标注？此操作不可撤销。");
        self.show_confirm("清空历史", &detail, "清空", |ok| {
            ok.then_some(crate::app::UserEvent::AnnotationsClearHistory)
        });
    }

    pub(crate) fn confirmed_clear_annotation_history(&mut self) {
        let ids: Vec<String> = self
            .annotation_history()
            .into_iter()
            .flat_map(|g| g.items.into_iter().map(|i| i.annotation.id))
            .collect();
        let n = ids.len();
        self.delete_archived_annotations(&ids);
        if n > 0 {
            self.flash(format!("已清空历史，共 {n} 条"));
        }
    }

    /// 打开 / 收起全局备注输入区。
    pub(in crate::app) fn open_global_note(&mut self) {
        self.annotations.ui.global = Some(TextField::default());
        self.annotations.ui.menu_open = false;
        self.focus = crate::app::Focus::AnnotationGlobal;
        self.request_redraw();
    }

    pub(in crate::app) fn close_global_note(&mut self) {
        self.annotations.ui.global = None;
        if self.focus == crate::app::Focus::AnnotationGlobal {
            self.focus = crate::app::Focus::Editor;
        }
        self.request_redraw();
    }

    /// 保存全局备注。
    pub(in crate::app) fn save_global_note(&mut self) {
        let Some(field) = self.annotations.ui.global.as_ref() else {
            return;
        };
        let note = field.text().trim().to_owned();
        if note.is_empty() {
            return;
        }
        self.sync_annotations();
        self.ensure_annotation_engine();
        let id = self
            .annotations
            .engine
            .as_mut()
            .and_then(|e| e.add_global(&note).map(|a| a.id.clone()));
        self.close_global_note();
        if let Some(id) = id {
            self.mark_entering(&id);
            self.annotations_changed();
        }
    }

    /// 双击卡片：就地编辑备注。
    pub(in crate::app) fn start_edit_annotation(&mut self, id: &str) {
        let Some(a) = self.annotations.engine.as_ref().and_then(|e| e.get(id)) else {
            return;
        };
        if card_status(a) == CardStatus::Orphan {
            return;
        }
        let mut field = TextField::default();
        field.set_text(&a.note);
        self.annotations.locate = None;
        self.annotations.ui.editing = Some((id.to_owned(), field));
        self.focus = crate::app::Focus::AnnotationEdit;
        self.request_redraw();
    }

    pub(in crate::app) fn cancel_edit_annotation(&mut self) {
        self.annotations.ui.editing = None;
        if self.focus == crate::app::Focus::AnnotationEdit {
            self.focus = crate::app::Focus::Editor;
        }
        self.request_redraw();
    }

    pub(in crate::app) fn commit_edit_annotation(&mut self) {
        let Some((id, field)) = self.annotations.ui.editing.as_ref() else {
            return;
        };
        let note = field.text();
        if note.trim().is_empty() {
            return;
        }
        let (id, note) = (id.clone(), note.to_owned());
        let updated = self
            .annotations
            .engine
            .as_mut()
            .is_some_and(|e| e.update_note(&id, &note));
        self.cancel_edit_annotation();
        if updated {
            self.annotations_changed();
        }
    }

    /// 刚保存的条目：面板正停在标注档时播入场动画。
    pub(in crate::app) fn mark_entering(&mut self, id: &str) {
        let showing = self.right_panel.open
            && self.right_panel.tab == crate::app::right_panel::PanelTab::Annotations;
        if !showing {
            return;
        }
        if let Some(clock) = self.clock(ENTER_GLOW) {
            let ui = &mut self.annotations.ui;
            ui.entering.retain(|(_, c)| !c.done());
            ui.entering.push((id.to_owned(), clock));
        }
    }

    /// 复制所有未复制的标注（1.x `copyAll`）：写进剪贴板，标为第 N 轮已复制并移入历史。
    pub(in crate::app) fn copy_pending_annotations(&mut self) {
        let pending: Vec<String> = self
            .annotations
            .current()
            .into_iter()
            .filter(|a| card_status(a) == CardStatus::Pending)
            .map(|a| a.id)
            .collect();
        if pending.is_empty() {
            return;
        }
        let Some(engine) = self.annotations.engine.as_mut() else {
            return;
        };
        let refs: Vec<&str> = pending.iter().map(String::as_str).collect();
        engine.ensure_origins(&refs);
        let items = engine.get_export(Some(&refs));
        if items.len() != pending.len() {
            self.notify(crate::app::NoticeKind::Error, "编辑器还没就绪，稍后再试");
            return;
        }
        let pathname = self
            .annotations
            .path
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        let text = momark_annotations::build_copy_text(&items, &pathname);
        let round = self.annotations.round.max(1);
        let at = now_ms();
        let sent: HashMap<String, u32> = items
            .iter()
            .map(|i| (i.id.clone(), u32::try_from(i.index).unwrap_or(u32::MAX)))
            .collect();
        for id in &pending {
            let index = sent.get(id).copied();
            self.with_annotation(id, |a| {
                a.copied = true;
                a.round = Some(round);
                a.sent_quote = Some(a.anchor.quote.clone());
                if index.is_some() {
                    a.sent_index = index;
                }
                a.archived = true;
                a.archived_at = Some(at);
            });
        }
        self.annotations.round = round + 1;
        self.annotations.copied_text = Some(text.clone());
        self.set_clipboard(text, false);
        self.annotations.ui.copy_done = Some(Instant::now());
        self.annotations.ui.archive_hint = self.annotation_counts().1 > 0;
        self.notify(crate::app::NoticeKind::Info, "已复制到剪贴板");
        self.notice.until = Some(Instant::now() + Duration::from_millis(2000));
        self.annotations_changed();
    }

    /// 「上一轮的 n 条可归档」：仍留在当前列表的已复制条目。
    pub(crate) fn archive_hint_ids(&self) -> Vec<String> {
        self.annotations
            .current()
            .into_iter()
            .filter(|a| card_status(a) == CardStatus::Copied)
            .map(|a| a.id)
            .collect()
    }
}

impl App {
    /// 鼠标在右栏标注档上时滚动列表。返回是否处理了。
    pub(in crate::app) fn scroll_annotation_panel(&mut self, (x, y): (f32, f32), dy: f32) -> bool {
        let showing = self.right_panel.open
            && self.right_panel.tab == crate::app::right_panel::PanelTab::Annotations
            && self.layout.right_panel_visible.contains(x, y);
        if !showing || dy == 0.0 {
            return false;
        }
        let ui = &mut self.annotations.ui;
        let next = (ui.scroll - dy).clamp(0.0, ui.scroll_max);
        if next != ui.scroll {
            ui.scroll = next;
            self.request_redraw();
        }
        true
    }

    fn ann_id(&self, i: u16) -> Option<String> {
        self.annotations.ui.ids.get(usize::from(i)).cloned()
    }

    /// 标注档里的点击。
    pub(in crate::app) fn click_annotation_panel(
        &mut self,
        part: crate::app::right_panel::PanelHit,
    ) {
        use crate::app::Focus;
        use crate::app::right_panel::{AnnTool, PanelHit as H};
        if !matches!(part, H::AnnMenu | H::AnnMenuArchive(_)) {
            self.annotations.ui.menu_open = false;
        }
        match part {
            H::AnnView(view) => self.set_annotation_view(view),
            H::AnnCard(i) => {
                let Some(id) = self.ann_id(i) else { return };
                let (x, y) = self.pointer.mouse;
                if self.click_count(x, y) == 2 {
                    self.start_edit_annotation(&id);
                } else {
                    self.reveal_annotation(&id);
                }
            }
            H::AnnTool(i, tool) => {
                let Some(id) = self.ann_id(i) else { return };
                match tool {
                    AnnTool::Edit => self.start_edit_annotation(&id),
                    AnnTool::Locate => self.reveal_annotation(&id),
                    AnnTool::Recopy => self.recopy_annotation(&id),
                    AnnTool::Archive => {
                        self.archive_annotations(&[id]);
                    }
                    AnnTool::Delete => self.delete_annotation(&id),
                }
            }
            H::AnnEditField => {
                self.focus = Focus::AnnotationEdit;
                let (x, y) = self.pointer.mouse;
                self.click_field(x, y);
            }
            H::AnnEditSave => self.commit_edit_annotation(),
            H::AnnEditCancel => self.cancel_edit_annotation(),
            H::AnnOrphanToggle => {
                self.annotations.ui.orphan_open = !self.annotations.ui.orphan_open;
            }
            H::AnnHintArchive => {
                let ids = self.archive_hint_ids();
                let n = self.archive_annotations(&ids);
                self.annotations.ui.archive_hint = false;
                if n > 0 {
                    self.flash_done(format!("已归档 {n} 条，可在「历史」里找到"));
                }
            }
            H::AnnHintClose => self.annotations.ui.archive_hint = false,
            H::AnnGlobalOpen => self.open_global_note(),
            H::AnnCopy => self.copy_pending_annotations(),
            H::AnnMenu => self.annotations.ui.menu_open = !self.annotations.ui.menu_open,
            H::AnnMenuArchive(which) => self.archive_annotations_by(which),
            H::AnnGlobalField => {
                self.focus = Focus::AnnotationGlobal;
                let (x, y) = self.pointer.mouse;
                self.click_field(x, y);
            }
            H::AnnGlobalSave => self.save_global_note(),
            H::AnnGlobalCancel => self.close_global_note(),
            H::AnnRound(round) => {
                let latest = self.annotation_history().first().map(|g| g.round);
                let open = self.history_round_open(round, latest);
                self.annotations.ui.open_rounds.insert(round, !open);
            }
            H::AnnRoundDelete(round) => self.delete_history_round(round),
            H::AnnHistory(i) | H::AnnHistoryLocate(i) => {
                if let Some(id) = self.ann_id(i) {
                    self.reveal_history_annotation(&id);
                }
            }
            H::AnnHistoryRestore(i) => {
                if let Some(id) = self.ann_id(i) {
                    self.restore_annotation(&id);
                }
            }
            H::AnnHistoryDelete(i) => {
                if let Some(id) = self.ann_id(i) {
                    self.delete_archived_annotations(&[id]);
                }
            }
            H::AnnClearHistory => self.clear_annotation_history(),
            H::AnnOnlyChanged => {
                self.annotations.ui.only_changed = !self.annotations.ui.only_changed;
            }
            H::AnnCopiedTextOpen => self.open_copied_drawer(),
            H::AnnAutoHistoryRestore => self.restore_auto_history(),
            H::AnnAutoHistoryDisable => self.disable_auto_history(),
            _ => {}
        }
        self.request_redraw();
    }

    /// 历史条目定位：按 1.x `revealTarget` 的结果跳到现在的位置或原段落，并说明。
    pub(in crate::app) fn reveal_history_annotation(&mut self, id: &str) {
        use momark_annotations::RevealStatus as R;
        let Some(engine) = self.annotations.engine.as_ref() else {
            return;
        };
        let target = engine.reveal_target(id);
        let message = match target.status {
            R::Range => None,
            R::Block => Some("原句已整句改写，已定位到它原来所在的段落"),
            R::Context => Some("这句话已被删除，已定位到它原来所在的段落"),
            R::Near => Some("原文已连同段落删除，已定位到它原来位置的附近"),
            R::None => Some("原文已删除，正文里找不到对应的位置"),
            R::Global => Some("全局备注针对整篇文档，没有对应的正文位置"),
        };
        let doc = engine.doc();
        let block = target.status != R::Range;
        let ranges: Vec<_> = if block {
            target
                .block_path
                .as_ref()
                .and_then(|p| doc.block_by_path(p))
                .map(|b| b.source_range.clone())
                .into_iter()
                .collect()
        } else {
            target
                .ranges
                .iter()
                .filter_map(|r| {
                    doc.block_by_path(&r.block_path)?
                        .utf16_range_to_doc_bytes(r.start, r.end)
                })
                .collect()
        };
        self.annotations.locate = None;
        if let Some(range) = ranges.first().cloned() {
            self.annotations.locate =
                Some(super::Locate::history(ranges, block, self.animations_on()));
            self.jump_to_annotation_bytes(if block {
                range.start..range.start
            } else {
                range
            });
        }
        if let Some(message) = message {
            self.flash(message);
        }
    }
}

impl App {
    /// 预览按排版位置滚动，以标注本身提示目标；源码视图仍以实际选区定位。
    pub(in crate::app) fn jump_to_annotation_bytes(&mut self, range: std::ops::Range<usize>) {
        let Some(doc) = self.editor.active() else {
            return;
        };
        let Some(rope) = doc.text().rope() else {
            return;
        };
        let len = rope.len_bytes();
        let (a, b) = (
            rope.byte_to_char(range.start.min(len)),
            rope.byte_to_char(range.end.min(len)),
        );
        let (line, col) = momark_core::Lines::pos_to_line_col(doc.text(), a);
        if self.markdown_shown_area() == Some(self.layout.editor) {
            self.focus = crate::app::Focus::Editor;
            self.jump_to_markdown_heading(line, col, 0);
        } else {
            self.jump_to(line, col, b.saturating_sub(a));
        }
    }
}

/// 底条菜单里的归档范围。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ArchiveWhich {
    Copied,
    Orphan,
    All,
}

fn history_item(
    annotation: Annotation,
    inspection: Option<&momark_annotations::AnnotationInspection>,
) -> HistoryItem {
    if annotation.is_global() {
        return HistoryItem {
            annotation,
            status: HistoryStatus::Global,
            comparison: None,
            before: None,
            now: None,
            block_match: false,
        };
    }
    let origin = origin_snapshot_of(&annotation);
    let before = origin
        .as_ref()
        .map(super::snapshot_snippet::render)
        .or_else(|| Some(super::HistorySnippet::plain(annotation.anchor.quote.clone())));
    let (Some(origin), Some(inspection)) = (origin, inspection) else {
        return HistoryItem {
            annotation,
            status: HistoryStatus::Pending,
            comparison: None,
            before,
            now: None,
            block_match: false,
        };
    };
    let comparison = compare_snapshots(
        &origin,
        inspection.inspect_match,
        inspection.snapshot.as_ref(),
    );
    let status = match comparison.status {
        CompareStatus::Unchanged => HistoryStatus::Unchanged,
        CompareStatus::Changed => HistoryStatus::Changed,
        CompareStatus::Rewritten => HistoryStatus::Rewritten,
        CompareStatus::Deleted => HistoryStatus::Deleted,
    };
    let now = inspection
        .snapshot
        .as_ref()
        .map(super::snapshot_snippet::render);
    HistoryItem {
        annotation,
        status,
        comparison: Some(comparison),
        before,
        now,
        block_match: inspection.inspect_match == InspectMatch::Block,
    }
}
