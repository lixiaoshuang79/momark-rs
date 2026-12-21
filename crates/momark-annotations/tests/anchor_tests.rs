//! 逐条移植自墨记 1.x `packages/muya/src/annotation/__tests__/anchor.spec.ts`
//! 与 `addGlobal.spec.ts`（纯数据 / Markdown 原文输入版本）。

use momark_annotations::utf16::{slice_utf16, take_prefix_utf16, utf16_len};
use momark_annotations::{
    AnchorState, Annotation, AnnotationEngine, SelectionSnapshot, dice_coefficient, normalize_text,
    resolve_to_markdown_bytes,
};

const DOC: &str =
    "# 第一章 概述\n\n用户可以在任意页面切换角色，系统根据当前角色实时刷新权限。\n\n第二段内容。\n";
const QUOTE: &str = "用户可以在任意页面切换角色";

fn snap(
    engine: &AnnotationEngine,
    from_ord: usize,
    from_off: usize,
    to_ord: usize,
    to_off: usize,
) -> SelectionSnapshot {
    let from = &engine.doc().blocks()[from_ord];
    let to = &engine.doc().blocks()[to_ord];
    SelectionSnapshot::new(from.path.clone(), from_off, to.path.clone(), to_off)
}

fn add_ann(
    engine: &mut AnnotationEngine,
    from_ord: usize,
    from_off: usize,
    to_ord: usize,
    to_off: usize,
    note: &str,
) -> Annotation {
    let s = snap(engine, from_ord, from_off, to_ord, to_off);
    engine
        .add_from_selection(&s, note)
        .expect("annotation created")
        .clone()
}

// ── 锚点提取 ──

#[test]
fn single_block_anchor_extracts_quote_context_neighbors_and_heading_path() {
    let mut engine = AnnotationEngine::new(DOC);
    let para_path = engine.doc().blocks()[1].path.clone();
    let para_name = engine.doc().blocks()[1].block_name.clone();
    let para_text = engine.doc().blocks()[1].text.clone();
    let next_text = engine.doc().blocks()[2].text.clone();

    let ann = add_ann(
        &mut engine,
        1,
        0,
        1,
        utf16_len(QUOTE),
        "这段逻辑不通——角色不由用户自行切换",
    );
    let anchor = &ann.anchor;

    assert_eq!(anchor.quote, QUOTE);
    assert_eq!(anchor.ranges.len(), 1);
    assert_eq!(anchor.ranges[0].block_path, para_path);
    assert_eq!(anchor.ranges[0].block_name, para_name);
    assert_eq!(anchor.ranges[0].start, 0);
    assert_eq!(anchor.ranges[0].end, utf16_len(QUOTE));
    assert_eq!(anchor.prefix, "");
    assert_eq!(anchor.suffix, "，系统根据当前角色实时刷新权限。");
    assert_eq!(anchor.block_text, para_text);
    assert_eq!(anchor.block_text_tail, None);
    assert_eq!(anchor.before_block_text, "# 第一章 概述");
    assert_eq!(anchor.after_block_text, take_prefix_utf16(&next_text, 48));
    assert_eq!(anchor.block_path, para_path);
    assert_eq!(anchor.heading_path, vec!["第一章 概述"]);

    assert_eq!(ann.anchor_state, AnchorState::Anchored);
    assert!(!ann.copied);
    assert!(!ann.archived);
    assert_eq!(ann.current_text.as_deref(), Some(QUOTE));
}

