//! 外部批量修改后自动切到标注历史（同 1.x `store/annotation.ts` + `annotationAutoHistory.ts`）。
//!
//! agent 改完文档、墨记重新载入后，如果最近复制的某一轮里有多处标注的内容被这次改动改动了，
//! 右栏自动切到「标注 → 历史」的那一轮，顶部横幅说明改了哪一轮、改了几处，可一键「返回」或
//! 「不再自动切换」。判定核心是**这次外部修改前后**的指纹对比，而不是「标注时 vs 现在」——
//! 后者会把早就改过、用户也早就看过的条目在每次外部保存时重复算进去（比如 git 切分支、别的
//! 工具顺手格式化文件），导致反复跳历史。
//!
//! 范围缩减（相对 1.x）：只处理当前文档（后台标签页切回前台时的二次评估留给下一轮）；判定
//! 达标后立即切换，不等待外部重载「停下来」或「用户交互空闲」——1.x 还会等 1.2s 没有新的重载
//! 再评估，并在那之后等最后一次按键 / 拖选之后 1.5s 再切，避免打扰正在操作的用户和把 agent
//! 连续保存的中间状态当成最终结果；这里改成每次重载落定后都立即评估，agent 多次保存会多算
//! 几次，但不会算错。

use std::collections::HashMap;

use momark_annotations::AnnotationInspection;

use super::panel::{HistoryGroup, HistoryStatus};

/// 只看最近几轮复制（agent 手里的通常就是最近一两轮）。
const MAX_ROUNDS: usize = 3;
/// 候选条目上限：最近一轮总是完整纳入，更早的轮次凑满这个数为止。
const MAX_ITEMS: usize = 60;
/// 批量判定：这一轮至少有这么多条被本次外部修改改动……
const MIN_CHANGED: usize = 2;
/// ……或者这一轮本来就很小（不超过这么多条）且改到了其中至少 1 条。
const SMALL_ROUND: usize = 2;

/// 已切换显示的横幅；面板据此渲染、提供「返回」「不再自动切换」。
#[derive(Clone)]
pub(crate) struct AutoHistoryShown {
    /// 滚到并高亮的那一轮。
    pub(crate) round: u32,
    /// `round` 这一轮里被这次改动改到的条目数，按状态分类（改 / 改写 / 删）。
    pub(crate) counts: (usize, usize, usize),
    /// 「返回」能否把右栏恢复到自动切换之前（没有之前的状态可恢复时为 `false`）。
    pub(crate) restorable: bool,
    /// 切换前的子视图，供「返回」还原。
    pub(crate) prev_view: super::panel::AnnView,
    /// 切换前各轮次的展开状态，供「返回」还原。
    pub(crate) prev_open_rounds: HashMap<u32, bool>,
}

/// 一条检视结果的指纹（对应 1.x `inspectionFingerprint`）：只取「现在的样子」（命中方式 +
/// 现在所在块的 markdown + 标注段在块内的区间），不取位置——前面插了几段导致整体下移，
/// 不算改动。
fn fingerprint(inspection: &AnnotationInspection) -> String {
    let snap = inspection.snapshot.as_ref();
    format!(
        "{:?}\u{1}{}\u{1}{}\u{1}{}",
        inspection.inspect_match,
        snap.map_or("", |s| s.markdown.as_str()),
        snap.map_or(-1, |s| s.mark_start),
        snap.map_or(-1, |s| s.mark_end),
    )
}

/// 把一批检视结果换成 `id → 指纹` 的映射；检视不到的 id（如刚好被删除、还没归档）不会出现
/// 在映射里，等同于「没有基线」，按「从未见过」处理。
pub(super) fn fingerprint_map(inspections: &[AnnotationInspection]) -> HashMap<String, String> {
    inspections
        .iter()
        .map(|i| (i.id.clone(), fingerprint(i)))
        .collect()
}

