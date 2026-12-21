//! 逐条移植自墨记 1.x：
//! - `packages/muya/src/annotation/__tests__/snapshot.spec.ts`
//! - `packages/muya/src/annotation/__tests__/historyLocate.spec.ts`（纯数据定位与共享索引等价性）
//! - `packages/muya/src/annotation/__tests__/historyScenario.spec.ts`（12 条标注完整验收场景）

use momark_annotations::utf16::{find_utf16, slice_utf16, utf16_len};
use momark_annotations::{
    AnchorState, Annotation, AnnotationAnchor, AnnotationEngine, AnnotationRange,
    AnnotationSnapshot, CaptureOptions, CompareStatus, DiffOp, DiffSegment, DocIndex, InspectMatch,
    PathSegment, RevealStatus, SelectionSnapshot, SnapshotKind, TableCellCoord, capture_snapshot,
    compare_snapshots, find_replacement_block, legacy_snapshot, origin_snapshot_of, plain_of_quote,
    relocate_annotation,
};
use std::collections::{BTreeMap, HashMap};

const DOC: &str = "\
# 星野阅读器

## 1. 登录与引导

本版本把首次启动的引导压缩为三步，**不再强制登录**，用户可以先用本地模式体验完整阅读流程。

> 设计取舍：引导可跳过，但跳过入口放在步骤二之后。

- `⌘ K` 打开命令面板
- `Esc` 关闭当前浮层

| 状态 | 触发条件 | 期望表现 |
| --- | --- | --- |
| 未登录 | 首次启动 | 显示本地模式入口 |
| 已登录 | 完成授权 | 同步书架与阅读进度 |

```ts
type ReaderMode = 'scroll' | 'page'
```

1. 本地写入成功即视为完成
2. 后台排队上传

同步失败不阻塞阅读，失败项进入重试队列。
";

fn find_block_ordinal(engine: &AnnotationEngine, needle: &str) -> usize {
    engine
        .doc()
        .blocks()
        .iter()
        .find(|b| b.text.contains(needle))
        .unwrap_or_else(|| panic!("block not found: {needle}"))
        .ordinal
}

fn annotate(engine: &mut AnnotationEngine, needle: &str, quote: &str, note: &str) -> Annotation {
    let ord = find_block_ordinal(engine, needle);
    let block = &engine.doc().blocks()[ord];
    let start = find_utf16(&block.text, quote, 0)
        .unwrap_or_else(|| panic!("quote {quote:?} not found in {:?}", block.text));
    let snap = SelectionSnapshot::new(
        block.path.clone(),
        start,
        block.path.clone(),
        start + utf16_len(quote),
    );
    engine
        .add_from_selection(&snap, note)
        .expect("annotation created")
        .clone()
}

fn marked(snapshot: &AnnotationSnapshot) -> &str {
    assert!(snapshot.mark_start >= 0 && snapshot.mark_end >= snapshot.mark_start);
    slice_utf16(
        &snapshot.markdown,
        snapshot.mark_start as usize,
        snapshot.mark_end as usize,
    )
}

// ============================================================================
// 一、snapshot.spec.ts：标注时快照（origin）
// ============================================================================

#[test]
fn origin_paragraph_preserves_inline_format_and_exact_mark() {
    let mut engine = AnnotationEngine::new(DOC);
    let ann = annotate(
        &mut engine,
        "**不再强制登录**",
        "**不再强制登录**",
        "改一下",
    );
    let origin = ann.origin.as_ref().expect("origin");

    assert_eq!(origin.kind, SnapshotKind::Paragraph);
    assert_eq!(origin.text, "**不再强制登录**");
    assert_eq!(origin.plain, "不再强制登录");
    assert_eq!(marked(origin), "**不再强制登录**");
    assert!(origin.markdown.contains("本版本把首次启动的引导压缩为三步"));
    assert_eq!(origin.legacy, None);
}

#[test]
fn origin_heading_records_level_and_keeps_hashes() {
    let mut engine = AnnotationEngine::new(DOC);
    let origin = annotate(&mut engine, "1. 登录与引导", "1. 登录与引导", "改一下")
        .origin
        .expect("origin");

    assert_eq!(origin.kind, SnapshotKind::Heading);
    assert_eq!(origin.level, Some(2));
    assert_eq!(origin.trail, vec!["atx-heading"]);
    assert_eq!(origin.markdown, "## 1. 登录与引导");
    assert_eq!(marked(&origin), "1. 登录与引导");
}

#[test]
fn origin_bullet_list_prunes_to_hit_item_only() {
    let mut engine = AnnotationEngine::new(DOC);
    let origin = annotate(&mut engine, "关闭当前浮层", "关闭当前浮层", "改一下")
        .origin
        .expect("origin");

    assert_eq!(origin.kind, SnapshotKind::List);
    assert_eq!(origin.trail, vec!["bullet-list", "list-item", "paragraph"]);
    assert_eq!(origin.markdown, "- `Esc` 关闭当前浮层");
}

#[test]
fn origin_ordered_list_preserves_original_item_number() {
    let mut engine = AnnotationEngine::new(DOC);
    let origin = annotate(&mut engine, "后台排队上传", "后台排队上传", "改一下")
        .origin
        .expect("origin");

    assert_eq!(origin.trail[0], "order-list");
    assert_eq!(origin.markdown, "2. 后台排队上传");
}