#[test]
fn cross_block_selection_normalizes_direction_and_joins_quote_with_newline() {
    let mut engine = AnnotationEngine::new(DOC);
    let para_path = engine.doc().blocks()[1].path.clone();
    let para_text = engine.doc().blocks()[1].text.clone();
    let next_path = engine.doc().blocks()[2].path.clone();
    let next_text = engine.doc().blocks()[2].text.clone();

    let forward = add_ann(&mut engine, 1, 14, 2, 3, "正向跨块");
    let backward = add_ann(&mut engine, 2, 3, 1, 14, "反向跨块");

    let expected_quote = format!(
        "{}\n{}",
        slice_utf16(&para_text, 14, utf16_len(&para_text)),
        slice_utf16(&next_text, 0, 3)
    );

    for ann in [&forward, &backward] {
        let a = &ann.anchor;
        assert_eq!(a.quote, expected_quote);
        assert_eq!(a.ranges.len(), 2);
        assert_eq!(a.ranges[0].block_path, para_path);
        assert_eq!(a.ranges[0].start, 14);
        assert_eq!(a.ranges[0].end, utf16_len(&para_text));
        assert_eq!(a.ranges[1].block_path, next_path);
        assert_eq!(a.ranges[1].start, 0);
        assert_eq!(a.ranges[1].end, 3);
        assert_eq!(a.block_text, para_text);
        assert_eq!(a.block_text_tail.as_deref(), Some(next_text.as_str()));
        assert_eq!(a.suffix, slice_utf16(&next_text, 3, 35));
        assert_eq!(a.after_block_text, "");
    }
    assert_eq!(forward.anchor.ranges, backward.anchor.ranges);
}

#[test]
fn blank_note_or_empty_selection_is_rejected() {
    let mut engine = AnnotationEngine::new(DOC);
    let s1 = snap(&engine, 1, 0, 1, utf16_len(QUOTE));
    let s2 = snap(&engine, 1, 3, 1, 3);

    assert!(engine.add_from_selection(&s1, "   ").is_none());
    assert!(engine.add_from_selection(&s2, "备注").is_none());
    assert!(engine.list().is_empty());
}

// ── 四段式重定位 ──

#[test]
fn stage1_in_place_recalculates_offset_and_keeps_anchored() {
    let mut engine = AnnotationEngine::new(DOC);
    let ann = add_ann(&mut engine, 1, 0, 1, utf16_len(QUOTE), "备注");

    let edited = DOC.replace(QUOTE, &format!("新增前缀{QUOTE}"));
    engine.replace_content(&edited);
    engine.relocate();

    let updated = engine.get(&ann.id).expect("exists");
    assert_eq!(updated.anchor_state, AnchorState::Anchored);
    assert_eq!(updated.anchor.ranges[0].start, 4);
    assert_eq!(updated.anchor.ranges[0].end, 4 + utf16_len(QUOTE));
    assert_eq!(updated.current_text.as_deref(), Some(QUOTE));
}

#[test]
fn stage2_global_exact_relocates_to_moved_block() {
    let mut engine = AnnotationEngine::new(DOC);
    let ann = add_ann(&mut engine, 1, 0, 1, utf16_len(QUOTE), "备注");

    let edited = format!("# 第一章 概述\n\n这里已经没有引文了。\n\n第二段内容。{QUOTE}\n");
    engine.replace_content(&edited);
    engine.relocate();

    let next_path = engine.doc().blocks()[2].path.clone();
    let updated = engine.get(&ann.id).expect("exists");
    assert_eq!(updated.anchor_state, AnchorState::Relocated);
    assert_eq!(updated.anchor.ranges.len(), 1);
    assert_eq!(updated.anchor.ranges[0].block_path, next_path);
    assert_eq!(updated.anchor.ranges[0].start, 6);
    assert_eq!(updated.anchor.ranges[0].end, 6 + utf16_len(QUOTE));
    assert_eq!(updated.current_text.as_deref(), Some(QUOTE));
}

#[test]
fn stage3_fuzzy_relocates_when_single_word_changed() {
    let mut engine = AnnotationEngine::new(DOC);
    let ann = add_ann(&mut engine, 1, 0, 1, utf16_len(QUOTE), "备注");

    let edited = DOC.replace("用户可以在任意页面切换角色", "用户可以在任意页面切换身份");
    engine.replace_content(&edited);
    engine.relocate();

    let para = &engine.doc().blocks()[1];
    let updated = engine.get(&ann.id).expect("exists");
    assert_eq!(updated.anchor_state, AnchorState::Relocated);
    let range = &updated.anchor.ranges[0];
    assert_eq!(range.block_path, para.path);

    let current = slice_utf16(&para.text, range.start, range.end);
    assert!(current.contains("用户可以在任意页面切换"));
    assert_eq!(updated.current_text.as_deref(), Some(current));
    assert_ne!(current, QUOTE);
}

