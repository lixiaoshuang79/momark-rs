//! 墨记插件的端到端测试：标注（选中 → 标注 → 保存 → 高亮 → 复制 → 删除）、右栏开合与地址栏。

use super::*;
use crate::app::right_panel::{PanelHit, PanelTab};
use momark_editor::PreviewMode;

const DOC: &str =
    "# 第一章 概述\n\n用户可以在任意页面切换角色，系统根据当前角色实时刷新权限。\n\n第二段内容。\n";

#[test]
fn annotate_a_selection_save_highlight_copy_and_delete() {
    let dir = search_folder("momark-annotate");
    let note = dir.join("prd.md");
    std::fs::write(&note, DOC).unwrap();
    let store = dir.join("annotations-store");
    let mut app = app_with(&note, false);
    app.annotations.use_store_dir(&store);
    assert!(app.annotations_on());

    // 选中「用户可以在任意页面切换角色」：工具栏里有「标注」。
    let text = app
        .editor
        .active()
        .unwrap()
        .text()
        .rope()
        .unwrap()
        .to_string();
    let byte = text.find("用户可以").unwrap();
    let from = text[..byte].chars().count();
    let to = from + "用户可以在任意页面切换角色".chars().count();
    app.editor.active_mut().unwrap().selection = momark_core::Selection::new(from, to);
    assert!(
        app.toolbar_tools()
            .contains(&crate::app::preview::markdown::toolbar::Tool::Annotate)
    );

    // 点「标注」：右栏打开到标注档，焦点在输入框。
    app.run_selection_tool(crate::app::preview::markdown::toolbar::Tool::Annotate);
    assert!(app.right_panel.open);
    assert_eq!(app.right_panel.tab, PanelTab::Annotations);
    assert_eq!(app.focus, Focus::AnnotationNote);
    assert_eq!(
        app.annotations.composer.as_ref().unwrap().quote,
        "用户可以在任意页面切换角色"
    );

    // 输入要求、回车保存：落盘一份 1.x 格式的 JSON。
    app.edit_field(|f| f.insert("改成「随时」"));
    app.commit_annotation();
    assert_eq!(app.focus, Focus::Editor);
    let list = app.annotations.current();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].note, "改成「随时」");
    assert_eq!(list[0].anchor.quote, "用户可以在任意页面切换角色");
    let files: Vec<_> = std::fs::read_dir(&store).unwrap().flatten().collect();
    assert_eq!(files.len(), 1);
    let json = std::fs::read_to_string(files[0].path()).unwrap();
    assert!(
        json.contains("\"version\": 3") || json.contains("\"version\":3"),
        "{json}"
    );
    assert!(json.contains("用户可以在任意页面切换角色"));

    // 正文高亮：批注装饰层覆盖引文的字节区间。
    let rev = app.editor.active().unwrap().revision;
    let built = app.annotation_decorations(rev).unwrap();
    assert_eq!(built.len(), 1);
    assert_eq!(built[0].range.start.0, byte);
    assert_eq!(
        built[0].range.end.0,
        byte + "用户可以在任意页面切换角色".len()
    );

    // 换个文档再回来：从磁盘重新载入。
    app.annotations.path = None;
    app.annotations.engine = None;
    assert!(app.sync_annotations());
    assert_eq!(app.annotations.current().len(), 1);

    // 复制未复制的标注：按 1.x 模板；复制后标为第 1 轮并移入历史。
    assert_eq!(app.annotation_counts(), (1, 0, 0));
    app.click_right_panel(PanelHit::AnnCopy);
    let copied = app.clipboard_text().unwrap_or_default();
    assert!(copied.starts_with("【文档标注】\n文件："), "{copied}");
    assert!(copied.contains("[1] 第一章 概述 ｜ L3"), "{copied}");
    assert!(copied.contains("修改要求：改成「随时」"));
    assert!(app.annotations.current().is_empty());
    let history = app.annotation_history();
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].round, 1);
    assert_eq!(history[0].items[0].annotation.sent_index, Some(1));
    assert!(history[0].items[0].annotation.copied);

    // 历史：画一帧拿到条目，「恢复」回到当前列表（仍为已复制），再归档、删除。
    app.click_right_panel(PanelHit::AnnView(crate::app::annotations::AnnView::History));
    paint(&mut app);
    app.click_right_panel(PanelHit::AnnHistoryRestore(0));
    assert_eq!(app.annotation_counts(), (0, 1, 0));
    app.click_right_panel(PanelHit::AnnView(crate::app::annotations::AnnView::Current));
    paint(&mut app);
    app.click_right_panel(PanelHit::AnnTool(
        0,
        crate::app::right_panel::AnnTool::Recopy,
    ));
    assert_eq!(app.annotation_counts(), (1, 0, 0));
    app.click_right_panel(PanelHit::AnnTool(
        0,
        crate::app::right_panel::AnnTool::Archive,
    ));
    assert!(app.annotations.current().is_empty());
    app.confirmed_clear_annotation_history();
    assert!(app.annotation_history().is_empty());

    // 全局备注：底条「＋ 全局备注」→ 输入 → 回车。
    app.click_right_panel(PanelHit::AnnGlobalOpen);
    assert_eq!(app.focus, Focus::AnnotationGlobal);
    app.edit_field(|f| f.insert("整体再精简一些"));
    app.save_global_note();
    let list = app.annotations.current();
    assert_eq!(list.len(), 1);
    assert!(list[0].is_global());
    paint(&mut app);

    // 就地编辑备注。
    app.click_right_panel(PanelHit::AnnTool(0, crate::app::right_panel::AnnTool::Edit));
    assert_eq!(app.focus, Focus::AnnotationEdit);
    app.edit_field(|f| {
        f.select_all();
        f.insert("全文精简到一半")
    });
    app.commit_edit_annotation();
    assert_eq!(app.annotations.current()[0].note, "全文精简到一半");

    // 卡片上的删除。
    paint(&mut app);
    app.click_right_panel(PanelHit::AnnTool(
        0,
        crate::app::right_panel::AnnTool::Delete,
    ));
    assert!(app.annotations.current().is_empty());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn right_panel_toggles_and_the_address_bar_opens_pages() {
    let dir = search_folder("momark-right-panel");
    let note = dir.join("a.md");
    std::fs::write(&note, "# 标题\n").unwrap();
    let mut app = app_with(&note, false);
    let editor_w = app.layout.editor.w;
    app.run_action(crate::keymap::Action::ToggleRightPanel);
    app.right_panel.motion = None;
    app.relayout();
    assert!(app.right_panel.open);
    assert_eq!(app.right_panel.pages.len(), 1, "第一次打开网页档时新开一页");
    assert!(app.layout.right_panel.w >= crate::app::right_panel::MIN_WIDTH);
    assert!(app.layout.editor.w < editor_w, "正文让出右栏的宽度");
    assert!(
        app.layout.editor.w >= crate::app::right_panel::EDITOR_MIN
            || app.layout.right_panel.w == crate::app::right_panel::MIN_WIDTH
    );

    app.click_right_panel(PanelHit::Address);
    assert_eq!(app.focus, Focus::Address);
    app.edit_field(|f| {
        f.select_all();
        f.insert("example.com")
    });
    app.commit_address();
    let page = app.right_panel.page().unwrap();
    assert_eq!(page.url, "https://example.com");
    assert!(
        matches!(page.pending, Some(crate::app::right_panel::WebCommand::Load(ref u)) if u == "https://example.com")
    );

    // 「⋯」菜单：放大、复制链接。
    app.open_context_menu(
        crate::app::input::context_menu::MenuTarget::WebPage,
        (0.0, 0.0),
    );
    app.run_menu_command(crate::app::input::context_menu::MenuCommand::WebZoomIn);
    assert!((app.right_panel.page().unwrap().zoom - 1.1).abs() < 1e-4);
    app.open_context_menu(
        crate::app::input::context_menu::MenuTarget::WebPage,
        (0.0, 0.0),
    );
    app.run_menu_command(crate::app::input::context_menu::MenuCommand::WebCopyLink);
    assert_eq!(app.clipboard_text().as_deref(), Some("https://example.com"));

    // 「⋯」菜单：适应宽度、移动端样式，各自独立打勾；手动缩放会关掉适应宽度。
    app.open_context_menu(
        crate::app::input::context_menu::MenuTarget::WebPage,
        (0.0, 0.0),
    );
    app.run_menu_command(crate::app::input::context_menu::MenuCommand::WebFitWidth);
    assert!(app.right_panel.page().unwrap().fit_width);
    assert!(!app.right_panel.page().unwrap().mobile);
    app.open_context_menu(
        crate::app::input::context_menu::MenuTarget::WebPage,
        (0.0, 0.0),
    );
    app.run_menu_command(crate::app::input::context_menu::MenuCommand::WebMobileMode);
    assert!(app.right_panel.page().unwrap().mobile);
    assert!(app.right_panel.page().unwrap().fit_width);
    assert!(matches!(
        app.right_panel.page().unwrap().pending,
        Some(crate::app::right_panel::WebCommand::Reload)
    ));
    app.open_context_menu(
        crate::app::input::context_menu::MenuTarget::WebPage,
        (0.0, 0.0),
    );
    app.run_menu_command(crate::app::input::context_menu::MenuCommand::WebZoomIn);
    assert!(!app.right_panel.page().unwrap().fit_width);
    app.open_context_menu(
        crate::app::input::context_menu::MenuTarget::WebPage,
        (0.0, 0.0),
    );
    app.run_menu_command(crate::app::input::context_menu::MenuCommand::WebMobileMode);
    assert!(!app.right_panel.page().unwrap().mobile);

    app.click_right_panel(PanelHit::NewPage);
    assert_eq!(app.right_panel.pages.len(), 2);
    app.cancel_address_edit();
    app.click_right_panel(PanelHit::PageClose(1));
    assert_eq!(app.right_panel.pages.len(), 1);

    app.run_action(crate::keymap::Action::ToggleRightPanel);
    app.right_panel.motion = None;
    app.relayout();
    assert!(!app.right_panel.open);
    assert_eq!(app.layout.editor.w, editor_w);
    let _ = std::fs::remove_dir_all(&dir);
}

