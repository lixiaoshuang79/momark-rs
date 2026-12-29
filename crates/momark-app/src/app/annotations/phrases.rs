//! 墨记 1.x 的常用语设置弹窗（`components/quickPhraseSettings.vue`）：本窗口模态。
//!
//! 卡片头的「管理常用语」打开；改完即写设置（没有保存按钮），卡片上的胶囊实时刷新。
//! - 点文字就地编辑：`↵` 提交、`Esc` 还原、失焦提交；空 = 还原，超长 / 重复抖动并在行下提示；
//! - 「添加常用语」：`↵` 提交后自动再开一行（连续录入），满 9 条为止；
//! - 删除 / 恢复默认后 5 秒内可撤销；
//! - 拖动行首手柄排序（其余行让位 160ms），或焦点行上按 `⌥↑` / `⌥↓`；
//! - 「完成」/ `Esc` / 点遮罩关闭。打开时不抢焦点：焦点仍留在卡片的输入框里。

use std::time::{Duration, Instant};

use crate::app::{App, Focus};
use crate::field::TextField;

/// 入场：200ms 标准缓动，淡入并从下方 6px 落位。
pub(crate) const OPEN: Duration = Duration::from_millis(200);
/// 错误提示保持时长。
pub(crate) const ERROR: Duration = Duration::from_millis(1400);
/// 抖动时长。
pub(crate) const SHAKE: Duration = Duration::from_millis(300);
/// 撤销条保持时长。
pub(crate) const UNDO: Duration = Duration::from_millis(5000);
/// 拖动时其余行让位 / 松手落位的过渡。
pub(crate) const SHIFT: Duration = Duration::from_millis(160);
/// 落点线出现动画。
pub(crate) const GAP_IN: Duration = Duration::from_millis(140);
/// 行高。
pub(crate) const ROW_H: f32 = 32.0;

/// 错误提示 / 抖动落在哪一行。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PhraseKey {
    Row(usize),
    New,
}

/// 可撤销的操作。
#[derive(Clone, Debug)]
pub(crate) enum PhraseUndo {
    /// 删掉的那一条与原下标（撤销时按原位插回）。
    Deleted { phrase: String, index: usize },
    /// 恢复默认之前的整张表。
    Reset(Vec<String>),
}

/// 弹窗上能点的部分。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PhrasePart {
    Reset,
    Text(usize),
    Grip(usize),
    Delete(usize),
    Field,
    Add,
    Undo,
    Done,
    RestoreDefaults,
    EmptyAdd,
    /// 卡片内的空白处。
    Card,
}

/// 拖动排序。
#[derive(Clone, Copy, Debug)]
pub(crate) struct PhraseDrag {
    pub(crate) from: usize,
    pub(crate) start_y: f32,
    pub(crate) dy: f32,
    pub(crate) to: usize,
    pub(crate) started: Instant,
}

/// 弹窗状态。
#[derive(Debug)]
pub(crate) struct PhraseSheet {
    pub(crate) opened: Instant,
    pub(crate) editing: Option<(usize, TextField)>,
    pub(crate) adding: Option<TextField>,
    pub(crate) error: Option<(PhraseKey, String, Instant)>,
    pub(crate) shake: Option<(PhraseKey, Instant)>,
    pub(crate) undo: Option<(PhraseUndo, String, Instant)>,
    pub(crate) drag: Option<PhraseDrag>,
    /// 松手后正在落位的行、起始位移与时刻。
    pub(crate) settle: Option<(usize, f32, Instant)>,
    /// 键盘焦点所在的行（`⌥↑` / `⌥↓` 移动它）。
    pub(crate) row_focus: Option<usize>,
    pub(crate) hover: Option<PhrasePart>,
    /// 关闭前焦点所在的位置（关闭时交还）。
    return_focus: Focus,
}

impl PhraseSheet {
    pub(crate) fn animating(&self, now: Instant) -> bool {
        let within = |t: Instant, d: Duration| now.duration_since(t) < d;
        within(self.opened, OPEN)
            || self.shake.is_some_and(|(_, t)| within(t, SHAKE))
            || self.error.as_ref().is_some_and(|(_, _, t)| within(*t, ERROR))
            || self.undo.as_ref().is_some_and(|(_, _, t)| within(*t, UNDO))
            || self.drag.is_some_and(|d| within(d.started, GAP_IN + SHIFT))
            || self.settle.is_some_and(|(_, _, t)| within(t, SHIFT))
    }
}

