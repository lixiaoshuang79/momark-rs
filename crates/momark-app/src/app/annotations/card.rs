//! 墨记 1.x 的标注卡片（`muya/src/ui/annotationTool`）：状态、计时与动作。
//!
//! 选中文字点「标注」后卡片浮在选区下方：头（「标注」/「标注 · 编辑」+ 管理常用语）→ 常用语
//! 胶囊 → 多行备注框（3 行起、10 行封顶）→ 底栏（情境提示或「＋ 存为常用语」、取消、保存）。
//!
//! - 点胶囊（或 ⌥1–⌥9）：胶囊落印 100ms 后以该短语为备注保存（已写的字由 `compose_note` 并入）；
//! - `⌘↵` 保存，备注为空时等于点第一枚胶囊；`↵` 换行；`Esc` 取消；
//! - 按住 ⌥ 120ms 后胶囊浮出数字角标；
//! - 入场：淡入 140ms、缩放 0.96→1 240ms、位移 300ms，内容分层错峰；退场：保存 150ms、取消 110ms。

use std::time::{Duration, Instant};

use super::Composer;
use crate::app::{App, Focus};

/// 按住 ⌥ 多久后浮出数字角标。
pub(crate) const ALT_REVEAL: Duration = Duration::from_millis(120);
/// 胶囊落印到真正保存的停顿。
pub(crate) const CHIP_SAVE_DELAY: Duration = Duration::from_millis(100);
/// 落印（实心强调色）保持时长。
pub(crate) const STAMP: Duration = Duration::from_millis(200);
/// 墨染动画时长。
pub(crate) const INK: Duration = Duration::from_millis(280);
/// 新胶囊出生动画时长。
pub(crate) const BORN: Duration = Duration::from_millis(300);
/// 入场动效总时长（最长一路是 300ms 位移 + 胶囊错峰）。
pub(crate) const ENTER: Duration = Duration::from_millis(620);
/// 保存后的退场。
pub(crate) const LEAVE: Duration = Duration::from_millis(150);
/// 取消 / Esc / 点外部的退场。
pub(crate) const LEAVE_QUICK: Duration = Duration::from_millis(110);
/// 底栏「已加入 · ⌥N」保持时长。
pub(crate) const HINT_FLASH: Duration = Duration::from_millis(1600);
/// 底栏「保存失败」保持时长。
pub(crate) const FAILED_HINT: Duration = Duration::from_millis(2200);
/// 底栏提示交叉淡入淡出。
pub(crate) const HINT_FADE: Duration = Duration::from_millis(120);
/// 保存后正文高亮接力：退场开始后多久点亮。
pub(crate) const RELAY_DELAY: Duration = Duration::from_millis(60);
/// 正文高亮接力动画时长。
pub(crate) const RELAY: Duration = Duration::from_millis(520);

/// 底栏情境提示（1.x `HINT_STATES`）。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum CardHint {
    #[default]
    Default,
    Hover,
    Alt,
    Saved,
    Failed,
    Typed,
}

/// 卡片的动效与临时状态。
#[derive(Clone, Debug, Default)]
pub(crate) struct CardFx {
    /// 打开的时刻（入场动画）。
    pub(crate) opened: Option<Instant>,
    /// 编辑态：命中的已有标注。
    pub(crate) editing: Option<String>,
    /// 按下 ⌥ 的时刻。
    pub(crate) alt_since: Option<Instant>,
    /// 落印的胶囊、时刻与墨染圆心（相对胶囊左上角）。
    pub(crate) stamp: Option<(usize, Instant, (f32, f32))>,
    /// 等待保存的胶囊（落印 100ms 后保存）。
    pub(crate) pending: Option<(usize, Instant)>,
    /// 提示位的临时覆盖（「已加入 · ⌥N」/「保存失败」）与到期时刻、文字。
    pub(crate) hint_override: Option<(CardHint, Instant, String)>,
    /// 当前显示的提示与上一个提示（交叉淡入淡出）。
    pub(crate) hint_shown: CardHint,
    pub(crate) hint_from: Option<(CardHint, Instant)>,
    /// 刚加入的常用语（出生动画）。
    pub(crate) born: Vec<(String, Instant)>,
    /// 卡片落在选区上方（入场方向朝下）。
    pub(crate) above: bool,
}

/// 正在退场的卡片：画面上淡出、不再响应。
pub(crate) struct CardGhost {
    pub(crate) composer: Composer,
    pub(crate) phrases: Vec<String>,
    pub(crate) started: Instant,
    pub(crate) quick: bool,
}