#[test]
fn stage4_orphaned_when_replaced_with_unrelated_text() {
    let mut engine = AnnotationEngine::new(DOC);
    let ann = add_ann(
        &mut engine,
        1,
        0,
        1,
        utf16_len(QUOTE),
        "这段逻辑不通——角色不由用户自行切换",
    );

    let edited = "# 第一章 概述\n\n完全无关的一段文字。\n\n第二段内容。\n";
    engine.replace_content(edited);
    engine.relocate();

    let updated = engine.get(&ann.id).expect("exists");
    assert_eq!(updated.anchor_state, AnchorState::Orphaned);
    assert_eq!(updated.current_text, None);
    assert_eq!(updated.note, "这段逻辑不通——角色不由用户自行切换");
    assert_eq!(updated.anchor.quote, QUOTE);
    assert!(resolve_to_markdown_bytes(engine.doc(), updated).is_empty());
}

#[test]
fn relocated_state_is_sticky_across_subsequent_relocates() {
    let mut engine = AnnotationEngine::new(DOC);
    let ann = add_ann(&mut engine, 1, 0, 1, utf16_len(QUOTE), "备注");

    let edited = format!("# 第一章 概述\n\n这里已经没有引文了。\n\n第二段内容。{QUOTE}\n");
    engine.replace_content(&edited);
    engine.relocate();
    assert_eq!(
        engine.get(&ann.id).expect("exists").anchor_state,
        AnchorState::Relocated
    );

    // 第二次跑：位置稳定后也不应退回 Anchored
    engine.relocate();
    let updated = engine.get(&ann.id).expect("exists");
    assert_eq!(updated.anchor_state, AnchorState::Relocated);
    assert_eq!(updated.anchor.ranges[0].start, 6);
}

#[test]
fn copied_annotation_compares_sent_quote_to_set_content_changed() {
    let mut engine = AnnotationEngine::new(DOC);
    let ann = add_ann(&mut engine, 1, 0, 1, utf16_len(QUOTE), "备注");

    {
        let entry = engine.get_mut(&ann.id).expect("exists");
        entry.copied = true;
        entry.round = Some(1);
        entry.sent_quote = Some(entry.anchor.quote.clone());
    }

    // 仅移动位置 → content_changed = false
    engine.replace_content(&DOC.replace(QUOTE, &format!("前缀{QUOTE}")));
    engine.relocate();
    assert_eq!(
        engine.get(&ann.id).expect("exists").content_changed,
        Some(false)
    );

    // 引文自身被改 → content_changed = true
    engine
        .replace_content(&DOC.replace("用户可以在任意页面切换角色", "用户可以在任意页面切换身份"));
    engine.relocate();
    assert_eq!(
        engine.get(&ann.id).expect("exists").content_changed,
        Some(true)
    );
}

#[test]
fn relocate_never_mutates_anchor_snapshot_hint_fields() {
    let mut engine = AnnotationEngine::new(DOC);
    let ann = add_ann(&mut engine, 1, 0, 1, utf16_len(QUOTE), "备注");
    let before_anchor = ann.anchor.clone();

    let edited = format!("# 第一章 概述\n\n这里已经没有引文了。\n\n第二段内容。{QUOTE}\n");
    engine.replace_content(&edited);
    engine.relocate();

    let updated = engine.get(&ann.id).expect("exists");
    assert_eq!(updated.anchor_state, AnchorState::Relocated);
    assert_eq!(updated.anchor.quote, before_anchor.quote);
    assert_eq!(updated.anchor.prefix, before_anchor.prefix);
    assert_eq!(updated.anchor.suffix, before_anchor.suffix);
    assert_eq!(updated.anchor.block_text, before_anchor.block_text);
    assert_eq!(
        updated.anchor.before_block_text,
        before_anchor.before_block_text
    );
    assert_eq!(
        updated.anchor.after_block_text,
        before_anchor.after_block_text
    );
    assert_eq!(updated.anchor.heading_path, before_anchor.heading_path);
}

