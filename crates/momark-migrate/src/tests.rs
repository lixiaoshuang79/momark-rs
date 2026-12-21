//! `momark-migrate` 单元测试：所有测试均使用内存 JSON 或临时目录样本，绝不读写用户真实目录。

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use momark_config::{AutoSave, Config, DefaultEol, StartupBehavior, TextWidth, ThemeChoice};
use momark_i18n::{Locale, LocaleChoice};
use serde_json::Value;

use crate::{
    KNOWN_LEGACY_KEYS, MappingQuality, MigrateError, MigrateOptions, UnmappedReason,
    legacy_preferences_path_in, plan_from_file, plan_from_str,
};

/// 已选非墨记主题的现有配置：1.x 的字号、行高偏好只在非墨记主题下生效并迁移。
fn plain_theme() -> Config {
    Config {
        light_theme: Some("momark-day".to_owned()),
        dark_theme: Some("momark-night".to_owned()),
        ..Config::default()
    }
}

#[test]
fn momark_theme_keeps_its_fixed_body_size() {
    let plan = plan_from_str(
        r#"{"theme": "light", "fontSize": 16, "lineHeight": 1.6}"#,
        &Config::default(),
        &default_opts(),
    )
    .expect("解析成功");
    assert_eq!(plan.target_config.markdown_font_size, None);
    assert_eq!(plan.target_config.markdown_line_height, None);
    assert!(
        ["fontSize", "lineHeight"]
            .iter()
            .all(|k| plan.unmapped.iter().any(|u| u.source_key == *k))
    );
}

fn default_opts() -> MigrateOptions {
    MigrateOptions {
        overwrite_existing: false,
        platform_default_eol: DefaultEol::Lf,
    }
}

fn temp_dir(tag: &str) -> PathBuf {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "momark-migrate-test-{}-{}-{n}",
        std::process::id(),
        tag
    ));
    std::fs::create_dir_all(&dir).expect("创建临时测试目录");
    dir
}

#[test]
fn legacy_path_helper_uses_momark_cn_folder() {
    let root = PathBuf::from("/tmp/fake-app-support");
    assert_eq!(
        legacy_preferences_path_in(&root),
        PathBuf::from("/tmp/fake-app-support/墨记/preferences.json")
    );
}

