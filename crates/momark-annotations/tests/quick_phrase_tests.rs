//! 逐条移植自墨记 1.x `packages/muya/src/annotation/__tests__/quickPhrase.spec.ts`。

use momark_annotations::{
    QUICK_PHRASE_MAX_COUNT, QUICK_PHRASE_MAX_LEN, collectable_phrase, collectable_phrase_default,
    compose_note, normalize_phrase, normalize_phrase_list,
};

const PHRASES: &[&str] = &["看不懂，优化表达", "删掉", "写详细", "待定"];

// ── normalizePhrase · 规范化 ──

#[test]
fn normalize_phrase_folds_every_kind_of_whitespace_into_one_plain_space() {
    assert_eq!(normalize_phrase("删掉\u{3000}重写"), "删掉 重写");
    assert_eq!(normalize_phrase("删掉\t\t重写"), "删掉 重写");
    assert_eq!(normalize_phrase("  删掉   重写  "), "删掉 重写");
}

#[test]
fn normalize_phrase_handles_empty_and_whitespace_only() {
    assert_eq!(normalize_phrase(""), "");
    assert_eq!(normalize_phrase("  \u{3000}\t\n "), "");
}

// ── composeNote · 备注合成 ──

#[test]
fn compose_note_uses_phrase_for_empty_note() {
    assert_eq!(compose_note("", "删掉"), "删掉");
    assert_eq!(compose_note("   \n  ", "删掉"), "删掉");
}

#[test]
fn compose_note_keeps_typed_note_untouched_when_already_contains_phrase() {
    assert_eq!(compose_note("删掉", "删掉"), "删掉");
    assert_eq!(
        compose_note("先看这里\n  删掉  ", "删掉"),
        "先看这里\n  删掉  "
    );
    assert_eq!(
        compose_note("先看这里\n删掉\u{3000}", "删掉"),
        "先看这里\n删掉\u{3000}"
    );
}

#[test]
fn compose_note_appends_with_newline_instead_of_overwriting() {
    assert_eq!(compose_note("这段逻辑不通", "删掉"), "这段逻辑不通\n删掉");
}

#[test]
fn compose_note_does_not_add_extra_blank_line_when_ending_with_newlines() {
    assert_eq!(compose_note("这段逻辑不通\n", "删掉"), "这段逻辑不通\n删掉");
    assert_eq!(
        compose_note("这段逻辑不通\n\n\n", "删掉"),
        "这段逻辑不通\n删掉"
    );
}

#[test]
fn compose_note_cleans_trailing_whitespace_only_lines() {
    assert_eq!(
        compose_note("这段逻辑不通\n  \n", "删掉"),
        "这段逻辑不通\n删掉"
    );
}

#[test]
fn compose_note_appends_again_after_line_was_edited() {
    let note = compose_note("", "写详细");
    let note = compose_note(&note, "删掉");
    assert_eq!(note, "写详细\n删掉");

    let edited = compose_note("写详细，补个例子\n删掉", "写详细");
    assert_eq!(edited, "写详细，补个例子\n删掉\n写详细");
}

// ── collectablePhrase · 存为常用语的采集判定 ──

#[test]
fn collectable_phrase_returns_normalized_value_when_collectable() {
    assert_eq!(
        collectable_phrase_default("  补一个字段  ", PHRASES),
        Some("补一个字段".to_string())
    );
    assert_eq!(
        collectable_phrase_default("删掉\u{3000}重写", PHRASES),
        Some("删掉 重写".to_string())
    );
}

#[test]
fn collectable_phrase_refuses_when_list_is_full() {
    let full: Vec<String> = (1..=QUICK_PHRASE_MAX_COUNT)
        .map(|i| format!("语{i}"))
        .collect();
    assert_eq!(collectable_phrase_default("新的一条", &full), None);
}

#[test]
fn collectable_phrase_refuses_empty_values() {
    assert_eq!(collectable_phrase_default("", PHRASES), None);
    assert_eq!(collectable_phrase_default("   \n ", PHRASES), None);
    assert_eq!(
        collectable_phrase_default("\u{3000}\u{3000}", PHRASES),
        None
    );
}

#[test]
fn collectable_phrase_refuses_values_longer_than_codepoint_limit() {
    let exact = "字".repeat(QUICK_PHRASE_MAX_LEN);
    let too_long = "字".repeat(QUICK_PHRASE_MAX_LEN + 1);
    assert_eq!(exact.chars().count(), 24);
    assert_eq!(collectable_phrase_default(&exact, PHRASES), Some(exact));
    assert_eq!(collectable_phrase_default(&too_long, PHRASES), None);
}

#[test]
fn collectable_phrase_refuses_multiline_notes() {
    assert_eq!(collectable_phrase_default("第一行\n第二行", PHRASES), None);
}

#[test]
fn collectable_phrase_refuses_duplicates_whitespace_insensitively() {
    assert_eq!(collectable_phrase_default("删掉", PHRASES), None);
    assert_eq!(collectable_phrase_default("  删掉  ", PHRASES), None);
    assert_eq!(collectable_phrase_default("删掉\u{3000}", PHRASES), None);
}

#[test]
fn collectable_phrase_honours_custom_limits() {
    assert_eq!(
        collectable_phrase("二字", PHRASES, 2, QUICK_PHRASE_MAX_COUNT),
        Some("二字".to_string())
    );
    assert_eq!(
        collectable_phrase("三个字", PHRASES, 2, QUICK_PHRASE_MAX_COUNT),
        None
    );
    assert_eq!(
        collectable_phrase("新的一条", PHRASES, QUICK_PHRASE_MAX_LEN, 4),
        None
    );
}

// ── normalizePhraseList · 整表规范化 ──

#[test]
fn normalize_phrase_list_normalizes_drops_blanks_dedups_and_truncates() {
    assert_eq!(
        normalize_phrase_list(
            &["  删掉  ", "删掉\u{3000}", "", "   ", "写详细"],
            QUICK_PHRASE_MAX_COUNT
        ),
        vec!["删掉", "写详细"]
    );
    assert_eq!(normalize_phrase_list(&["a", "a", "b"], 1), vec!["a"]);
    let too_long = "字".repeat(QUICK_PHRASE_MAX_LEN + 1);
    assert_eq!(
        normalize_phrase_list(&[too_long.as_str(), "ok"], QUICK_PHRASE_MAX_COUNT),
        vec!["ok"]
    );
}
