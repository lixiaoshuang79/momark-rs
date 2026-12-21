//! [`AttributionMap`] 与归属重映射逻辑的单元测试。

use super::*;

fn ai(agent: &str, model: &str) -> Contributor {
    Contributor {
        kind: ContributorKind::Ai,
        agent: Some(agent.to_owned()),
        model: Some(model.to_owned()),
        vendor: None,
    }
}

#[test]
fn infer_vendor_handles_common_models_and_provider_prefixes() {
    assert_eq!(
        Contributor::infer_vendor("claude-sonnet-4-5"),
        Some("anthropic")
    );
    assert_eq!(Contributor::infer_vendor("gpt-5"), Some("openai"));
    assert_eq!(Contributor::infer_vendor("o3-mini"), Some("openai"));
    assert_eq!(Contributor::infer_vendor("codex-mini"), Some("openai"));
    assert_eq!(Contributor::infer_vendor("gemini-2.5-pro"), Some("google"));
    assert_eq!(
        Contributor::infer_vendor("deepseek-reasoner"),
        Some("deepseek")
    );
    assert_eq!(
        Contributor::infer_vendor("openai/custom-model"),
        Some("openai")
    );
    assert_eq!(Contributor::infer_vendor("unknown-local-llm"), None);
}

#[test]
fn mark_range_normalizes_overlaps_and_merges_adjacent_same_origin() {
    let text = "abcdefghij";
    let mut map = AttributionMap::default();
    map.mark_range(
        0..4,
        ai("claude-code", "claude-sonnet-4-5"),
        Some("s1".into()),
        None,
        Some(text),
    );
    map.mark_range(
        4..8,
        ai("claude-code", "claude-sonnet-4-5"),
        Some("s1".into()),
        None,
        Some(text),
    );
    assert_eq!(map.spans().len(), 1);
    assert_eq!((map.spans()[0].start, map.spans()[0].end), (0, 8));
    assert_eq!(
        map.spans()[0].contributor.vendor.as_deref(),
        Some("anthropic")
    );

    // 用另一来源覆盖中间一段，自动切成三段不重叠区间。
    map.mark_range(
        2..5,
        Contributor::new(ContributorKind::Quote),
        None,
        None,
        Some(text),
    );
    assert_eq!(map.spans().len(), 3);
    assert_eq!((map.spans()[0].start, map.spans()[0].end), (0, 2));
    assert_eq!(map.spans()[1].contributor.kind, ContributorKind::Quote);
    assert_eq!((map.spans()[1].start, map.spans()[1].end), (2, 5));
    assert_eq!((map.spans()[2].start, map.spans()[2].end), (5, 8));
}

#[test]
fn apply_change_splits_ai_span_on_manual_typing_and_shrinks_on_delete() {
    let text = "Hello AI world.";
    let mut map = AttributionMap::default();
    map.mark_range(6..14, ai("cursor", "gpt-5"), None, None, Some(text));

    // 在 "AI world" 中间手动插入 "human "（位置 9）。
    let change = Change {
        start: 9,
        removed: String::new(),
        inserted: "human ".to_owned(),
    };
    let after = "Hello AI human world.";
    map.apply_change(&change, Some(after));

    assert_eq!(map.spans().len(), 2);
    assert_eq!(
        slice_chars(after, map.spans()[0].start..map.spans()[0].end),
        "AI "
    );
    assert_eq!(
        slice_chars(after, map.spans()[1].start..map.spans()[1].end),
        "world"
    );

    // 在第二个 AI 区间内删掉 "or"，相邻同源片段自动合并收敛。
    let del = Change {
        start: 16,
        removed: "or".to_owned(),
        inserted: String::new(),
    };
    let after_del = "Hello AI human wld.";
    map.apply_change(&del, Some(after_del));
    assert_eq!(
        slice_chars(after_del, map.spans()[1].start..map.spans()[1].end),
        "wld"
    );
}