#[test]
fn origin_table_keeps_header_and_hit_row_with_cell_coord() {
    let mut engine = AnnotationEngine::new(DOC);
    let origin = annotate(
        &mut engine,
        "同步书架与阅读进度",
        "同步书架与阅读进度",
        "改一下",
    )
    .origin
    .expect("origin");

    assert_eq!(origin.kind, SnapshotKind::Table);
    assert_eq!(origin.cell, Some(TableCellCoord { row: 2, col: 2 }));
    assert!(origin.markdown.contains("状态"));
    assert!(origin.markdown.contains("已登录"));
    assert!(!origin.markdown.contains("未登录"));
    assert_eq!(marked(&origin), "同步书架与阅读进度");
}

#[test]
fn origin_blockquote_and_code_block() {
    let mut engine = AnnotationEngine::new(DOC);
    let quote = annotate(&mut engine, "引导可跳过", "引导可跳过", "改一下")
        .origin
        .expect("quote origin");
    let code = annotate(&mut engine, "ReaderMode", "ReaderMode", "改一下")
        .origin
        .expect("code origin");

    assert_eq!(quote.kind, SnapshotKind::Quote);
    assert!(quote.markdown.starts_with("> "));
    assert_eq!(code.kind, SnapshotKind::Code);
    assert_eq!(code.lang.as_deref(), Some("ts"));
    assert!(code.markdown.starts_with("```ts"));
    assert_eq!(marked(&code), "ReaderMode");
}

#[test]
fn capture_snapshot_snaps_sentinel_outside_bold_delimiter() {
    let engine = AnnotationEngine::new(DOC);
    let ord = find_block_ordinal(&engine, "不再强制登录");
    let block = &engine.doc().blocks()[ord];
    let at = find_utf16(&block.text, "**不再", 0).expect("find bold");

    let snap = capture_snapshot(
        engine.doc(),
        &[AnnotationRange {
            block_path: block.path.clone(),
            block_name: block.block_name.clone(),
            start: at + 1,
            end: at + 8,
        }],
        CaptureOptions::default(),
    )
    .expect("snapshot");

    assert!(snap.markdown.contains("**不再强制登录**"));
    assert_eq!(
        snap.mark_start as usize,
        find_utf16(&snap.markdown, "**不再", 0).expect("find in md")
    );
}

// ============================================================================
// 二、snapshot.spec.ts：inspect() 现在的样子
// ============================================================================

#[test]
fn inspect_unchanged_annotation_is_located_and_unchanged() {
    let mut engine = AnnotationEngine::new(DOC);
    let ann = annotate(&mut engine, "1. 登录与引导", "1. 登录与引导", "改一下");
    engine.get_mut(&ann.id).expect("exists").archived = true;

    let res = engine.inspect(Some(&[ann.id.as_str()]));
    assert_eq!(res.len(), 1);
    assert_eq!(res[0].inspect_match, InspectMatch::Located);
    let cmp = compare_snapshots(
        ann.origin.as_ref().expect("origin"),
        res[0].inspect_match,
        res[0].snapshot.as_ref(),
    );
    assert_eq!(cmp.status, CompareStatus::Unchanged);
}

#[test]
fn inspect_detects_heading_level_format_text_and_deletion_changes() {
    let mut engine = AnnotationEngine::new(DOC);
    let heading = annotate(&mut engine, "1. 登录与引导", "1. 登录与引导", "改一下");
    let bold = annotate(
        &mut engine,
        "**不再强制登录**",
        "**不再强制登录**",
        "改一下",
    );
    let cell = annotate(
        &mut engine,
        "同步书架与阅读进度",
        "同步书架与阅读进度",
        "改一下",
    );
    let gone = annotate(
        &mut engine,
        "同步失败不阻塞阅读，失败项进入重试队列。",
        "同步失败不阻塞阅读，失败项进入重试队列。",
        "改一下",
    );
    for id in [&heading.id, &bold.id, &cell.id, &gone.id] {
        engine.get_mut(id).expect("exists").archived = true;
    }

    let next = DOC
        .replace("## 1. 登录与引导", "### 1. 登录与引导")
        .replace("**不再强制登录**", "不再强制登录")
        .replace("同步书架与阅读进度", "同步书架、笔记与阅读进度")
        .replace("同步失败不阻塞阅读，失败项进入重试队列。\n", "");
    engine.replace_content(&next);

    let results: HashMap<_, _> = engine
        .inspect(None)
        .into_iter()
        .map(|r| (r.id.clone(), r))
        .collect();

    let h = &results[&heading.id];
    let hc = compare_snapshots(
        heading.origin.as_ref().expect("o"),
        h.inspect_match,
        h.snapshot.as_ref(),
    );
    assert_eq!(h.snapshot.as_ref().expect("s").level, Some(3));
    assert_eq!(hc.status, CompareStatus::Changed);
    assert!(hc.block);
    assert!(!hc.text);

    let b = &results[&bold.id];
    let bc = compare_snapshots(
        bold.origin.as_ref().expect("o"),
        b.inspect_match,
        b.snapshot.as_ref(),
    );
    assert_eq!(b.inspect_match, InspectMatch::Located);
    assert_eq!(bc.status, CompareStatus::Changed);
    assert!(bc.format);
    assert!(!bc.text);

    let c = &results[&cell.id];
    let cc = compare_snapshots(
        cell.origin.as_ref().expect("o"),
        c.inspect_match,
        c.snapshot.as_ref(),
    );
    assert_eq!(c.inspect_match, InspectMatch::Located);
    assert_eq!(cc.status, CompareStatus::Changed);
    assert!(cc.text);
    assert!(
        cc.diff
            .as_ref()
            .expect("diff")
            .iter()
            .any(|seg| seg.op == DiffOp::Insert && seg.text.contains("笔记"))
    );

    let g = &results[&gone.id];
    assert_eq!(g.inspect_match, InspectMatch::Missing);
    assert_eq!(
        compare_snapshots(
            gone.origin.as_ref().expect("o"),
            g.inspect_match,
            g.snapshot.as_ref()
        )
        .status,
        CompareStatus::Deleted
    );
}