/// 校验失败的原因。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Invalid {
    Empty,
    Long,
    Dup,
}

fn validate(phrases: &[String], value: &str, except: Option<usize>) -> Result<String, Invalid> {
    let phrase = momark_annotations::normalize_phrase(value);
    if phrase.is_empty() {
        return Err(Invalid::Empty);
    }
    if phrase.chars().count() > momark_annotations::QUICK_PHRASE_MAX_LEN {
        return Err(Invalid::Long);
    }
    let dup = phrases.iter().enumerate().any(|(i, p)| {
        Some(i) != except && momark_annotations::normalize_phrase(p) == phrase
    });
    if dup {
        return Err(Invalid::Dup);
    }
    Ok(phrase)
}

fn error_text(reason: Invalid) -> String {
    match reason {
        Invalid::Long => format!("最多 {} 字", momark_annotations::QUICK_PHRASE_MAX_LEN),
        _ => "已存在".to_owned(),
    }
}

/// 达到 18 字才显示「n/24」计数。
pub(crate) fn len_hint(value: &str) -> String {
    let n = value.chars().count();
    if n >= 18 {
        format!("{n}/{}", momark_annotations::QUICK_PHRASE_MAX_LEN)
    } else {
        String::new()
    }
}

impl App {
    pub(crate) fn phrase_sheet_animating(&self) -> bool {
        self.annotations
            .phrase_sheet
            .as_ref()
            .is_some_and(|s| s.animating(Instant::now()))
    }

    /// 打开常用语设置弹窗（卡片保持打开，焦点不动）。
    pub(in crate::app) fn open_phrase_sheet(&mut self) {
        self.annotations.phrase_sheet = Some(PhraseSheet {
            opened: Instant::now(),
            editing: None,
            adding: None,
            error: None,
            shake: None,
            undo: None,
            drag: None,
            settle: None,
            row_focus: None,
            hover: None,
            return_focus: self.focus,
        });
        self.request_redraw();
    }

    /// 关闭弹窗：放弃进行中的编辑，焦点交还给卡片。
    pub(in crate::app) fn close_phrase_sheet(&mut self) {
        let Some(sheet) = self.annotations.phrase_sheet.take() else {
            return;
        };
        if self.focus == Focus::PhraseField {
            self.focus = if self.annotation_card_open() {
                Focus::AnnotationNote
            } else {
                sheet.return_focus
            };
        }
        self.request_redraw();
    }

    fn flash_phrase_error(&mut self, key: PhraseKey, reason: Invalid) {
        if let Some(sheet) = self.annotations.phrase_sheet.as_mut() {
            let now = Instant::now();
            sheet.error = Some((key, error_text(reason), now));
            sheet.shake = Some((key, now));
        }
        self.request_redraw();
    }

    /// 点文字：就地编辑第 `index` 条。
    pub(in crate::app) fn start_phrase_edit(&mut self, index: usize) {
        self.blur_phrase_fields();
        let phrases = self.quick_phrases();
        let Some(phrase) = phrases.get(index) else {
            return;
        };
        if let Some(sheet) = self.annotations.phrase_sheet.as_mut() {
            sheet.editing = Some((index, TextField::with_text(phrase, false)));
            sheet.row_focus = Some(index);
            self.focus = Focus::PhraseField;
        }
        self.request_redraw();
    }

    fn cancel_phrase_edit(&mut self) {
        if let Some(sheet) = self.annotations.phrase_sheet.as_mut() {
            sheet.editing = None;
        }
    }

    /// `↵` 提交编辑：空 = 还原，超长 / 重复留在编辑态并提示。
    fn commit_phrase_edit(&mut self) {
        let Some((index, value)) = self
            .annotations
            .phrase_sheet
            .as_ref()
            .and_then(|s| s.editing.as_ref())
            .map(|(i, f)| (*i, f.text().to_owned()))
        else {
            return;
        };
        let mut phrases = self.quick_phrases();
        match validate(&phrases, &value, Some(index)) {
            Err(Invalid::Empty) => self.cancel_phrase_edit(),
            Err(reason) => return self.flash_phrase_error(PhraseKey::Row(index), reason),
            Ok(phrase) => {
                if phrases.get(index) != Some(&phrase) && index < phrases.len() {
                    phrases[index] = phrase;
                    self.set_quick_phrases(phrases);
                }
                self.cancel_phrase_edit();
            }
        }
        self.focus_sheet_away_from_field();
    }