#[test]
fn maps_auto_save_true_and_false() {
    let plan_on = plan_from_str(r#"{"autoSave": true}"#, &Config::default(), &default_opts())
        .expect("解析成功");
    assert_eq!(plan_on.target_config.auto_save, Some(AutoSave::AfterDelay));
    assert_eq!(plan_on.mapped[0].target_key, "editor.autoSave");
    assert_eq!(plan_on.mapped[0].quality, MappingQuality::Approximate);
    assert!(plan_on.mapped[0].will_write);

    let plan_off = plan_from_str(
        r#"{"autoSave": false}"#,
        &Config::default(),
        &default_opts(),
    )
    .expect("解析成功");
    assert_eq!(plan_off.target_config.auto_save, Some(AutoSave::Off));
    assert_eq!(plan_off.mapped[0].quality, MappingQuality::Exact);
}

#[test]
fn maps_title_bar_style() {
    let custom = plan_from_str(
        r#"{"titleBarStyle": "custom"}"#,
        &Config::default(),
        &default_opts(),
    )
    .expect("解析成功");
    assert_eq!(custom.target_config.ui_native_title_bar, Some(false));
    assert_eq!(custom.mapped[0].quality, MappingQuality::Exact);

    let native = plan_from_str(
        r#"{"titleBarStyle": "native"}"#,
        &Config::default(),
        &default_opts(),
    )
    .expect("解析成功");
    assert_eq!(native.target_config.ui_native_title_bar, Some(true));
}

#[test]
fn maps_open_folder_in_new_window() {
    let plan = plan_from_str(
        r#"{"openFolderInNewWindow": true}"#,
        &Config::default(),
        &default_opts(),
    )
    .expect("解析成功");
    assert_eq!(plan.target_config.open_folder_in_new_window, Some(true));
    assert_eq!(plan.mapped[0].target_key, "editor.openFolderInNewWindow");
    assert_eq!(plan.mapped[0].quality, MappingQuality::Exact);
}

#[test]
fn maps_zoom_exact_and_clamped() {
    let exact =
        plan_from_str(r#"{"zoom": 1.25}"#, &Config::default(), &default_opts()).expect("解析成功");
    assert_eq!(exact.target_config.ui_zoom, Some(125));
    assert_eq!(exact.mapped[0].quality, MappingQuality::Exact);

    let low =
        plan_from_str(r#"{"zoom": 0.5}"#, &Config::default(), &default_opts()).expect("解析成功");
    assert_eq!(low.target_config.ui_zoom, Some(70));
    assert_eq!(low.mapped[0].quality, MappingQuality::Approximate);
    assert!(
        low.mapped[0]
            .note
            .as_deref()
            .is_some_and(|n| n.contains("70%"))
    );

    let high =
        plan_from_str(r#"{"zoom": 2.5}"#, &Config::default(), &default_opts()).expect("解析成功");
    assert_eq!(high.target_config.ui_zoom, Some(200));
    assert_eq!(high.mapped[0].quality, MappingQuality::Approximate);
}

#[test]
fn maps_startup_action_and_default_directory() {
    let blank = plan_from_str(
        r#"{"startUpAction": "blank", "defaultDirectoryToOpen": ""}"#,
        &Config::default(),
        &default_opts(),
    )
    .expect("解析成功");
    assert_eq!(
        blank.target_config.startup_behavior,
        Some(StartupBehavior::NewFile)
    );
    assert_eq!(blank.target_config.default_file_location, None);

    let last_folder = plan_from_str(
        r#"{"startUpAction": "openLastFolder"}"#,
        &Config::default(),
        &default_opts(),
    )
    .expect("解析成功");
    assert_eq!(
        last_folder.target_config.startup_behavior,
        Some(StartupBehavior::RestoreFolders)
    );

    let specific_folder = plan_from_str(
        r#"{"startUpAction": "folder", "defaultDirectoryToOpen": "/Users/demo/Notes"}"#,
        &Config::default(),
        &default_opts(),
    )
    .expect("解析成功");
    assert_eq!(
        specific_folder.target_config.startup_behavior,
        Some(StartupBehavior::NewFile)
    );
    assert_eq!(
        specific_folder
            .target_config
            .default_file_location
            .as_deref(),
        Some("/Users/demo/Notes")
    );

    let legacy_last = plan_from_str(
        r#"{"startUpAction": "lastState"}"#,
        &Config::default(),
        &default_opts(),
    )
    .expect("解析成功");
    assert_eq!(
        legacy_last.target_config.startup_behavior,
        Some(StartupBehavior::RestoreFolders)
    );

    let legacy_all = plan_from_str(
        r#"{"startUpAction": "restoreAll"}"#,
        &Config::default(),
        &default_opts(),
    )
    .expect("解析成功");
    assert_eq!(
        legacy_all.target_config.startup_behavior,
        Some(StartupBehavior::RestoreFilesAndFolders)
    );
}

#[test]
fn maps_restore_layout_and_tab_bar_visibility() {
    let plan = plan_from_str(
        r#"{"restoreLayoutState": false, "tabBarVisibility": false}"#,
        &Config::default(),
        &default_opts(),
    )
    .expect("解析成功");
    assert_eq!(plan.target_config.restore_window, Some(false));
    assert_eq!(plan.target_config.ui_persistent_tabs, Some(false));
    assert_eq!(plan.mapped.len(), 2);

    let plan_show = plan_from_str(
        r#"{"tabBarVisibility": true}"#,
        &Config::default(),
        &default_opts(),
    )
    .expect("解析成功");
    assert_eq!(plan_show.target_config.ui_persistent_tabs, Some(true));
    assert_eq!(plan_show.mapped[0].quality, MappingQuality::Exact);
}

#[test]
fn maps_language_supported_fallback_and_unsupported() {
    let zh = plan_from_str(
        r#"{"language": "zh-CN"}"#,
        &Config::default(),
        &default_opts(),
    )
    .expect("解析成功");
    assert_eq!(
        zh.target_config.language,
        Some(LocaleChoice::Fixed(Locale::ZhCn))
    );
    assert_eq!(zh.mapped[0].quality, MappingQuality::Exact);

    let en = plan_from_str(r#"{"language": "en"}"#, &Config::default(), &default_opts())
        .expect("解析成功");
    assert_eq!(
        en.target_config.language,
        Some(LocaleChoice::Fixed(Locale::EnUs))
    );
    assert_eq!(en.mapped[0].quality, MappingQuality::Exact);

    let tw = plan_from_str(
        r#"{"language": "zh-TW"}"#,
        &Config::default(),
        &default_opts(),
    )
    .expect("解析成功");
    assert_eq!(
        tw.target_config.language,
        Some(LocaleChoice::Fixed(Locale::ZhCn))
    );
    assert_eq!(tw.mapped[0].quality, MappingQuality::Approximate);

    let auto = plan_from_str(
        r#"{"language": "auto"}"#,
        &Config::default(),
        &default_opts(),
    )
    .expect("解析成功");
    assert_eq!(auto.target_config.language, Some(LocaleChoice::Auto));

    let ja = plan_from_str(r#"{"language": "ja"}"#, &Config::default(), &default_opts())
        .expect("解析成功");
    assert_eq!(ja.target_config.language, None);
    assert_eq!(ja.unmapped.len(), 1);
    assert_eq!(ja.unmapped[0].reason, UnmappedReason::UnsupportedValue);
}

#[test]
fn maps_theme_follow_system_and_claude_pair() {
    let plan = plan_from_str(
        r#"{
            "followSystemTheme": true,
            "theme": "claude-light",
            "lightModeTheme": "claude-light",
            "darkModeTheme": "claude-dark"
        }"#,
        &Config::default(),
        &default_opts(),
    )
    .expect("解析成功");
    assert_eq!(plan.target_config.theme, Some(ThemeChoice::Auto));
    assert_eq!(
        plan.target_config.light_theme.as_deref(),
        Some("momark-light")
    );
    assert_eq!(
        plan.target_config.dark_theme.as_deref(),
        Some("momark-dark")
    );
    assert!(plan.unmapped.is_empty());
}

#[test]
fn maps_theme_fixed_dark_classic_and_third_party_fallback() {
    let classic = plan_from_str(
        r#"{
            "followSystemTheme": false,
            "theme": "dark",
            "lightModeTheme": "light",
            "darkModeTheme": "dark"
        }"#,
        &Config::default(),
        &default_opts(),
    )
    .expect("解析成功");
    assert_eq!(classic.target_config.theme, Some(ThemeChoice::Dark));
    assert_eq!(
        classic.target_config.dark_theme.as_deref(),
        Some("momark-dark")
    );
    assert_eq!(
        classic.target_config.light_theme.as_deref(),
        Some("momark-light")
    );

    // 第三方配色（dracula）保留深色极性，但具体主题名进入 unmapped 提示回退
    let dracula = plan_from_str(
        r#"{
            "followSystemTheme": false,
            "theme": "dracula"
        }"#,
        &Config::default(),
        &default_opts(),
    )
    .expect("解析成功");
    assert_eq!(dracula.target_config.theme, Some(ThemeChoice::Dark));
    assert_eq!(dracula.target_config.dark_theme, None);
    assert_eq!(dracula.unmapped.len(), 1);
    assert_eq!(dracula.unmapped[0].source_key, "theme");
    assert_eq!(dracula.unmapped[0].reason, UnmappedReason::UnsupportedValue);
}

#[test]
fn maps_typography_fonts_sizes_line_height_and_width() {
    // 默认 Anthropic 与 ui-monospace 走 DefaultAligned，不覆写主题/系统默认
    let defaults = plan_from_str(
        r#"{
            "editorFontFamily": "Anthropic",
            "codeFontFamily": "ui-monospace",
            "editorLineWidth": ""
        }"#,
        &Config::default(),
        &default_opts(),
    )
    .expect("解析成功");
    assert_eq!(defaults.target_config.markdown_body_font, None);
    assert_eq!(defaults.target_config.editor_font, None);
    assert_eq!(defaults.target_config.markdown_content_width, None);
    assert_eq!(defaults.write_count(), 0);
    assert_eq!(defaults.mapped.len(), 3);
    assert!(
        defaults
            .mapped
            .iter()
            .all(|item| item.quality == MappingQuality::DefaultAligned)
    );

    // 自定义字体、字号、行高、像素宽度
    let custom = plan_from_str(
        r#"{
            "editorFontFamily": "PingFang SC",
            "fontSize": 18,
            "lineHeight": 1.75,
            "editorLineWidth": "820px",
            "codeFontFamily": "JetBrains Mono",
            "codeFontSize": 15,
            "codeBlockLineNumbers": true
        }"#,
        &plain_theme(),
        &default_opts(),
    )
    .expect("解析成功");
    assert_eq!(
        custom.target_config.markdown_body_font.as_deref(),
        Some("PingFang SC")
    );
    assert_eq!(custom.target_config.markdown_font_size, Some(18.0));
    assert_eq!(custom.target_config.markdown_line_height, Some(1.75));
    assert_eq!(custom.target_config.markdown_content_width, Some(820));
    assert_eq!(custom.target_config.markdown_text_width, None);
    assert_eq!(
        custom.target_config.editor_font.as_deref(),
        Some("JetBrains Mono")
    );
    assert_eq!(custom.target_config.editor_size, Some(15.0));
    assert_eq!(custom.target_config.markdown_code_line_numbers, Some(true));

    // 100% 映射为 TextWidth::Full
    let full = plan_from_str(
        r#"{"editorLineWidth": "100%"}"#,
        &Config::default(),
        &default_opts(),
    )
    .expect("解析成功");
    assert_eq!(
        full.target_config.markdown_text_width,
        Some(TextWidth::Full)
    );
    assert_eq!(full.target_config.markdown_content_width, None);

    // 80ch 记为 UnsupportedValue；85% 映射为百分比宽度
    let ch = plan_from_str(
        r#"{"editorLineWidth": "80ch"}"#,
        &Config::default(),
        &default_opts(),
    )
    .expect("解析成功");
    assert_eq!(ch.unmapped.len(), 1);
    assert_eq!(ch.unmapped[0].reason, UnmappedReason::UnsupportedValue);

    let pct = plan_from_str(
        r#"{"editorLineWidth": "85%"}"#,
        &Config::default(),
        &default_opts(),
    )
    .expect("解析成功");
    assert!(pct.unmapped.is_empty());
    assert_eq!(pct.target_config.markdown_content_width_percent, Some(85));
    assert_eq!(pct.target_config.markdown_content_width, None);

    // 宽度超限钳制
    let clamped_px = plan_from_str(
        r#"{"editorLineWidth": "300px"}"#,
        &Config::default(),
        &default_opts(),
    )
    .expect("解析成功");
    assert_eq!(clamped_px.target_config.markdown_content_width, Some(400));
    assert_eq!(clamped_px.mapped[0].quality, MappingQuality::Approximate);
}

#[test]
fn maps_editing_and_file_representation_fields() {
    let plan = plan_from_str(
        r#"{
            "autoPairMarkdownSyntax": false,
            "tabSize": 2,
            "endOfLine": "crlf",
            "trimTrailingNewline": 1
        }"#,
        &Config::default(),
        &default_opts(),
    )
    .expect("解析成功");
    assert_eq!(plan.target_config.markdown_auto_pair, Some(false));
    assert_eq!(plan.target_config.tab_width, Some(2));
    assert_eq!(
        plan.target_config.default_line_ending,
        Some(DefaultEol::CrLf)
    );
    assert_eq!(plan.target_config.insert_final_newline, Some(true));

    // endOfLine = "default" 遵循 MigrateOptions::platform_default_eol
    let win_opts = MigrateOptions {
        overwrite_existing: false,
        platform_default_eol: DefaultEol::CrLf,
    };
    let eol_default = plan_from_str(
        r#"{"endOfLine": "default", "trimTrailingNewline": 2}"#,
        &Config::default(),
        &win_opts,
    )
    .expect("解析成功");
    assert_eq!(
        eol_default.target_config.default_line_ending,
        Some(DefaultEol::CrLf)
    );
    assert_eq!(eol_default.target_config.insert_final_newline, Some(false));
}