#[test]
fn inspect_maps_rewritten_sentence_to_block_instead_of_deleted() {
    let mut engine = AnnotationEngine::new(DOC);
    let ann = annotate(
        &mut engine,
        "失败项进入重试队列",
        "失败项进入重试队列",
        "改一下",
    );
    engine.get_mut(&ann.id).expect("exists").archived = true;

    let next = DOC.replace(
        "同步失败不阻塞阅读，失败项进入重试队列。",
        "上传出错时静默重试，最多三次后提醒。",
    );
    engine.replace_content(&next);

    let res = engine.inspect(Some(&[ann.id.as_str()]));
    assert_eq!(res[0].inspect_match, InspectMatch::Block);
    let block_path = res[0].block_path.as_ref().expect("block_path");
    assert_eq!(
        engine.doc().block_by_path(block_path).expect("block").text,
        "上传出错时静默重试，最多三次后提醒。"
    );
    let snap = res[0].snapshot.as_ref().expect("snap");
    assert_eq!(snap.markdown, "上传出错时静默重试，最多三次后提醒。");
    assert_eq!(snap.mark_start, -1);
    assert_eq!(
        compare_snapshots(
            ann.origin.as_ref().expect("o"),
            res[0].inspect_match,
            Some(snap)
        )
        .status,
        CompareStatus::Rewritten
    );
}

#[test]
fn inspect_treats_rewritten_whole_block_annotation_as_located_with_diff() {
    let mut engine = AnnotationEngine::new(DOC);
    let ann = annotate(
        &mut engine,
        "同步失败不阻塞阅读，失败项进入重试队列。",
        "同步失败不阻塞阅读，失败项进入重试队列。",
        "改一下",
    );
    engine.get_mut(&ann.id).expect("exists").archived = true;

    let next = DOC.replace(
        "同步失败不阻塞阅读，失败项进入重试队列。",
        "上传出错时静默重试，最多三次后提醒。",
    );
    engine.replace_content(&next);

    let res = engine.inspect(Some(&[ann.id.as_str()]));
    let snap = res[0].snapshot.as_ref().expect("snap");
    let cmp = compare_snapshots(
        ann.origin.as_ref().expect("o"),
        res[0].inspect_match,
        Some(snap),
    );
    assert_eq!(res[0].inspect_match, InspectMatch::Located);
    assert_eq!(marked(snap), "上传出错时静默重试，最多三次后提醒。");
    assert_eq!(cmp.status, CompareStatus::Changed);
    assert!(cmp.text);
    assert!(!cmp.diff.expect("diff").is_empty());
}

#[test]
fn inspect_is_read_only_and_never_mutates_archived_anchor() {
    let mut engine = AnnotationEngine::new(DOC);
    let ann = annotate(&mut engine, "后台排队上传", "后台排队上传", "改一下");
    engine.get_mut(&ann.id).expect("exists").archived = true;

    engine.replace_content(&DOC.replace("2. 后台排队上传", "2. 立即后台排队上传"));
    let before = engine.get(&ann.id).expect("exists").clone();

    let res = engine.inspect(Some(&[ann.id.as_str()]));
    assert_eq!(res[0].inspect_match, InspectMatch::Located);
    let range = &res[0].ranges.as_ref().expect("ranges")[0];
    let block = engine
        .doc()
        .block_by_path(&range.block_path)
        .expect("block");
    assert_eq!(
        slice_utf16(&block.text, range.start, range.end),
        "后台排队上传"
    );

    let after = engine.get(&ann.id).expect("exists");
    assert_eq!(after.anchor, before.anchor);
    assert_eq!(after.anchor_state, before.anchor_state);
}

#[test]
fn inspect_skips_global_annotations() {
    let mut engine = AnnotationEngine::new(DOC);
    let g = engine.add_global("整体再精简").expect("global").clone();
    engine.get_mut(&g.id).expect("exists").archived = true;

    assert!(engine.inspect(None).is_empty());
}

#[test]
fn ensure_origins_only_backfills_intact_entries() {
    let mut engine = AnnotationEngine::new(DOC);
    let intact = annotate(&mut engine, "后台排队上传", "后台排队上传", "改一下");
    let edited = annotate(
        &mut engine,
        "本地写入成功即视为完成",
        "本地写入成功即视为完成",
        "改一下",
    );
    engine.get_mut(&intact.id).expect("e").origin = None;
    engine.get_mut(&edited.id).expect("e").origin = None;

    engine.replace_content(&DOC.replace("本地写入成功即视为完成", "本地写入成功就算完成"));
    engine.relocate();

    assert_eq!(
        engine.ensure_origins(&[intact.id.as_str(), edited.id.as_str()]),
        1
    );
    assert_eq!(
        engine
            .get(&intact.id)
            .expect("e")
            .origin
            .as_ref()
            .expect("origin")
            .markdown,
        "2. 后台排队上传"
    );
    assert!(engine.get(&edited.id).expect("e").origin.is_none());
}

#[test]
fn get_export_with_ids_returns_in_document_order() {
    let mut engine = AnnotationEngine::new(DOC);
    let a = annotate(&mut engine, "后台排队上传", "后台排队上传", "改一下");
    let b = annotate(&mut engine, "1. 登录与引导", "1. 登录与引导", "改一下");

    let items = engine.get_export(Some(&[a.id.as_str(), b.id.as_str()]));
    let ids: Vec<&str> = items.iter().map(|i| i.id.as_str()).collect();
    assert_eq!(ids, vec![b.id.as_str(), a.id.as_str()]);
}