/// 候选轮次（1.x `pickCandidateRounds`）：最近 [`MAX_ROUNDS`] 轮真正复制过的（round ≥ 1；
/// round 0 是「没复制就归档」的条目，从没发给过 agent，不参与判定）。最近一轮完整纳入，更早的
/// 轮次在不超过 [`MAX_ITEMS`] 条的前提下整轮纳入。全局备注不检视。
///
/// `groups` 须按轮次从新到旧排列（与 [`super::App::annotation_history`] 的顺序一致）。
pub(super) fn candidate_rounds(groups: &[HistoryGroup]) -> Vec<(u32, Vec<(String, HistoryStatus)>)> {
    let mut picked: Vec<(u32, Vec<(String, HistoryStatus)>)> = Vec::new();
    let mut total = 0usize;
    for group in groups {
        if picked.len() >= MAX_ROUNDS {
            break;
        }
        if group.round < 1 {
            continue;
        }
        let items: Vec<(String, HistoryStatus)> = group
            .items
            .iter()
            .filter(|i| i.annotation.global != Some(true))
            .map(|i| (i.annotation.id.clone(), i.status))
            .collect();
        if items.is_empty() {
            continue;
        }
        if !picked.is_empty() && total + items.len() > MAX_ITEMS {
            break;
        }
        total += items.len();
        picked.push((group.round, items));
    }
    picked
}

/// 一条历史标注算不算「被这次外部修改改动了」（1.x `isAffected`）。
fn is_affected(status: HistoryStatus, before: Option<&String>, after: &str) -> bool {
    if !matches!(
        status,
        HistoryStatus::Changed | HistoryStatus::Rewritten | HistoryStatus::Deleted
    ) {
        return false;
    }
    match before {
        // 没有基线：只能看「标注时 vs 现在」——已经改了就算（status 本就是这么算出来的）。
        None => true,
        Some(before) => before != after,
    }
}

/// 一轮是否达到「批量改动」（1.x `isBatch`）：≥ 2 条，或本来就只有 1–2 条且改到了 1 条。
fn is_batch(affected: usize, total: usize) -> bool {
    affected >= MIN_CHANGED || (affected >= 1 && total <= SMALL_ROUND)
}

/// [`decide`] 的结果：`(切到的那一轮, 所有达标的轮次（新的在前）, 该轮按状态分类的改动条数,
/// 该轮被改动的条目 id, 该轮参与判定的条目数)`。
pub(super) type Decision = (u32, Vec<u32>, (usize, usize, usize), Vec<String>, usize);

