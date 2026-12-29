//! Reply only for a uniquely identified, active, saved document. Never focus a window.
use super::App;
use momark_config::Json;
use momark_core::attribution::AttributionMap;
use std::path::Path;

pub(crate) fn query<'a>(windows: impl Iterator<Item = &'a mut App>, path: &Path) -> Option<Json> {
    let mut selected = None;
    for app in windows {
        if app.config.experimental_agent == Some(false) {
            return None;
        }
        let mut found = false;
        for doc in &app.editor.documents {
            let Some(file) = doc.path.as_ref() else {
                continue;
            };
            if file != path
                && momark_config::files::canonicalize(file).as_deref().ok() != Some(path)
            {
                continue;
            }
            if found
                || selected.is_some()
                || app.editor.active()?.id != doc.id
                || doc.is_dirty()
                || doc.has_cursors()
                || !app.active_is_markdown()
            {
                return None;
            }
            found = true;
        }
        if found {
            selected = Some(app);
        }
    }
    let app = selected?;
    app.sync_annotations();
    let doc = app.editor.active()?;
    let rope = doc.text().rope()?;
    let preview = &app.preview.markdown;
    let selection =
        if preview.doc == Some(doc.id) && preview.selection.is_some() && !app.markdown_live() {
            if !preview.is_checked(doc.revision) {
                return None;
            }
            app.markdown_selected_text().map_or(Json::Null, |text| {
                let (a, b) = preview.selection.unwrap();
                Json::object([
                    ("renderedText", Json::String(text)),
                    ("renderedStart", Json::Number(a.min(b) as f64)),
                    ("renderedEnd", Json::Number(a.max(b) as f64)),
                ])
            })
        } else if doc.selection.is_empty() {
            Json::Null
        } else {
            let range = app
                .markdown_operation_range()
                .unwrap_or_else(|| doc.selection.range());
            Json::object([
                ("startChar", Json::Number(range.start as f64)),
                ("endChar", Json::Number(range.end as f64)),
                ("text", Json::String(rope.get_slice(range)?.to_string())),
            ])
        };
    let notes = if app.annotations_on() {
        if app.annotations.path != doc.path {
            return None;
        }
        Json::Array(
            app.annotations
                .current()
                .into_iter()
                .map(|a| {
                    Json::object([
                        ("id", Json::String(a.id)),
                        ("note", Json::String(a.note)),
                        ("global", Json::Bool(a.global.unwrap_or(false))),
                        ("quote", Json::String(a.anchor.quote)),
                        ("prefix", Json::String(a.anchor.prefix)),
                        ("suffix", Json::String(a.anchor.suffix)),
                        ("state", Json::String(format!("{:?}", a.anchor_state))),
                        (
                            "currentText",
                            a.current_text.map_or(Json::Null, Json::String),
                        ),
                    ])
                })
                .collect(),
        )
    } else {
        Json::Null
    };
    Some(Json::object([
        ("path", Json::String(path.to_str()?.into())),
        (
            "bufferRev",
            Json::String(AttributionMap::fingerprint(&rope.to_string())),
        ),
        (
            "instance",
            Json::String(format!("{}:{:?}", std::process::id(), doc.id)),
        ),
        ("revision", Json::String(doc.revision.to_string())),
        ("selection", selection),
        ("annotations", notes),
    ]))
}

#[test]
#[allow(clippy::disallowed_methods)]
fn agent_context_tracks_selection_and_rejects_ambiguity() {
    use momark_core::Selection;
    use momark_editor::{Command, Editor};
    let dir = std::env::temp_dir().join(format!("momark-doc-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let file = dir.join("墨记.md");
    std::fs::write(&file, "a中文🙂b").unwrap();
    let file = std::fs::canonicalize(file).unwrap();
    let open = || {
        let mut app = App::new(
            Editor::default(),
            None,
            super::Bench::from_env(),
            Default::default(),
        );
        app.annotations.use_store_dir(&dir);
        app.open_path(&file);
        app
    };
    let mut app = open();
    let mut second = open();
    assert!(query([&mut app, &mut second].into_iter(), &file).is_none());
    assert!(query([&mut app].into_iter(), &dir.join("other.md")).is_none());
    app.sync_annotations();
    let mut engine = momark_annotations::AnnotationEngine::new("a中文🙂b");
    engine.add_global("改短").unwrap();
    app.annotations.engine = Some(engine);
    app.editor.active_mut().unwrap().selection = Selection::new(4, 1);
    let get = |app: &mut App| query([app].into_iter(), &file);
    let result = get(&mut app).unwrap().compact();
    assert!(
        result.contains("中文🙂") && result.contains("改短"),
        "{result}"
    );
    app.editor.active_mut().unwrap().selection = Selection::point(1);
    assert!(
        get(&mut app)
            .unwrap()
            .compact()
            .contains("\"selection\":null")
    );
    app.plugins.manager = Some(momark_plugins::Manager::open(
        dir.join("plugins"),
        dir.join("data"),
        &[],
    ));
    assert!(!app.annotations_on());
    assert!(
        get(&mut app)
            .unwrap()
            .compact()
            .contains("\"annotations\":null")
    );
    app.config.experimental_agent = Some(false);
    assert!(get(&mut app).is_none());
    app.config.experimental_agent = Some(true);
    app.run(Command::Insert("dirty".into()));
    assert!(get(&mut app).is_none());
    std::fs::remove_dir_all(dir).unwrap();
}