// ============================================================================
// 三、snapshot.spec.ts：v2 旧条目反推（legacySnapshot）与 plainOfQuote
// ============================================================================

fn legacy_base(quote: &str, prefix: &str, block_text: &str, block_name: &str) -> Annotation {
    Annotation {
        id: "legacy".to_string(),
        anchor: AnnotationAnchor {
            ranges: vec![AnnotationRange {
                block_path: vec![PathSegment::Index(0), PathSegment::Key("text".to_string())],
                block_name: block_name.to_string(),
                start: 0,
                end: utf16_len(quote).max(1),
            }],
            quote: quote.to_string(),
            prefix: prefix.to_string(),
            suffix: String::new(),
            block_text: block_text.to_string(),
            block_text_tail: None,
            before_block_text: String::new(),
            after_block_text: String::new(),
            block_path: vec![PathSegment::Index(0), PathSegment::Key("text".to_string())],
            heading_path: Vec::new(),
            extra: BTreeMap::new(),
        },
        note: "n".to_string(),
        global: None,
        copied: true,
        round: None,
        sent_quote: None,
        sent_index: None,
        origin: None,
        archived: true,
        archived_at: None,
        anchor_state: AnchorState::Anchored,
        current_text: None,
        content_changed: None,
        created_at: 1,
        updated_at: 1,
        extra: BTreeMap::new(),
    }
}

#[test]
fn legacy_snapshot_locates_paragraph_by_prefix() {
    let ann = legacy_base("加粗", "前面**", "加粗 前面**加粗**", "paragraph.content");
    let snap = legacy_snapshot(&ann).expect("legacy");
    assert_eq!(snap.legacy, Some(true));
    assert_eq!(snap.mark_start as usize, utf16_len("加粗 前面**"));
    assert_eq!(marked(&snap), "加粗");
}

#[test]
fn legacy_snapshot_reconstructs_heading_and_table_cell() {
    let h_ann = legacy_base("键盘操作", "", "### 1.1 键盘操作", "atxheading.content");
    let heading = legacy_snapshot(&h_ann).expect("heading");
    assert_eq!(heading.kind, SnapshotKind::Heading);
    assert_eq!(heading.level, Some(3));
    assert_eq!(marked(&heading), "键盘操作");

    let c_ann = legacy_base("首次启动", "", "首次启动", "table.cell.content");
    let cell = legacy_snapshot(&c_ann).expect("cell");
    assert_eq!(cell.kind, SnapshotKind::Table);
    assert_eq!(cell.markdown, "| 首次启动 |\n| --- |");
    assert_eq!(marked(&cell), "首次启动");
}

#[test]
fn origin_snapshot_of_prefers_real_origin_and_returns_none_for_global() {
    let ann = legacy_base("x", "", "x", "paragraph.content");
    assert_eq!(origin_snapshot_of(&ann).expect("legacy").legacy, Some(true));

    let mut global = legacy_base("", "", "", "paragraph.content");
    global.global = Some(true);
    assert!(origin_snapshot_of(&global).is_none());
}

#[test]
fn legacy_vs_v3_snapshot_compares_block_coarsely() {
    let legacy = legacy_snapshot(&legacy_base(
        "后台排队上传",
        "",
        "后台排队上传",
        "paragraph.content",
    ))
    .expect("legacy");
    let mut engine = AnnotationEngine::new(DOC);
    let ann = annotate(&mut engine, "后台排队上传", "后台排队上传", "改");
    let now =
        capture_snapshot(engine.doc(), &ann.anchor.ranges, CaptureOptions::default()).expect("now");

    assert_eq!(now.kind, SnapshotKind::List);
    let cmp = compare_snapshots(&legacy, InspectMatch::Located, Some(&now));
    assert_eq!(cmp.status, CompareStatus::Unchanged);
    assert!(!cmp.block);
    assert!(!cmp.text);
}

#[test]
fn plain_of_quote_strips_inline_markers_and_heading_hashes() {
    assert_eq!(
        plain_of_quote("## **标题** `x`", SnapshotKind::Heading),
        "标题 x"
    );
    assert_eq!(
        plain_of_quote("`code` 保留", SnapshotKind::Code),
        "`code` 保留"
    );
}

// ============================================================================
// 四、historyLocate.spec.ts：纯数据定位目标与共享索引等价性
// ============================================================================

const LOCATE_DOC: &str = "\
# 星野阅读器

## 1. 登录与引导

本版本把首次启动的引导压缩为三步，**不再强制登录**，用户可以先用本地模式体验完整阅读流程。

- `⌘ K` 打开命令面板
- `Esc` 关闭当前浮层

```ts
const defaultMode = 'scroll'
```

历史里保留当轮的全部批注。当前版本只保留引文与备注。

同步失败不阻塞阅读，失败项进入重试队列。

结尾段落。
";