/// 判定这次外部修改要不要切到历史、切到哪一轮（纯函数，对应 1.x `decideAutoHistory`）。
pub(super) fn decide(
    candidates: &[(u32, Vec<(String, HistoryStatus)>)],
    before: &HashMap<String, String>,
    after: &HashMap<String, String>,
) -> Option<Decision> {
    struct Hit {
        round: u32,
        affected_ids: Vec<String>,
        counts: (usize, usize, usize),
        total: usize,
    }
    let mut hits: Vec<Hit> = Vec::new();
    for (round, items) in candidates {
        let mut affected_ids = Vec::new();
        let mut counts = (0usize, 0usize, 0usize);
        for (id, status) in items {
            let empty = String::new();
            let after_fp = after.get(id).unwrap_or(&empty);
            if is_affected(*status, before.get(id), after_fp) {
                affected_ids.push(id.clone());
                match status {
                    HistoryStatus::Changed => counts.0 += 1,
                    HistoryStatus::Rewritten => counts.1 += 1,
                    HistoryStatus::Deleted => counts.2 += 1,
                    _ => {}
                }
            }
        }
        if is_batch(affected_ids.len(), items.len()) {
            hits.push(Hit { round: *round, affected_ids, counts, total: items.len() });
        }
    }
    if hits.is_empty() {
        return None;
    }
    let rounds: Vec<u32> = hits.iter().map(|h| h.round).collect();
    // `hits` 保持「新的在前」（与 `candidates` 顺序一致）：严格大于才替换，同条数时保留较新的
    // 那轮（agent 手里最新的那份清单）。
    let mut best = 0;
    for (i, h) in hits.iter().enumerate() {
        if h.affected_ids.len() > hits[best].affected_ids.len() {
            best = i;
        }
    }
    let Hit { round, affected_ids, counts, total } = hits.into_iter().nth(best)?;
    Some((round, rounds, counts, affected_ids, total))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::annotations::panel::{AnnView, HistoryItem};
    use momark_annotations::{Annotation, AnnotationAnchor, AnnotationRange, PathSegment};

    fn anchor(quote: &str) -> AnnotationAnchor {
        AnnotationAnchor {
            ranges: vec![AnnotationRange {
                block_path: vec![PathSegment::Index(0)],
                block_name: "paragraph.content".to_owned(),
                start: 0,
                end: quote.encode_utf16().count(),
            }],
            quote: quote.to_owned(),
            prefix: String::new(),
            suffix: String::new(),
            block_text: quote.to_owned(),
            block_text_tail: None,
            before_block_text: String::new(),
            after_block_text: String::new(),
            block_path: vec![PathSegment::Index(0)],
            heading_path: Vec::new(),
            extra: Default::default(),
        }
    }

    fn item(id: &str, status: HistoryStatus, global: bool) -> HistoryItem {
        let annotation = Annotation {
            id: id.to_owned(),
            anchor: anchor("原文"),
            note: "备注".to_owned(),
            global: global.then_some(true),
            copied: true,
            round: Some(1),
            sent_quote: None,
            sent_index: None,
            origin: None,
            archived: true,
            archived_at: Some(0),
            anchor_state: momark_annotations::AnchorState::Anchored,
            current_text: None,
            content_changed: None,
            created_at: 0,
            updated_at: 0,
            extra: Default::default(),
        };
        HistoryItem {
            annotation,
            status,
            comparison: None,
            before: None,
            now: None,
            block_match: false,
        }
    }

    fn group(round: u32, items: Vec<HistoryItem>) -> HistoryGroup {
        HistoryGroup { round, at: 0, items }
    }

    #[test]
    fn candidate_rounds_skips_round_zero_and_global_items() {
        let groups = vec![
            group(2, vec![item("a", HistoryStatus::Changed, false), item("g", HistoryStatus::Changed, true)]),
            group(0, vec![item("z", HistoryStatus::Unchanged, false)]),
            group(1, vec![item("b", HistoryStatus::Unchanged, false)]),
        ];
        let picked = candidate_rounds(&groups);
        assert_eq!(picked.len(), 2);
        assert_eq!(picked[0].0, 2);
        assert_eq!(picked[0].1, vec![("a".to_owned(), HistoryStatus::Changed)]);
        assert_eq!(picked[1].0, 1);
    }

    #[test]
    fn candidate_rounds_caps_total_items_after_the_first_round() {
        let big: Vec<HistoryItem> = (0..70)
            .map(|i| item(&format!("r2-{i}"), HistoryStatus::Unchanged, false))
            .collect();
        let groups = vec![
            group(2, big),
            group(1, vec![item("r1", HistoryStatus::Unchanged, false)]),
        ];
        let picked = candidate_rounds(&groups);
        // 最近一轮（70 条）完整纳入——即便超出 MAX_ITEMS；更早的轮次因总数会超限被丢弃。
        assert_eq!(picked.len(), 1);
        assert_eq!(picked[0].1.len(), 70);
    }

    #[test]
    fn is_affected_requires_a_counted_status() {
        assert!(!is_affected(HistoryStatus::Unchanged, None, "x"));
        assert!(!is_affected(HistoryStatus::Pending, None, "x"));
        assert!(!is_affected(HistoryStatus::Global, None, "x"));
    }

    #[test]
    fn is_affected_without_baseline_falls_back_to_counted_status() {
        assert!(is_affected(HistoryStatus::Changed, None, "现在的样子"));
        assert!(is_affected(HistoryStatus::Deleted, None, ""));
    }

    #[test]
    fn is_affected_with_baseline_requires_the_fingerprint_to_differ() {
        let before = "同样的样子".to_owned();
        assert!(!is_affected(HistoryStatus::Changed, Some(&before), "同样的样子"));
        assert!(is_affected(HistoryStatus::Changed, Some(&before), "改过的样子"));
    }

    #[test]
    fn is_batch_small_round_needs_only_one_hit() {
        assert!(!is_batch(0, 2));
        assert!(is_batch(1, 2));
        assert!(is_batch(1, 1));
        assert!(!is_batch(1, 3));
        assert!(is_batch(2, 3));
    }

    #[test]
    fn decide_returns_none_when_no_round_is_batch_changed() {
        let candidates = vec![(1u32, vec![("a".to_owned(), HistoryStatus::Changed)])];
        let before: HashMap<String, String> = [("a".to_owned(), "同样".to_owned())].into();
        let after: HashMap<String, String> = [("a".to_owned(), "同样".to_owned())].into();
        assert!(decide(&candidates, &before, &after).is_none());
    }

    #[test]
    fn decide_picks_the_round_with_the_most_affected_items() {
        let candidates = vec![
            (2u32, vec![("a".to_owned(), HistoryStatus::Changed), ("b".to_owned(), HistoryStatus::Changed)]),
            (1u32, vec![("c".to_owned(), HistoryStatus::Changed)]),
        ];
        // 第 2 轮两条都改了（达标，2 条）；第 1 轮一条改了但本轮总共只有 1 条（达标，小轮）。
        let before: HashMap<String, String> = HashMap::new();
        let after: HashMap<String, String> = [
            ("a".to_owned(), "x".to_owned()),
            ("b".to_owned(), "y".to_owned()),
            ("c".to_owned(), "z".to_owned()),
        ]
        .into();
        let (round, rounds, counts, affected_ids, total) = decide(&candidates, &before, &after).unwrap();
        assert_eq!(round, 2, "两轮都达标，应选改动条数更多的第 2 轮");
        assert_eq!(rounds, vec![2, 1], "达标的轮次都展开");
        assert_eq!(counts, (2, 0, 0));
        assert_eq!(affected_ids, vec!["a".to_owned(), "b".to_owned()]);
        assert_eq!(total, 2);
    }

    #[test]
    fn decide_ties_prefer_the_newer_round() {
        let candidates = vec![
            (2u32, vec![("a".to_owned(), HistoryStatus::Changed), ("b".to_owned(), HistoryStatus::Changed)]),
            (1u32, vec![("c".to_owned(), HistoryStatus::Changed), ("d".to_owned(), HistoryStatus::Changed)]),
        ];
        let before: HashMap<String, String> = HashMap::new();
        let after: HashMap<String, String> = [
            ("a".to_owned(), "x".to_owned()),
            ("b".to_owned(), "y".to_owned()),
            ("c".to_owned(), "z".to_owned()),
            ("d".to_owned(), "w".to_owned()),
        ]
        .into();
        let (round, ..) = decide(&candidates, &before, &after).unwrap();
        assert_eq!(round, 2, "两轮改动条数相同（都是 2），应选较新的第 2 轮");
    }

    /// `AutoHistoryShown`/`ExternalSession` 只是承载状态的结构体，这里只验证字段能正常构造
    /// （编译期已经检查过字段形状，运行时断言防止字段被悄悄改成不兼容的含义）。
    #[test]
    fn shown_banner_state_round_trips() {
        let shown = AutoHistoryShown {
            round: 3,
            counts: (2, 0, 1),
            restorable: true,
            prev_view: AnnView::Current,
            prev_open_rounds: HashMap::new(),
        };
        assert_eq!(shown.round, 3);
        assert!(shown.restorable);
        assert_eq!(shown.prev_view, AnnView::Current);
    }
}
