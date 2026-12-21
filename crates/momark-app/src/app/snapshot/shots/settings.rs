//! 截图的测试：设置浮层、快捷键一页、格式化一页，格式化出错和安装说明。

use super::*;

#[test]
#[ignore = "截图，手动运行"]
fn snapshot_settings() {
    let dir = search_folder("settings-shot");

    for (tag, dark) in [("light", false), ("dark", true)] {
        let mut app = app_with(&dir.join("short.rs"), dark);
        app.theme_choice = ThemeChoice::Auto;
        app.config.editor_font = Some("Menlo".to_owned());
        app.open_settings();
        paint(&mut app);

        // 第一页「通用」，鼠标停在分类栏的「编辑器」上。
        let (x, y) = settings_point(&app, SettingsPart::Page(SettingsPage::Editor));
        app.on_mouse_move(x, y);
        shoot(&mut app, &format!("settings-{tag}"));

        // 切换到「编辑器」页，鼠标停在字号的加号上。
        app.settings_show_page(SettingsPage::Editor);
        let (x, y) = settings_point(&app, SettingsPart::Increase(Setting::EditorSize));
        app.on_mouse_move(x, y);
        shoot(&mut app, &format!("settings-editor-{tag}"));

        // 用键盘移到 Tab 宽度一项上。
        for _ in 0..2 {
            app.settings_move(true);
        }
        app.on_mouse_move(4.0, 4.0);
        shoot(&mut app, &format!("settings-keyboard-{tag}"));

        // 修改字体名，输入系统中不存在的名称。
        app.settings_start_editing(Setting::EditorFont);
        app.edit_field(|f| {
            f.select_all();
            f.insert("Comic Sanz")
        });
        app.settings_commit_field();
        shoot(&mut app, &format!("settings-error-{tag}"));

        // 离开输入框：输入退回原值，出错原因仍留在该行。
        app.settings_leave_field();
        shoot(&mut app, &format!("settings-error-left-{tag}"));

        // 窗口很矮时，卡片缩小到窗口以内，内容区域改为滚动。
        app.settings.error = None;
        app.frame.renderer = Some(
            Renderer::offscreen(820.0, 420.0, SCALE, app.palette.frame_bg, None, None).unwrap(),
        );
        app.relayout();
        shoot(&mut app, &format!("settings-small-{tag}"));
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[ignore = "截图，手动运行"]
fn snapshot_keys_page() {
    use crate::keymap::{KeyCode, Mods, Stroke};

    for (tag, dark) in [("light", false), ("dark", true)] {
        let mut app = blank_app(dark);
        app.open_settings();
        app.settings_show_page(SettingsPage::Keys);
        app.on_mouse_move(4.0, 4.0);
        shoot(&mut app, &format!("keys-{tag}"));

        // 按名称搜索。
        app.edit_field(|f| f.insert("路径"));
        shoot(&mut app, &format!("keys-search-{tag}"));

        // 录制按键：按下 ⌘K，列出以 ⌘K 开头的组合键。
        app.toggle_recording();
        app.keys_page_stroke(Stroke {
            key: KeyCode::Char('k'),
            mods: if cfg!(target_os = "macos") {
                Mods::META
            } else {
                Mods::CTRL
            },
        });
        shoot(&mut app, &format!("keys-record-{tag}"));
    }
}

#[test]
#[ignore = "截图，手动运行"]
fn snapshot_settings_terminal() {
    use crate::app::terminal::shells::ShellChoice;

    let dir = search_folder("settings-terminal-shot");
    for (tag, dark) in [("light", false), ("dark", true)] {
        let mut app = app_with(&dir.join("short.rs"), dark);
        app.config.terminal_enabled = Some(true);
        app.open_settings();
        // 检测到的 shell 换成固定的几个，截图不随机器变化。
        let shell = |name: &str, command: &str| ShellChoice {
            name: name.to_owned(),
            command: command.to_owned(),
        };
        app.terminal.shells = vec![
            shell("zsh", "/bin/zsh"),
            shell("bash", "/opt/homebrew/bin/bash"),
            shell(
                "Git Bash",
                r#""C:\Program Files\Git\bin\bash.exe" --login -i"#,
            ),
        ];
        app.config.terminal_size = Some(13.0);
        app.settings_show_page(SettingsPage::Terminal);
        app.on_mouse_move(4.0, 4.0);
        shoot(&mut app, &format!("settings-terminal-{tag}"));

        // 「默认 Shell」的菜单：系统默认和检测到的 shell，副标题是启动命令。
        app.settings_open_menu(Setting::TerminalShell);
        shoot(&mut app, &format!("settings-terminal-shell-{tag}"));
        app.overlays.context_menu = None;

        // 自定义命令：没有设置时输入框为空，以淡色显示填写提示。
        app.settings_start_editing(Setting::TerminalShell);
        shoot(&mut app, &format!("settings-terminal-custom-{tag}"));
        app.settings_cancel_field();

        // 滚动到底：开关一组和 Meta 键。
        app.settings_scroll_by(-1000.0);
        shoot(&mut app, &format!("settings-terminal-bottom-{tag}"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[ignore = "截图，手动运行"]
fn snapshot_english() {
    // 切换的是整个进程的界面语言，只能单独运行，结束时恢复源语言。
    momark_i18n::set_locale(momark_i18n::Locale::EnUs);
    let dir = search_folder("english-shot");

    let mut app = app_with(&dir.join("short.rs"), false);
    app.config.editor_font = Some("Menlo".to_owned());
    shoot(&mut app, "english-editor");

    app.config.terminal_enabled = Some(true);
    app.open_settings();
    shoot(&mut app, "english-settings");
    for page in [
        SettingsPage::Appearance,
        SettingsPage::Editor,
        SettingsPage::Workspace,
        SettingsPage::ImportExport,
        SettingsPage::Terminal,
        SettingsPage::Keys,
    ] {
        app.settings_show_page(page);
        shoot(
            &mut app,
            &format!("english-settings-{}", page.title().to_lowercase()),
        );
    }

    momark_i18n::set_locale(momark_i18n::Locale::SOURCE);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[ignore = "截图，手动运行"]
fn snapshot_general_settings() {
    let dir = search_folder("settings-general-shot");
    for (tag, dark) in [("light", false), ("dark", true)] {
        let mut app = app_with(&dir.join("short.rs"), dark);
        app.open_settings();
        app.settings_show_page(SettingsPage::General);
        *app.link.shared.update_state.borrow_mut() =
            crate::momark::UpdateState::Found("0.1.400".into());
        paint(&mut app);
        let (x, y) = settings_point(&app, SettingsPart::Action(Setting::Updates));
        app.on_mouse_move(x, y);
        shoot(&mut app, &format!("settings-general-{tag}"));

        // 不支持应用内更新：只写明原因，没有按钮；鼠标停在一个链接上。
        *app.link.shared.update_state.borrow_mut() = crate::momark::UpdateState::Off;
        app.settings_open_result(Setting::Repository);
        let (x, y) = settings_point(&app, SettingsPart::Link(Setting::Repository));
        app.on_mouse_move(x, y);
        shoot(&mut app, &format!("settings-general-off-{tag}"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// 截图：界面缩放为 125%、150%、200% 时的窗口和设置（`zoom-<百分比>`、`zoom-<百分比>-settings`）。
///
/// 窗口的物理尺寸不变，界面、编辑区和终端一同放大。
#[test]
#[ignore = "截图，手动运行"]
fn snapshot_zoom() {
    let dir = search_folder("zoom-shot");
    for zoom in [125, 150, 200] {
        let mut app = app_with(&dir.join("short.rs"), false);
        app.config.terminal_enabled = Some(true);
        app.set_zoom(zoom);
        app.on_mouse_move(4.0, 4.0);
        shoot(&mut app, &format!("zoom-{zoom}"));
        app.open_settings();
        shoot(&mut app, &format!("zoom-{zoom}-settings"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// 截图：分类栏顶部的搜索框，搜索「字号」时各页的结果（`settings-search-*`），以及没有匹配时
/// 的说明（`settings-search-empty-*`）。
#[test]
#[ignore = "截图，手动运行"]
fn snapshot_settings_search() {
    let dir = search_folder("settings-search-shot");
    for (tag, dark) in [("light", false), ("dark", true)] {
        let mut app = app_with(&dir.join("short.rs"), dark);
        app.config.terminal_enabled = Some(true);
        app.open_settings();
        app.on_mouse_move(4.0, 4.0);
        shoot(&mut app, &format!("settings-search-idle-{tag}"));

        app.focus_settings_search();
        app.edit_field(|f| f.insert("字号"));
        shoot(&mut app, &format!("settings-search-{tag}"));

        app.edit_field(|f| {
            f.set_text("没有这一项");
            true
        });
        shoot(&mut app, &format!("settings-search-empty-{tag}"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// 插件页：内置官方插件、待授权的第三方插件、可回退的已安装插件。
#[test]
#[ignore = "截图，手动运行"]
fn snapshot_plugins_page() {
    let dir = search_folder("plugins-shot");
    let root = dir.join("momark-plugins");
    let make = |id: &str, version: &str, webview: bool| {
        let src = root.join("src").join(format!("{id}-{version}"));
        std::fs::create_dir_all(&src).unwrap();
        let mut toml = format!(
            "schema_version = 1\nid = \"{id}\"\nname = \"{}\"\nversion = \"{version}\"\nauthor = \"社区作者\"\ndescription = \"{}\"\n",
            if webview {
                "思维导图"
            } else {
                "字数统计增强"
            },
            if webview {
                "给文档加上思维导图视图，支持折叠与导出 PNG。"
            } else {
                "在状态栏显示阅读时长与段落数。"
            }
        );
        if webview {
            toml.push_str("\n[[contributes.panels]]\nid = \"map\"\ntitle = \"思维导图\"\nlocation = \"right\"\nrunner = { kind = \"wasm\", program = \"plugin.wasm\" }\n");
            std::fs::write(src.join("plugin.wasm"), b"\0asm\x01\0\0\0").unwrap();
            toml.push_str("\n[permissions]\nwebview = true\nstorage = true\nnetwork = [\"https://api.example.com\"]\n");
        }
        std::fs::write(src.join("momark-plugin.toml"), toml).unwrap();
        src
    };
    for (tag, dark) in [("light", false), ("dark", true)] {
        let _ = std::fs::remove_dir_all(&root);
        let mut manager = momark_plugins::Manager::open(
            root.join("installed-root"),
            root.join("data"),
            &crate::app::plugins::BUILTINS,
        );
        manager
            .install_dir(&make("acme.mindmap", "0.3.0", true), false)
            .unwrap();
        manager
            .install_dir(&make("lin.wordcount", "1.1.0", false), false)
            .unwrap();
        manager
            .install_dir(&make("lin.wordcount", "1.2.0", false), false)
            .unwrap();
        let mut app = app_with(&dir.join("short.rs"), dark);
        app.plugins.infos = manager.list();
        app.plugins.manager = Some(manager);
        app.open_settings();
        app.settings_show_page(SettingsPage::Extensions);
        app.on_mouse_move(4.0, 4.0);
        shoot(&mut app, &format!("settings-plugins-{tag}"));
        let body = app.settings_layout().body;
        app.settings.scroll = app.extensions_layout(body).max_scroll();
        shoot(&mut app, &format!("settings-plugins-scrolled-{tag}"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// 墨记右栏：网页档（两页、加载中）与标注档。网页本体是系统网页视图，离屏截图里只有外壳。
#[test]
#[ignore = "截图，手动运行"]
fn snapshot_right_panel() {
    let dir = search_folder("right-panel-shot");
    for (tag, dark) in [("light", false), ("dark", true)] {
        let mut app = app_with(&dir.join("short.rs"), dark);
        app.right_panel.open = true;
        app.right_panel.new_page("https://www.rust-lang.org/learn");
        app.right_panel.new_page("https://example.com/");
        for page in &mut app.right_panel.pages {
            page.loading = false;
        }
        app.right_panel.pages[0].title = "Learn Rust".to_owned();
        app.right_panel.active = 0;
        app.relayout();
        paint(&mut app);
        shoot(&mut app, &format!("right-panel-web-{tag}"));
        app.right_panel.tab = crate::app::right_panel::PanelTab::Annotations;
        paint(&mut app);
        shoot(&mut app, &format!("right-panel-annotations-{tag}"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// 墨记标注：右栏「标注」档的输入卡片与列表，正文里的高亮。
#[test]
#[ignore = "截图，手动运行"]
fn snapshot_annotations() {
    let dir = search_folder("annotations-shot");
    let note = dir.join("prd.md");
    std::fs::write(
        &note,
        "# 第一章 概述\n\n用户可以在任意页面切换角色，系统根据当前角色实时刷新权限。\n\n## 1.1 权限模型\n\n管理员可以查看全部数据，普通成员只能看到自己创建的条目。\n",
    )
    .unwrap();
    for (tag, dark) in [("light", false), ("dark", true)] {
        let mut app = app_with(&note, dark);
        app.annotations
            .use_store_dir(&dir.join(format!("store-{tag}")));
        let text = app
            .editor
            .active()
            .unwrap()
            .text()
            .rope()
            .unwrap()
            .to_string();
        let add = |app: &mut App, quote: &str, note: &str| {
            let byte = text.find(quote).unwrap();
            let from = text[..byte].chars().count();
            app.editor.active_mut().unwrap().selection =
                momark_core::Selection::new(from, from + quote.chars().count());
            app.start_annotation();
            app.edit_field(|f| f.insert(note));
            app.commit_annotation();
        };
        add(
            &mut app,
            "在任意页面切换角色",
            "改成「随时在顶栏切换」，和设计稿一致",
        );
        add(
            &mut app,
            "普通成员只能看到自己创建的条目",
            "补充：团队管理员可以看到本团队的条目",
        );
        // 再起一条，停在输入卡片上。
        let byte = text.find("实时刷新权限").unwrap();
        let from = text[..byte].chars().count();
        app.editor.active_mut().unwrap().selection = momark_core::Selection::new(from, from + 6);
        app.start_annotation();
        app.right_panel.motion = None;
        app.relayout();
        paint(&mut app);
        shoot(&mut app, &format!("annotations-{tag}"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// 墨记窗口外壳：横线标题轨、常驻标题轨、浮动文件抽屉。
#[test]
#[ignore = "截图，手动运行"]
fn snapshot_momark_shell() {
    let dir = search_folder("momark-shell-shot");
    let note = dir.join("prd.md");
    std::fs::write(
        &note,
        "# 第一章 概述\n\n用户可以在任意页面切换角色。\n\n## 1.1 权限模型\n\n管理员可以查看全部数据。\n\n## 1.2 角色切换\n\n切换后实时刷新。\n\n### 1.2.1 细则\n\n正文。\n",
    )
    .unwrap();
    for (tag, dark) in [("light", false), ("dark", true)] {
        let mut app = app_with(&note, dark);
        app.set_sidebar(false);
        app.panels.sidebar.motion = None;
        app.relayout();
        paint(&mut app);
        shoot(&mut app, &format!("shell-rail-{tag}"));
        app.toggle_heading_rail_pinned();
        app.relayout();
        paint(&mut app);
        shoot(&mut app, &format!("shell-rail-pinned-{tag}"));
        app.toggle_heading_rail_pinned();
        app.toggle_folder_drawer();
        app.relayout();
        paint(&mut app);
        shoot(&mut app, &format!("shell-drawer-{tag}"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// 墨记浮层：右键菜单与右上角提示条（同 1.x 的 `.rp-pop` 与 `.mt-notification`）。
#[test]
#[ignore = "截图，手动运行"]
fn snapshot_momark_overlays() {
    use crate::app::NoticeKind;
    let dir = search_folder("momark-overlays-shot");
    let note = dir.join("note.md");
    std::fs::write(
        &note,
        "# 浮层\n\n一段正文，用来在上面点右键。\n\n第二段。\n",
    )
    .unwrap();
    for (tag, dark) in [("light", false), ("dark", true)] {
        let mut app = app_with(&note, dark);
        app.set_sidebar(false);
        app.panels.sidebar.motion = None;
        app.relayout();
        paint(&mut app);
        app.notify(NoticeKind::Done, "已复制到剪贴板");
        app.notice.entering = None;
        let area = app.preview.markdown.area;
        app.context_click(area.x + 120.0, area.y + 90.0);
        paint(&mut app);
        if let Some(rect) = app.popup().map(|p| p.levels[0].row_rects[1]) {
            app.on_mouse_move(rect.x + 30.0, rect.y + rect.h / 2.0);
        }
        paint(&mut app);
        shoot(&mut app, &format!("overlays-{tag}"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// 右栏「文档」档的空态（同 1.x `docMode.vue`）。
#[test]
#[ignore = "截图，手动运行"]
fn snapshot_momark_doc_tab() {
    let dir = search_folder("momark-doc-tab-shot");
    let note = dir.join("note.md");
    std::fs::write(&note, "# 文档档\n\n正文。\n").unwrap();
    let recent: Vec<_> = ["需求说明.md", "会议纪要.md", "周报.md"]
        .iter()
        .map(|n| {
            let p = dir.join(n);
            std::fs::write(&p, "# x\n").unwrap();
            p
        })
        .collect();
    for (tag, dark) in [("light", false), ("dark", true)] {
        let mut app = app_with(&note, dark);
        app.set_sidebar(false);
        app.panels.sidebar.motion = None;
        app.state.recent_files = recent.clone();
        app.run_action(crate::keymap::Action::RightPanelDoc);
        app.right_panel.motion = None;
        app.relayout();
        paint(&mut app);
        paint(&mut app);
        shoot(&mut app, &format!("doc-tab-{tag}"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[ignore = "截图，手动运行"]
fn snapshot_momark_annotations() {
    let dir = search_folder("momark-annotations-shot");
    let note = dir.join("prd.md");
    let doc = "# 第一章 概述\n\n用户可以在任意页面切换角色，系统根据当前角色实时刷新权限。\n\n第二段内容，需要补充异常处理的说明。\n\n第三段：上线计划与回滚方案。\n";
    std::fs::write(&note, doc).unwrap();
    for (tag, dark) in [("light", false), ("dark", true)] {
        let mut app = app_with(&note, dark);
        app.annotations
            .use_store_dir(&dir.join(format!("store-{tag}")));
        app.set_sidebar(false);
        app.panels.sidebar.motion = None;
        let add = |app: &mut App, quote: &str, note: &str| {
            let text = app
                .editor
                .active()
                .unwrap()
                .text()
                .rope()
                .unwrap()
                .to_string();
            let byte = text.find(quote).unwrap();
            let from = text[..byte].chars().count();
            let to = from + quote.chars().count();
            app.editor.active_mut().unwrap().selection = momark_core::Selection::new(from, to);
            app.start_annotation();
            app.edit_field(|f| f.insert(note));
            app.commit_annotation();
        };
        add(&mut app, "任意页面切换角色", "改成「随时」");
        app.copy_pending_annotations();
        add(
            &mut app,
            "补充异常处理",
            "列出三类异常：网络、权限、超时，并说明每类的兜底提示文案",
        );
        add(&mut app, "回滚方案", "回滚要写明触发条件");
        app.open_global_note();
        app.edit_field(|f| f.insert("整体再精简一些"));
        app.save_global_note();
        app.right_panel.motion = None;
        app.annotations.ui.entering.clear();
        app.relayout();
        paint(&mut app);
        paint(&mut app);
        shoot(&mut app, &format!("annotations-{tag}"));
        app.set_annotation_view(crate::app::annotations::AnnView::History);
        app.annotations.ui.seg_motion = None;
        paint(&mut app);
        shoot(&mut app, &format!("annotations-history-{tag}"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[ignore = "截图，手动运行"]
fn snapshot_momark_annotation_card() {
    let dir = search_folder("momark-annotation-card-shot");
    let note = dir.join("prd.md");
    std::fs::write(&note, "# 第一章 概述\n\n用户可以在任意页面切换角色，系统根据当前角色实时刷新权限。\n\n第二段内容。\n").unwrap();
    for (tag, dark) in [("light", false), ("dark", true)] {
        let mut app = app_with(&note, dark);
        app.ui_tokens.is_momark = true;
        app.annotations
            .use_store_dir(&dir.join(format!("store-{tag}")));
        app.set_sidebar(false);
        app.panels.sidebar.motion = None;
        paint(&mut app);
        let text = app
            .editor
            .active()
            .unwrap()
            .text()
            .rope()
            .unwrap()
            .to_string();
        let byte = text.find("任意页面").unwrap();
        let from = text[..byte].chars().count();
        app.editor.active_mut().unwrap().selection = momark_core::Selection::new(from, from + 8);
        paint(&mut app);
        if app.ime.cursor.is_none() {
            app.ime.cursor = Some(momark_render::Rect::new(400.0, 120.0, 1.0, 20.0));
        }
        app.run_selection_tool(crate::app::preview::markdown::toolbar::Tool::Annotate);
        paint(&mut app);
        shoot(&mut app, &format!("annotation-card-{tag}"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}