    /// 失焦 = 提交；非法值不写入：空静默还原，超长 / 重复还原并给出原因。
    fn blur_phrase_edit(&mut self) {
        let Some((index, value)) = self
            .annotations
            .phrase_sheet
            .as_ref()
            .and_then(|s| s.editing.as_ref())
            .map(|(i, f)| (*i, f.text().to_owned()))
        else {
            return;
        };
        match validate(&self.quick_phrases(), &value, Some(index)) {
            Err(Invalid::Empty) => self.cancel_phrase_edit(),
            Err(reason) => {
                self.flash_phrase_error(PhraseKey::Row(index), reason);
                self.cancel_phrase_edit();
            }
            Ok(_) => self.commit_phrase_edit(),
        }
    }

    /// 打开「添加」行。
    pub(in crate::app) fn open_phrase_add(&mut self) {
        self.blur_phrase_fields();
        if self.quick_phrases().len() >= momark_annotations::QUICK_PHRASE_MAX_COUNT {
            return;
        }
        if let Some(sheet) = self.annotations.phrase_sheet.as_mut() {
            sheet.adding = Some(TextField::default());
            self.focus = Focus::PhraseField;
        }
        self.request_redraw();
    }

    fn cancel_phrase_add(&mut self) {
        if let Some(sheet) = self.annotations.phrase_sheet.as_mut() {
            sheet.adding = None;
        }
    }

    /// `↵` 提交新增：成功后清空再开一行（连续录入），满 9 条时收起。
    fn commit_phrase_add(&mut self) {
        let Some(value) = self
            .annotations
            .phrase_sheet
            .as_ref()
            .and_then(|s| s.adding.as_ref())
            .map(|f| f.text().to_owned())
        else {
            return;
        };
        let mut phrases = self.quick_phrases();
        match validate(&phrases, &value, None) {
            Err(Invalid::Empty) => {
                self.cancel_phrase_add();
                self.focus_sheet_away_from_field();
            }
            Err(reason) => self.flash_phrase_error(PhraseKey::New, reason),
            Ok(phrase) => {
                phrases.push(phrase);
                let full = phrases.len() >= momark_annotations::QUICK_PHRASE_MAX_COUNT;
                self.set_quick_phrases(phrases);
                if let Some(sheet) = self.annotations.phrase_sheet.as_mut() {
                    if full {
                        sheet.adding = None;
                    } else {
                        sheet.adding = Some(TextField::default());
                    }
                }
                if full {
                    self.focus_sheet_away_from_field();
                }
            }
        }
        self.request_redraw();
    }

    /// 焦点离开弹窗里的输入框（回到卡片或原处）。
    fn focus_sheet_away_from_field(&mut self) {
        if self.focus == Focus::PhraseField
            && self
                .annotations
                .phrase_sheet
                .as_ref()
                .is_some_and(|s| s.editing.is_none() && s.adding.is_none())
        {
            self.focus = Focus::PhraseSheet;
        }
        self.request_redraw();
    }

    /// 点到别处：编辑行按失焦提交，添加行收起。
    fn blur_phrase_fields(&mut self) {
        self.blur_phrase_edit();
        self.cancel_phrase_add();
        if self.focus == Focus::PhraseField {
            self.focus = Focus::PhraseSheet;
        }
    }

    /// 删除第 `index` 条，5 秒内可撤销。
    pub(in crate::app) fn remove_phrase(&mut self, index: usize) {
        let mut phrases = self.quick_phrases();
        if index >= phrases.len() {
            return;
        }
        let phrase = phrases.remove(index);
        self.set_quick_phrases(phrases);
        if let Some(sheet) = self.annotations.phrase_sheet.as_mut() {
            match sheet.editing.as_mut() {
                Some((i, _)) if *i == index => sheet.editing = None,
                Some((i, _)) if *i > index => *i -= 1,
                _ => {}
            }
            sheet.undo = Some((
                PhraseUndo::Deleted {
                    phrase: phrase.clone(),
                    index,
                },
                format!("已删除「{phrase}」"),
                Instant::now(),
            ));
        }
        self.request_redraw();
    }