#[test]
fn maps_image_folder_and_exclusions() {
    let enabled = plan_from_str(
        r#"{
            "imageInsertAction": "folder",
            "imagePreferRelativeDirectory": true,
            "imageRelativeDirectoryName": "${filename}.assets",
            "treePathExcludePatterns": ["node_modules", "*.tmp"],
            "searchExclusions": ["*.tmp", "dist/**"]
        }"#,
        &Config::default(),
        &default_opts(),
    )
    .expect("解析成功");
    assert_eq!(
        enabled.target_config.markdown_image_folder.as_deref(),
        Some("${filename}.assets")
    );
    assert_eq!(
        enabled.target_config.files_exclude,
        vec![
            "node_modules".to_owned(),
            "*.tmp".to_owned(),
            "dist/**".to_owned(),
        ]
    );
    assert!(enabled.unmapped.is_empty());

    // 未开启相对目录 + imageInsertAction=upload
    let upload = plan_from_str(
        r#"{
            "imageInsertAction": "upload",
            "imagePreferRelativeDirectory": false,
            "imageRelativeDirectoryName": "assets"
        }"#,
        &Config::default(),
        &default_opts(),
    )
    .expect("解析成功");
    assert_eq!(upload.target_config.markdown_image_folder, None);
    assert_eq!(upload.unmapped.len(), 1);
    assert_eq!(upload.unmapped[0].source_key, "imageInsertAction");
    assert_eq!(upload.unmapped[0].reason, UnmappedReason::PluginFeature);
}