impl CardFx {
    /// 动画是否还在进行（需要继续出帧）。
    pub(crate) fn animating(&self, now: Instant) -> bool {
        let within = |at: Instant, d: Duration| now.duration_since(at) < d;
        self.opened.is_some_and(|t| within(t, ENTER))
            || self.alt_since.is_some_and(|t| within(t, ALT_REVEAL + Duration::from_millis(140)))
            || self.stamp.is_some_and(|(_, t, _)| within(t, STAMP.max(INK)))
            || self.pending.is_some()
            || self.hint_override.as_ref().is_some_and(|(_, until, _)| now < *until)
            || self.hint_from.is_some_and(|(_, t)| within(t, HINT_FADE))
            || self.born.iter().any(|(_, t)| within(*t, BORN))
    }

    /// ⌥ 角标是否已浮出，以及浮出动画进度（0–1）。
    pub(crate) fn alt_reveal(&self, now: Instant) -> Option<f32> {
        let since = self.alt_since?;
        let t = now.checked_duration_since(since + ALT_REVEAL)?;
        Some((t.as_secs_f32() / 0.14).min(1.0))
    }
}

impl App {
    /// 标注卡片（浮在选区下方的那种）是否打开着。
    pub(crate) fn annotation_card_open(&self) -> bool {
        self.annotations
            .composer
            .as_ref()
            .is_some_and(|c| c.anchor.is_some())
    }

    /// 标注卡片上的常用语（1.x：应用级一份，最多 9 条）。
    pub(crate) fn quick_phrases(&self) -> Vec<String> {
        match &self.config.annotation_quick_phrases {
            Some(list) => momark_annotations::normalize_phrase_list(
                list,
                momark_annotations::QUICK_PHRASE_MAX_COUNT,
            ),
            None => super::DEFAULT_QUICK_PHRASES
                .iter()
                .map(|s| (*s).to_owned())
                .collect(),
        }
    }

    /// 写入常用语（设置弹窗、「＋ 存为常用语」）：改完即落盘；卡片开着时新出现的胶囊播出生动画。
    pub(crate) fn set_quick_phrases(&mut self, list: Vec<String>) {
        let before = self.quick_phrases();
        let list =
            momark_annotations::normalize_phrase_list(&list, momark_annotations::QUICK_PHRASE_MAX_COUNT);
        if list == before {
            return;
        }
        let now = Instant::now();
        if let Some(fx) = self.annotations.composer.as_mut().map(|c| &mut c.fx) {
            for phrase in list.iter().filter(|p| !before.contains(p)) {
                fx.born.push((phrase.clone(), now));
            }
        }
        self.config.annotation_quick_phrases = Some(list);
        self.save_config();
        self.request_redraw();
    }

    /// 点第 `index` 枚胶囊（或 ⌥N）：落印并在 100ms 后以它为备注保存。`point` 是点击点相对胶囊
    /// 左上角的位置（墨染圆心），键盘触发时为胶囊中心。
    pub(in crate::app) fn click_card_chip(&mut self, index: usize, point: Option<(f32, f32)>) {
        if index >= self.quick_phrases().len() {
            return;
        }
        let Some(composer) = self.annotations.composer.as_mut() else {
            return;
        };
        let now = Instant::now();
        composer.fx.stamp = Some((index, now, point.unwrap_or((-1.0, -1.0))));
        composer.fx.pending = Some((index, now + CHIP_SAVE_DELAY));
        self.request_redraw();
    }

    /// 每帧之前：到点的胶囊保存、过期的临时状态。
    pub(in crate::app) fn tick_annotation_card(&mut self) {
        let now = Instant::now();
        if let Some(ghost) = &self.annotations.card_ghost {
            let d = if ghost.quick { LEAVE_QUICK } else { LEAVE };
            if now.duration_since(ghost.started) >= d {
                self.annotations.card_ghost = None;
            }
        }
        if self
            .annotations
            .relay
            .as_ref()
            .is_some_and(|(_, t)| now.duration_since(*t) >= RELAY_DELAY + RELAY)
        {
            self.annotations.relay = None;
            self.annotations.deco_key = None;
        }
        let Some(composer) = self.annotations.composer.as_mut() else {
            return;
        };
        let fx = &mut composer.fx;
        fx.born.retain(|(_, t)| now.duration_since(*t) < BORN);
        if fx
            .hint_override
            .as_ref()
            .is_some_and(|(_, until, _)| now >= *until)
        {
            fx.hint_override = None;
        }
        if let Some((index, at)) = fx.pending
            && now >= at
        {
            fx.pending = None;
            self.save_annotation_card(Some(index));
        }
    }

    /// 卡片动画是否在进行。
    pub(crate) fn annotation_card_animating(&self) -> bool {
        let now = Instant::now();
        self.annotations.card_ghost.is_some()
            || self.annotations.relay.is_some()
            || self
                .annotations
                .composer
                .as_ref()
                .is_some_and(|c| c.anchor.is_some() && c.fx.animating(now))
    }