    /// 恢复默认（与默认完全一致时不可点），5 秒内可撤销。
    pub(in crate::app) fn reset_phrases(&mut self) {
        let before = self.quick_phrases();
        let defaults: Vec<String> = super::DEFAULT_QUICK_PHRASES
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        if before == defaults {
            return;
        }
        self.set_quick_phrases(defaults);
        if let Some(sheet) = self.annotations.phrase_sheet.as_mut() {
            sheet.editing = None;
            sheet.adding = None;
            sheet.undo = Some((PhraseUndo::Reset(before), "已恢复默认".to_owned(), Instant::now()));
        }
        if self.focus == Focus::PhraseField {
            self.focus = Focus::PhraseSheet;
        }
        self.request_redraw();
    }

    /// 撤销：删除按原下标插回（同名已存在则不插），恢复默认还回整张旧表。
    pub(in crate::app) fn apply_phrase_undo(&mut self) {
        let Some((undo, _, _)) = self
            .annotations
            .phrase_sheet
            .as_mut()
            .and_then(|s| s.undo.take())
        else {
            return;
        };
        match undo {
            PhraseUndo::Reset(list) => self.set_quick_phrases(list),
            PhraseUndo::Deleted { phrase, index } => {
                let mut phrases = self.quick_phrases();
                if !phrases.contains(&phrase) {
                    phrases.insert(index.min(phrases.len()), phrase);
                }
                self.set_quick_phrases(phrases);
            }
        }
    }

    /// 把第 `from` 条移到第 `to` 条的位置。
    fn move_phrase(&mut self, from: usize, to: usize) {
        let mut phrases = self.quick_phrases();
        if from >= phrases.len() || to >= phrases.len() || from == to {
            return;
        }
        let item = phrases.remove(from);
        phrases.insert(to, item);
        self.set_quick_phrases(phrases);
    }

    /// 弹窗是否打开着。
    pub(crate) fn phrase_sheet_open(&self) -> bool {
        self.annotations.phrase_sheet.is_some()
    }

    /// 弹窗打开时的按键：返回是否已处理。
    pub(in crate::app) fn phrase_sheet_key(
        &mut self,
        key: &winit::keyboard::Key,
        alt: bool,
    ) -> bool {
        use winit::keyboard::{Key, NamedKey};
        if self.annotations.phrase_sheet.is_none() {
            return false;
        }
        let in_field = self.focus == Focus::PhraseField;
        match key {
            Key::Named(NamedKey::Escape) if in_field => {
                let adding = self
                    .annotations
                    .phrase_sheet
                    .as_ref()
                    .is_some_and(|s| s.adding.is_some());
                if adding {
                    self.cancel_phrase_add();
                } else {
                    self.cancel_phrase_edit();
                }
                self.focus_sheet_away_from_field();
                true
            }
            Key::Named(NamedKey::Escape) => {
                self.close_phrase_sheet();
                true
            }
            Key::Named(NamedKey::Enter) if in_field => {
                let adding = self
                    .annotations
                    .phrase_sheet
                    .as_ref()
                    .is_some_and(|s| s.adding.is_some());
                if adding {
                    self.commit_phrase_add();
                } else {
                    self.commit_phrase_edit();
                }
                true
            }
            Key::Named(k @ (NamedKey::ArrowUp | NamedKey::ArrowDown))
                if alt && !in_field && self.focus == Focus::PhraseSheet =>
            {
                let Some(from) = self.annotations.phrase_sheet.as_ref().and_then(|s| s.row_focus)
                else {
                    return true;
                };
                let to = if *k == NamedKey::ArrowUp {
                    from.checked_sub(1)
                } else {
                    Some(from + 1)
                };
                if let Some(to) = to.filter(|&t| t < self.quick_phrases().len()) {
                    self.move_phrase(from, to);
                    if let Some(sheet) = self.annotations.phrase_sheet.as_mut() {
                        sheet.row_focus = Some(to);
                    }
                }
                true
            }
            // 焦点在弹窗本身（没有输入框）时，其余按键不落到底下的卡片和正文。
            _ => self.focus == Focus::PhraseSheet,
        }
    }