#[test]
fn reveal_target_covers_range_block_context_near_none_and_global() {
    // 1. range：前面插段后仍定位到段内精确区间，且不改写条目
    let mut engine = AnnotationEngine::new(LOCATE_DOC);
    let ann = annotate(
        &mut engine,
        "失败项进入重试队列",
        "失败项进入重试队列",
        "改",
    );
    engine.get_mut(&ann.id).expect("e").archived = true;
    let edited = LOCATE_DOC
        .replace("结尾段落。", "结尾段落。\n\n补充一段。")
        .replace("# 星野阅读器", "# 星野阅读器\n\n新的导语。");
    engine.replace_content(&edited);
    let before = engine.get(&ann.id).expect("e").anchor.clone();
    let r = engine.reveal_target(&ann.id);
    assert_eq!(r.status, RevealStatus::Range);
    assert_eq!(
        r.inspection.as_ref().expect("i").inspect_match,
        InspectMatch::Located
    );
    assert_eq!(engine.get(&ann.id).expect("e").anchor, before);

    // 2. block：整句改写定位到原段落
    let mut engine = AnnotationEngine::new(LOCATE_DOC);
    let ann = annotate(
        &mut engine,
        "失败项进入重试队列",
        "失败项进入重试队列",
        "改",
    );
    engine.get_mut(&ann.id).expect("e").archived = true;
    engine.replace_content(&LOCATE_DOC.replace(
        "同步失败不阻塞阅读，失败项进入重试队列。",
        "上传出错时静默重试，最多三次后提醒。",
    ));
    let r = engine.reveal_target(&ann.id);
    assert_eq!(r.status, RevealStatus::Block);
    assert!(
        engine
            .doc()
            .block_by_path(r.block_path.as_ref().expect("bp"))
            .expect("b")
            .text
            .contains("上传出错时静默重试")
    );

    // 3. context：这一句被删，定位到原段落
    let mut engine = AnnotationEngine::new(LOCATE_DOC);
    let ann = annotate(
        &mut engine,
        "当前版本只保留引文与备注。",
        "当前版本只保留引文与备注。",
        "改",
    );
    engine.get_mut(&ann.id).expect("e").archived = true;
    engine.replace_content(&LOCATE_DOC.replace("当前版本只保留引文与备注。", ""));
    let r = engine.reveal_target(&ann.id);
    assert_eq!(
        r.inspection.as_ref().expect("i").inspect_match,
        InspectMatch::Missing
    );
    assert_eq!(r.status, RevealStatus::Context);
    assert_eq!(
        engine
            .doc()
            .block_by_path(r.block_path.as_ref().expect("bp"))
            .expect("b")
            .text,
        "历史里保留当轮的全部批注。"
    );

    // 4. near：整段被删，退到原相邻段落
    let mut engine = AnnotationEngine::new(LOCATE_DOC);
    let ann = annotate(
        &mut engine,
        "失败项进入重试队列",
        "失败项进入重试队列",
        "改",
    );
    engine.get_mut(&ann.id).expect("e").archived = true;
    engine.replace_content(&LOCATE_DOC.replace("同步失败不阻塞阅读，失败项进入重试队列。\n\n", ""));
    let r = engine.reveal_target(&ann.id);
    assert_eq!(r.status, RevealStatus::Near);
    assert!(
        engine
            .doc()
            .block_by_path(r.block_path.as_ref().expect("bp"))
            .expect("b")
            .text
            .contains("当前版本只保留引文与备注")
    );

    // 5. none：全文面目全非
    let mut engine = AnnotationEngine::new(LOCATE_DOC);
    let ann = annotate(
        &mut engine,
        "失败项进入重试队列",
        "失败项进入重试队列",
        "改",
    );
    engine.get_mut(&ann.id).expect("e").archived = true;
    engine.replace_content("# 全新的文档\n\n完全不同的内容。\n");
    assert_eq!(engine.reveal_target(&ann.id).status, RevealStatus::None);

    // 6. global 与不存在 id
    let g = engine.add_global("整体再精简").expect("g").clone();
    assert_eq!(engine.reveal_target(&g.id).status, RevealStatus::Global);
    assert_eq!(
        engine.reveal_target("no-such-id").status,
        RevealStatus::None
    );

    // 7. 代码块里的标注 & v2 旧条目同样可定位
    let mut engine = AnnotationEngine::new(LOCATE_DOC);
    let code_ann = annotate(&mut engine, "defaultMode", "defaultMode", "改");
    let v2_ann = annotate(&mut engine, "打开命令面板", "打开命令面板", "改");
    engine.get_mut(&code_ann.id).expect("e").archived = true;
    engine.get_mut(&v2_ann.id).expect("e").archived = true;
    engine.get_mut(&v2_ann.id).expect("e").origin = None;
    assert_eq!(
        engine.reveal_target(&code_ann.id).status,
        RevealStatus::Range
    );
    assert_eq!(engine.reveal_target(&v2_ann.id).status, RevealStatus::Range);
}

#[test]
fn inspect_rejects_empty_bridged_range_at_paragraph_end() {
    let mut engine =
        AnnotationEngine::new("开头的句子。中间要标注的句子。结尾的句子。\n\n下一段。\n");
    let ann = annotate(&mut engine, "结尾的句子。", "结尾的句子。", "改");
    engine.get_mut(&ann.id).expect("e").archived = true;

    engine.replace_content("开头的句子。中间要标注的句子。\n\n下一段。\n");
    let res = engine.inspect(Some(&[ann.id.as_str()]));
    assert_ne!(res[0].inspect_match, InspectMatch::Located);
}