// ── findAtSnapshot ──

#[test]
fn find_at_selection_hits_contained_range_and_caret_but_misses_partial_or_outside() {
    let mut engine = AnnotationEngine::new(DOC);
    let q_len = utf16_len(QUOTE);
    let ann = add_ann(&mut engine, 1, 0, 1, q_len, "备注");

    let s_inside = snap(&engine, 1, 2, 1, 6);
    let hit = engine.find_at_selection(&s_inside).expect("hit inside");
    assert_eq!(hit.id, ann.id);
    assert_eq!(engine.active_id(), Some(ann.id.as_str()));

    // 部分重叠（跨过右边界）不命中
    let s_partial = snap(&engine, 1, q_len - 2, 1, q_len + 2);
    assert!(engine.find_at_selection(&s_partial).is_none());

    // 折叠光标落在标注内命中
    let s_caret = snap(&engine, 1, 3, 1, 3);
    assert_eq!(
        engine.find_at_selection(&s_caret).map(|a| a.id.as_str()),
        Some(ann.id.as_str())
    );

    // 完全在标注外
    let s_out = snap(&engine, 1, q_len + 5, 1, q_len + 7);
    assert!(engine.find_at_selection(&s_out).is_none());
}

// ── 归一化与 2-gram Dice ──

#[test]
fn normalize_text_strips_markers_zero_width_folds_spaces_and_unifies_punct() {
    let raw = "**加粗** \u{200B}文字，好 ";
    let norm = normalize_text(raw);

    assert_eq!(norm.text, "加粗 文字,好");
    assert_eq!(norm.map.len(), norm.chars.len());
    assert_eq!(slice_utf16(raw, norm.map[0], norm.map[0] + 1), "加");
    let last = norm.map[norm.chars.len() - 1];
    assert_eq!(slice_utf16(raw, last, last + 1), "好");
}

#[test]
fn dice_coefficient_boundary_values() {
    assert!((dice_coefficient(QUOTE, QUOTE) - 1.0).abs() < 1e-12);
    assert_eq!(dice_coefficient(QUOTE, "完全不同的另一段文本内容"), 0.0);
    assert!(dice_coefficient(QUOTE, "用户可以在任意页面切换身份") > 0.75);
    assert_eq!(dice_coefficient("", QUOTE), 0.0);
}

// ── getExport 与行号 ──

#[test]
fn list_and_get_export_follow_document_order_with_1_based_index() {
    let mut engine = AnnotationEngine::new(DOC);
    let para_text = engine.doc().blocks()[1].text.clone();
    let later = add_ann(&mut engine, 2, 0, 2, 3, "第二条");
    let earlier = add_ann(&mut engine, 1, 0, 1, utf16_len(QUOTE), "第一条");

    let list_notes: Vec<String> = engine.list().into_iter().map(|a| a.note).collect();
    let list_ids: Vec<String> = engine.list().into_iter().map(|a| a.id).collect();
    assert_eq!(list_notes, vec!["第一条", "第二条"]);
    assert_eq!(list_ids, vec![earlier.id.clone(), later.id.clone()]);

    let items = engine.get_export(None);
    assert_eq!(
        items.iter().map(|i| i.note.as_str()).collect::<Vec<_>>(),
        vec!["第一条", "第二条"]
    );
    assert_eq!(
        items.iter().map(|i| i.index).collect::<Vec<_>>(),
        vec![1, 2]
    );
    assert_eq!(items[0].heading_path, vec!["第一章 概述"]);
    assert!(!items[0].orphaned);
    assert_eq!(items[0].quote, QUOTE);
    assert_eq!(items[0].block_text, para_text);
    assert!(!items[0].fragment);

    // ids 子集：index 重新从 1 起
    let sub = engine.get_export(Some(&[later.id.as_str()]));
    assert_eq!(sub.len(), 1);
    assert_eq!(sub[0].index, 1);
}

