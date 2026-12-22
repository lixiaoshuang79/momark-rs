//! 右栏「文档」档（对齐 1.x）：右栏里是单篇分屏文档（无标签栏），标题在顶栏「文件A | 文件B」，
//! 切换档位 / 开合面板不丢状态，关闭右栏文档回到标签栏。

use super::*;
use crate::app::right_panel::{HEAD_H, PanelHit, PanelTab};
use crate::keymap::Action;

fn setup(name: &str) -> (App, PathBuf, PathBuf, PathBuf) {
    let dir = sample_folder(name);
    let a = dir.join("a.md");
    let b = dir.join("b.md");
    std::fs::write(&a, "# A\n").unwrap();
    std::fs::write(&b, "# B\n").unwrap();
    let mut app = app_with(&a, false);
    app.state.recent_files = vec![b.clone()];
    app.run_action(Action::RightPanelDoc);
    app.right_panel.motion = None;
    app.relayout();
    paint(&mut app);
    (app, dir, a, b)
}

fn open_recent(app: &mut App) {
    app.click_right_panel(PanelHit::DocRecent(0));
    app.right_panel.motion = None;
    app.relayout();
    paint(app);
}

fn main_pane(app: &App) -> momark_editor::panes::PaneId {
    app.editor.panes.tree.panes()[0]
}

fn doc_id_of(app: &App, path: &Path) -> momark_editor::DocumentId {
    let canonical = momark_editor::canonical_path(path);
    app.editor
        .documents
        .iter()
        .find(|d| d.path.as_deref() == Some(canonical.as_path()))
        .map(|d| d.id)
        .expect("文档已打开")
}