#[test]
fn apply_paste_edits_marks_only_changed_words_as_ai() {
    let full_old = "Title\n\nI like fast cats.\n";
    let old_slice = "I like fast cats.";
    let pasted = "I really like clever cats.";
    let full_new = "Title\n\nI really like clever cats.\n";

    let mut map = AttributionMap::default();
    map.apply_paste_edits(
        7..24,
        old_slice,
        pasted,
        AttributionSource {
            contributor: ai("claude-code", "claude-sonnet-4-5"),
            conversation_id: None,
            updated_at: None,
        },
        Some(full_new),
    );

    let marked: Vec<&str> = map
        .spans()
        .iter()
        .map(|s| slice_chars(full_new, s.start..s.end))
        .collect();
    assert!(marked.iter().any(|part| part.contains("really")));
    assert!(marked.iter().any(|part| part.contains("clever")));
    // 原文未改动的 "I " 和 "cats." 保持为人类归属。
    let stats = map.stats(full_new.chars().count());
    assert!(stats.human_chars >= 7);
    assert!(full_old.len() < full_new.len());
}

#[test]
fn remap_from_baseline_and_quotes_track_external_edits() {
    let old_text = "# 标题\n\n第一段人类文本。\n\nAI 生成的核心结论段落。\n\n结尾。\n";
    let ai_start = old_text.chars().count() - "AI 生成的核心结论段落。\n\n结尾。\n".chars().count();
    let ai_end = ai_start + "AI 生成的核心结论段落。".chars().count();

    let mut map = AttributionMap::default();
    map.mark_range(
        ai_start..ai_end,
        ai("codex", "gpt-5"),
        None,
        None,
        Some(old_text),
    );

    let new_text =
        "# 标题\n\n新增的前言段落。\n\n第一段人类文本。\n\nAI 生成的核心结论段落。\n\n结尾。\n";
    let mut by_diff = map.clone();
    by_diff.remap_from_baseline(old_text, new_text);
    assert_eq!(by_diff.spans().len(), 1);
    assert_eq!(
        slice_chars(new_text, by_diff.spans()[0].start..by_diff.spans()[0].end),
        "AI 生成的核心结论段落。"
    );

    // 没有基线文件时，仅凭 TextQuote 锚点也能重定位到最新偏移。
    let mut by_quote = map;
    by_quote.remap_with_quotes(new_text);
    assert_eq!(by_quote.spans().len(), 1);
    assert_eq!(
        slice_chars(new_text, by_quote.spans()[0].start..by_quote.spans()[0].end),
        "AI 生成的核心结论段落。"
    );
}

#[test]
fn record_external_diff_preserves_existing_spans_and_marks_new_ai_changes() {
    let old_text = "Intro line.\n\nOld AI paragraph.\n";
    let mut map = AttributionMap::default();
    let old_ai_start = "Intro line.\n\n".chars().count();
    let old_ai_end = old_ai_start + "Old AI paragraph.".chars().count();
    map.mark_range(
        old_ai_start..old_ai_end,
        ai("cursor", "gpt-5"),
        None,
        None,
        Some(old_text),
    );

    let new_text = "Intro line.\n\nOld AI paragraph.\n\nNew section by Claude.\n";
    map.record_external_diff(
        old_text,
        new_text,
        ai("claude-code", "claude-sonnet-4-5"),
        Some("sess-9".into()),
        Some("2026-12-02T14:30:00Z".into()),
    );

    assert_eq!(map.spans().len(), 2);
    assert_eq!(
        slice_chars(new_text, map.spans()[0].start..map.spans()[0].end),
        "Old AI paragraph."
    );
    assert_eq!(map.spans()[0].contributor.agent.as_deref(), Some("cursor"));
    assert!(
        slice_chars(new_text, map.spans()[1].start..map.spans()[1].end)
            .contains("New section by Claude.")
    );
    assert_eq!(
        map.spans()[1].contributor.agent.as_deref(),
        Some("claude-code")
    );
}