#[test]
fn respects_overwrite_existing_option() {
    let existing = Config {
        markdown_font_size: Some(20.0),
        markdown_custom_font_size: Some(false),
        tab_width: Some(2),
        ..plain_theme()
    };
    let sample = r#"{"fontSize": 16, "tabSize": 4, "codeBlockLineNumbers": true}"#;

    let keep = plan_from_str(sample, &existing, &default_opts()).expect("解析成功");
    assert_eq!(keep.target_config.markdown_font_size, Some(20.0));
    assert_eq!(keep.target_config.tab_width, Some(2));
    assert_eq!(keep.target_config.markdown_code_line_numbers, Some(true));
    assert_eq!(keep.write_count(), 1);
    assert!(
        keep.mapped
            .iter()
            .any(|m| m.target_key == "markdown.fontSize" && m.existing_conflict && !m.will_write)
    );

    let overwrite = plan_from_str(
        sample,
        &existing,
        &MigrateOptions {
            overwrite_existing: true,
            ..default_opts()
        },
    )
    .expect("解析成功");
    assert_eq!(overwrite.target_config.markdown_font_size, Some(16.0));
    assert_eq!(
        overwrite.target_config.markdown_custom_font_size,
        Some(true)
    );
    assert_eq!(overwrite.target_config.tab_width, Some(4));
    assert_eq!(overwrite.write_count(), 3);
}

