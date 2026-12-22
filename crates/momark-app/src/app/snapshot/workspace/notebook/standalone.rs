//! 没有文件夹时单独打开 Markdown 文件的大纲与标题栏。

use super::*;

#[test]
fn momark_title_bar_path_toggle_and_word_count_cycle() {
    use crate::app::WordCountMode;

    let (mut app, root) = note_app("momark-title-bar");
    let note = root.join("薄荷.md");
    app.open_path(&note);
    app.track_words();
    paint(&mut app);

    assert_eq!(app.layout.title_bar.h, 40.0);
    assert!(app.hits.document_title.w > 0.0);
    assert!(app.hits.title_word_count.w > 0.0);
    assert!(!app.status.title_path_collapsed);
    assert_eq!(app.status.word_count_mode, WordCountMode::Words);

    // 单击标题路径：在缩略路径与纯文件名之间切换。
    let title = app.hits.document_title;
    press(&mut app, title);
    assert!(app.status.title_path_collapsed);
    press(&mut app, title);
    assert!(!app.status.title_path_collapsed);

    // 单击右侧字数按钮：在词数 → 段落数 → 字符数之间循环。
    let wc = app.hits.title_word_count;
    press(&mut app, wc);
    assert_eq!(app.status.word_count_mode, WordCountMode::Paragraphs);
    press(&mut app, wc);
    assert_eq!(app.status.word_count_mode, WordCountMode::Characters);
    press(&mut app, wc);
    assert_eq!(app.status.word_count_mode, WordCountMode::Words);

    let _ = std::fs::remove_dir_all(root.parent().unwrap());
}

#[test]
fn standalone_markdown_file_shows_outline_without_a_folder() {
    let dir = sample_folder("standalone-markdown-outline");
    let note = dir.join("solo.md");
    std::fs::write(&note, "# Solo\n\n## Details\n\ntext\n").unwrap();

    let mut app = blank_app(false);
    app.panels.sidebar.legacy_chrome = false;
    app.open_path(&note);
    app.restore_sidebar_for_window();
    paint(&mut app);
    assert!(app.library_root().is_none());
    assert!(!app.sidebar_open());

    // 大纲现在由左侧标题轨承载：⌘7 常驻展开标题轨，停靠侧栏保持收起（不再有「显示文件」
    // 切换按钮，也就不会出现停在大纲视图却回不去文件视图的死角）。
    app.run_action(crate::keymap::Action::ShowOutline);
    app.panels.sidebar.heading_rail_motion = None;
    paint(&mut app);
    assert!(!app.sidebar_open());
    assert!(app.panels.sidebar.heading_rail_pinned);
    assert!(app.heading_rail_visible());
    let items: Vec<_> = app
        .panels
        .outline
        .items
        .iter()
        .map(|s| (s.depth, s.name.as_str()))
        .collect();
    assert_eq!(items, [(0, "Solo"), (1, "Details")]);

    let row = app
        .hits
        .heading_rail
        .iter()
        .find(|(_, i)| *i == 1)
        .unwrap()
        .0;
    press(&mut app, row);
    let doc = app.editor.active().unwrap();
    assert_eq!(doc.text().line_of(doc.selection.head), 2);

    app.toggle_heading_rail_pinned();
    app.panels.sidebar.heading_rail_motion = None;
    paint(&mut app);
    assert!(!app.panels.sidebar.heading_rail_pinned);
    assert!(!app.sidebar_open());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn standalone_markdown_outline_respects_the_outline_setting() {
    use crate::keymap::Action::ShowOutline;
    use crate::layout::Setting;

    let dir = sample_folder("standalone-markdown-outline-setting");
    let note = dir.join("solo.md");
    std::fs::write(&note, "# Solo\n").unwrap();

    let mut app = blank_app(false);
    app.panels.sidebar.legacy_chrome = false;
    app.open_path(&note);
    app.run_action(ShowOutline);
    app.panels.sidebar.heading_rail_motion = None;
    paint(&mut app);
    assert!(app.panels.sidebar.heading_rail_pinned);
    assert!(app.heading_rail_visible());

    let mut config = app.config.clone();
    config.outline = Some(false);
    app.adopt_config(config);
    paint(&mut app);
    assert!(!app.heading_rail_eligible());
    assert!(!app.heading_rail_visible());

    app.run_action(ShowOutline);
    assert!(!app.heading_rail_visible());
    assert_ne!(app.focus, Focus::Outline);

    app.settings_toggle(Setting::Outline);
    paint(&mut app);
    assert!(app.heading_rail_eligible());
    assert!(app.heading_rail_visible());
    app.settings_toggle(Setting::Outline);
    assert!(!app.heading_rail_visible());

    let _ = std::fs::remove_dir_all(dir);
}