#[test]
fn export_line_numbers_handle_cross_block_and_trailing_newline() {
    let mut engine = AnnotationEngine::new("段一文字。\n\n段二文字。\n");
    let ann = add_ann(&mut engine, 0, 2, 1, 2, "跨块行号");
    assert_eq!(ann.anchor.quote, "文字。\n段二");

    let items = engine.get_export(None);
    assert_eq!(items[0].line_start, Some(1));
    assert_eq!(items[0].line_end, Some(3));

    // 引文正好在行尾结束（含行尾换行）回退一行
    let mut engine2 = AnnotationEngine::new("第一行\n第二行\n");
    assert_eq!(engine2.doc().blocks()[0].text, "第一行\n第二行");
    add_ann(&mut engine2, 0, 0, 0, 4, "含换行");
    let items2 = engine2.get_export(None);
    assert_eq!(items2[0].line_start, Some(1));
    assert_eq!(items2[0].line_end, Some(1));
}

#[test]
fn export_marks_fragment_when_quote_cuts_inline_marker() {
    let mut engine = AnnotationEngine::new("**角色**内容\n");
    assert_eq!(engine.doc().blocks()[0].text, "**角色**内容");
    add_ann(&mut engine, 0, 3, 0, 8, "切了标记");

    let items = engine.get_export(None);
    assert_eq!(items[0].quote, "色**内容");
    assert!(items[0].fragment);
}

// ── addGlobal.spec.ts 全部 3 条用例 ──

#[test]
fn add_global_creates_unanchored_entry_with_export_flag() {
    let mut engine = AnnotationEngine::new(DOC);
    let ann = engine
        .add_global("整篇语气再精简些")
        .expect("global created")
        .clone();

    assert!(ann.is_global());
    assert!(ann.anchor.ranges.is_empty());
    assert_eq!(ann.note, "整篇语气再精简些");
    assert!(resolve_to_markdown_bytes(engine.doc(), &ann).is_empty());

    let items = engine.get_export(None);
    let item = items
        .iter()
        .find(|i| i.note == "整篇语气再精简些")
        .expect("found in export");
    assert!(item.global);
}

#[test]
fn add_global_rejects_blank_note() {
    let mut engine = AnnotationEngine::new(DOC);
    assert!(engine.add_global("   ").is_none());
}

#[test]
fn relocate_leaves_global_annotation_anchored() {
    let mut engine = AnnotationEngine::new(DOC);
    let ann = engine.add_global("整篇意见").expect("global").clone();

    engine.replace_content("# 全新文档\n\n内容全换了。\n");
    engine.relocate();

    let after = engine.get(&ann.id).expect("still there");
    assert_eq!(after.anchor_state, AnchorState::Anchored);
}

// ── Rust 原生字节区间互操作测试（含中文与 Emoji UTF-16 代理对） ──

#[test]
fn byte_range_roundtrip_handles_cjk_and_emoji_surrogate_pairs() {
    let md = "# 标题 🚀\n\n前缀 🎉 **重点内容** 结束。\n";
    let mut engine = AnnotationEngine::new(md);
    let target = "**重点内容**";
    let byte_start = md.find(target).expect("find");
    let byte_end = byte_start + target.len();

    let ann = engine
        .add_from_byte_range(byte_start, byte_end, "加粗检查")
        .expect("add by byte range")
        .clone();
    assert_eq!(ann.anchor.quote, target);

    let resolved = resolve_to_markdown_bytes(engine.doc(), &ann);
    assert_eq!(resolved, vec![byte_start..byte_end]);
    assert_eq!(&md[resolved[0].clone()], target);
}