#[test]
fn covers_all_81_known_legacy_keys_with_zero_unknowns() {
    // 构造包含 1.x schema.json + static/preference.json 全部 81 个键的完整样本
    let full_sample_str = r#"{
        "annotationAutoHistory": true,
        "annotationEnabled": true,
        "annotationQuickPhrases": ["看不懂，优化表达", "删掉"],
        "autoCheck": false,
        "autoGuessEncoding": true,
        "autoNormalizeLineEndings": false,
        "autoPairBracket": true,
        "autoPairMarkdownSyntax": true,
        "autoPairQuote": true,
        "autoSave": false,
        "autoSaveDelay": 5000,
        "bulletListMarker": "-",
        "codeBlockLineNumbers": false,
        "codeFontFamily": "SF Mono",
        "codeFontSize": 14,
        "customCss": "",
        "darkModeTheme": "claude-dark",
        "defaultDirectoryToOpen": "",
        "defaultEncoding": "utf8",
        "editorFontFamily": "Anthropic",
        "editorLineWidth": "100%",
        "endOfLine": "default",
        "fileSortBy": "created",
        "fileSortOrder": "asc",
        "followSystemTheme": true,
        "fontSize": 16,
        "footnote": false,
        "frontmatterType": "-",
        "headingRailPinned": false,
        "hideLinkPopup": false,
        "hideQuickInsertHint": false,
        "hideScrollbar": false,
        "imageInsertAction": "upload",
        "imageInsertBehavior": "render",
        "imagePreferRelativeDirectory": false,
        "imageRelativeDirectoryBase": "file",
        "imageRelativeDirectoryName": "assets",
        "imageUploaderEnabled": true,
        "imageUploaderService": "picgo",
        "isGitlabCompatibilityEnabled": false,
        "isHtmlEnabled": true,
        "language": "zh-CN",
        "lastOpenedFolder": "",
        "lightModeTheme": "claude-light",
        "lineHeight": 1.6,
        "listIndentation": 1,
        "openFilesInNewWindow": false,
        "openFolderInNewWindow": false,
        "openedFilesInSidebar": true,
        "orderListDelimiter": ".",
        "plantumlServer": "https://www.plantuml.com/plantuml",
        "preferHeadingStyle": "atx",
        "preferLooseListItem": true,
        "restoreLayoutState": true,
        "rightPanelRatio": 0.3,
        "rightSplitRatio": 0.5,
        "searchExclusions": [],
        "searchFollowSymlinks": true,
        "searchIncludeHidden": false,
        "searchMaxFileSize": "",
        "searchNoIgnore": false,
        "sequenceTheme": "hand",
        "sourceCodeModeEnabled": false,
        "spellcheckerEnabled": false,
        "spellcheckerLanguage": "en-US",
        "spellcheckerNoUnderline": false,
        "startUpAction": "blank",
        "superSubScript": false,
        "tabBarVisibility": true,
        "tabSize": 4,
        "textDirection": "ltr",
        "theme": "claude-light",
        "titleBarStyle": "custom",
        "treePathExcludePatterns": [],
        "trimTrailingNewline": 2,
        "trimUnnecessaryCodeBlockEmptyLines": true,
        "turboMode": false,
        "watcherUsePolling": false,
        "wordWrapInToc": false,
        "wrapCodeBlocks": false,
        "zoom": 1.0
    }"#;
    let full_sample: Value = serde_json::from_str(full_sample_str).expect("合法 JSON");

    let obj = full_sample.as_object().expect("JSON 对象");
    assert_eq!(obj.len(), 81);
    assert_eq!(KNOWN_LEGACY_KEYS.len(), 81);
    let known: HashSet<&str> = KNOWN_LEGACY_KEYS.iter().copied().collect();
    for key in obj.keys() {
        assert!(known.contains(key.as_str()), "遗漏已知键 {key}");
    }

    let plan = plan_from_str(
        &full_sample.to_string(),
        &Config::default(),
        &default_opts(),
    )
    .expect("完整样本解析成功");

    // 所有 81 个键都必须被准确分类，不能出现 UnknownKey、InvalidValue 或遗漏
    let mut accounted: HashSet<&str> = HashSet::new();
    for item in &plan.mapped {
        for key in &item.source_keys {
            accounted.insert(key.as_str());
        }
    }
    for item in &plan.unmapped {
        accounted.insert(item.source_key.as_str());
        assert_ne!(
            item.reason,
            UnmappedReason::UnknownKey,
            "已知键 {} 不应归类为 UnknownKey",
            item.source_key
        );
        assert_ne!(
            item.reason,
            UnmappedReason::InvalidValue,
            "合法样本键 {} 不应归类为 InvalidValue",
            item.source_key
        );
    }
    assert_eq!(
        accounted.len(),
        81,
        "全部 81 个 1.x 键都应出现在 mapped 或 unmapped 清单中"
    );

    // 验证生成的 Config 写出后可被 momark-config 零警告无损读回
    let serialized = plan.target_config.to_json();
    let (reparsed, problems) = Config::parse(&serialized);
    assert!(
        problems.is_empty(),
        "迁移后的 config.json 回读出现问题：{problems:?}\n{serialized}"
    );
    assert_eq!(reparsed, plan.target_config);
}