/// 「⋯」网页菜单：布局对齐 1.x 缩放三联热区，菜单停留期间网页画面不被隐藏，缩放/适应宽度/
/// 复制链接都在菜单内原地反馈、不叠加全局提示条，复制完成后按 1.x 的延迟自动收起。
#[test]
fn web_menu_stays_open_for_zoom_fit_and_copy_without_hiding_the_page() {
    use winit::keyboard::{Key, NamedKey};

    let dir = search_folder("momark-web-menu");
    let note = dir.join("a.md");
    std::fs::write(&note, "# 标题\n").unwrap();
    let mut app = app_with(&note, false);
    app.run_action(crate::keymap::Action::ToggleRightPanel);
    app.right_panel.motion = None;
    app.relayout();
    app.click_right_panel(PanelHit::Address);
    app.edit_field(|f| {
        f.select_all();
        f.insert("example.com")
    });
    app.commit_address();
    paint(&mut app);

    app.click_right_panel(PanelHit::Menu);
    assert!(app.popup().is_some_and(|p| p.web), "⋯ 按钮弹出网页专用菜单");
    paint(&mut app);
    assert!(
        app.hits.right_panel_web.is_some(),
        "菜单打开时网页画面的挂载区域仍然保留，不被隐藏"
    );

    // 布局：缩放三联热区紧挨着排成一行，菜单右对齐在「⋯」按钮正下方（1.x `.rp-more .rp-pop`）。
    let rects = app.popup().unwrap().levels[0].row_rects.clone();
    assert!(rects.len() >= 10, "缩放三联 + 其余 7 行");
    assert!((rects[0].bottom() - rects[1].bottom()).abs() < 0.5);
    assert!((rects[1].bottom() - rects[2].bottom()).abs() < 0.5);
    assert!((rects[0].right() - rects[1].x).abs() < 0.5);
    assert!((rects[1].right() - rects[2].x).abs() < 0.5);
    let card = app.popup().unwrap().levels[0].rect;
    let anchor = app
        .hits
        .right_panel
        .iter()
        .find(|(_, h)| *h == PanelHit::Menu)
        .unwrap()
        .0;
    assert!((card.right() - anchor.right()).abs() < 0.5, "右对齐在「⋯」按钮下方");

    // 键盘：Home 落到缩放行，→ 在三联热区内移动，Enter 放大——菜单留在原处，没有全局提示条。
    assert!(app.popup_logical_key(&Key::Named(NamedKey::Home)));
    assert_eq!(app.popup().unwrap().levels[0].hover, Some(0));
    assert!(app.popup_logical_key(&Key::Named(NamedKey::ArrowRight)));
    assert!(app.popup_logical_key(&Key::Named(NamedKey::ArrowRight)));
    assert_eq!(app.popup().unwrap().levels[0].hover, Some(2), "停在放大键");
    assert!(app.popup_logical_key(&Key::Named(NamedKey::Enter)));
    assert!(app.popup().is_some(), "点缩放不关菜单");
    assert!((app.right_panel.page().unwrap().zoom - 1.1).abs() < 1e-4);
    assert!(app.status.message.is_none(), "缩放百分比由菜单自身呈现，不叠加提示条");

    // 适应宽度：同样原地切换，不出提示条；手动缩放已关掉它，这里重新开启。
    assert!(app.popup_logical_key(&Key::Named(NamedKey::ArrowDown)));
    assert_eq!(app.popup().unwrap().levels[0].hover, Some(3), "跳到适应宽度开关");
    assert!(app.popup_logical_key(&Key::Named(NamedKey::Enter)));
    assert!(app.popup().is_some());
    assert!(app.right_panel.page().unwrap().fit_width);
    assert!(app.status.message.is_none());

    // 移动端样式是会关闭菜单的开关（同 1.x），只路过不选中；继续走到复制链接。
    assert!(app.popup_logical_key(&Key::Named(NamedKey::ArrowDown)));
    assert_eq!(app.popup().unwrap().levels[0].hover, Some(4), "路过移动端样式开关");
    assert!(app.popup_logical_key(&Key::Named(NamedKey::ArrowDown)));
    assert_eq!(app.popup().unwrap().levels[0].hover, Some(6), "路过在浏览器中打开");
    assert!(app.popup_logical_key(&Key::Named(NamedKey::ArrowDown)));
    assert_eq!(app.popup().unwrap().levels[0].hover, Some(7), "停在复制链接");
    assert!(matches!(
        app.popup().unwrap().levels[0].rows[7],
        crate::app::input::context_menu::PopupRow::Item { .. }
    ));

    app.popup_logical_key(&Key::Named(NamedKey::Enter));
    assert_eq!(app.clipboard_text().as_deref(), Some("https://example.com"));
    assert!(app.popup().is_some(), "复制后菜单原地保留勾选反馈，不收起");
    assert!(
        app.popup().unwrap().copied_until.is_some(),
        "勾选态有到期时刻，而不是弹一条全局 toast"
    );
    assert!(app.status.message.is_none(), "复制反馈画在菜单里，不叠加提示条");

    // 到期后随动画帧自动收起，不需要用户再点一下。
    if let Some(menu) = &mut app.overlays.context_menu
        && let Some(popup) = &mut menu.popup
    {
        popup.copied_until = Some(web_time::Instant::now());
    }
    app.settle_animations();
    assert!(app.popup().is_none(), "复制反馈到期后菜单自动收起");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn annotating_a_deeply_nested_document_does_not_crash() {
    // 与 Momark 的极深嵌套用例同量级：标注引擎的解析在大栈线程里运行。
    let dir = search_folder("momark-annotate-deep");
    let note = dir.join("deep.md");
    let lists: String = (0..300)
        .map(|i| format!("{}- x{i}\n", "  ".repeat(i)))
        .collect();
    let text = format!("{} deep\n\n{lists}\n尾段可以标注。\n", ">".repeat(20_000));
    std::fs::write(&note, &text).unwrap();
    let mut app = app_with(&note, false);
    app.annotations.use_store_dir(&dir.join("store"));
    let rope_text = app
        .editor
        .active()
        .unwrap()
        .text()
        .rope()
        .unwrap()
        .to_string();
    let byte = rope_text.find("尾段").unwrap();
    let from = rope_text[..byte].chars().count();
    app.editor.active_mut().unwrap().selection = momark_core::Selection::new(from, from + 2);
    app.start_annotation();
    app.edit_field(|f| f.insert("看看"));
    app.commit_annotation();
    assert_eq!(app.annotations.current().len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

/// 编译（或复用）插件模板的 wasm 产物。
fn template_wasm() -> std::path::PathBuf {
    let root =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/plugin-template");
    let wasm = root.join("target/wasm32-unknown-unknown/release/momark_plugin_template.wasm");
    if !wasm.is_file() {
        let status = std::process::Command::new("cargo")
            .args([
                "build",
                "--release",
                "--target",
                "wasm32-unknown-unknown",
                "--manifest-path",
            ])
            .arg(root.join("Cargo.toml"))
            .status()
            .unwrap();
        assert!(status.success());
    }
    wasm
}

#[test]
fn wasm_plugin_commands_appear_in_the_palette_and_edit_the_document() {
    let dir = search_folder("momark-wasm-command");
    let note = dir.join("a.md");
    std::fs::write(&note, "# 标题\n\n正文。\n").unwrap();
    // 装一个第三方 wasm 插件（模板），授权。
    let src = dir.join("plugin-src");
    std::fs::create_dir_all(&src).unwrap();
    let tpl =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/plugin-template");
    std::fs::copy(
        tpl.join("momark-plugin.toml"),
        src.join("momark-plugin.toml"),
    )
    .unwrap();
    std::fs::copy(template_wasm(), src.join("plugin.wasm")).unwrap();
    let mut manager = momark_plugins::Manager::open(
        dir.join("plugins"),
        dir.join("data"),
        &crate::app::plugins::BUILTINS,
    );
    let report = manager.install_dir(&src, false).unwrap();
    manager.grant(&report.id).unwrap();

    let mut app = app_with(&note, false);
    app.plugins.infos = manager.list();
    app.plugins.manager = Some(manager);
    app.plugins.wasm = Some(momark_plugin_runtime::WasmRuntime::with_services(
        std::sync::Arc::new(momark_plugin_runtime::LocalHostServices::new(
            &dir.join("data"),
        )),
    ));

    let commands = app.plugins.commands();
    let front = commands
        .iter()
        .position(|c| c.command_id == "insert-frontmatter")
        .expect("模板提供插入属性头的命令");

    // 命令面板里搜得到。
    app.open_palette();
    app.edit_field(|f| f.insert("属性头"));
    app.palette_refresh();
    // 墨记主题的命令面板：插件命令排在五组命令与原生命令之后（见 `momark_palette::decode`）。
    let base =
        crate::app::momark_palette::entries().len() + crate::app::input::palette::palette().len();
    assert!(
        app.overlays.picker.hits.contains(&(base + front)),
        "{:?}",
        app.overlays.picker.hits
    );

    // 选中运行：文档开头插入属性头，可以撤销。
    app.overlays.picker.selected = app
        .overlays
        .picker
        .hits
        .iter()
        .position(|&h| h == base + front)
        .unwrap();
    app.palette_accept();
    let text = app
        .editor
        .active()
        .unwrap()
        .text()
        .rope()
        .unwrap()
        .to_string();
    assert!(text.starts_with("---"), "{text}");
    app.run_action(crate::keymap::Action::Undo);
    let text = app
        .editor
        .active()
        .unwrap()
        .text()
        .rope()
        .unwrap()
        .to_string();
    assert_eq!(text, "# 标题\n\n正文。\n");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn wasm_fence_renderers_turn_claimed_code_blocks_into_images() {
    let dir = search_folder("momark-wasm-fence");
    let src = dir.join("plugin-src");
    std::fs::create_dir_all(&src).unwrap();
    let tpl =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/plugin-template");
    std::fs::copy(
        tpl.join("momark-plugin.toml"),
        src.join("momark-plugin.toml"),
    )
    .unwrap();
    std::fs::copy(template_wasm(), src.join("plugin.wasm")).unwrap();
    let mut manager = momark_plugins::Manager::open(
        dir.join("plugins"),
        dir.join("data"),
        &crate::app::plugins::BUILTINS,
    );
    let report = manager.install_dir(&src, false).unwrap();
    manager.grant(&report.id).unwrap();

    let note = dir.join("a.md");
    std::fs::write(&note, "# 徽章\n\n```badge\n构建通过\n```\n").unwrap();
    let mut app = app_with(&note, false);
    app.plugins.infos = manager.list();
    app.plugins.manager = Some(manager);
    app.register_fence_renderers_in(dir.join("data"));
    assert!(momark_preview::markdown::fence_plugins::claims("badge"));

    // 渲染出 SVG 文件，并缓存（第二次直接取文件）。
    let first = momark_preview::markdown::fence_plugins::render("badge", "构建通过\n", false)
        .expect("插件渲染出 SVG");
    let svg = std::fs::read_to_string(&first).unwrap();
    assert!(svg.contains("<svg"), "{svg}");
    let again =
        momark_preview::markdown::fence_plugins::render("badge", "构建通过\n", false).unwrap();
    assert_eq!(first, again);

    // 关掉插件：语言不再被认领，代码块照常显示源码。
    app.plugins.infos.iter_mut().for_each(|p| p.enabled = false);
    app.register_fence_renderers_in(dir.join("data"));
    assert!(!momark_preview::markdown::fence_plugins::claims("badge"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// 右栏「文档」档（同 1.x）：最近打开的文件在编辑区右侧分屏打开，右栏收起；可合并分屏。
#[test]
fn doc_tab_opens_a_recent_file_in_a_right_split() {
    let dir = sample_folder("right-panel-doc");
    let mut app = app_with(&dir.join("short.rs"), false);
    let other = dir.join("README.md");
    std::fs::write(&other, "# 另一篇\n").unwrap();
    app.state.recent_files = vec![other.clone()];
    app.run_action(crate::keymap::Action::RightPanelDoc);
    app.right_panel.motion = None;
    app.relayout();
    paint(&mut app);
    assert!(app.right_panel.open);
    assert_eq!(app.right_panel.tab, PanelTab::Doc);
    assert!(
        app.hits
            .right_panel
            .iter()
            .any(|(_, h)| *h == PanelHit::DocRecent(0)),
        "最近打开列表里有这个文件"
    );
    assert!(
        app.hits
            .right_panel
            .iter()
            .any(|(_, h)| *h == PanelHit::DocOpen)
    );

    app.click_right_panel(PanelHit::DocRecent(0));
    assert!(app.editor.panes.is_split());
    let opened = app.editor.active().unwrap().path.clone().unwrap();
    assert!(opened.ends_with("right-panel-doc/README.md"), "{opened:?}");
    assert!(app.right_panel.open, "右栏保持展开，单栏承载分屏文档");

    app.click_right_panel(PanelHit::DocUnsplit);
    assert!(!app.editor.panes.is_split());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn momark_annotation_card_floats_under_the_selection_and_saves_a_phrase() {
    let dir = search_folder("momark-annotate-card");
    let note = dir.join("prd.md");
    std::fs::write(&note, DOC).unwrap();
    let store = dir.join("annotations-store");
    let mut app = app_with(&note, false);
    app.annotations.use_store_dir(&store);
    let text = app
        .editor
        .active()
        .unwrap()
        .text()
        .rope()
        .unwrap()
        .to_string();
    let byte = text.find("第二段").unwrap();
    let from = text[..byte].chars().count();
    app.editor.active_mut().unwrap().selection = momark_core::Selection::new(from, from + 3);
    // 锚点现在直接查排版结果（见 `App::annotation_anchor_rect`），不再靠手动摆一个假的
    // `ime.cursor`；选区工具栏（含「标注」按钮）只在预览模式下出现，真实点击「标注」前
    // 文档必然已经在预览模式——先切过去、画一帧，让排版结果落到 `session.layout`。
    app.set_preview_mode(PreviewMode::Preview);
    paint(&mut app);
    app.run_selection_tool(crate::app::preview::markdown::toolbar::Tool::Annotate);
    // 1.x `muya-annotation-request` → `annotationStore.REVEAL()`：卡片浮在选区下方创建的
    // 同时，右栏背后也已切到标注档并展开（不等保存后才切，卡片收起时面板已经候在那）。
    assert!(app.right_panel.open, "1.x 创建时也展开右栏");
    assert_eq!(
        app.right_panel.tab,
        crate::app::right_panel::PanelTab::Annotations,
        "1.x 切到标注档"
    );
    assert_eq!(app.focus, Focus::AnnotationNote);
    let anchor = {
        let rope = app.editor.active().unwrap().text().rope().unwrap();
        app.annotation_anchor_rect(rope.char_to_byte(from + 3))
            .expect("选区末尾应查得到排版位置")
    };
    paint(&mut app);
    let (card, parts) = app.hits.annotation_card.clone().expect("画出卡片");
    assert!(card.y > anchor.y, "卡片在选区下方");
    let chip = parts
        .iter()
        .find(|(_, p)| *p == crate::app::AnnCardPart::Chip(0))
        .map(|(r, _)| *r)
        .unwrap();
    super::click(&mut app, (chip.x + chip.w / 2.0, chip.y + chip.h / 2.0));
    // 1.x：点胶囊先落印，100ms 后才真正保存（`tick_annotation_card`）。
    std::thread::sleep(std::time::Duration::from_millis(120));
    app.tick_annotation_card();
    let list = app.annotations.current();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].note, "看不懂，优化表达");
    assert!(app.annotations.composer.is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

/// 截图：常用语设置弹窗——非空列表、空列表两种状态，浅色/深色各一张，供人工核对视觉效果。
#[test]
#[ignore = "截图，手动运行"]
fn snapshot_phrase_sheet() {
    for dark in [false, true] {
        let theme = if dark { "dark" } else { "light" };
        let dir = search_folder(&format!("momark-phrase-sheet-{theme}"));
        let note = dir.join("prd.md");
        std::fs::write(&note, DOC).unwrap();
        let store = dir.join("annotations-store");
        let mut app = app_with(&note, dark);
        app.annotations.use_store_dir(&store);
        let text = app
            .editor
            .active()
            .unwrap()
            .text()
            .rope()
            .unwrap()
            .to_string();
        let byte = text.find("第二段").unwrap();
        let from = text[..byte].chars().count();
        app.editor.active_mut().unwrap().selection = momark_core::Selection::new(from, from + 3);
        app.set_preview_mode(PreviewMode::Preview);
        paint(&mut app);
        app.run_selection_tool(crate::app::preview::markdown::toolbar::Tool::Annotate);
        app.open_phrase_sheet();
        // 入场 200ms 淡入在测试机上常常一帧内就画完，立刻截图会拍到刚打开、尚未淡入的
        // 透明瞬间（深色主题在本机复现过：弹窗完全拍不到）；把入场时刻往前拨过
        // PHRASE_OPEN，截的是动画结束后的稳态，与其它截图测试回拨时间戳的惯例一致。
        app.annotations.phrase_sheet.as_mut().unwrap().opened = std::time::Instant::now()
            - crate::app::annotations::PHRASE_OPEN
            - std::time::Duration::from_millis(50);
        shoot(&mut app, &format!("phrase-sheet-filled-{theme}"));

        // 清空列表，看空状态（大号「添加常用语」+「或恢复默认的四条」）。
        app.set_quick_phrases(Vec::new());
        shoot(&mut app, &format!("phrase-sheet-empty-{theme}"));

        // 就地编辑第一条，确认多行输入框与字数提示。
        app.set_quick_phrases(
            crate::app::annotations::DEFAULT_QUICK_PHRASES
                .iter()
                .map(|s| (*s).to_owned())
                .collect(),
        );
        app.start_phrase_edit(0);
        shoot(&mut app, &format!("phrase-sheet-editing-{theme}"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// 「只看有变化」只隐藏「未改动」——删除、改写、待比对都要留着（1.x `visibleItems`）；
/// 默认关闭。
#[test]
fn only_changed_toggle_hides_unchanged_history_items() {
    use crate::app::annotations::HistoryStatus;

    let dir = search_folder("momark-history-only-changed");
    let note = dir.join("prd.md");
    let text = "前文。\n\n第一句内容。\n\n第二句内容。\n\n后文。\n";
    std::fs::write(&note, text).unwrap();
    let store = dir.join("annotations-store");
    let mut app = app_with(&note, false);
    app.annotations.use_store_dir(&store);

    let annotate = |app: &mut App, needle: &str, note_text: &str| {
        let text = app
            .editor
            .active()
            .unwrap()
            .text()
            .rope()
            .unwrap()
            .to_string();
        let byte = text.find(needle).unwrap();
        let from = text[..byte].chars().count();
        let to = from + needle.chars().count();
        app.editor.active_mut().unwrap().selection = momark_core::Selection::new(from, to);
        app.run_selection_tool(crate::app::preview::markdown::toolbar::Tool::Annotate);
        app.edit_field(|f| f.insert(note_text));
        app.commit_annotation();
    };
    annotate(&mut app, "第一句内容", "改第一句");
    annotate(&mut app, "第二句内容", "改第二句");

    // 复制：两条一起进第 1 轮历史。
    app.click_right_panel(PanelHit::AnnCopy);
    assert_eq!(app.annotation_history().len(), 1);
    assert_eq!(app.annotation_history()[0].items.len(), 2);

    // 只改第一句，第二句原样：下一次对比一个「改」一个「未改」。
    let text = app
        .editor
        .active()
        .unwrap()
        .text()
        .rope()
        .unwrap()
        .to_string();
    let byte = text.find("第一句内容").unwrap();
    let from = text[..byte].chars().count();
    let to = from + "第一句内容".chars().count();
    app.editor.active_mut().unwrap().selection = momark_core::Selection::new(from, to);
    app.run(momark_editor::Command::Insert("第一句改动后的内容".into()));

    app.click_right_panel(PanelHit::AnnView(crate::app::annotations::AnnView::History));
    paint(&mut app);
    let history = app.annotation_history();
    let statuses: Vec<HistoryStatus> = history[0].items.iter().map(|i| i.status).collect();
    assert_eq!(
        statuses.iter().filter(|s| **s == HistoryStatus::Changed).count(),
        1,
        "{statuses:?}"
    );
    assert_eq!(
        statuses
            .iter()
            .filter(|s| **s == HistoryStatus::Unchanged)
            .count(),
        1,
        "{statuses:?}"
    );

    // 默认关闭：两条都画出来（`ui.ids` 是本帧实际画出的条目）。
    assert!(!app.annotations.ui.only_changed);
    assert_eq!(app.annotations.ui.ids.len(), 2);

    // 打开开关：只画出「改」的那条。
    app.click_right_panel(PanelHit::AnnOnlyChanged);
    assert!(app.annotations.ui.only_changed);
    paint(&mut app);
    assert_eq!(app.annotations.ui.ids.len(), 1);

    // 关掉开关：恢复两条。
    app.click_right_panel(PanelHit::AnnOnlyChanged);
    paint(&mut app);
    assert_eq!(app.annotations.ui.ids.len(), 2);

    let _ = std::fs::remove_dir_all(&dir);
}

/// 外部批量修改后自动切到历史（1.x `store/annotation.ts` 的 `NOTE_EXTERNAL_RELOAD` +
/// `decideAutoHistory`）：一轮两条都改了算批量，自动切到历史、展开该轮、弹出横幅；
/// 「返回」把右栏恢复到切换之前；「不再自动切换」关掉偏好，之后的外部重载不再触发。
#[test]
fn external_reload_that_changes_a_round_switches_to_history() {
    use crate::app::annotations::AnnView;

    let dir = search_folder("momark-auto-history");
    let note = dir.join("prd.md");
    let text = "前文。\n\n第一句内容。\n\n第二句内容。\n\n后文。\n";
    std::fs::write(&note, text).unwrap();
    let store = dir.join("annotations-store");
    let mut app = app_with(&note, false);
    app.annotations.use_store_dir(&store);
    // 文档打开后路径会规范化（如 macOS `/var` → `/private/var`）；用它而不是 `note` 本身，
    // 与 `watch.rs` 真实传入 `doc.path.clone()` 的情形一致。
    let doc_path = app.editor.active().unwrap().path.clone().unwrap();

    let annotate = |app: &mut App, needle: &str, note_text: &str| {
        let text = app
            .editor
            .active()
            .unwrap()
            .text()
            .rope()
            .unwrap()
            .to_string();
        let byte = text.find(needle).unwrap();
        let from = text[..byte].chars().count();
        let to = from + needle.chars().count();
        app.editor.active_mut().unwrap().selection = momark_core::Selection::new(from, to);
        app.run_selection_tool(crate::app::preview::markdown::toolbar::Tool::Annotate);
        app.edit_field(|f| f.insert(note_text));
        app.commit_annotation();
    };
    annotate(&mut app, "第一句内容", "改第一句");
    annotate(&mut app, "第二句内容", "改第二句");
    app.click_right_panel(PanelHit::AnnCopy);
    assert_eq!(app.annotation_history().len(), 1);
    assert_eq!(app.annotation_history()[0].items.len(), 2);

    // 回到当前档：之后能断言「返回」确实把视图切回这里。
    app.click_right_panel(PanelHit::AnnView(AnnView::Current));
    assert_eq!(app.annotations.ui.view, AnnView::Current);

    // 正文被替换之前：记下候选条目「现在的样子」做基线（对应 1.x `loadChange` 调用
    // `NOTE_EXTERNAL_RELOAD` 的时机）。
    app.sync_annotations();
    app.note_external_annotation_reload(&doc_path);

    // 「外部修改」：两句都改了（agent 批量改写），模拟内容被整篇替换。
    let replace = |app: &mut App, needle: &str, with: &str| {
        let text = app
            .editor
            .active()
            .unwrap()
            .text()
            .rope()
            .unwrap()
            .to_string();
        let byte = text.find(needle).unwrap();
        let from = text[..byte].chars().count();
        let to = from + needle.chars().count();
        app.editor.active_mut().unwrap().selection = momark_core::Selection::new(from, to);
        app.run(momark_editor::Command::Insert(with.into()));
    };
    replace(&mut app, "第一句内容", "第一句被 agent 改写的内容");
    replace(&mut app, "第二句内容", "第二句被 agent 改写的内容");

    // 下一次同步（对应 1.x 的 `evaluateExternal`）判定两条都改了，达标，自动切到历史。
    assert!(app.sync_annotations());
    assert_eq!(app.annotations.ui.view, AnnView::History);
    let shown = app.annotations.auto_history.clone().expect("应当弹出自动切换横幅");
    assert_eq!(shown.round, 1);
    assert_eq!(shown.counts, (2, 0, 0), "两条都是「改」");
    assert!(app.history_round_open(1, Some(1)), "命中的轮次应当展开");

    // 「返回」：恢复到切换之前的子视图。
    app.click_right_panel(PanelHit::AnnAutoHistoryRestore);
    assert_eq!(app.annotations.ui.view, AnnView::Current);
    assert!(app.annotations.auto_history.is_none());

    // 重新触发一次，这次点「不再自动切换」。
    app.sync_annotations();
    app.note_external_annotation_reload(&doc_path);
    replace(&mut app, "第一句被 agent 改写的内容", "第一句又被改写一次");
    replace(&mut app, "第二句被 agent 改写的内容", "第二句又被改写一次");
    app.sync_annotations();
    assert!(app.annotations.auto_history.is_some());
    app.click_right_panel(PanelHit::AnnAutoHistoryDisable);
    assert!(app.annotations.auto_history.is_none());
    assert_eq!(app.config.annotation_auto_history, Some(false));

    // 关掉之后：同样的批量改动不再触发。
    app.sync_annotations();
    app.note_external_annotation_reload(&doc_path);
    replace(&mut app, "第一句又被改写一次", "第三次改写");
    replace(&mut app, "第二句又被改写一次", "第三次改写");
    app.sync_annotations();
    assert!(
        app.annotations.auto_history.is_none(),
        "关闭偏好后不应再自动切换"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// 「已复制文本」抽屉（1.x 归档菜单里的 `copiedText` 项）：没有复制过时打不开；复制后能从菜单
/// 打开，点遮罩/`Esc`/关闭图标/底部「关闭」都收起，点内容区不收起；内容足够长时能滚动，且挡住
/// 下层滚动。
#[test]
fn copied_text_drawer_opens_scrolls_and_closes() {
    let dir = search_folder("momark-copied-drawer");
    let note = dir.join("prd.md");
    std::fs::write(&note, "正文\n").unwrap();
    let mut app = app_with(&note, false);

    // 没有复制过文本：菜单里本就没有这一项，直接拿着这个 hit 点也打不开（防御）。
    assert!(app.annotations.copied_text.is_none());
    app.click_right_panel(PanelHit::AnnCopiedTextOpen);
    assert!(!app.copied_drawer_open());

    // 模拟「复制全部」落下的全文：够长，折行后会超过视口，需要滚动。
    let long = (0..80)
        .map(|i| format!("第 {i} 行：这是一条用来撑满抽屉、测试折行与滚动的标注文本。"))
        .collect::<Vec<_>>()
        .join("\n");
    app.annotations.copied_text = Some(long);

    app.click_right_panel(PanelHit::AnnMenu);
    assert!(app.annotations.ui.menu_open);
    app.click_right_panel(PanelHit::AnnCopiedTextOpen);
    assert!(app.copied_drawer_open());
    assert!(
        !app.annotations.ui.menu_open,
        "点「已复制文本」应顺带收起归档菜单"
    );

    paint(&mut app);
    assert!(
        app.annotations.copied_drawer_scroll_max > 0.0,
        "80 行长文本折行后应超过视口，需要能滚动"
    );

    // 滚轮：鼠标在内容区内才滚；最大值由上一帧的折行高度回填，超界自动夹住。
    // 滚轮位移向下滚动为负（与 `scroll_target_by` 的约定一致）。
    let l = crate::app::annotations::copied_drawer_layout(app.layout.window);
    let inside = (
        l.content.x + l.content.w / 2.0,
        l.content.y + l.content.h / 2.0,
    );
    assert!(app.scroll_copied_drawer(inside, -40.0));
    assert_eq!(app.annotations.copied_drawer_scroll, 40.0);
    assert!(app.scroll_copied_drawer(inside, -1_000_000.0));
    assert_eq!(
        app.annotations.copied_drawer_scroll,
        app.annotations.copied_drawer_scroll_max
    );
    // 鼠标不在内容区（抽屉仍模态）：挡住下层滚动，但不滚自己。
    let scroll_before = app.annotations.copied_drawer_scroll;
    assert!(app.scroll_copied_drawer((0.0, 0.0), 40.0));
    assert_eq!(app.annotations.copied_drawer_scroll, scroll_before);

    // 点遮罩（卡片以外）收起。
    app.copied_drawer_mouse_down(0.0, 0.0);
    assert!(!app.copied_drawer_open());

    // 重新打开，`Esc` 收起。
    app.open_copied_drawer();
    assert!(app.copied_drawer_open());
    app.copied_drawer_key(&winit::keyboard::Key::Named(
        winit::keyboard::NamedKey::Escape,
    ));
    assert!(!app.copied_drawer_open());

    // 重新打开：点内容区不收起；点头部关闭图标收起。
    app.open_copied_drawer();
    paint(&mut app);
    let l = crate::app::annotations::copied_drawer_layout(app.layout.window);
    app.copied_drawer_mouse_down(l.content.x + 4.0, l.content.y + 4.0);
    assert!(app.copied_drawer_open(), "点内容区不应收起");
    app.copied_drawer_mouse_down(
        l.close_icon.x + l.close_icon.w / 2.0,
        l.close_icon.y + l.close_icon.h / 2.0,
    );
    assert!(!app.copied_drawer_open());

    // 重新打开：点底部「关闭」按钮收起。
    app.open_copied_drawer();
    paint(&mut app);
    let l = crate::app::annotations::copied_drawer_layout(app.layout.window);
    app.copied_drawer_mouse_down(
        l.footer_close.x + l.footer_close.w / 2.0,
        l.footer_close.y + l.footer_close.h / 2.0,
    );
    assert!(!app.copied_drawer_open());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn annotation_badges_follow_document_order_across_formats_and_paragraphs() {
    use momark_richtext::{DecorationKind, MarkStyle};
    let dir = search_folder("momark-body-badges");
    let note = dir.join("正文.md");
    let text = format!(
        "# 序号\n\n**首字**以及{}\n\n下一段文字。\n\n最后一条。\n",
        "换行文字".repeat(20)
    );
    std::fs::write(&note, &text).unwrap();
    let mut app = app_with(&note, false);
    app.annotations.use_store_dir(&dir.join("store"));
    app.config.ui_animations = Some(false);
    app.set_preview_mode(PreviewMode::Preview);
    super::preview::settle(&mut app);
    let revision = app.editor.active().unwrap().revision;
    // 倒序标注。第一条从隐藏的加粗分隔符开始，跨格式、折行和段落。
    for (start, end) in [("最后", "一条"), ("**首字", "文字。")] {
        let from = text[..text.find(start).unwrap()].chars().count();
        let to = text[..text.find(end).unwrap()].chars().count();
        app.editor.active_mut().unwrap().selection = momark_core::Selection::new(from, to);
        app.start_annotation();
        app.save_annotation_card(Some(0));
        assert!(app.editor.active().unwrap().selection.is_empty());
        super::preview::settle(&mut app);
    }
    assert_eq!(app.editor.active().unwrap().revision, revision);
    let list = app.annotations.current();
    assert_eq!(list.len(), 2);
    let marks = app
        .annotations
        .deco_ids
        .iter()
        .map(|id| {
            let dec = app.preview.markdown.session.decorations.get(*id).unwrap();
            let DecorationKind::Mark {
                style:
                    MarkStyle::Annotation {
                        index,
                        first,
                        copied,
                    },
            } = dec.kind
            else {
                panic!("缺少标注")
            };
            (index, first, copied)
        })
        .collect::<Vec<_>>();
    assert_eq!(
        marks,
        [(1, true, false), (1, false, false), (2, true, false)]
    );
    let rects = &app.hits.annotation_marks;
    assert!(rects.len() > 4, "应跨格式、折行、跨段：{rects:?}");
    let pixel = |app: &App, x: f32, y: f32| {
        let img = app.frame.renderer.as_ref().unwrap().image().unwrap();
        img.pixels[(y * SCALE) as usize * img.width as usize + (x * SCALE) as usize]
    };
    // 角标在左上角向外延伸 6px，只取数字上方的实色部分。
    let badge = |app: &App, r: Rect| pixel(app, r.x, r.y - 4.5);
    let first = rects[0];
    let solid = badge(&app, first);
    assert_ne!(solid, pixel(&app, first.x - 10., first.y - 4.5));
    assert_eq!(solid, badge(&app, *rects.last().unwrap()));
    for &r in &rects[1..rects.len() - 1] {
        assert_ne!(solid, badge(&app, r), "重复角标：{r:?}");
    }
    let from = text[..text.find("首字").unwrap()].chars().count();
    app.editor.active_mut().unwrap().selection = momark_core::Selection::new(from, from + 2);
    app.start_annotation();
    // 同 1.x rangesContainSelection：只选首段可以另建一条；编辑时选区须覆盖原首尾段。
    assert!(
        app.annotations
            .composer
            .as_ref()
            .unwrap()
            .fx
            .editing
            .is_none()
    );
    app.cancel_annotation();
    let to = text[..text.find("下一段").unwrap()].chars().count() + 2;
    app.editor.active_mut().unwrap().selection = momark_core::Selection::new(from, to);
    app.start_annotation();
    assert_eq!(
        app.annotations
            .composer
            .as_ref()
            .unwrap()
            .fx
            .editing
            .as_ref(),
        Some(&list[0].id)
    );
    assert_eq!(
        app.annotations
            .annotation_paint(std::time::Instant::now())
            .active,
        Some(1)
    );
    app.save_annotation_card(Some(1));
    paint(&mut app);
    assert_eq!(app.annotations.current().len(), 2, "编辑不会重复新增");
    let bg = pixel(&app, first.x + 3., first.bottom() - 2.);
    app.on_mouse_move(first.x + 3., first.y + 5.);
    paint(&mut app);
    assert_ne!(
        bg,
        pixel(&app, first.x + 3., first.bottom() - 2.),
        "悬停时底色变深"
    );
    app.reveal_annotation(&list[0].id);
    paint(&mut app);
    let fx = app.annotations.annotation_paint(std::time::Instant::now());
    assert_eq!(fx.active, Some(1));
    assert_eq!(fx.pulse, None, "关闭动态效果仍显示焦点环");
    app.copy_pending_annotations();
    app.reveal_history_annotation(&list[0].id);
    paint(&mut app);
    assert!(app.hits.annotation_marks.is_empty());
    assert!(
        !app.annotations
            .annotation_paint(std::time::Instant::now())
            .flash
            .is_empty()
    );
    app.restore_annotation(&list[0].id);
    paint(&mut app);
    assert_ne!(solid, badge(&app, app.hits.annotation_marks[0]));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn folder_filter_pills_have_clear_ends_and_the_panel_casts_a_soft_shadow() {
    use crate::app::workspace::folder_drawer::DrawerHit;
    let dir = search_folder("momark-panel-edges");
    let note = dir.join("note.md");
    std::fs::write(&note, DOC).unwrap();
    for dark in [false, true] {
        let mut app = app_with(&note, dark);
        app.config.ui_animations = Some(false);
        let pixel = |app: &App, x: f32, y: f32| {
            let image = app.frame.renderer.as_ref().unwrap().image().unwrap();
            image.pixels[(y * SCALE) as usize * image.width as usize + (x * SCALE) as usize]
        };
        app.open_folder_drawer();
        for md in [true, false] {
            app.panels.folder_drawer.markdown_only = md;
            paint(&mut app);
            let off = if md { DrawerHit::ChipAll } else { DrawerHit::ChipMarkdown };
            let &(chip, _) = app.panels.folder_drawer.hits.iter().find(|(_, h)| *h == off).unwrap();
            let y = chip.y + chip.h / 2.;
            let base = pixel(&app, chip.x - 2., y);
            for x in [chip.x + 3., chip.right() - 3.] {
                assert_eq!(pixel(&app, x, y), base, "未选中胶囊两端应透出卡片底色");
            }
        }
        app.close_folder_drawer();
        app.show_right_panel_tab(PanelTab::Web);
        paint(&mut app);
        let r = app.layout.right_panel_visible;
        let y = r.y + r.h * 0.5;
        assert_ne!(pixel(&app, r.x - 2., y), pixel(&app, r.x - 20., y));
        assert_ne!(pixel(&app, r.x, y), pixel(&app, r.x + 2., y));
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// 网页档的分隔条热区横跨面板左缘：盖在网页视图上的那一段也必须命中分隔条，能悬停出
/// 拖动光标并按下拖动，而不是被下面的网页视图接走变成选中文档文字。
#[test]
fn web_divider_grabs_inside_the_web_view_area() {
    let dir = search_folder("momark-web-divider");
    let note = dir.join("a.md");
    std::fs::write(&note, "# 标题\n").unwrap();
    let mut app = app_with(&note, false);
    app.run_action(crate::keymap::Action::ToggleRightPanel);
    app.right_panel.motion = None;
    app.relayout();
    paint(&mut app);

    let divider = app.layout.right_panel_divider;
    let panel = app.layout.right_panel;
    let web = app.hits.right_panel_web.expect("网页档记录网页内容区");
    assert!(
        (divider.x - (panel.x - 8.0)).abs() <= 0.51,
        "正文一侧留 8px：{divider:?}"
    );
    assert!(
        (divider.right() - (panel.x + 4.0)).abs() <= 0.51,
        "面板内侧留 4px：{divider:?}"
    );
    assert!(divider.right() > web.x, "热区右半段压到网页视图上");

    // 在网页视图覆盖的那段热区上：悬停是分隔条，按下进入右栏拖动，向左拖能加宽。
    let y = divider.y + divider.h / 2.0;
    let x = divider.right() - 1.0;
    assert!(web.contains(x, y), "({x},{y}) 应在网页内容区内：{web:?}");
    app.on_mouse_move(x, y);
    assert_eq!(app.pointer.hover, Hover::RightPanelDivider);
    let before = app.layout.right_panel.w;
    app.on_mouse_down(MouseButton::Left);
    assert_eq!(app.pointer.drag, Drag::RightPanelDivider);
    app.on_mouse_move(x - 80.0, y);
    assert!(app.layout.right_panel.w > before + 60.0, "向左拖动加宽右栏");
    app.on_mouse_up(MouseButton::Left);
    assert_eq!(app.pointer.drag, Drag::None);
    let _ = std::fs::remove_dir_all(&dir);
}

/// 双击卡片进入就地编辑后，点进输入框应放置光标（而非保持全选），可直接在原位置插入文字。
#[test]
fn clicking_inside_an_annotation_edit_field_places_the_caret_for_in_place_editing() {
    use winit::event::ElementState;
    use winit::keyboard::{Key, KeyCode, KeyLocation, PhysicalKey};
    let dir = search_folder("momark-annotate-edit-caret");
    let note = dir.join("prd.md");
    std::fs::write(&note, DOC).unwrap();
    let store = dir.join("annotations-store");
    let mut app = app_with(&note, false);
    app.annotations.use_store_dir(&store);
    let text = app.editor.active().unwrap().text().rope().unwrap().to_string();
    let byte = text.find("用户可以").unwrap();
    let from = text[..byte].chars().count();
    let to = from + "用户可以在任意页面切换角色".chars().count();
    app.editor.active_mut().unwrap().selection = momark_core::Selection::new(from, to);
    app.run_selection_tool(crate::app::preview::markdown::toolbar::Tool::Annotate);
    let original = "对应文档的gitlab链接，不然不知道说的是什么";
    app.edit_field(|f| f.insert(original));
    app.commit_annotation();
    paint(&mut app);

    // 双击卡片进入就地编辑（初始全选）。
    let card = app
        .hits
        .right_panel
        .iter()
        .find(|(_, h)| matches!(h, PanelHit::AnnCard(_)))
        .map(|(r, _)| *r)
        .expect("卡片");
    let (cx, cy) = (card.x + card.w / 2.0, card.y + card.h / 2.0);
    app.on_mouse_move(cx, cy);
    for _ in 0..2 {
        app.on_mouse_down(MouseButton::Left);
        app.on_mouse_up(MouseButton::Left);
    }
    paint(&mut app);
    assert_eq!(app.focus, Focus::AnnotationEdit);
    assert_eq!(
        app.annotations.ui.editing.as_ref().unwrap().1.selection(),
        (0, original.len())
    );

    // 点进输入框约三分之一处：光标落在文字中间，选区收起。
    let field = app
        .hits
        .right_panel
        .iter()
        .find(|(_, h)| *h == PanelHit::AnnEditField)
        .map(|(r, _)| *r)
        .expect("输入框");
    let (fx, fy) = (field.x + field.w * 0.35, field.y + field.h / 2.0);
    app.on_mouse_move(fx, fy);
    app.on_mouse_down(MouseButton::Left);
    app.on_mouse_up(MouseButton::Left);
    paint(&mut app);
    let (_, edit) = app.annotations.ui.editing.as_ref().unwrap();
    let caret = edit.caret();
    assert_eq!(edit.selection(), (caret, caret), "点击后应收起选区并放置光标");
    assert!(caret > 0 && caret < original.len(), "光标应落在文字中间: {caret}");

    // 在光标处键入字符：原文字保留，只插入新字符。
    let press = crate::app::input::keyboard::KeyPress {
        state: ElementState::Pressed,
        logical_key: Key::Character("X".into()),
        physical_key: PhysicalKey::Code(KeyCode::KeyX),
        location: KeyLocation::Standard,
        text: Some("X".to_owned()),
        repeat: false,
    };
    app.on_key_press(&press, "X", None);
    let updated = app.annotations.ui.editing.as_ref().unwrap().1.text().to_owned();
    assert_eq!(updated.len(), original.len() + 1);
    assert!(updated.contains('X'));
    assert!(updated.starts_with(&original[..caret]));
    assert!(updated.ends_with(&original[caret..]));

    // 保存按钮生效：写回新文案并收起编辑框。
    app.click_right_panel(PanelHit::AnnEditSave);
    assert!(app.annotations.ui.editing.is_none());
    assert_eq!(app.annotations.current()[0].note, updated);
    let _ = std::fs::remove_dir_all(&dir);
}

/// 点击标注备注框的任意一行，光标都应落在点击处的字素边界上。
#[test]
fn clicking_the_annotation_note_places_the_caret_at_the_clicked_character() {
    let dir = search_folder("momark-annotation-note-click");
    let note = dir.join("prd.md");
    std::fs::write(&note, DOC).unwrap();
    let mut app = app_with(&note, false);
    app.annotations.use_store_dir(&dir.join("store"));
    let text = app
        .editor
        .active()
        .unwrap()
        .text()
        .rope()
        .unwrap()
        .to_string();
    let byte = text.find("第二段").unwrap();
    let from = text[..byte].chars().count();
    app.editor.active_mut().unwrap().selection = momark_core::Selection::new(from, from + 3);
    app.set_preview_mode(PreviewMode::Preview);
    paint(&mut app);
    app.run_selection_tool(crate::app::preview::markdown::toolbar::Tool::Annotate);
    let note_text = "第一行备注文字\n第二行备注文字";
    let field = &mut app.annotations.composer.as_mut().unwrap().field;
    field.insert(note_text);
    field.set_caret(0, false);
    paint(&mut app);

    let (_, parts) = app.hits.annotation_card.clone().expect("画出标注卡片");
    let note_rect = parts
        .iter()
        .find(|(_, p)| *p == crate::app::AnnCardPart::Note)
        .map(|(r, _)| *r)
        .unwrap();
    let view = &app.annotations.composer.as_ref().unwrap().field.view;
    let pos = "第一行备注文字\n第二".len();
    let x = view
        .stops
        .iter()
        .zip(&view.rows)
        .find(|((p, _), r)| **r == 1 && *p == pos)
        .map(|((_, x), _)| *x)
        .unwrap();
    let click = (view.origin + x + 0.5, view.top + view.line_height * 1.5);
    assert!(
        note_rect.contains(click.0, click.1),
        "点击位置 {click:?} 应在备注框 {note_rect:?} 内"
    );
    super::click(&mut app, click);
    assert_eq!(
        app.annotations.composer.as_ref().unwrap().field.caret(),
        pos,
        "第二行点击后的光标应落在对应字素边界"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// 常用语弹窗的输入框同样要支持点击定位与拖选。
#[test]
fn phrase_sheet_field_places_the_caret_and_drags_a_selection() {
    let dir = search_folder("momark-phrase-field-click");
    let note = dir.join("prd.md");
    std::fs::write(&note, DOC).unwrap();
    let mut app = app_with(&note, false);
    app.annotations.use_store_dir(&dir.join("store"));
    let byte = DOC.find("第二段").unwrap();
    let from = DOC[..byte].chars().count();
    app.editor.active_mut().unwrap().selection = momark_core::Selection::new(from, from + 3);
    app.set_preview_mode(PreviewMode::Preview);
    paint(&mut app);
    app.run_selection_tool(crate::app::preview::markdown::toolbar::Tool::Annotate);
    app.set_quick_phrases(
        crate::app::annotations::DEFAULT_QUICK_PHRASES
            .iter()
            .map(|s| (*s).to_owned())
            .collect(),
    );
    app.open_phrase_sheet();
    app.start_phrase_edit(0);
    app.annotations.phrase_sheet.as_mut().unwrap().opened = std::time::Instant::now()
        - crate::app::annotations::PHRASE_OPEN
        - std::time::Duration::from_secs(1);
    paint(&mut app);

    let (_, parts) = app.hits.phrase_sheet.clone().expect("画出常用语弹窗");
    let field_rect = parts
        .iter()
        .find(|(_, p)| *p == crate::app::annotations::PhrasePart::Field)
        .map(|(r, _)| *r)
        .unwrap();
    let view = &app
        .annotations
        .phrase_sheet
        .as_ref()
        .unwrap()
        .editing
        .as_ref()
        .unwrap()
        .1
        .view;
    let text = app
        .annotations
        .phrase_sheet
        .as_ref()
        .unwrap()
        .editing
        .as_ref()
        .unwrap()
        .1
        .text()
        .to_owned();
    let target = text[..text.find('优').unwrap()].len();
    let x_at = |pos: usize| view.stops.iter().find(|(p, _)| *p == pos).unwrap().1;
    let y = field_rect.y + field_rect.h / 2.0;
    let first = (view.origin + x_at(target) + 0.5, y);
    let second = (view.origin + x_at(text.len()) - 0.5, y);
    assert!(field_rect.contains(first.0, first.1));
    super::click(&mut app, first);
    let caret = app
        .annotations
        .phrase_sheet
        .as_ref()
        .unwrap()
        .editing
        .as_ref()
        .unwrap()
        .1
        .caret();
    assert_eq!(caret, target, "单击应把光标放到点击位置");

    app.on_mouse_move(first.0, first.1);
    app.on_mouse_down_with_click_count(winit::event::MouseButton::Left, Some(1));
    app.on_mouse_move(second.0, second.1);
    let selection = app
        .annotations
        .phrase_sheet
        .as_ref()
        .unwrap()
        .editing
        .as_ref()
        .unwrap()
        .1
        .selection();
    app.on_mouse_up(winit::event::MouseButton::Left);
    assert_eq!(
        selection,
        (target, text.len()),
        "在输入框内拖动应选中一段文字"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// 地址栏已处于编辑态时，再次点击应移动光标，不应重新全选。
#[test]
fn clicking_an_already_editing_address_bar_moves_the_caret() {
    let dir = search_folder("momark-address-click");
    let note = dir.join("a.md");
    std::fs::write(&note, "# 标题\n").unwrap();
    let mut app = app_with(&note, false);
    app.run_action(crate::keymap::Action::ToggleRightPanel);
    app.right_panel.motion = None;
    app.relayout();
    app.click_right_panel(PanelHit::Address);
    app.edit_field(|f| {
        f.set_text("example.com/path");
        f.set_caret(0, false);
        true
    });
    paint(&mut app);
    let address = app
        .hits
        .right_panel
        .iter()
        .find(|(_, h)| *h == PanelHit::Address)
        .map(|(r, _)| *r)
        .expect("地址栏命中区域");
    let view = &app.right_panel.address.as_ref().unwrap().view;
    let target = "example.com/".len();
    let x = view
        .stops
        .iter()
        .find(|(p, _)| *p == target)
        .map(|(_, x)| *x)
        .unwrap();
    let click = (view.origin + x + 0.5, view.area.y + view.area.h / 2.0);
    assert!(
        address.contains(click.0, click.1),
        "点击位置 {click:?} 应在地址栏 {address:?} 内"
    );
    super::click(&mut app, click);
    assert_eq!(app.focus, Focus::Address);
    let field = app.right_panel.address.as_ref().unwrap();
    assert_eq!(field.caret(), target, "第二次点击应定位光标");
    assert!(field.selection().0 == field.selection().1, "不应保持全选");
    let _ = std::fs::remove_dir_all(&dir);
}
