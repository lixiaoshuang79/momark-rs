//! 移植自墨记 1.x `packages/desktop/test/unit/annotation/annotationStore.spec.ts`
//! 并补充 1.x 真实格式 JSON（v2 / v3 / 未来更高版本 / 脏辅助字段）往返测试。

use momark_annotations::{
    ANNOTATION_FILE_VERSION, AnchorState, Annotation, AnnotationAnchor, AnnotationRange,
    AnnotationSavePayload, AnnotationStore, MAX_HISTORY_ENTRIES, MAX_HISTORY_ROUNDS, PathSegment,
    SnapshotKind, TableCellCoord, doc_key, merge_annotations, merge_union,
    migrate_annotation_document, prune_annotations,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

const DOC: &str = "/tmp/docs/PRD.md";

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new() -> Self {
        let seq = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let path = std::env::temp_dir().join(format!("momark-ann-test-{pid}-{seq}"));
        fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn make_anchor(quote: &str) -> AnnotationAnchor {
    AnnotationAnchor {
        ranges: vec![AnnotationRange {
            block_path: vec![PathSegment::Index(0)],
            block_name: "paragraph.content".to_string(),
            start: 0,
            end: quote.encode_utf16().count(),
        }],
        quote: quote.to_string(),
        prefix: String::new(),
        suffix: String::new(),
        block_text: quote.to_string(),
        block_text_tail: None,
        before_block_text: String::new(),
        after_block_text: String::new(),
        block_path: vec![PathSegment::Index(0)],
        heading_path: vec!["第一章".to_string()],
        extra: BTreeMap::new(),
    }
}

fn make_annotation(id: &str) -> Annotation {
    Annotation {
        id: id.to_string(),
        anchor: make_anchor("原文"),
        note: "备注".to_string(),
        global: None,
        copied: false,
        round: None,
        sent_quote: None,
        sent_index: None,
        origin: None,
        archived: false,
        archived_at: None,
        anchor_state: AnchorState::Anchored,
        current_text: None,
        content_changed: None,
        created_at: 1,
        updated_at: 1,
        extra: BTreeMap::new(),
    }
}

fn list_dir_names(dir: &TempDir) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(&dir.path)
        .expect("read dir")
        .map(|entry| {
            entry
                .expect("entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    names
}

// ── 1. key 与文件布局 ──

#[test]
fn file_name_is_sha1_of_absolute_path() {
    let dir = TempDir::new();
    let store = AnnotationStore::new(&dir.path).expect("init store");
    let key = doc_key(DOC).expect("key");

    // 与系统 shasum -a 1 / Node crypto.createHash('sha1') 严格一致
    assert_eq!(key, "75f829b85919c42992353c04901bb7de26bd5925");
    assert_eq!(key.len(), 40);
    assert!(
        key.chars()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
    );
    assert_eq!(
        store.file_for_path(DOC),
        Some(dir.path.join(format!("{key}.json")))
    );
}

#[test]
fn empty_path_has_no_key_and_never_writes_to_disk() {
    let dir = TempDir::new();
    let store = AnnotationStore::new(&dir.path).expect("init store");

    assert_eq!(store.file_for_path(""), None);
    assert_eq!(store.file_for_path("   "), None);
    store
        .save(&AnnotationSavePayload {
            pathname: String::new(),
            round: 1,
            doc_hash: None,
            annotations: vec![make_annotation("a1")],
        })
        .expect("save empty path is no-op");
    assert!(list_dir_names(&dir).is_empty());
}

// ── 2. 读写往返 ──

#[test]
fn load_missing_file_returns_empty_v3_document() {
    let dir = TempDir::new();
    let store = AnnotationStore::new(&dir.path).expect("init store");
    let doc = store.load(DOC);

    assert_eq!(doc.version, ANNOTATION_FILE_VERSION);
    assert_eq!(doc.pathname, DOC);
    assert_eq!(doc.round, 0);
    assert!(doc.annotations.is_empty());
}

#[test]
fn save_and_load_roundtrip_preserves_entries_and_round() {
    let dir = TempDir::new();
    let store = AnnotationStore::new(&dir.path).expect("init store");
    let mut a2 = make_annotation("a2");
    a2.copied = true;
    a2.round = Some(1);

    store
        .save(&AnnotationSavePayload {
            pathname: DOC.to_string(),
            round: 3,
            doc_hash: Some("abc".to_string()),
            annotations: vec![make_annotation("a1"), a2],
        })
        .expect("save");

    let loaded = store.load(DOC);
    assert_eq!(loaded.version, 3);
    assert_eq!(loaded.round, 3);
    assert_eq!(loaded.doc_hash.as_deref(), Some("abc"));
    let ids: Vec<&str> = loaded.annotations.iter().map(|a| a.id.as_str()).collect();
    assert_eq!(ids, vec!["a1", "a2"]);
    assert!(loaded.updated_at.is_some());

    let raw: Value = serde_json::from_str(
        &fs::read_to_string(store.file_for_path(DOC).expect("path")).expect("read"),
    )
    .expect("json");
    assert_eq!(raw["pathname"], DOC);
    assert_eq!(raw["version"], 3);
}

#[test]
fn corrupt_or_empty_file_degrades_to_empty_document() {
    let dir = TempDir::new();
    let store = AnnotationStore::new(&dir.path).expect("init store");
    let file = store.file_for_path(DOC).expect("file");

    fs::write(&file, "   ").expect("write blank");
    assert!(store.load(DOC).annotations.is_empty());

    fs::write(&file, "{ not json").expect("write invalid json");
    assert!(store.load(DOC).annotations.is_empty());

    fs::write(&file, r#"{"version":3,"annotations":"not-an-array"}"#).expect("write bad shape");
    assert!(store.load(DOC).annotations.is_empty());
}

// ── 3. 条目级合并 ──

#[test]
fn merge_annotations_prefers_incoming_and_does_not_resurrect_deleted() {
    let mut old = make_annotation("a1");
    old.note = "磁盘旧备注".to_string();
    let gone = make_annotation("gone");

    let mut next = make_annotation("a1");
    next.note = "新备注".to_string();

    let merged = merge_annotations(&[old, gone], &[next]);
    assert_eq!(merged.len(), 1);
    assert_eq!(merged[0].id, "a1");
    assert_eq!(merged[0].note, "新备注");
}

#[test]
fn merge_annotations_preserves_disk_optional_fields_missing_in_incoming() {
    let mut on_disk = make_annotation("a1");
    on_disk.archived = true;
    on_disk.archived_at = Some(1234);
    on_disk.current_text = Some("命中文本".to_string());

    let mut incoming = make_annotation("a1");
    incoming.note = "只改了备注".to_string();
    incoming.archived_at = None;
    incoming.current_text = None;

    let merged = merge_annotations(&[on_disk], &[incoming]);
    assert_eq!(merged[0].archived_at, Some(1234));
    assert_eq!(merged[0].current_text.as_deref(), Some("命中文本"));
    assert_eq!(merged[0].note, "只改了备注");
}

#[test]
fn merge_annotations_accepts_fresh_entries() {
    let merged = merge_annotations(&[], &[make_annotation("fresh")]);
    assert_eq!(merged.len(), 1);
    assert_eq!(merged[0].id, "fresh");
}

// ── 4. 迁移用并集合并 ──

#[test]
fn merge_union_keeps_target_first_and_appends_source() {
    let mut src = make_annotation("src");
    src.note = "被移入".to_string();
    let mut dst = make_annotation("dst");
    dst.note = "目标原有".to_string();

    let merged = merge_union(&[src], &[dst]);
    let ids: Vec<&str> = merged.iter().map(|a| a.id.as_str()).collect();
    let notes: Vec<&str> = merged.iter().map(|a| a.note.as_str()).collect();
    assert_eq!(ids, vec!["dst", "src"]);
    assert_eq!(notes, vec!["目标原有", "被移入"]);
}

#[test]
fn merge_union_resolves_same_id_by_newer_updated_at() {
    let mut src_newer = make_annotation("a1");
    src_newer.note = "源较新".to_string();
    src_newer.updated_at = 20;
    let mut dst_older = make_annotation("a1");
    dst_older.note = "目标较旧".to_string();
    dst_older.updated_at = 10;

    let res1 = merge_union(&[src_newer], &[dst_older]);
    assert_eq!(res1.len(), 1);
    assert_eq!(res1[0].note, "源较新");

    let mut src_older = make_annotation("a1");
    src_older.note = "源较旧".to_string();
    src_older.updated_at = 10;
    let mut dst_newer = make_annotation("a1");
    dst_newer.note = "目标较新".to_string();
    dst_newer.updated_at = 20;

    let res2 = merge_union(&[src_older], &[dst_newer]);
    assert_eq!(res2.len(), 1);
    assert_eq!(res2[0].note, "目标较新");
}

// ── 5. 历史容量修剪 ──

#[test]
fn prune_annotations_drops_oldest_rounds_and_keeps_live() {
    let live = make_annotation("live");
    let mut all = vec![live];
    for r in 0u32..4 {
        let mut h = make_annotation(&format!("h{r}"));
        h.archived = true;
        h.round = Some(r);
        h.archived_at = Some(u64::from(r));
        all.push(h);
    }

    let kept = prune_annotations(&all, 2, MAX_HISTORY_ENTRIES);
    let ids: Vec<&str> = kept.iter().map(|a| a.id.as_str()).collect();
    assert_eq!(ids, vec!["live", "h2", "h3"]);
}

#[test]
fn prune_annotations_drops_oldest_archived_at_beyond_max_entries() {
    let mut all = vec![make_annotation("live")];
    for at in [10u64, 30, 20] {
        let mut h = make_annotation(&format!("at{at}"));
        h.archived = true;
        h.round = Some(1);
        h.archived_at = Some(at);
        all.push(h);
    }

    let kept = prune_annotations(&all, MAX_HISTORY_ROUNDS, 2);
    let ids: Vec<&str> = kept.iter().map(|a| a.id.as_str()).collect();
    assert_eq!(ids, vec!["live", "at30", "at20"]);
}

#[test]
fn prune_annotations_returns_unchanged_when_no_archived() {
    let list = vec![make_annotation("a"), make_annotation("b")];
    assert_eq!(
        prune_annotations(&list, MAX_HISTORY_ROUNDS, MAX_HISTORY_ENTRIES).len(),
        2
    );
}

// ── 6. 改名迁移 ──

#[test]
fn migrate_path_moves_file_and_rewrites_pathname() {
    let dir = TempDir::new();
    let store = AnnotationStore::new(&dir.path).expect("init");
    let to = "/tmp/docs/PRD-renamed.md";

    store
        .save(&AnnotationSavePayload {
            pathname: DOC.to_string(),
            round: 2,
            doc_hash: None,
            annotations: vec![make_annotation("a1")],
        })
        .expect("save");
    store.migrate_path(DOC, to).expect("migrate");

    assert!(store.load(DOC).annotations.is_empty());
    let moved = store.load(to);
    assert_eq!(moved.pathname, to);
    assert_eq!(moved.round, 2);
    assert_eq!(moved.annotations.len(), 1);
    assert_eq!(moved.annotations[0].id, "a1");
    assert_eq!(
        list_dir_names(&dir),
        vec![format!("{}.json", doc_key(to).expect("key"))]
    );
}

#[test]
fn migrate_path_is_idempotent_when_missing_or_same() {
    let dir = TempDir::new();
    let store = AnnotationStore::new(&dir.path).expect("init");
    store
        .migrate_path("/tmp/none.md", "/tmp/other.md")
        .expect("missing ok");
    store.migrate_path(DOC, DOC).expect("same ok");
}

#[test]
fn migrate_path_followed_by_save_merges_against_new_key() {
    let dir = TempDir::new();
    let store = AnnotationStore::new(&dir.path).expect("init");
    let to = "/tmp/docs/PRD-2.md";

    let mut old = make_annotation("a1");
    old.note = "旧".to_string();
    store
        .save(&AnnotationSavePayload {
            pathname: DOC.to_string(),
            round: 1,
            doc_hash: None,
            annotations: vec![old],
        })
        .expect("save old");

    store.migrate_path(DOC, to).expect("migrate");

    let mut next = make_annotation("a1");
    next.note = "新".to_string();
    store
        .save(&AnnotationSavePayload {
            pathname: to.to_string(),
            round: 2,
            doc_hash: None,
            annotations: vec![next],
        })
        .expect("save new");

    assert_eq!(store.load(to).annotations[0].note, "新");
}

#[test]
fn migrate_path_unions_with_existing_target_and_takes_max_round() {
    let dir = TempDir::new();
    let store = AnnotationStore::new(&dir.path).expect("init");
    let to = "/tmp/docs/PRD-existing.md";

    let mut src = make_annotation("src");
    src.note = "被移入".to_string();
    let mut dst = make_annotation("dst");
    dst.note = "目标原有".to_string();

    store
        .save(&AnnotationSavePayload {
            pathname: DOC.to_string(),
            round: 2,
            doc_hash: None,
            annotations: vec![src],
        })
        .expect("save src");
    store
        .save(&AnnotationSavePayload {
            pathname: to.to_string(),
            round: 5,
            doc_hash: None,
            annotations: vec![dst],
        })
        .expect("save dst");

    store.migrate_path(DOC, to).expect("migrate");

    let moved = store.load(to);
    assert_eq!(moved.pathname, to);
    assert_eq!(moved.round, 5);
    let ids: Vec<&str> = moved.annotations.iter().map(|a| a.id.as_str()).collect();
    let notes: Vec<&str> = moved.annotations.iter().map(|a| a.note.as_str()).collect();
    assert_eq!(ids, vec!["dst", "src"]);
    assert_eq!(notes, vec!["目标原有", "被移入"]);
    assert_eq!(
        list_dir_names(&dir),
        vec![format!("{}.json", doc_key(to).expect("key"))]
    );
    assert!(store.load(DOC).annotations.is_empty());

    // 模拟渲染层拿回并集后再落盘，目标条目依然健在
    store
        .save(&AnnotationSavePayload {
            pathname: to.to_string(),
            round: moved.round,
            doc_hash: moved.doc_hash,
            annotations: moved.annotations,
        })
        .expect("resave merged");
    let after = store.load(to);
    let ids2: Vec<&str> = after.annotations.iter().map(|a| a.id.as_str()).collect();
    assert_eq!(ids2, vec!["dst", "src"]);
}

// ── 7. 墨记 1.x 真实格式 JSON 往返与跨版本兼容测试 ──

#[test]
fn roundtrip_v2_json_from_momark_1x_upgrades_cleanly_without_losing_fields() {
    // 按 1.x 1.7.2 (version: 2) 格式构造的真实落盘 JSON 样本
    let v2_json = r###"{
        "version": 2,
        "pathname": "/Users/demo/notes/PRD.md",
        "docHash": "deadbeef1234",
        "round": 2,
        "updatedAt": 1727400000000,
        "annotations": [
            {
                "id": "muya-v2-001",
                "anchor": {
                    "ranges": [
                        {
                            "blockPath": [2, "text"],
                            "blockName": "paragraph.content",
                            "start": 18,
                            "end": 28
                        }
                    ],
                    "quote": "**不再强制登录**",
                    "prefix": "本版本把首次启动的引导压缩为三步，",
                    "suffix": "，用户可以先用本地模式体验完整阅读流程。",
                    "blockText": "本版本把首次启动的引导压缩为三步，**不再强制登录**，用户可以先用本地模式体验完整阅读流程。",
                    "beforeBlockText": "## 1. 登录与引导",
                    "afterBlockText": "设计取舍：引导可跳过",
                    "blockPath": [2, "text"],
                    "headingPath": ["星野阅读器", "1. 登录与引导"]
                },
                "note": "这里再确认一下游客态权限",
                "copied": true,
                "round": 1,
                "sentQuote": "**不再强制登录**",
                "archived": true,
                "archivedAt": 1727399900000,
                "anchorState": "anchored",
                "currentText": "**不再强制登录**",
                "contentChanged": false,
                "createdAt": 1727390000000,
                "updatedAt": 1727399900000
            }
        ]
    }"###;

    let dir = TempDir::new();
    let store = AnnotationStore::new(&dir.path).expect("init");
    let doc_path = "/Users/demo/notes/PRD.md";
    let file = store.file_for_path(doc_path).expect("file");
    fs::write(&file, v2_json).expect("write v2");

    // 读入并自动升级到 v3
    let loaded = store.load(doc_path);
    assert_eq!(loaded.version, 3);
    assert_eq!(loaded.round, 2);
    assert_eq!(loaded.doc_hash.as_deref(), Some("deadbeef1234"));
    assert_eq!(loaded.annotations.len(), 1);
    let ann = &loaded.annotations[0];
    assert_eq!(ann.id, "muya-v2-001");
    assert_eq!(ann.anchor.quote, "**不再强制登录**");
    assert_eq!(
        ann.anchor.block_path,
        vec![PathSegment::Index(2), PathSegment::Key("text".to_string())]
    );
    assert_eq!(ann.anchor.heading_path, vec!["星野阅读器", "1. 登录与引导"]);
    assert_eq!(ann.origin, None);
    assert_eq!(ann.sent_index, None);

    // 写回盘再读出，全部字段语义一致
    store
        .save(&AnnotationSavePayload {
            pathname: doc_path.to_string(),
            round: loaded.round,
            doc_hash: loaded.doc_hash.clone(),
            annotations: loaded.annotations.clone(),
        })
        .expect("resave");

    let reloaded = store.load(doc_path);
    assert_eq!(reloaded.version, 3);
    assert_eq!(reloaded.annotations, loaded.annotations);

    // 验证写出的 JSON 键名完全符合 1.x camelCase 契约
    let raw: Value = serde_json::from_str(&fs::read_to_string(&file).expect("read")).expect("json");
    assert_eq!(
        raw["annotations"][0]["anchor"]["blockPath"],
        json!([2, "text"])
    );
    assert_eq!(raw["annotations"][0]["anchorState"], "anchored");
    assert_eq!(raw["annotations"][0]["sentQuote"], "**不再强制登录**");
    assert!(raw["annotations"][0].get("origin").is_none());
}

#[test]
fn roundtrip_v3_json_with_origin_snapshot_table_cell_and_global_entry() {
    // 按 1.x 1.7.3+ (version: 3) 完整格式构造的真实落盘 JSON 样本
    let v3_value = json!({
        "version": 3,
        "pathname": "/Users/demo/notes/review.md",
        "docHash": "cafebabe",
        "round": 4,
        "updatedAt": 1732000000000u64,
        "annotations": [
            {
                "id": "muya-v3-table",
                "anchor": {
                    "ranges": [{
                        "blockPath": [5, "children", 2, "children", 2, "text"],
                        "blockName": "table.cell.content",
                        "start": 0,
                        "end": 9
                    }],
                    "quote": "同步书架与阅读进度",
                    "prefix": "",
                    "suffix": "",
                    "blockText": "同步书架与阅读进度",
                    "beforeBlockText": "完成授权",
                    "afterBlockText": "type ReaderMode = 'scroll' | 'page'",
                    "blockPath": [5, "children", 2, "children", 2, "text"],
                    "headingPath": ["星野阅读器", "1. 登录与引导"]
                },
                "note": "补上离线缓存说明",
                "copied": true,
                "round": 3,
                "sentQuote": "同步书架与阅读进度",
                "sentIndex": 2,
                "origin": {
                    "kind": "table",
                    "trail": ["table", "table.row", "table.cell"],
                    "cell": { "row": 2, "col": 2 },
                    "markdown": "| 状态 | 触发条件 | 期望表现 |\n| --- | --- | --- |\n| 已登录 | 完成授权 | 同步书架与阅读进度 |",
                    "markStart": 59,
                    "markEnd": 68,
                    "text": "同步书架与阅读进度",
                    "plain": "同步书架与阅读进度",
                    "capturedAt": 1731990000000u64
                },
                "archived": true,
                "archivedAt": 1731995000000u64,
                "anchorState": "relocated",
                "currentText": "同步书架、笔记与阅读进度",
                "contentChanged": true,
                "createdAt": 1731990000000u64,
                "updatedAt": 1731995000000u64
            },
            {
                "id": "muya-v3-global",
                "anchor": {
                    "ranges": [],
                    "quote": "",
                    "prefix": "",
                    "suffix": "",
                    "blockText": "",
                    "beforeBlockText": "",
                    "afterBlockText": "",
                    "blockPath": [],
                    "headingPath": []
                },
                "note": "整体语气再精简些",
                "global": true,
                "copied": false,
                "archived": false,
                "anchorState": "anchored",
                "createdAt": 1731996000000u64,
                "updatedAt": 1731996000000u64
            }
        ]
    });

    let doc_path = "/Users/demo/notes/review.md";
    let parsed = migrate_annotation_document(&v3_value, doc_path).expect("migrate v3");
    assert_eq!(parsed.annotations.len(), 2);

    let first = &parsed.annotations[0];
    let origin = first.origin.as_ref().expect("origin");
    assert_eq!(origin.kind, SnapshotKind::Table);
    assert_eq!(origin.cell, Some(TableCellCoord { row: 2, col: 2 }));
    assert_eq!(first.sent_index, Some(2));
    assert_eq!(first.anchor_state, AnchorState::Relocated);

    let second = &parsed.annotations[1];
    assert!(second.is_global());

    // 序列化后重新解析为 Value，与原 JSON 逐字段语义完全一致
    let reserialized: Value = serde_json::to_value(&parsed).expect("to value");
    assert_eq!(reserialized, v3_value);
}

#[test]
fn higher_unknown_version_is_still_loaded_and_extra_fields_preserved() {
    let future_v9 = json!({
        "version": 9,
        "pathname": DOC,
        "round": 7,
        "futureDocFlag": "keep-me",
        "annotations": [
            {
                "id": "future-1",
                "anchor": {
                    "ranges": [{ "blockPath": [0, "text"], "blockName": "paragraph.content", "start": 0, "end": 2 }],
                    "quote": "原文",
                    "prefix": "",
                    "suffix": "",
                    "blockText": "原文",
                    "beforeBlockText": "",
                    "afterBlockText": "",
                    "blockPath": [0, "text"],
                    "headingPath": [],
                    "futureAnchorHint": 42
                },
                "note": "未来版本批注",
                "copied": false,
                "archived": false,
                "anchorState": "anchored",
                "createdAt": 100,
                "updatedAt": 100,
                "futureColorTag": "amber"
            }
        ]
    });

    let migrated = migrate_annotation_document(&future_v9, DOC).expect("load future version");
    assert_eq!(migrated.version, ANNOTATION_FILE_VERSION);
    assert_eq!(migrated.round, 7);
    assert_eq!(migrated.extra.get("futureDocFlag"), Some(&json!("keep-me")));
    assert_eq!(migrated.annotations.len(), 1);
    assert_eq!(
        migrated.annotations[0].extra.get("futureColorTag"),
        Some(&json!("amber"))
    );
    assert_eq!(
        migrated.annotations[0].anchor.extra.get("futureAnchorHint"),
        Some(&json!(42))
    );

    // 写盘再读回来，未来扩展字段依然无损保留
    let dir = TempDir::new();
    let store = AnnotationStore::new(&dir.path).expect("init");
    let file = store.file_for_path(DOC).expect("file");
    fs::write(&file, serde_json::to_string(&future_v9).expect("ser")).expect("write");

    let loaded = store.load(DOC);
    assert_eq!(loaded.annotations[0].id, "future-1");
    assert_eq!(
        loaded.annotations[0].extra.get("futureColorTag"),
        Some(&json!("amber"))
    );
}

#[test]
fn migrate_strips_corrupted_origin_and_invalid_sent_index_without_dropping_entry() {
    let dirty = json!({
        "version": 3,
        "pathname": DOC,
        "round": 1,
        "annotations": [
            {
                "id": "dirty-1",
                "anchor": {
                    "ranges": [],
                    "quote": "引文",
                    "prefix": "",
                    "suffix": "",
                    "blockText": "引文",
                    "beforeBlockText": "",
                    "afterBlockText": "",
                    "blockPath": [],
                    "headingPath": []
                },
                "note": "脏快照要被摘掉",
                "copied": true,
                "archived": true,
                "anchorState": "anchored",
                "origin": { "kind": "paragraph", "markdown": "缺少 markStart 等字段" },
                "sentIndex": 0,
                "createdAt": 1,
                "updatedAt": 1
            },
            {
                "id": "dirty-2",
                "anchor": {
                    "ranges": [],
                    "quote": "引文2",
                    "prefix": "",
                    "suffix": "",
                    "blockText": "引文2",
                    "beforeBlockText": "",
                    "afterBlockText": "",
                    "blockPath": [],
                    "headingPath": []
                },
                "note": "小数 sentIndex 要被摘掉",
                "copied": true,
                "archived": true,
                "anchorState": "anchored",
                "origin": "not-an-object",
                "sentIndex": 1.5,
                "createdAt": 2,
                "updatedAt": 2
            }
        ]
    });

    let doc = migrate_annotation_document(&dirty, DOC).expect("migrate dirty");
    assert_eq!(doc.annotations.len(), 2);
    assert!(doc.annotations[0].origin.is_none());
    assert!(doc.annotations[0].sent_index.is_none());
    assert!(doc.annotations[1].origin.is_none());
    assert!(doc.annotations[1].sent_index.is_none());
}

/// 真实 1.x 标注文件的无损往返：`MOMARK_RT_DIR=<装有 1.x *.json 的副本目录> cargo test -p momark-annotations -- --ignored real_1x`。
/// 逐个文件 load → save 到临时目录，除 `updatedAt` 外 JSON 必须逐字段一致。
#[test]
#[ignore = "需要 MOMARK_RT_DIR 指向 1.x 标注文件副本"]
fn real_1x_files_round_trip_losslessly() {
    let Some(src) = std::env::var_os("MOMARK_RT_DIR") else {
        return;
    };
    let src = std::path::PathBuf::from(src);
    let out = std::env::temp_dir().join(format!("momark-rt-{}", std::process::id()));
    let store = momark_annotations::store::AnnotationStore::new(&out).unwrap();
    let mut checked = 0;
    for entry in std::fs::read_dir(&src).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let mut original: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        let pathname = original["pathname"].as_str().unwrap().to_owned();
        let source = momark_annotations::store::AnnotationStore::new(&src).unwrap();
        let doc = source.load(&pathname);
        let payload = momark_annotations::types::AnnotationSavePayload {
            pathname: pathname.clone(),
            round: doc.round,
            doc_hash: doc.doc_hash.clone(),
            annotations: doc.annotations.clone(),
        };
        store.save(&payload).unwrap();
        let mut saved: serde_json::Value = serde_json::from_slice(
            &std::fs::read(store.file_for_path(&pathname).unwrap()).unwrap(),
        )
        .unwrap();
        original.as_object_mut().unwrap().remove("updatedAt");
        saved.as_object_mut().unwrap().remove("updatedAt");
        // 1.x 写回时同样把 v2 抬升为 v3。
        original["version"] = saved["version"].clone();
        assert_eq!(saved, original, "{}", path.display());
        checked += 1;
    }
    assert!(checked > 0);
    eprintln!("round-tripped {checked} files");
}