#[test]
fn handles_invalid_values_unknown_keys_and_parse_errors() {
    assert!(matches!(
        plan_from_str("not json", &Config::default(), &default_opts()),
        Err(MigrateError::InvalidJson(_))
    ));
    assert!(matches!(
        plan_from_str("[1, 2, 3]", &Config::default(), &default_opts()),
        Err(MigrateError::RootNotObject)
    ));

    let mixed = r#"{
        "autoSave": "yes",
        "zoom": -1,
        "tabSize": 2.5,
        "legacyMysteryKey": 42
    }"#;
    let plan = plan_from_str(mixed, &Config::default(), &default_opts()).expect("容错解析");
    assert_eq!(plan.write_count(), 0);
    assert!(
        plan.unmapped
            .iter()
            .any(|u| { u.source_key == "autoSave" && u.reason == UnmappedReason::InvalidValue })
    );
    assert!(
        plan.unmapped
            .iter()
            .any(|u| { u.source_key == "zoom" && u.reason == UnmappedReason::InvalidValue })
    );
    assert!(
        plan.unmapped
            .iter()
            .any(|u| { u.source_key == "tabSize" && u.reason == UnmappedReason::InvalidValue })
    );
    assert!(
        plan.unmapped.iter().any(|u| {
            u.source_key == "legacyMysteryKey" && u.reason == UnmappedReason::UnknownKey
        })
    );
}

