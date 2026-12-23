use super::*;

fn copy_dir_recursive(src: &Path, dst: &Path) {
    std::fs::create_dir_all(dst).unwrap();
    for entry in std::fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir_recursive(&src_path, &dst_path);
        } else {
            std::fs::copy(&src_path, &dst_path).unwrap();
        }
    }
}

fn copy_canonical_example(tag: &str) -> (PathBuf, PathBuf) {
    let dir = sample_folder(tag);
    let root = dir.join("Sound & Acoustics Lab");
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/public/example");
    copy_dir_recursive(&src, &root);
    (dir, root)
}

fn showcase_app(dark: bool, locale: momark_i18n::Locale) -> App {
    momark_i18n::set_locale(locale);
    let mut app = blank_app(dark);
    app.panels.sidebar.legacy_chrome = false;
    app.restore_panel_width();
    app.restore_sidebar_for_window();
    App::apply_preview_state(&mut app.editor, &app.state);
    app
}

fn settle_markdown_and_images(app: &mut App) {
    for _ in 0..8 {
        app.wait_for_markdown();
        paint(app);
    }
}

#[test]
#[ignore = "generate README showcase screenshots"]
fn shoot_readme_showcase() {
    use momark_editor::PreviewMode;

    let (dir, root) = copy_canonical_example("momark-readme-showcase");
    let sampling_note = root.join("Sampling, Nyquist & Aliasing.md");
    let json_path = root.join("studio-rig-routing.json");

    // 1. Hero: Paper-card library home (light theme)
    let mut home_app = showcase_app(false, momark_i18n::Locale::EnUs);
    home_app.open_path(&root);
    paint(&mut home_app);
    shoot(&mut home_app, "readme-home");

    // 2. Live-formatted Markdown writing (light theme)
    let mut write_app = showcase_app(false, momark_i18n::Locale::EnUs);
    write_app.open_path(&root);
    write_app.open_path(&sampling_note);
    paint(&mut write_app);
    write_app.set_preview_mode(PreviewMode::Preview);
    settle_markdown_and_images(&mut write_app);
    shoot(&mut write_app, "readme-write");

    // 3. Quick Search + Dark theme
    let mut search_app = showcase_app(true, momark_i18n::Locale::EnUs);
    search_app.open_path(&root);
    search_app.open_path(&sampling_note);
    paint(&mut search_app);
    search_app.set_preview_mode(PreviewMode::Preview);
    settle_markdown_and_images(&mut search_app);
    search_app.open_notebook_search();
    paint(&mut search_app);
    search_app.edit_field(|f| f.insert("Harmonic"));
    paint(&mut search_app);
    settle_markdown_and_images(&mut search_app);
    shoot(&mut search_app, "readme-search-dark");

    // 4. Local Reference Preview: Interactive JSON Graph (light theme)
    let mut ref_app = showcase_app(false, momark_i18n::Locale::EnUs);
    ref_app.open_path(&root);
    ref_app.open_path(&json_path);
    paint(&mut ref_app);
    ref_app.set_preview_mode(PreviewMode::Preview);
    ref_app.advance_previews();
    ref_app.wait_for_json();
    paint(&mut ref_app);
    shoot(&mut ref_app, "readme-reference");

    momark_i18n::set_locale(momark_i18n::Locale::SOURCE);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
#[ignore = "generate website showcase screenshots"]
fn shoot_site_showcase() {
    use momark_editor::PreviewMode;

    let (dir, root) = copy_canonical_example("momark-site-showcase");
    let prose_note = root.join("Harmonic Series & Temperament.md");
    let math_note = root.join("Sampling, Nyquist & Aliasing.md");
    let code_note = root.join("Synthesis DSP/Zero-Allocation Biquad Filter in Rust.md");
    let cjk_note = root.join("Acoustics/房间三维驻波与小空间声学治理.md");
    let focus_note = root.join("Music Theory/为什么大七和弦听起来松弛.md");
    let json_path = root.join("studio-rig-routing.json");
    let csv_path = root.join("acoustic-room-sweep.csv");

    // 1. home
    let mut app = showcase_app(false, momark_i18n::Locale::EnUs);
    app.open_path(&root);
    paint(&mut app);
    shoot(&mut app, "home");

    // 2. prose (with vintage harmonic engraving plate)
    let mut app = showcase_app(false, momark_i18n::Locale::EnUs);
    app.open_path(&root);
    app.open_path(&prose_note);
    paint(&mut app);
    app.set_preview_mode(PreviewMode::Preview);
    settle_markdown_and_images(&mut app);
    shoot(&mut app, "prose");

    // 3. math (YAML properties, Callout, LaTeX, Mermaid flowchart, table)
    let mut app = showcase_app(false, momark_i18n::Locale::EnUs);
    app.open_path(&root);
    app.open_path(&math_note);
    paint(&mut app);
    app.set_preview_mode(PreviewMode::Preview);
    settle_markdown_and_images(&mut app);
    shoot(&mut app, "math");

    // 4. code (Rust DSP Biquad + checklist, scrolled to show Rust block & checklist)
    let mut app = showcase_app(false, momark_i18n::Locale::EnUs);
    app.open_path(&root);
    app.open_path(&code_note);
    paint(&mut app);
    app.set_preview_mode(PreviewMode::Preview);
    settle_markdown_and_images(&mut app);
    let area = app.preview.markdown.area;
    app.pointer.mouse = (area.x + 80.0, area.y + 80.0);
    app.on_wheel(MouseScrollDelta::PixelDelta(PhysicalPosition::new(
        0.0, -1420.0,
    )));
    settle_markdown_and_images(&mut app);
    shoot(&mut app, "code");

    // 5. cjk (Simplified Chinese UI + CJK typography + room mode equations + SVG)
    let mut app = showcase_app(false, momark_i18n::Locale::ZhCn);
    app.open_path(&root);
    app.open_path(&cjk_note);
    paint(&mut app);
    app.set_preview_mode(PreviewMode::Preview);
    settle_markdown_and_images(&mut app);
    shoot(&mut app, "cjk");

    // 6. source (Collapsed sidebar + syntax-highlighted Rust Markdown source)
    let mut app = showcase_app(false, momark_i18n::Locale::EnUs);
    app.open_path(&root);
    app.open_path(&code_note);
    paint(&mut app);
    app.set_preview_mode(PreviewMode::Source);
    app.set_sidebar(false);
    paint(&mut app);
    shoot(&mut app, "source");

    // 7. focus (Collapsed sidebar + Focus Mode dimming + Typewriter centering on Chinese harmony prose)
    let mut app = showcase_app(false, momark_i18n::Locale::ZhCn);
    app.open_path(&root);
    app.open_path(&focus_note);
    paint(&mut app);
    app.set_preview_mode(PreviewMode::Preview);
    settle_markdown_and_images(&mut app);
    assert!(app.run_action(crate::keymap::Action::MarkdownFocusMode));
    assert!(app.run_action(crate::keymap::Action::MarkdownTypewriterMode));
    app.set_sidebar(false);
    {
        let doc = app.editor.active_mut().unwrap();
        let text = doc.text().rope().unwrap().to_string();
        let needle = "然而一旦把和弦按现代爵士与流行编曲的习惯拉开排列";
        let byte = text.find(needle).unwrap();
        let ch = doc.text().rope().unwrap().byte_to_char(byte);
        doc.selection = momark_core::Selection::point(ch);
    }
    app.start_live_editing();
    app.scroll.keyed = true;
    app.ensure_caret_visible();
    app.scroll.glide = None;
    settle_markdown_and_images(&mut app);
    shoot(&mut app, "focus");

    // 8. search-light (Cmd+P quick search in light mode)
    let mut app = showcase_app(false, momark_i18n::Locale::EnUs);
    app.open_path(&root);
    app.open_path(&math_note);
    paint(&mut app);
    app.set_preview_mode(PreviewMode::Preview);
    settle_markdown_and_images(&mut app);
    app.open_notebook_search();
    paint(&mut app);
    app.edit_field(|f| f.insert("Harmonic"));
    paint(&mut app);
    settle_markdown_and_images(&mut app);
    shoot(&mut app, "search-light");

    // 9. reference (Interactive JSON Graph)
    let mut app = showcase_app(false, momark_i18n::Locale::EnUs);
    app.open_path(&root);
    app.open_path(&json_path);
    paint(&mut app);
    app.set_preview_mode(PreviewMode::Preview);
    app.advance_previews();
    app.wait_for_json();
    paint(&mut app);
    shoot(&mut app, "reference");

    // 10. csv (Full-page 31-band acoustic room sweep CSV table)
    let mut app = showcase_app(false, momark_i18n::Locale::EnUs);
    app.open_path(&root);
    app.open_path(&csv_path);
    paint(&mut app);
    app.set_preview_mode(PreviewMode::Preview);
    app.wait_for_tables();
    paint(&mut app);
    shoot(&mut app, "csv");

    momark_i18n::set_locale(momark_i18n::Locale::SOURCE);
    let _ = std::fs::remove_dir_all(dir);
}

fn copy_canonical_example_zh(tag: &str) -> (PathBuf, PathBuf) {
    let dir = sample_folder(tag);
    let root = dir.join("声音与声学工作台");
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/public/example-zh");
    copy_dir_recursive(&src, &root);
    (dir, root)
}

#[test]
#[ignore = "generate zh-CN README showcase screenshots"]
fn shoot_readme_showcase_zh() {
    use momark_editor::PreviewMode;

    let (dir, root) = copy_canonical_example_zh("momark-readme-showcase-zh");
    let sampling_note = root.join("采样定理、量化噪声与混叠.md");
    let json_path = root.join("studio-rig-routing.json");

    // 1. Hero: Paper-card library home (light theme, zh-CN)
    let mut home_app = showcase_app(false, momark_i18n::Locale::ZhCn);
    home_app.open_path(&root);
    paint(&mut home_app);
    shoot(&mut home_app, "readme-home");

    // 2. Live-formatted Markdown writing (light theme, zh-CN)
    let mut write_app = showcase_app(false, momark_i18n::Locale::ZhCn);
    write_app.open_path(&root);
    write_app.open_path(&sampling_note);
    paint(&mut write_app);
    write_app.set_preview_mode(PreviewMode::Preview);
    settle_markdown_and_images(&mut write_app);
    shoot(&mut write_app, "readme-write");

    // 3. Quick Search + Dark theme (zh-CN)
    let mut search_app = showcase_app(true, momark_i18n::Locale::ZhCn);
    search_app.open_path(&root);
    search_app.open_path(&sampling_note);
    paint(&mut search_app);
    search_app.set_preview_mode(PreviewMode::Preview);
    settle_markdown_and_images(&mut search_app);
    search_app.open_notebook_search();
    paint(&mut search_app);
    search_app.edit_field(|f| f.insert("泛音"));
    paint(&mut search_app);
    settle_markdown_and_images(&mut search_app);
    shoot(&mut search_app, "readme-search-dark");

    // 4. Local Reference Preview: Interactive JSON Graph (light theme, zh-CN)
    let mut ref_app = showcase_app(false, momark_i18n::Locale::ZhCn);
    ref_app.open_path(&root);
    ref_app.open_path(&json_path);
    paint(&mut ref_app);
    ref_app.set_preview_mode(PreviewMode::Preview);
    ref_app.advance_previews();
    ref_app.wait_for_json();
    paint(&mut ref_app);
    shoot(&mut ref_app, "readme-reference");

    momark_i18n::set_locale(momark_i18n::Locale::SOURCE);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
#[ignore = "generate zh-CN website showcase screenshots"]
fn shoot_site_showcase_zh() {
    use momark_editor::PreviewMode;

    let (dir, root) = copy_canonical_example_zh("momark-site-showcase-zh");
    let prose_note = root.join("泛音列、纯律与十二平均律.md");
    let math_note = root.join("采样定理、量化噪声与混叠.md");
    let code_note = root.join("合成器与 DSP/用 Rust 实现零分配双二阶滤波器.md");
    let cjk_note = root.join("声学与波谱/房间三维驻波与小空间声学治理.md");
    let focus_note = root.join("乐理与和声/为什么大七和弦听起来松弛.md");
    let json_path = root.join("studio-rig-routing.json");
    let csv_path = root.join("acoustic-room-sweep.csv");

    // 1. home
    let mut app = showcase_app(false, momark_i18n::Locale::ZhCn);
    app.open_path(&root);
    paint(&mut app);
    shoot(&mut app, "home");

    // 2. prose
    let mut app = showcase_app(false, momark_i18n::Locale::ZhCn);
    app.open_path(&root);
    app.open_path(&prose_note);
    paint(&mut app);
    app.set_preview_mode(PreviewMode::Preview);
    settle_markdown_and_images(&mut app);
    shoot(&mut app, "prose");

    // 3. math
    let mut app = showcase_app(false, momark_i18n::Locale::ZhCn);
    app.open_path(&root);
    app.open_path(&math_note);
    paint(&mut app);
    app.set_preview_mode(PreviewMode::Preview);
    settle_markdown_and_images(&mut app);
    shoot(&mut app, "math");

    // 4. code
    let mut app = showcase_app(false, momark_i18n::Locale::ZhCn);
    app.open_path(&root);
    app.open_path(&code_note);
    paint(&mut app);
    app.set_preview_mode(PreviewMode::Preview);
    settle_markdown_and_images(&mut app);
    let area = app.preview.markdown.area;
    app.pointer.mouse = (area.x + 80.0, area.y + 80.0);
    app.on_wheel(MouseScrollDelta::PixelDelta(PhysicalPosition::new(
        0.0, -1420.0,
    )));
    settle_markdown_and_images(&mut app);
    shoot(&mut app, "code");

    // 5. cjk
    let mut app = showcase_app(false, momark_i18n::Locale::ZhCn);
    app.open_path(&root);
    app.open_path(&cjk_note);
    paint(&mut app);
    app.set_preview_mode(PreviewMode::Preview);
    settle_markdown_and_images(&mut app);
    shoot(&mut app, "cjk");

    // 6. source
    let mut app = showcase_app(false, momark_i18n::Locale::ZhCn);
    app.open_path(&root);
    app.open_path(&code_note);
    paint(&mut app);
    app.set_preview_mode(PreviewMode::Source);
    app.set_sidebar(false);
    paint(&mut app);
    shoot(&mut app, "source");

    // 7. focus
    let mut app = showcase_app(false, momark_i18n::Locale::ZhCn);
    app.open_path(&root);
    app.open_path(&focus_note);
    paint(&mut app);
    app.set_preview_mode(PreviewMode::Preview);
    settle_markdown_and_images(&mut app);
    assert!(app.run_action(crate::keymap::Action::MarkdownFocusMode));
    assert!(app.run_action(crate::keymap::Action::MarkdownTypewriterMode));
    app.set_sidebar(false);
    {
        let doc = app.editor.active_mut().unwrap();
        let text = doc.text().rope().unwrap().to_string();
        let needle = "然而一旦把和弦按现代爵士与流行编曲的习惯拉开排列";
        let byte = text.find(needle).unwrap();
        let ch = doc.text().rope().unwrap().byte_to_char(byte);
        doc.selection = momark_core::Selection::point(ch);
    }
    app.start_live_editing();
    app.scroll.keyed = true;
    app.ensure_caret_visible();
    app.scroll.glide = None;
    settle_markdown_and_images(&mut app);
    shoot(&mut app, "focus");

    // 8. search-light
    let mut app = showcase_app(false, momark_i18n::Locale::ZhCn);
    app.open_path(&root);
    app.open_path(&math_note);
    paint(&mut app);
    app.set_preview_mode(PreviewMode::Preview);
    settle_markdown_and_images(&mut app);
    app.open_notebook_search();
    paint(&mut app);
    app.edit_field(|f| f.insert("泛音"));
    paint(&mut app);
    settle_markdown_and_images(&mut app);
    shoot(&mut app, "search-light");

    // 9. reference
    let mut app = showcase_app(false, momark_i18n::Locale::ZhCn);
    app.open_path(&root);
    app.open_path(&json_path);
    paint(&mut app);
    app.set_preview_mode(PreviewMode::Preview);
    app.advance_previews();
    app.wait_for_json();
    paint(&mut app);
    shoot(&mut app, "reference");

    // 10. csv
    let mut app = showcase_app(false, momark_i18n::Locale::ZhCn);
    app.open_path(&root);
    app.open_path(&csv_path);
    paint(&mut app);
    app.set_preview_mode(PreviewMode::Preview);
    app.wait_for_tables();
    paint(&mut app);
    shoot(&mut app, "csv");

    momark_i18n::set_locale(momark_i18n::Locale::SOURCE);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
#[ignore = "墨记首页截图"]
fn shoot_native_review() {
    use momark_editor::PreviewMode;
    let base = search_folder("native-review");
    let dir = base.join("文稿/街角图书馆/读者服务/借阅指南");
    std::fs::create_dir_all(&dir).unwrap();
    let note = dir.join("借阅规则.md");
    let doc = "# 街角图书馆\n\n周六，阅览室开始试行自助借还。读者可用借阅卡在门口的机器上办理借书和续借。\n\n## 借阅期限\n\n每张卡可借五本书，借期为三十天。到期前可续借一次。\n\n| 馆藏 | 借期 | 续借 |\n| --- | --- | --- |\n| 图书 | 30 天 | 1 次 |\n| 过刊 | 14 天 | 0 次 |\n\n## 归还图书\n\n闭馆后，请将图书投入北门旁的还书箱。工作人员会在次日开馆前登记。\n\n## 预约取书\n\n收到到馆通知后，请在三天内凭借阅卡到一楼服务台取书。\n";
    std::fs::write(&note, doc).unwrap();
    let mut app = showcase_app(false, momark_i18n::Locale::ZhCn);
    assert!(app.writing_workspace());
    assert_eq!(app.active_theme.meta.id, "momark.light");
    assert!(app.ui_tokens.is_momark);
    app.apply_fonts().unwrap();
    app.annotations.use_store_dir(&base.join("store"));
    app.open_path(&dir);
    app.open_path(&note);
    app.set_sidebar(false);
    app.panels.sidebar.motion = None;
    app.set_preview_mode(PreviewMode::Preview);
    settle_markdown_and_images(&mut app);
    app.toggle_heading_rail_pinned();
    for (quote, text) in [
        ("到期前可续借一次。", "有人预约的书还能续借吗？请补充说明。"),
        (
            "北门旁的还书箱",
            "附一张位置图，方便第一次来馆的读者找到入口。",
        ),
        ("三天内", "遇到闭馆日，取书期限是否顺延？"),
    ] {
        let start = doc[..doc.find(quote).unwrap()].chars().count();
        app.editor.active_mut().unwrap().selection =
            momark_core::Selection::new(start, start + quote.chars().count());
        app.start_annotation();
        app.edit_field(|f| f.insert(text));
        app.commit_annotation();
        paint(&mut app);
    }
    assert!(app.right_panel.open);
    assert!(app.panels.sidebar.heading_rail_pinned);
    std::thread::sleep(std::time::Duration::from_millis(650));
    settle_markdown_and_images(&mut app);
    shoot(&mut app, "native-review");
    let other = dir.join("馆员手册.md");
    std::fs::write(&other, "# 馆员手册\n\n## 续借\n\n有其他读者预约的馆藏，到期后须归还。\n\n## 预约\n\n预约书保留三个开馆日，周一闭馆，保留期顺延。\n\n## 联系读者\n\n到馆当天发送取书通知。\n").unwrap();
    app.state.recent_files = vec![other];
    app.run_action(crate::keymap::Action::RightPanelDoc);
    app.right_panel.motion = None;
    paint(&mut app);
    app.click_right_panel(crate::app::right_panel::PanelHit::DocRecent(0));
    assert!(app.editor.panes.is_split());
    settle_markdown_and_images(&mut app);
    shoot(&mut app, "native-doc");
    let mut settings = showcase_app(false, momark_i18n::Locale::ZhCn);
    settings.apply_fonts().unwrap();
    let manager = momark_plugins::Manager::open(
        base.join("plugins"),
        base.join("data"),
        &crate::app::plugins::BUILTINS,
    );
    settings.plugins.infos = manager.list();
    settings.plugins.manager = Some(manager);
    settings.open_settings();
    settings.settings_show_page(SettingsPage::Extensions);
    settings.on_mouse_move(4.0, 4.0);
    shoot(&mut settings, "native-plugins");
    std::fs::remove_dir_all(base).unwrap();
}