#[test]
fn doc_index_matches_unindexed_relocate_and_replacement_across_240_paragraphs() {
    let pool: Vec<char> =
        "天地玄黄宇宙洪荒日月盈昃辰宿列张寒来暑往秋收冬藏闰余成岁律吕调阳云腾致雨露结为霜金生丽水玉出昆冈剑号巨阙珠称夜光"
            .chars()
            .collect();
    let mut seed: u64 = 7;
    let mut next_rand = || -> usize {
        seed = (seed * 9301 + 49297) % 233280;
        ((seed as f64 / 233280.0) * (pool.len() as f64)) as usize
    };
    let mut sentence = |n: usize| -> String { (0..n).map(|_| pool[next_rand()]).collect() };

    let paragraphs: Vec<String> = (0..240)
        .map(|i| format!("{}，{}。第{}段。", sentence(18), sentence(14), i))
        .collect();
    let initial_md = format!("{}\n", paragraphs.join("\n\n"));

    let mut engine = AnnotationEngine::new(&initial_md);
    let mut items = Vec::new();
    for idx in [10usize, 20, 30, 40, 50, 60] {
        let q = slice_utf16(&paragraphs[idx], 2, 24).to_string();
        let ann = annotate(&mut engine, &q, &q, "改");
        engine.get_mut(&ann.id).expect("e").archived = true;
        items.push(ann);
    }

    let mut edited = paragraphs;
    let p30 = &edited[30];
    edited[30] = format!(
        "{}{}",
        slice_utf16(p30, 0, 8),
        slice_utf16(p30, 10, utf16_len(p30))
    ); // 改两字 → 模糊
    edited[40] = format!("{}。", sentence(30)); // 整段改写
    edited.remove(50); // 删掉
    edited.insert(3, "插入的一段新内容。".to_string()); // 其余下移
    engine.replace_content(&format!("{}\n", edited.join("\n\n")));

    let index = DocIndex::new(engine.doc());
    for item in &items {
        let mut plain = item.clone();
        let mut shared = item.clone();
        relocate_annotation(&mut plain, engine.doc(), None);
        relocate_annotation(&mut shared, engine.doc(), Some(&index));
        assert_eq!(shared.anchor.ranges, plain.anchor.ranges);
        assert_eq!(shared.anchor_state, plain.anchor_state);
        assert_eq!(
            find_replacement_block(engine.doc(), item, Some(&index)),
            find_replacement_block(engine.doc(), item, None)
        );
    }

    let results: HashMap<_, _> = engine
        .inspect(None)
        .into_iter()
        .map(|r| (r.id.clone(), r))
        .collect();
    assert_eq!(results[&items[0].id].inspect_match, InspectMatch::Located);
    assert_eq!(results[&items[2].id].inspect_match, InspectMatch::Located);
    assert_ne!(results[&items[4].id].inspect_match, InspectMatch::Located);
}

// ============================================================================
// 五、historyScenario.spec.ts：12 条标注完整验收场景
// ============================================================================

const SAMPLE: &str = "\
# 星野阅读器 · 交互评审稿

## 1. 登录与引导

本版本把首次启动的引导压缩为三步，**不再强制登录**，用户可以先用本地模式体验完整阅读流程。引导只在首次启动出现，之后从「设置 → 通用」重新打开。

> 设计取舍：引导可跳过，但跳过入口放在步骤二之后，避免用户在还没理解产品价值时直接离开。

### 1.1 键盘操作

- `⌘ K` 打开命令面板
- `⌘ /` 查看快捷键
- `Esc` 关闭当前浮层

### 1.2 状态对照

| 状态 | 触发条件 | 期望表现 |
| --- | --- | --- |
| 未登录 | 首次启动 | 显示本地模式入口 |
| 已登录 | 完成授权 | 同步书架与阅读进度 |

## 2. 阅读界面

正文区域采用单栏排版，行宽 68 个字符。**页边批注**在宽屏下默认展开，窄屏收起为图标；图标上显示未读批注数量。

```ts
type ReaderMode = 'scroll' | 'page'

const defaultMode: ReaderMode = 'scroll'
```

> 批注与划线共用同一套锚点；删除原文后，批注进入历史并标记失效。

### 2.1 批注历史

每一轮批注在复制给外部工具后归档。历史里保留当轮的全部批注，允许恢复单条，也允许整组删除。当前版本只保留引文与备注，不记录批注发起时的排版样式。

## 3. 数据与同步

同步采用增量队列，冲突时以本地最后修改时间为准。**同步失败不阻塞阅读**，失败项进入重试队列，最多重试三次。

1. 本地写入成功即视为完成
2. 后台排队上传
3. 连续失败后提示用户手动重试
";