#[test]
fn file_plan_is_read_only_and_apply_roundtrips_cleanly() {
    let dir = temp_dir("roundtrip");
    let legacy_file = dir.join("preferences.json");
    let target_file = dir.join("momark-config.json");

    let legacy_json = r#"{
  "autoSave": true,
  "zoom": 1.125,
  "language": "zh-CN",
  "followSystemTheme": true,
  "lightModeTheme": "claude-light",
  "darkModeTheme": "claude-dark",
  "fontSize": 17,
  "lineHeight": 1.65,
  "editorLineWidth": "760px",
  "codeFontFamily": "SF Mono",
  "codeFontSize": 14,
  "codeBlockLineNumbers": true,
  "autoPairMarkdownSyntax": true,
  "tabSize": 2,
  "endOfLine": "lf",
  "trimTrailingNewline": 1,
  "imagePreferRelativeDirectory": true,
  "imageRelativeDirectoryName": "assets/${filename}",
  "treePathExcludePatterns": ["node_modules"],
  "annotationEnabled": true
}
"#;
    std::fs::write(&legacy_file, legacy_json).expect("写入样本 1.x 文件");

    let base = Config::default();
    let plan = plan_from_file(&legacy_file, &base, &default_opts()).expect("生成迁移计划");
    assert_eq!(plan.source_path.as_deref(), Some(legacy_file.as_path()));
    assert!(plan.has_changes(&base));
    assert!(!target_file.exists(), "仅生成计划时不得提前写目标文件");

    let saved = plan.apply_to(&target_file, &base).expect("应用迁移计划");
    assert!(target_file.exists());
    assert_eq!(saved.config, plan.target_config);

    // 验证通过 momark-config 读回完全一致且无校验问题
    let (loaded, problems) = Config::load_from(&target_file);
    assert!(problems.is_empty(), "读回产生问题：{problems:?}");
    assert_eq!(loaded, plan.target_config);

    // 验证 1.x 源文件分毫未动（只读约束）
    let after_legacy = std::fs::read_to_string(&legacy_file).expect("读回 1.x 样本");
    assert_eq!(after_legacy, legacy_json);

    // 缺失文件返回 SourceNotFound
    let missing = dir.join("does-not-exist.json");
    assert!(matches!(
        plan_from_file(&missing, &base, &default_opts()),
        Err(MigrateError::SourceNotFound(_))
    ));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn handles_bom_clamping_and_remaining_enum_variants() {
    // 带 UTF-8 BOM + 多项范围钳制 + trimTrailingNewline=0/3 + imageInsertAction="path"
    let bom_json = "\u{feff}{\
        \"fontSize\": 8, \
        \"lineHeight\": 4.0, \
        \"codeFontSize\": 40, \
        \"tabSize\": 32, \
        \"trimTrailingNewline\": 0, \
        \"imageInsertAction\": \"path\", \
        \"followSystemTheme\": false\
    }";
    let plan = plan_from_str(bom_json, &plain_theme(), &default_opts()).expect("BOM 兼容");
    assert_eq!(plan.target_config.markdown_font_size, Some(10.0));
    assert_eq!(plan.target_config.markdown_line_height, Some(3.0));
    assert_eq!(plan.target_config.editor_size, Some(32.0));
    assert_eq!(plan.target_config.tab_width, Some(16));
    assert_eq!(plan.target_config.insert_final_newline, Some(false));
    assert_eq!(plan.target_config.theme, Some(ThemeChoice::Light));
    assert!(plan.unmapped.iter().any(|u| {
        u.source_key == "imageInsertAction" && u.reason == UnmappedReason::UnsupportedSetting
    }));

    let t3 = plan_from_str(
        r#"{"trimTrailingNewline": 3}"#,
        &Config::default(),
        &default_opts(),
    )
    .expect("解析成功");
    assert_eq!(t3.target_config.insert_final_newline, Some(false));
}