#[test]
fn doc_tab_opens_a_single_docked_document_without_a_second_tab_bar() {
    let (mut app, dir, a, b) = setup("right-doc-single");
    open_recent(&mut app);

    // 右栏保持打开在「文档」档，文档停靠在右栏里，编辑区没有拆成两个窗格。
    assert!(app.right_panel.open);
    assert_eq!(app.right_panel.tab, PanelTab::Doc);
    let docked = app.editor.panes.docked().expect("停靠窗格");
    assert_eq!(app.editor.panes.focused, docked);
    assert!(!app.editor.panes.is_tree_split());
    let b_id = doc_id_of(&app, &b);
    let a_id = doc_id_of(&app, &a);
    assert_eq!(app.editor.docked_doc(), Some(b_id));
    assert_eq!(app.editor.pane_tabs(docked), (vec![b_id], Some(b_id)));

    // 主栏标签与当前文档保持原样：新文档只是主栏里的一个非当前标签。
    let main = main_pane(&app);
    assert_eq!(app.editor.pane_tabs(main), (vec![a_id, b_id], Some(a_id)));

    // 停靠窗格占右栏头部以下的正文区，和主编辑区左右分开；它没有标签栏。
    let rects = &app.panes.rects;
    let docked_rect = rects.iter().find(|r| r.id == docked).expect("停靠矩形");
    let panel = app.layout.right_panel;
    assert_eq!(docked_rect.editor.y, panel.y + HEAD_H);
    assert_eq!(docked_rect.editor.x, panel.x);
    assert_eq!(docked_rect.editor.w, panel.w);
    assert_eq!(docked_rect.tabs, Rect::default());
    assert_eq!(docked_rect.top_bar, Rect::default());
    assert_eq!(app.layout.editor, docked_rect.editor);
    let main_rect = rects.iter().find(|r| r.id == main).expect("主窗格矩形");
    assert!(main_rect.editor.right() <= panel.x + 0.5);
    assert_eq!(app.layout.title_bar.h, 0.0);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn docked_editor_edits_and_keeps_unsaved_content_across_focus_and_tab_switches() {
    let (mut app, dir, a, b) = setup("right-doc-edit");
    open_recent(&mut app);
    let b_id = doc_id_of(&app, &b);
    let a_id = doc_id_of(&app, &a);
    let main = main_pane(&app);
    let docked = app.editor.panes.docked().unwrap();

    // 在右栏编辑器里输入：文档变脏，主栏标签原样。
    app.run(Command::Insert("右侧编辑".into()));
    let doc = app.editor.document(b_id).unwrap();
    assert!(doc.is_dirty());
    assert!(doc.text().rope().unwrap().to_string().contains("右侧编辑"));
    assert_eq!(app.editor.pane_tabs(main), (vec![a_id, b_id], Some(a_id)));

    // 点回左侧主窗格：当前文档是左侧的 A，右栏文档和未保存内容都还在。
    app.focus_pane(main);
    assert_eq!(app.editor.active().map(|d| d.id), Some(a_id));
    paint(&mut app);
    assert_eq!(app.editor.docked_doc(), Some(b_id));
    assert!(app.editor.document(b_id).unwrap().is_dirty());
    assert!(app.editor.pane_tabs(docked).0 == vec![b_id]);

    // 再切回右栏：仍是刚才编辑过的 B，内容未丢。
    app.focus_pane(docked);
    assert_eq!(app.editor.active().map(|d| d.id), Some(b_id));
    assert!(
        app.editor
            .document(b_id)
            .unwrap()
            .text()
            .rope()
            .unwrap()
            .to_string()
            .contains("右侧编辑")
    );

    // 切到网页档：焦点退回编辑窗格，停靠文档保留；切回文档档仍显示同一篇。
    app.click_right_panel(PanelHit::Segment(PanelTab::Web));
    app.relayout();
    paint(&mut app);
    assert_eq!(app.right_panel.tab, PanelTab::Web);
    assert_eq!(app.editor.panes.focused, main);
    assert_eq!(app.editor.docked_doc(), Some(b_id));
    assert!(
        app.panes.rects.iter().all(|r| r.id != docked),
        "网页档不显示停靠窗格"
    );
    app.click_right_panel(PanelHit::Segment(PanelTab::Doc));
    app.relayout();
    paint(&mut app);
    assert_eq!(app.right_panel.tab, PanelTab::Doc);
    assert!(app.panes.rects.iter().any(|r| r.id == docked));
    assert_eq!(app.editor.docked_doc(), Some(b_id));
    assert!(app.editor.document(b_id).unwrap().is_dirty());

    // 收起再展开右栏：停靠文档与未保存内容不变。
    app.focus_pane(docked);
    app.toggle_right_panel();
    app.right_panel.motion = None;
    app.relayout();
    paint(&mut app);
    assert!(!app.right_panel.open);
    assert_eq!(app.editor.panes.focused, main);
    assert_eq!(app.editor.docked_doc(), Some(b_id));
    app.toggle_right_panel();
    app.right_panel.motion = None;
    app.relayout();
    paint(&mut app);
    assert!(app.right_panel.open);
    assert_eq!(app.right_panel.tab, PanelTab::Doc);
    assert_eq!(app.editor.docked_doc(), Some(b_id));
    assert!(app.editor.document(b_id).unwrap().is_dirty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn closing_right_doc_returns_the_document_to_tabs_with_its_unsaved_edits() {
    let (mut app, dir, a, b) = setup("right-doc-close");
    open_recent(&mut app);
    let a_id = doc_id_of(&app, &a);
    let b_id = doc_id_of(&app, &b);
    let main = main_pane(&app);

    app.run(Command::Insert("未保存".into()));
    assert!(app.editor.document(b_id).unwrap().is_dirty());

    app.close_right_doc();
    app.right_panel.motion = None;
    app.relayout();
    paint(&mut app);

    assert_eq!(app.editor.panes.docked(), None);
    assert!(!app.editor.panes.is_split());
    assert!(app.right_panel.open, "右栏保持打开，回到文档档空态");
    assert_eq!(app.right_panel.tab, PanelTab::Doc);
    assert_eq!(app.editor.panes.focused, main);
    assert_eq!(app.editor.active().map(|d| d.id), Some(b_id));
    let (tabs, active) = app.editor.pane_tabs(main);
    assert_eq!(tabs, vec![a_id, b_id]);
    assert_eq!(active, Some(b_id));
    let doc = app.editor.document(b_id).unwrap();
    assert!(doc.is_dirty());
    assert!(doc.text().rope().unwrap().to_string().contains("未保存"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn swap_and_title_bar_controls_exchange_and_close_the_split() {
    let dir = sample_folder("right-doc-title");
    let a = dir.join("a.md");
    let b = dir.join("b.md");
    std::fs::write(&a, "# A\n").unwrap();
    std::fs::write(&b, "# B\n").unwrap();
    // 墨记写作工作区才有顶部标题栏。
    let mut app = blank_app(false);
    app.panels.sidebar.legacy_chrome = false;
    app.open_path(&dir);
    app.open_path(&a);
    app.state.recent_files = vec![b.clone()];
    app.relayout();
    paint(&mut app);
    app.run_action(Action::RightPanelDoc);
    app.right_panel.motion = None;
    app.relayout();
    paint(&mut app);
    open_recent(&mut app);

    let a_id = doc_id_of(&app, &a);
    let b_id = doc_id_of(&app, &b);
    let main = main_pane(&app);
    let docked = app.editor.panes.docked().unwrap();
    assert!(app.layout.title_bar.h > 0.0);
    assert!(app.hits.split_swap.w > 0.0 && app.hits.split_close.w > 0.0);
    assert_eq!(app.hits.document_title, Rect::default());
    assert_eq!(app.editor.docked_doc(), Some(b_id));
    assert_eq!(app.editor.pane_tabs(main).1, Some(a_id));

    // 点顶栏中间竖线：左右交换（右侧文档到左侧当前，左侧当前进右栏分屏）。
    let swap = app.hits.split_swap;
    click(&mut app, (swap.x + swap.w / 2.0, swap.y + swap.h / 2.0));
    paint(&mut app);
    assert_eq!(app.editor.docked_doc(), Some(a_id));
    assert_eq!(app.editor.pane_tabs(main).1, Some(b_id));
    assert_eq!(app.editor.pane_tabs(docked).0, vec![a_id]);
    assert_eq!(app.editor.pane_tabs(main).0, vec![a_id, b_id]);

    // 点右侧文档名后的 ×：关闭右栏文档，文档回到左侧并成为当前标签。
    assert!(app.hits.split_close.w > 0.0);
    let close = app.hits.split_close;
    click(&mut app, (close.x + close.w / 2.0, close.y + close.h / 2.0));
    paint(&mut app);
    assert_eq!(app.editor.panes.docked(), None);
    assert!(!app.editor.panes.is_split());
    assert_eq!(app.editor.active().map(|d| d.id), Some(a_id));
    assert_eq!(app.hits.split_swap, Rect::default());
    assert_eq!(app.hits.split_close, Rect::default());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn dragging_the_active_tab_into_the_right_panel_moves_left_to_a_neighbour() {
    let dir = sample_folder("right-doc-drag");
    let a = dir.join("a.md");
    let b = dir.join("b.md");
    std::fs::write(&a, "# A\n").unwrap();
    std::fs::write(&b, "# B\n").unwrap();
    let mut app = app_with(&a, false);
    app.open_path(&b);
    app.state.recent_files = vec![b.clone()];
    app.run_action(Action::RightPanelDoc);
    app.right_panel.motion = None;
    app.relayout();
    paint(&mut app);

    let a_id = doc_id_of(&app, &a);
    let b_id = doc_id_of(&app, &b);
    let main = main_pane(&app);
    assert_eq!(app.editor.active().map(|d| d.id), Some(b_id));

    app.open_in_right_split_from_tab(&b);
    app.right_panel.motion = None;
    app.relayout();
    paint(&mut app);
    assert_eq!(app.editor.docked_doc(), Some(b_id));
    let (tabs, active) = app.editor.pane_tabs(main);
    assert_eq!(tabs, vec![a_id, b_id]);
    assert_eq!(active, Some(a_id), "拖走的当前标签由相邻标签接替");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn doc_new_creates_an_untitled_docked_document_keeping_the_left_tab() {
    let (mut app, dir, a, _b) = setup("right-doc-new");
    let a_id = doc_id_of(&app, &a);
    let main = main_pane(&app);
    let before = app.editor.pane_tabs(main).0.len();

    app.click_right_panel(PanelHit::DocNew);
    app.right_panel.motion = None;
    app.relayout();
    paint(&mut app);

    let docked = app.editor.panes.docked().expect("新建文档停靠在右栏");
    assert_eq!(app.editor.panes.focused, docked);
    let untitled = app.editor.docked_doc().expect("未命名文档");
    assert!(app.editor.document(untitled).unwrap().path.is_none());
    assert_eq!(app.editor.pane_tabs(docked).0, vec![untitled]);
    let (tabs, active) = app.editor.pane_tabs(main);
    assert_eq!(tabs.len(), before + 1);
    assert!(tabs.contains(&untitled));
    assert_eq!(active, Some(a_id), "左侧保持原当前文档");
    let _ = std::fs::remove_dir_all(&dir);
}