#[test]
fn history_scenario_12_annotations_full_acceptance() {
    let mut engine = AnnotationEngine::new(SAMPLE);
    let h2 = annotate(&mut engine, "1. 登录与引导", "1. 登录与引导", "改：h2");
    let bold = annotate(
        &mut engine,
        "**不再强制登录**",
        "**不再强制登录**",
        "改：bold",
    );
    let quote = annotate(&mut engine, "引导可跳过", "引导可跳过", "改：quote");
    let h3 = annotate(&mut engine, "1.1 键盘操作", "1.1 键盘操作", "改：h3");
    let inline_code = annotate(&mut engine, "`⌘ K`", "`⌘ K`", "改：inlineCode");
    let esc = annotate(&mut engine, "关闭当前浮层", "关闭当前浮层", "改：esc");
    let cell = annotate(
        &mut engine,
        "显示本地模式入口",
        "显示本地模式入口",
        "改：cell",
    );
    let cell_head = annotate(&mut engine, "期望表现", "期望表现", "改：cellHead");
    let code = annotate(&mut engine, "defaultMode", "defaultMode", "改：code");
    let margin = annotate(&mut engine, "**页边批注**", "**页边批注**", "改：margin");
    let history = annotate(
        &mut engine,
        "不记录批注发起时的排版样式",
        "不记录批注发起时的排版样式",
        "改：history",
    );
    let retry = annotate(
        &mut engine,
        "连续失败后提示用户手动重试",
        "连续失败后提示用户手动重试",
        "改：retry",
    );

    let all = [
        &h2,
        &bold,
        &quote,
        &h3,
        &inline_code,
        &esc,
        &cell,
        &cell_head,
        &code,
        &margin,
        &history,
        &retry,
    ];
    for item in all {
        assert!(item.origin.is_some());
        engine.get_mut(&item.id).expect("e").archived = true;
    }

    let edited = SAMPLE
        .replace("## 1. 登录与引导", "### 1. 登录与引导")
        .replace("**不再强制登录**", "不再强制登录")
        .replace("`Esc` 关闭当前浮层", "`Esc` 关闭所有浮层")
        .replace("显示本地模式入口", "显示本地模式与登录入口")
        .replace(
            "const defaultMode: ReaderMode = 'scroll'",
            "const defaultMode: ReaderMode = 'page'",
        )
        .replace("**页边批注**", "`页边批注`")
        .replace("当前版本只保留引文与备注，不记录批注发起时的排版样式。", "")
        .replace("3. 连续失败后提示用户手动重试\n", "");
    engine.replace_content(&edited);

    let results: HashMap<_, _> = engine
        .inspect(None)
        .into_iter()
        .map(|r| (r.id.clone(), r))
        .collect();
    assert_eq!(results.len(), 12);

    let cmp_of = |item: &Annotation| {
        let r = &results[&item.id];
        compare_snapshots(
            item.origin.as_ref().expect("origin"),
            r.inspect_match,
            r.snapshot.as_ref(),
        )
    };

    let h2_c = cmp_of(&h2);
    assert_eq!(h2_c.status, CompareStatus::Changed);
    assert!(h2_c.block && !h2_c.text);
    assert_eq!(results[&h2.id].snapshot.as_ref().expect("s").level, Some(3));

    let bold_c = cmp_of(&bold);
    assert_eq!(bold_c.status, CompareStatus::Changed);
    assert!(bold_c.format && !bold_c.text);

    assert_eq!(cmp_of(&quote).status, CompareStatus::Unchanged);
    assert_eq!(cmp_of(&h3).status, CompareStatus::Unchanged);
    assert_eq!(cmp_of(&inline_code).status, CompareStatus::Unchanged);
    assert_eq!(cmp_of(&cell_head).status, CompareStatus::Unchanged);

    // 短引文改两个字：靠前后文夹出精确区间与逐字差异
    let esc_c = cmp_of(&esc);
    assert_eq!(esc_c.status, CompareStatus::Changed);
    assert!(esc_c.text);
    assert_eq!(
        results[&esc.id].snapshot.as_ref().expect("s").text,
        "关闭所有浮层"
    );
    assert_eq!(
        esc_c.diff,
        Some(vec![
            DiffSegment {
                op: DiffOp::Equal,
                text: "关闭".to_string()
            },
            DiffSegment {
                op: DiffOp::Delete,
                text: "当前".to_string()
            },
            DiffSegment {
                op: DiffOp::Insert,
                text: "所有".to_string()
            },
            DiffSegment {
                op: DiffOp::Equal,
                text: "浮层".to_string()
            },
        ])
    );

    // 整格标注被改长：精修为整格
    let cell_c = cmp_of(&cell);
    assert_eq!(cell_c.status, CompareStatus::Changed);
    assert!(cell_c.text);
    assert_eq!(
        results[&cell.id].snapshot.as_ref().expect("s").kind,
        SnapshotKind::Table
    );
    assert_eq!(
        results[&cell.id].snapshot.as_ref().expect("s").text,
        "显示本地模式与登录入口"
    );
    assert_eq!(
        cell_c.diff,
        Some(vec![
            DiffSegment {
                op: DiffOp::Equal,
                text: "显示本地模式".to_string()
            },
            DiffSegment {
                op: DiffOp::Insert,
                text: "与登录".to_string()
            },
            DiffSegment {
                op: DiffOp::Equal,
                text: "入口".to_string()
            },
        ])
    );

    // 代码块仅周围上下文改动：unchanged + context = true
    let code_c = cmp_of(&code);
    assert_eq!(code_c.status, CompareStatus::Unchanged);
    assert!(code_c.context);

    // 加粗 → 行内代码：format = true
    let margin_c = cmp_of(&margin);
    assert_eq!(margin_c.status, CompareStatus::Changed);
    assert!(margin_c.format);

    // 段落还在、该句被删：deleted + 带回所在段落语境
    assert_eq!(cmp_of(&history).status, CompareStatus::Deleted);
    let history_now = &results[&history.id];
    assert_eq!(history_now.inspect_match, InspectMatch::Missing);
    let history_snap = history_now.snapshot.as_ref().expect("context snap");
    assert!(history_snap.markdown.contains("也允许整组删除。"));
    assert_eq!(history_snap.mark_start, -1);

    // 列表项整条删除：deleted
    assert_eq!(cmp_of(&retry).status, CompareStatus::Deleted);
}

// ============================================================================
// 六、补充边界：任务列表勾选态变化、重复文本只读检视、长文本开窗、1.x JSON 端到端
// ============================================================================

#[test]
fn task_list_snapshot_tracks_checked_state_changes() {
    let md = "- [ ] 完成数据层\n- [x] 补齐测试\n";
    let mut engine = AnnotationEngine::new(md);
    let ann = annotate(&mut engine, "完成数据层", "完成数据层", "进度");
    let origin = ann.origin.as_ref().expect("origin");
    assert_eq!(origin.kind, SnapshotKind::Task);
    assert_eq!(origin.checked, Some(false));
    assert_eq!(origin.markdown, "- [ ] 完成数据层");

    engine.get_mut(&ann.id).expect("e").archived = true;
    engine.replace_content("- [x] 完成数据层\n- [x] 补齐测试\n");

    let res = engine.inspect(Some(&[ann.id.as_str()]));
    let now = res[0].snapshot.as_ref().expect("now");
    assert_eq!(now.kind, SnapshotKind::Task);
    assert_eq!(now.checked, Some(true));

    let cmp = compare_snapshots(origin, res[0].inspect_match, Some(now));
    assert_eq!(cmp.status, CompareStatus::Changed);
    assert!(cmp.block && !cmp.text);
}