    /// 弹窗打开时按下鼠标：返回是否已处理（弹窗是模态，打开期间总是处理）。
    pub(in crate::app) fn phrase_sheet_mouse_down(&mut self, x: f32, y: f32) -> bool {
        if self.annotations.phrase_sheet.is_none() {
            return false;
        }
        let part = self.phrase_part_at(x, y);
        // 点到输入框本身以外的地方，先让正在编辑的输入框失焦。
        if part != Some(PhrasePart::Field) {
            match part {
                Some(PhrasePart::Grip(_)) | Some(PhrasePart::Delete(_)) | None => {
                    self.blur_phrase_fields()
                }
                _ => {
                    self.blur_phrase_edit();
                    if !matches!(part, Some(PhrasePart::Add)) {
                        self.cancel_phrase_add();
                    }
                }
            }
        }
        match part {
            None => self.close_phrase_sheet(),
            Some(PhrasePart::Reset) | Some(PhrasePart::RestoreDefaults) => self.reset_phrases(),
            Some(PhrasePart::Text(i)) => self.start_phrase_edit(i),
            Some(PhrasePart::Delete(i)) => self.remove_phrase(i),
            Some(PhrasePart::Add) | Some(PhrasePart::EmptyAdd) => self.open_phrase_add(),
            Some(PhrasePart::Undo) => self.apply_phrase_undo(),
            Some(PhrasePart::Done) => self.close_phrase_sheet(),
            Some(PhrasePart::Field) => {
                self.focus = Focus::PhraseField;
                self.click_field(x, y);
            }
            Some(PhrasePart::Grip(i)) => {
                if let Some(sheet) = self.annotations.phrase_sheet.as_mut() {
                    sheet.editing = None;
                    sheet.row_focus = Some(i);
                    sheet.drag = Some(PhraseDrag {
                        from: i,
                        start_y: y,
                        dy: 0.0,
                        to: i,
                        started: Instant::now(),
                    });
                }
                self.focus = Focus::PhraseSheet;
            }
            Some(PhrasePart::Card) => {
                if self.focus == Focus::PhraseField {
                    self.focus = Focus::PhraseSheet;
                }
            }
        }
        if !matches!(part, None | Some(PhrasePart::Field))
            && self.focus != Focus::PhraseField
            && self.annotations.phrase_sheet.is_some()
        {
            self.focus = Focus::PhraseSheet;
        }
        self.request_redraw();
        true
    }

    /// 弹窗打开时移动鼠标：拖动排序与悬停。返回是否已处理。
    pub(in crate::app) fn phrase_sheet_mouse_move(&mut self, x: f32, y: f32) -> bool {
        if self.annotations.phrase_sheet.is_none() {
            return false;
        }
        let part = self.phrase_part_at(x, y);
        let count = self.quick_phrases().len();
        if let Some(sheet) = self.annotations.phrase_sheet.as_mut() {
            sheet.hover = part;
            if let Some(drag) = sheet.drag.as_mut() {
                drag.dy = y - drag.start_y;
                let raw = ((drag.from as f32 * ROW_H + drag.dy) / ROW_H).round();
                drag.to = (raw.max(0.0) as usize).min(count.saturating_sub(1));
            }
        }
        if self.pointer.drag == crate::app::Drag::Field
            && let Some(field) = self.focused_field()
        {
            let pos = field.view.position_at_point(x, y);
            field.set_caret(pos, true);
        }
        self.request_redraw();
        true
    }

    /// 松开鼠标：结束拖动排序。
    pub(in crate::app) fn phrase_sheet_mouse_up(&mut self) {
        let Some(drag) = self
            .annotations
            .phrase_sheet
            .as_mut()
            .and_then(|s| s.drag.take())
        else {
            return;
        };
        if drag.to != drag.from {
            self.move_phrase(drag.from, drag.to);
        }
        if let Some(sheet) = self.annotations.phrase_sheet.as_mut() {
            // 落位：这一行按新位置折算松手时的位移，再平滑归零。
            let offset = drag.dy + (drag.from as f32 - drag.to as f32) * ROW_H;
            sheet.settle = Some((drag.to, offset, Instant::now()));
            sheet.row_focus = Some(drag.to);
        }
        self.request_redraw();
    }

    fn phrase_part_at(&self, x: f32, y: f32) -> Option<PhrasePart> {
        let (card, parts) = self.hits.phrase_sheet.as_ref()?;
        if !card.contains(x, y) {
            return None;
        }
        Some(
            parts
                .iter()
                .rev()
                .find(|(r, _)| r.contains(x, y))
                .map_or(PhrasePart::Card, |(_, p)| *p),
        )
    }
}