    /// ⌥ 按下 / 松开（修饰键变化）。
    pub(in crate::app) fn annotation_card_alt(&mut self, pressed: bool) {
        if !self.annotation_card_open() || self.focus != Focus::AnnotationNote {
            return;
        }
        if let Some(c) = self.annotations.composer.as_mut() {
            match (pressed, c.fx.alt_since) {
                (true, None) => c.fx.alt_since = Some(Instant::now()),
                (false, Some(_)) => c.fx.alt_since = None,
                _ => return,
            }
            self.request_redraw();
        }
    }

    /// `⌘↵`：有备注就保存，备注为空时以第一枚胶囊直接落标。
    pub(in crate::app) fn command_enter_annotation_card(&mut self) {
        let empty = self
            .annotations
            .composer
            .as_ref()
            .is_none_or(|c| c.field.text().trim().is_empty());
        if empty {
            if !self.quick_phrases().is_empty() {
                self.click_card_chip(0, None);
            }
        } else {
            self.save_annotation_card(None);
        }
    }

    /// 保存并收场：编辑态改备注，新建态落一条新标注；`phrase` 是胶囊路径。
    pub(in crate::app) fn save_annotation_card(&mut self, phrase: Option<usize>) {
        let phrases = self.quick_phrases();
        let Some(composer) = self.annotations.composer.as_ref() else {
            return;
        };
        let value = composer.field.text().to_owned();
        let note = match phrase.and_then(|i| phrases.get(i)) {
            Some(phrase) => momark_annotations::compose_note(&value, phrase),
            None => value.trim().to_owned(),
        };
        if note.trim().is_empty() {
            return;
        }
        let (start, end) = (composer.start, composer.end);
        let editing = composer.fx.editing.clone();
        self.sync_annotations();
        self.ensure_annotation_engine();
        let saved = match &editing {
            Some(id) => self
                .annotations
                .engine
                .as_mut()
                .is_some_and(|e| e.update_note(id, &note))
                .then(|| id.clone()),
            None => self.annotations.engine.as_mut().and_then(|e| {
                e.add_from_byte_range(start, end, &note)
                    .map(|a| a.id.clone())
            }),
        };
        let Some(id) = saved else {
            // 条目已被删 / 锚点提取失败：不退场，底栏亮一句失败提示，字留给用户。
            if let Some(c) = self.annotations.composer.as_mut() {
                c.fx.hint_override = Some((
                    CardHint::Failed,
                    Instant::now() + FAILED_HINT,
                    "保存失败，请重试".to_owned(),
                ));
            }
            self.request_redraw();
            return;
        };
        if editing.is_none() {
            self.mark_entering(&id);
            self.annotations.relay = Some((id, Instant::now()));
        }
        self.annotations.synced_rev = self.editor.active().map(|d| d.revision);
        self.annotations.generation += 1;
        self.save_annotations();
        self.leave_annotation_card(false);
    }

    /// 卡片退场：保存后 150ms、取消 110ms。
    pub(in crate::app) fn leave_annotation_card(&mut self, quick: bool) {
        let Some(mut composer) = self.annotations.composer.take() else {
            return;
        };
        if self.focus == Focus::AnnotationNote {
            self.focus = Focus::Editor;
        }
        if composer.anchor.is_some() && self.animations_on() {
            composer.fx.pending = None;
            composer.fx.alt_since = None;
            self.annotations.card_ghost = Some(CardGhost {
                composer,
                phrases: self.quick_phrases(),
                started: Instant::now(),
                quick,
            });
        }
        self.request_redraw();
    }

    /// 「＋ 存为常用语」：写进常用语，提示位就地播「已加入 · ⌥N」。
    pub(in crate::app) fn collect_card_phrase(&mut self) {
        let mut phrases = self.quick_phrases();
        let Some(phrase) = self.annotations.composer.as_ref().and_then(|c| {
            momark_annotations::collectable_phrase_default(c.field.text(), &phrases)
        }) else {
            return;
        };
        phrases.push(phrase);
        let n = phrases.len();
        self.set_quick_phrases(phrases);
        if let Some(c) = self.annotations.composer.as_mut() {
            c.fx.hint_override = Some((
                CardHint::Saved,
                Instant::now() + HINT_FLASH,
                format!("已加入 · ⌥{n}"),
            ));
        }
        self.request_redraw();
    }

    /// 卡片里可以「存为常用语」的那句（备注单行、不重复、未满 9 条）。
    pub(crate) fn card_collectable(&self) -> Option<String> {
        let c = self.annotations.composer.as_ref()?;
        momark_annotations::collectable_phrase_default(c.field.text(), &self.quick_phrases())
    }
}