#[test]
fn inspect_duplicate_text_never_rewrites_archived_ranges() {
    let doc = "重复出现的一句话。\n\n中间一段。\n\n重复出现的一句话。\n\n结尾段。\n";
    let mut engine = AnnotationEngine::new(doc);
    // 选第二处「重复出现的一句话。」
    let second = engine
        .doc()
        .blocks()
        .iter()
        .rev()
        .find(|b| b.text == "重复出现的一句话。")
        .expect("second block")
        .clone();
    let snap = SelectionSnapshot::new(
        second.path.clone(),
        0,
        second.path.clone(),
        utf16_len(&second.text),
    );
    let ann = engine.add_from_selection(&snap, "改").expect("add").clone();
    engine.get_mut(&ann.id).expect("e").archived = true;
    let before_ranges = engine.get(&ann.id).expect("e").anchor.ranges.clone();

    engine.replace_content("重复出现的一句话。\n\n中间一段。\n\n结尾段。\n");
    let _ = engine.inspect(Some(&[ann.id.as_str()]));

    assert_eq!(engine.get(&ann.id).expect("e").anchor.ranges, before_ranges);
}

#[test]
fn long_paragraph_and_code_block_are_windowed_around_annotation() {
    let long_para = format!("{}目标片段{}", "甲".repeat(800), "乙".repeat(800));
    let mut engine = AnnotationEngine::new(&format!("{long_para}\n"));
    let ann = annotate(&mut engine, "目标片段", "目标片段", "长段开窗");
    let origin = ann.origin.as_ref().expect("origin");
    assert!(origin.markdown.starts_with('…'));
    assert!(origin.markdown.ends_with('…'));
    assert_eq!(marked(origin), "目标片段");
    assert!(utf16_len(&origin.markdown) < 1000);

    let code_lines: Vec<String> = (0..40)
        .map(|i| format!("let line_{i} = {};", "x".repeat(40)))
        .collect();
    let long_code = format!("```rust\n{}\n```\n", code_lines.join("\n"));
    let mut engine_code = AnnotationEngine::new(&long_code);
    let cann = annotate(&mut engine_code, "line_20", "line_20", "长代码开窗");
    let corigin = cann.origin.as_ref().expect("code origin");
    assert_eq!(corigin.kind, SnapshotKind::Code);
    assert_eq!(marked(corigin), "line_20");
    assert!(corigin.markdown.contains('…'));
}

#[test]
fn end_to_end_load_1x_json_relocate_on_edited_markdown_and_save_back() {
    use momark_annotations::{AnnotationSavePayload, AnnotationStore};
    use std::fs;

    let tmp = std::env::temp_dir().join(format!("momark-e2e-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let store = AnnotationStore::new(&tmp).expect("store");
    let doc_path = "/Users/demo/e2e.md";
    let file = store.file_for_path(doc_path).expect("file");

    // 模拟 1.x 写出的标注文件
    let legacy_json = r###"{
        "version": 2,
        "pathname": "/Users/demo/e2e.md",
        "round": 1,
        "annotations": [
            {
                "id": "e2e-1",
                "anchor": {
                    "ranges": [{ "blockPath": [1, "text"], "blockName": "paragraph.content", "start": 0, "end": 13 }],
                    "quote": "用户可以在任意页面切换角色",
                    "prefix": "",
                    "suffix": "，系统根据当前角色实时刷新权限。",
                    "blockText": "用户可以在任意页面切换角色，系统根据当前角色实时刷新权限。",
                    "beforeBlockText": "# 第一章",
                    "afterBlockText": "结尾。",
                    "blockPath": [1, "text"],
                    "headingPath": ["第一章"]
                },
                "note": "确认权限范围",
                "copied": true,
                "round": 1,
                "sentQuote": "用户可以在任意页面切换角色",
                "archived": false,
                "anchorState": "anchored",
                "createdAt": 1000,
                "updatedAt": 1000
            }
        ]
    }"###;
    fs::write(&file, legacy_json).expect("write");

    // 读入并用修改后的 Markdown 重定位
    let loaded = store.load(doc_path);
    let edited_md = "# 第一章\n\n新增的一段导语。\n\n用户可以在任意页面切换身份，系统根据当前角色实时刷新权限。\n\n结尾。\n";
    let mut engine = AnnotationEngine::new(edited_md);
    engine.set_annotations(loaded.annotations);

    let ann = engine.get("e2e-1").expect("exists");
    assert_eq!(ann.anchor_state, AnchorState::Relocated);
    assert_eq!(ann.content_changed, Some(true));
    assert!(
        ann.current_text
            .as_deref()
            .expect("current")
            .contains("用户可以在任意页面切换")
    );

    // 落盘写回 v3 JSON 并验证 1.x 字段兼容
    store
        .save(&AnnotationSavePayload {
            pathname: doc_path.to_string(),
            round: loaded.round,
            doc_hash: None,
            annotations: engine.raw_annotations().to_vec(),
        })
        .expect("save");

    let reloaded = store.load(doc_path);
    assert_eq!(reloaded.version, 3);
    assert_eq!(reloaded.annotations[0].anchor_state, AnchorState::Relocated);
    assert_eq!(reloaded.annotations[0].content_changed, Some(true));
    // 原始引文快照保持不变
    assert_eq!(
        reloaded.annotations[0].anchor.quote,
        "用户可以在任意页面切换角色"
    );

    let _ = fs::remove_dir_all(&tmp);
}
