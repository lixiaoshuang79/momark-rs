//! 实时预览中与墨记 1.x 对齐的链接单击与括号配对。

use super::*;

/// 同墨记 1.x：渲染态的链接普通单击直接打开；光标已在该块里（链接显示为原文）时单击放置光标。
#[test]
fn plain_click_opens_a_rendered_link_but_edits_an_expanded_one() {
    let url = "./destination.md";
    let source = "第一段。\n\n见 [文档](./destination.md)。\n";
    let link_center = |app: &App| {
        let r = app
            .hits
            .markdown_links
            .iter()
            .find(|(_, target)| target == url)
            .expect("链接命中区")
            .0;
        (r.x + r.w / 2.0, r.y + r.h / 2.0)
    };

    // 光标在链接所在的段落里：单击只编辑，不打开。
    let (mut app, dir) = live_doc("md-link-click-edit", source);
    std::fs::write(dir.join("destination.md"), "# Destination\n").unwrap();
    let live = app.editor.active().unwrap().path.clone();
    put_caret(&mut app, "见 ", true);
    app.start_live_editing();
    settle(&mut app);
    let at = link_center(&app);
    super::click(&mut app, at);
    settle(&mut app);
    assert_eq!(app.editor.active().unwrap().path, live);

    // 光标在别的段落：单击直接打开链接。
    put_caret(&mut app, "第一段", true);
    settle(&mut app);
    let at = link_center(&app);
    super::click(&mut app, at);
    settle(&mut app);
    let opened = app.editor.active().unwrap().path.clone().unwrap();
    assert!(opened.ends_with("destination.md"), "{opened:?}");
    let _ = std::fs::remove_dir_all(dir);
}

/// 同墨记 1.x：括号自动配对；选中文字后按开符号包裹选区。
#[test]
fn brackets_pair_and_wrap_the_selection_like_1x() {
    use winit::keyboard::Key;
    let (mut app, dir) = live_doc("md-pair-wrap", "一段文字\n");
    put_caret(&mut app, "一段文字", true);
    app.start_live_editing();
    settle(&mut app);
    assert!(app.markdown_key(&Key::Character("(".into()), false));
    settle(&mut app);
    assert_eq!(with_caret(&app), "一段文字(|)\n");
    app.run(momark_editor::Command::Undo);
    app.run(momark_editor::Command::Undo);
    settle(&mut app);
    assert_eq!(doc_text(&app), "一段文字\n");
    app.editor.active_mut().unwrap().selection = momark_core::Selection::new(1, 3);
    assert!(app.markdown_key(&Key::Character("[".into()), false));
    settle(&mut app);
    assert_eq!(doc_text(&app), "一[段文]字\n");
    let _ = std::fs::remove_dir_all(dir);
}
