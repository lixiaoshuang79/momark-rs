//! 墨记 1.x 偏好字段到 `momark-config` 的逐项映射规则。

use std::collections::HashSet;

use momark_config::{AutoSave, Config, DefaultEol, StartupBehavior, TextWidth, ThemeChoice};
use momark_i18n::{Locale, LocaleChoice};
use serde_json::{Map, Value};

use crate::types::{
    MappedItem, MappingQuality, MigrateOptions, MigrationPlan, UnmappedItem, UnmappedReason,
};

mod theme;
mod unmapped;
use theme::*;
use unmapped::*;

mod typography;
use typography::*;

mod files;
use files::*;

/// 墨记 1.x 全部已知偏好键名（取自 `packages/desktop/src/main/preferences/schema.json`
/// 与 `packages/desktop/static/preference.json` 的并集，共 81 项）。
pub const KNOWN_LEGACY_KEYS: &[&str] = &[
    "annotationAutoHistory",
    "annotationEnabled",
    "annotationQuickPhrases",
    "autoCheck",
    "autoGuessEncoding",
    "autoNormalizeLineEndings",
    "autoPairBracket",
    "autoPairMarkdownSyntax",
    "autoPairQuote",
    "autoSave",
    "autoSaveDelay",
    "bulletListMarker",
    "codeBlockLineNumbers",
    "codeFontFamily",
    "codeFontSize",
    "customCss",
    "darkModeTheme",
    "defaultDirectoryToOpen",
    "defaultEncoding",
    "editorFontFamily",
    "editorLineWidth",
    "endOfLine",
    "fileSortBy",
    "fileSortOrder",
    "followSystemTheme",
    "fontSize",
    "footnote",
    "frontmatterType",
    "headingRailPinned",
    "hideLinkPopup",
    "hideQuickInsertHint",
    "hideScrollbar",
    "imageInsertAction",
    "imageInsertBehavior",
    "imagePreferRelativeDirectory",
    "imageRelativeDirectoryBase",
    "imageRelativeDirectoryName",
    "imageUploaderEnabled",
    "imageUploaderService",
    "isGitlabCompatibilityEnabled",
    "isHtmlEnabled",
    "language",
    "lastOpenedFolder",
    "lightModeTheme",
    "lineHeight",
    "listIndentation",
    "openFilesInNewWindow",
    "openFolderInNewWindow",
    "openedFilesInSidebar",
    "orderListDelimiter",
    "plantumlServer",
    "preferHeadingStyle",
    "preferLooseListItem",
    "restoreLayoutState",
    "rightPanelRatio",
    "rightSplitRatio",
    "searchExclusions",
    "searchFollowSymlinks",
    "searchIncludeHidden",
    "searchMaxFileSize",
    "searchNoIgnore",
    "sequenceTheme",
    "sourceCodeModeEnabled",
    "spellcheckerEnabled",
    "spellcheckerLanguage",
    "spellcheckerNoUnderline",
    "startUpAction",
    "superSubScript",
    "tabBarVisibility",
    "tabSize",
    "textDirection",
    "theme",
    "titleBarStyle",
    "treePathExcludePatterns",
    "trimTrailingNewline",
    "trimUnnecessaryCodeBlockEmptyLines",
    "turboMode",
    "watcherUsePolling",
    "wordWrapInToc",
    "wrapCodeBlocks",
    "zoom",
];

/// 1.x 内置浅色主题名单（出处：`prefComponents/theme/config.ts`）。
const LEGACY_LIGHT_THEMES: &[&str] = &[
    "claude-light",
    "ayu-light",
    "light",
    "catppuccin-latte",
    "everforest-light",
    "graphite",
    "gruvbox-light",
    "rose-pine-dawn",
    "solarized-light",
    "tokyo-night-light",
    "ulysses",
];

/// 1.x 内置深色主题名单（出处：`prefComponents/theme/config.ts`）。
const LEGACY_DARK_THEMES: &[&str] = &[
    "claude-dark",
    "ayu-dark",
    "ayu-mirage",
    "dark",
    "catppuccin-mocha",
    "cyberdream",
    "dracula",
    "everforest-dark",
    "gruvbox-dark",
    "horizon-dark",
    "kanagawa",
    "material-dark",
    "monokai-pro",
    "nightfox",
    "nord",
    "one-dark",
    "oxocarbon-dark",
    "palenight",
    "rose-pine",
    "rose-pine-moon",
    "solarized-dark",
    "synthwave-84",
    "tokyo-night",
    "tokyo-night-storm",
];

/// 构建完整的迁移计划。
pub(crate) fn build_plan(
    root: &Map<String, Value>,
    existing: &Config,
    options: &MigrateOptions,
) -> MigrationPlan {
    let mut target = existing.clone();
    let mut mapped = Vec::new();
    let mut unmapped = Vec::new();
    let mut handled: HashSet<&str> = HashSet::new();

    // 1. 通用与启动行为
    map_auto_save(
        root,
        existing,
        options,
        &mut target,
        &mut mapped,
        &mut unmapped,
        &mut handled,
    );
    map_title_bar_style(
        root,
        existing,
        options,
        &mut target,
        &mut mapped,
        &mut unmapped,
        &mut handled,
    );
    map_open_folder_in_new_window(
        root,
        existing,
        options,
        &mut target,
        &mut mapped,
        &mut unmapped,
        &mut handled,
    );
    map_zoom(
        root,
        existing,
        options,
        &mut target,
        &mut mapped,
        &mut unmapped,
        &mut handled,
    );
    map_startup_action(
        root,
        existing,
        options,
        &mut target,
        &mut mapped,
        &mut unmapped,
        &mut handled,
    );
    map_default_directory(
        root,
        existing,
        options,
        &mut target,
        &mut mapped,
        &mut unmapped,
        &mut handled,
    );
    map_restore_layout(
        root,
        existing,
        options,
        &mut target,
        &mut mapped,
        &mut unmapped,
        &mut handled,
    );
    map_tab_bar_visibility(
        root,
        existing,
        options,
        &mut target,
        &mut mapped,
        &mut unmapped,
        &mut handled,
    );
    map_language(
        root,
        existing,
        options,
        &mut target,
        &mut mapped,
        &mut unmapped,
        &mut handled,
    );

    // 2. 主题组（followSystemTheme / theme / lightModeTheme / darkModeTheme）
    map_theme_group(
        root,
        existing,
        options,
        &mut target,
        &mut mapped,
        &mut unmapped,
        &mut handled,
    );

    // 3. 排版与编辑区字体
    map_editor_font_family(
        root,
        existing,
        options,
        &mut target,
        &mut mapped,
        &mut unmapped,
        &mut handled,
    );
    map_font_size(
        root,
        existing,
        options,
        &mut target,
        &mut mapped,
        &mut unmapped,
        &mut handled,
    );
    map_line_height(
        root,
        existing,
        options,
        &mut target,
        &mut mapped,
        &mut unmapped,
        &mut handled,
    );
    map_editor_line_width(
        root,
        existing,
        options,
        &mut target,
        &mut mapped,
        &mut unmapped,
        &mut handled,
    );
    map_code_font_family(
        root,
        existing,
        options,
        &mut target,
        &mut mapped,
        &mut unmapped,
        &mut handled,
    );
    map_code_font_size(
        root,
        existing,
        options,
        &mut target,
        &mut mapped,
        &mut unmapped,
        &mut handled,
    );
    map_code_block_line_numbers(
        root,
        existing,
        options,
        &mut target,
        &mut mapped,
        &mut unmapped,
        &mut handled,
    );

    map_annotation(
        root,
        existing,
        options,
        &mut target,
        &mut mapped,
        &mut unmapped,
        &mut handled,
    );

    // 4. 编辑与文件表示
    map_auto_pair_markdown(
        root,
        existing,
        options,
        &mut target,
        &mut mapped,
        &mut unmapped,
        &mut handled,
    );
    map_tab_size(
        root,
        existing,
        options,
        &mut target,
        &mut mapped,
        &mut unmapped,
        &mut handled,
    );
    map_end_of_line(
        root,
        existing,
        options,
        &mut target,
        &mut mapped,
        &mut unmapped,
        &mut handled,
    );
    map_trim_trailing_newline(
        root,
        existing,
        options,
        &mut target,
        &mut mapped,
        &mut unmapped,
        &mut handled,
    );

    // 5. 图片目录与排除规则
    map_image_folder_group(
        root,
        existing,
        options,
        &mut target,
        &mut mapped,
        &mut unmapped,
        &mut handled,
    );
    map_files_exclude_group(
        root,
        existing,
        options,
        &mut target,
        &mut mapped,
        &mut unmapped,
        &mut handled,
    );

    // 6. 其余未映射键按字典序稳定归类
    let mut remaining_keys: Vec<&String> = root
        .keys()
        .filter(|key| !handled.contains(key.as_str()))
        .collect();
    remaining_keys.sort();
    for key in remaining_keys {
        if let Some(value) = root.get(key) {
            let (reason, detail) = classify_unmapped_key(key);
            unmapped.push(UnmappedItem {
                source_key: key.clone(),
                source_summary: summarize_value(value),
                reason,
                detail: detail.to_owned(),
            });
        }
    }

    MigrationPlan {
        source_path: None,
        target_config: target,
        mapped,
        unmapped,
    }
}

/// 统一写入可覆盖字段并生成 [`MappedItem`]。
#[allow(clippy::too_many_arguments)]
fn apply_option_field<T>(
    existing_has_value: bool,
    options: &MigrateOptions,
    source_keys: Vec<String>,
    target_key: &str,
    source_summary: String,
    target_summary: String,
    quality: MappingQuality,
    note: Option<String>,
    value: T,
    write: impl FnOnce(T),
    mapped: &mut Vec<MappedItem>,
) {
    let will_write = !existing_has_value || options.overwrite_existing;
    if will_write {
        write(value);
    }
    let final_note = if existing_has_value && !options.overwrite_existing {
        let skip_msg = "目标配置已存在用户自定义值，未覆盖（开启覆盖选项后可替换）";
        Some(match note {
            Some(prev) => format!("{prev}；{skip_msg}"),
            None => skip_msg.to_owned(),
        })
    } else {
        note
    };
    mapped.push(MappedItem {
        source_keys,
        target_key: target_key.to_owned(),
        source_summary,
        target_summary,
        quality,
        note: final_note,
        will_write,
        existing_conflict: existing_has_value,
    });
}

fn push_default_aligned(
    source_keys: Vec<String>,
    target_key: &str,
    source_summary: String,
    target_summary: String,
    note: impl Into<String>,
    mapped: &mut Vec<MappedItem>,
) {
    mapped.push(MappedItem {
        source_keys,
        target_key: target_key.to_owned(),
        source_summary,
        target_summary,
        quality: MappingQuality::DefaultAligned,
        note: Some(note.into()),
        will_write: false,
        existing_conflict: false,
    });
}

fn push_invalid(key: &str, value: &Value, expected: &str, unmapped: &mut Vec<UnmappedItem>) {
    unmapped.push(UnmappedItem {
        source_key: key.to_owned(),
        source_summary: summarize_value(value),
        reason: UnmappedReason::InvalidValue,
        detail: format!("字段 `{key}` 格式无效：期望{expected}"),
    });
}

fn map_auto_save(
    root: &Map<String, Value>,
    existing: &Config,
    options: &MigrateOptions,
    target: &mut Config,
    mapped: &mut Vec<MappedItem>,
    unmapped: &mut Vec<UnmappedItem>,
    handled: &mut HashSet<&str>,
) {
    let Some(value) = root.get("autoSave") else {
        return;
    };
    handled.insert("autoSave");
    let Some(enabled) = value.as_bool() else {
        push_invalid("autoSave", value, "布尔值", unmapped);
        return;
    };
    let (mapped_val, label, quality, note) = if enabled {
        (
            AutoSave::AfterDelay,
            "afterDelay",
            MappingQuality::Approximate,
            Some("1.x 开启自动保存映射为延迟自动保存（原生版使用固定延迟，不读取 autoSaveDelay 毫秒值）".to_owned()),
        )
    } else {
        (AutoSave::Off, "off", MappingQuality::Exact, None)
    };
    apply_option_field(
        existing.auto_save.is_some(),
        options,
        vec!["autoSave".to_owned()],
        "editor.autoSave",
        enabled.to_string(),
        label.to_owned(),
        quality,
        note,
        mapped_val,
        |v| target.auto_save = Some(v),
        mapped,
    );
}

fn map_title_bar_style(
    root: &Map<String, Value>,
    existing: &Config,
    options: &MigrateOptions,
    target: &mut Config,
    mapped: &mut Vec<MappedItem>,
    unmapped: &mut Vec<UnmappedItem>,
    handled: &mut HashSet<&str>,
) {
    let Some(value) = root.get("titleBarStyle") else {
        return;
    };
    handled.insert("titleBarStyle");
    let Some(style) = value.as_str() else {
        push_invalid(
            "titleBarStyle",
            value,
            "字符串（\"custom\" 或 \"native\"）",
            unmapped,
        );
        return;
    };
    let native = match style {
        "custom" => false,
        "native" => true,
        _ => {
            push_invalid("titleBarStyle", value, "\"custom\" 或 \"native\"", unmapped);
            return;
        }
    };
    apply_option_field(
        existing.ui_native_title_bar.is_some(),
        options,
        vec!["titleBarStyle".to_owned()],
        "ui.titleBarStyle",
        style.to_owned(),
        style.to_owned(),
        MappingQuality::Exact,
        None,
        native,
        |v| target.ui_native_title_bar = Some(v),
        mapped,
    );
}

fn map_open_folder_in_new_window(
    root: &Map<String, Value>,
    existing: &Config,
    options: &MigrateOptions,
    target: &mut Config,
    mapped: &mut Vec<MappedItem>,
    unmapped: &mut Vec<UnmappedItem>,
    handled: &mut HashSet<&str>,
) {
    let Some(value) = root.get("openFolderInNewWindow") else {
        return;
    };
    handled.insert("openFolderInNewWindow");
    let Some(flag) = value.as_bool() else {
        push_invalid("openFolderInNewWindow", value, "布尔值", unmapped);
        return;
    };
    apply_option_field(
        existing.open_folder_in_new_window.is_some(),
        options,
        vec!["openFolderInNewWindow".to_owned()],
        "editor.openFolderInNewWindow",
        flag.to_string(),
        flag.to_string(),
        MappingQuality::Exact,
        None,
        flag,
        |v| target.open_folder_in_new_window = Some(v),
        mapped,
    );
}

fn map_zoom(
    root: &Map<String, Value>,
    existing: &Config,
    options: &MigrateOptions,
    target: &mut Config,
    mapped: &mut Vec<MappedItem>,
    unmapped: &mut Vec<UnmappedItem>,
    handled: &mut HashSet<&str>,
) {
    let Some(value) = root.get("zoom") else {
        return;
    };
    handled.insert("zoom");
    let Some(raw) = value.as_f64().filter(|v| v.is_finite() && *v > 0.0) else {
        push_invalid("zoom", value, "正数倍率（0.5–2.0）", unmapped);
        return;
    };
    let pct = (raw * 100.0).round();
    let min = f64::from(*Config::ZOOM_RANGE.start());
    let max = f64::from(*Config::ZOOM_RANGE.end());
    let clamped = pct.clamp(min, max) as u16;
    let was_clamped = (pct - f64::from(clamped)).abs() > f64::EPSILON;
    let (quality, note) = if was_clamped {
        (
            MappingQuality::Approximate,
            Some(format!(
                "1.x 缩放倍率 {raw}（{pct:.0}%）超出原生版范围 {min:.0}%–{max:.0}%，已钳制为 {clamped}%"
            )),
        )
    } else {
        (MappingQuality::Exact, None)
    };
    apply_option_field(
        existing.ui_zoom.is_some(),
        options,
        vec!["zoom".to_owned()],
        "ui.zoom",
        format!("{raw}"),
        format!("{clamped}%"),
        quality,
        note,
        clamped,
        |v| target.ui_zoom = Some(v),
        mapped,
    );
}

fn map_startup_action(
    root: &Map<String, Value>,
    existing: &Config,
    options: &MigrateOptions,
    target: &mut Config,
    mapped: &mut Vec<MappedItem>,
    unmapped: &mut Vec<UnmappedItem>,
    handled: &mut HashSet<&str>,
) {
    let Some(value) = root.get("startUpAction") else {
        return;
    };
    handled.insert("startUpAction");
    let Some(action) = value.as_str() else {
        push_invalid("startUpAction", value, "字符串", unmapped);
        return;
    };
    let (behavior, quality, note) = match action {
        "blank" => (StartupBehavior::NewFile, MappingQuality::Exact, None),
        "openLastFolder" => (StartupBehavior::RestoreFolders, MappingQuality::Exact, None),
        "lastState" => (
            StartupBehavior::RestoreFolders,
            MappingQuality::Approximate,
            Some("1.x 历史值 `lastState` 已按 1.x 迁移语义映射为恢复上次文件夹".to_owned()),
        ),
        "folder" => (
            StartupBehavior::NewFile,
            MappingQuality::Approximate,
            Some(
                "原生版 `new-file` 配合 `editor.defaultFileLocation` 启动时会自动打开指定默认文件夹"
                    .to_owned(),
            ),
        ),
        "restoreAll" => (
            StartupBehavior::RestoreFilesAndFolders,
            MappingQuality::Approximate,
            Some("1.x 历史值 `restoreAll` 映射为恢复上次打开的文件夹和文件标签".to_owned()),
        ),
        _ => {
            push_invalid(
                "startUpAction",
                value,
                "\"blank\"、\"openLastFolder\" 或 \"folder\"",
                unmapped,
            );
            return;
        }
    };
    apply_option_field(
        existing.startup_behavior.is_some(),
        options,
        vec!["startUpAction".to_owned()],
        "editor.startupBehavior",
        action.to_owned(),
        behavior.name().to_owned(),
        quality,
        note,
        behavior,
        |v| target.startup_behavior = Some(v),
        mapped,
    );
}

fn map_default_directory(
    root: &Map<String, Value>,
    existing: &Config,
    options: &MigrateOptions,
    target: &mut Config,
    mapped: &mut Vec<MappedItem>,
    unmapped: &mut Vec<UnmappedItem>,
    handled: &mut HashSet<&str>,
) {
    let Some(value) = root.get("defaultDirectoryToOpen") else {
        return;
    };
    handled.insert("defaultDirectoryToOpen");
    let Some(dir) = value.as_str() else {
        push_invalid("defaultDirectoryToOpen", value, "字符串路径", unmapped);
        return;
    };
    let trimmed = dir.trim();
    if trimmed.is_empty() {
        push_default_aligned(
            vec!["defaultDirectoryToOpen".to_owned()],
            "editor.defaultFileLocation",
            "\"\"".to_owned(),
            "未设置（默认）".to_owned(),
            "1.x 未指定默认打开目录，无需写入",
            mapped,
        );
        return;
    }
    apply_option_field(
        existing.default_file_location.is_some(),
        options,
        vec!["defaultDirectoryToOpen".to_owned()],
        "editor.defaultFileLocation",
        trimmed.to_owned(),
        trimmed.to_owned(),
        MappingQuality::Exact,
        None,
        trimmed.to_owned(),
        |v| target.default_file_location = Some(v),
        mapped,
    );
}

fn map_restore_layout(
    root: &Map<String, Value>,
    existing: &Config,
    options: &MigrateOptions,
    target: &mut Config,
    mapped: &mut Vec<MappedItem>,
    unmapped: &mut Vec<UnmappedItem>,
    handled: &mut HashSet<&str>,
) {
    let Some(value) = root.get("restoreLayoutState") else {
        return;
    };
    handled.insert("restoreLayoutState");
    let Some(flag) = value.as_bool() else {
        push_invalid("restoreLayoutState", value, "布尔值", unmapped);
        return;
    };
    apply_option_field(
        existing.restore_window.is_some(),
        options,
        vec!["restoreLayoutState".to_owned()],
        "editor.restoreWindow",
        flag.to_string(),
        flag.to_string(),
        MappingQuality::Approximate,
        Some("映射为启动时恢复窗口大小与位置；侧栏与右栏宽度比例由原生版界面单独管理".to_owned()),
        flag,
        |v| target.restore_window = Some(v),
        mapped,
    );
}

fn map_tab_bar_visibility(
    root: &Map<String, Value>,
    existing: &Config,
    options: &MigrateOptions,
    target: &mut Config,
    mapped: &mut Vec<MappedItem>,
    unmapped: &mut Vec<UnmappedItem>,
    handled: &mut HashSet<&str>,
) {
    let Some(value) = root.get("tabBarVisibility") else {
        return;
    };
    handled.insert("tabBarVisibility");
    let Some(visible) = value.as_bool() else {
        push_invalid("tabBarVisibility", value, "布尔值", unmapped);
        return;
    };
    let (quality, note) = if visible {
        (MappingQuality::Exact, None)
    } else {
        (
            MappingQuality::Approximate,
            Some(
                "原生版 `ui.persistentTabs = false` 仅在单标签页时隐藏标签栏，多标签时仍显示"
                    .to_owned(),
            ),
        )
    };
    apply_option_field(
        existing.ui_persistent_tabs.is_some(),
        options,
        vec!["tabBarVisibility".to_owned()],
        "ui.persistentTabs",
        visible.to_string(),
        visible.to_string(),
        quality,
        note,
        visible,
        |v| target.ui_persistent_tabs = Some(v),
        mapped,
    );
}

fn map_language(
    root: &Map<String, Value>,
    existing: &Config,
    options: &MigrateOptions,
    target: &mut Config,
    mapped: &mut Vec<MappedItem>,
    unmapped: &mut Vec<UnmappedItem>,
    handled: &mut HashSet<&str>,
) {
    let Some(value) = root.get("language") else {
        return;
    };
    handled.insert("language");
    let Some(raw) = value.as_str() else {
        push_invalid("language", value, "BCP 47 语言标签字符串", unmapped);
        return;
    };
    let trimmed = raw.trim();
    if trimmed.eq_ignore_ascii_case("auto") {
        apply_option_field(
            existing.language.is_some(),
            options,
            vec!["language".to_owned()],
            "language",
            trimmed.to_owned(),
            LocaleChoice::Auto.key().to_owned(),
            MappingQuality::Exact,
            None,
            LocaleChoice::Auto,
            |v| target.language = Some(v),
            mapped,
        );
        return;
    }

    let Some(locale) = Locale::matching(trimmed) else {
        unmapped.push(UnmappedItem {
            source_key: "language".to_owned(),
            source_summary: trimmed.to_owned(),
            reason: UnmappedReason::UnsupportedValue,
            detail: format!(
                "原生版当前仅内置简体中文（zh-CN）与英文（en-US）语言包，暂不支持 `{trimmed}`"
            ),
        });
        return;
    };

    let normalized = trimmed.replace('_', "-");
    let is_traditional_zh = normalized.eq_ignore_ascii_case("zh-tw")
        || normalized.eq_ignore_ascii_case("zh-hk")
        || normalized.eq_ignore_ascii_case("zh-hant");
    let (quality, note) = if is_traditional_zh {
        (
            MappingQuality::Approximate,
            Some(format!(
                "原生版暂未内置繁体中文语言包，`{trimmed}` 已回退映射为简体中文 `zh-CN`"
            )),
        )
    } else {
        (MappingQuality::Exact, None)
    };
    let choice = LocaleChoice::Fixed(locale);
    apply_option_field(
        existing.language.is_some(),
        options,
        vec!["language".to_owned()],
        "language",
        trimmed.to_owned(),
        choice.key().to_owned(),
        quality,
        note,
        choice,
        |v| target.language = Some(v),
        mapped,
    );
}

fn map_code_block_line_numbers(
    root: &Map<String, Value>,
    existing: &Config,
    options: &MigrateOptions,
    target: &mut Config,
    mapped: &mut Vec<MappedItem>,
    unmapped: &mut Vec<UnmappedItem>,
    handled: &mut HashSet<&str>,
) {
    let Some(value) = root.get("codeBlockLineNumbers") else {
        return;
    };
    handled.insert("codeBlockLineNumbers");
    let Some(flag) = value.as_bool() else {
        push_invalid("codeBlockLineNumbers", value, "布尔值", unmapped);
        return;
    };
    apply_option_field(
        existing.markdown_code_line_numbers.is_some(),
        options,
        vec!["codeBlockLineNumbers".to_owned()],
        "markdown.codeLineNumbers",
        flag.to_string(),
        flag.to_string(),
        MappingQuality::Exact,
        None,
        flag,
        |v| target.markdown_code_line_numbers = Some(v),
        mapped,
    );
}

/// 标注：常用语（`annotationQuickPhrases`）与外部修改后自动切到历史（`annotationAutoHistory`）。
fn map_annotation(
    root: &Map<String, Value>,
    existing: &Config,
    options: &MigrateOptions,
    target: &mut Config,
    mapped: &mut Vec<MappedItem>,
    unmapped: &mut Vec<UnmappedItem>,
    handled: &mut HashSet<&str>,
) {
    if let Some(value) = root.get("annotationQuickPhrases") {
        handled.insert("annotationQuickPhrases");
        match value.as_array() {
            Some(items) if items.iter().all(Value::is_string) => {
                let list: Vec<String> = items
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect();
                let list = momark_annotations::normalize_phrase_list(
                    &list,
                    momark_annotations::QUICK_PHRASE_MAX_COUNT,
                );
                apply_option_field(
                    existing.annotation_quick_phrases.is_some(),
                    options,
                    vec!["annotationQuickPhrases".to_owned()],
                    "annotation.quickPhrases",
                    summarize_value(value),
                    format!("{list:?}"),
                    MappingQuality::Exact,
                    None,
                    list,
                    |v| target.annotation_quick_phrases = Some(v),
                    mapped,
                );
            }
            _ => push_invalid("annotationQuickPhrases", value, "字符串数组", unmapped),
        }
    }
    if let Some(value) = root.get("annotationAutoHistory") {
        handled.insert("annotationAutoHistory");
        let Some(flag) = value.as_bool() else {
            push_invalid("annotationAutoHistory", value, "布尔值", unmapped);
            return;
        };
        apply_option_field(
            existing.annotation_auto_history.is_some(),
            options,
            vec!["annotationAutoHistory".to_owned()],
            "annotation.autoHistory",
            flag.to_string(),
            flag.to_string(),
            MappingQuality::Exact,
            None,
            flag,
            |v| target.annotation_auto_history = Some(v),
            mapped,
        );
    }
}

fn map_auto_pair_markdown(
    root: &Map<String, Value>,
    existing: &Config,
    options: &MigrateOptions,
    target: &mut Config,
    mapped: &mut Vec<MappedItem>,
    unmapped: &mut Vec<UnmappedItem>,
    handled: &mut HashSet<&str>,
) {
    let Some(value) = root.get("autoPairMarkdownSyntax") else {
        return;
    };
    handled.insert("autoPairMarkdownSyntax");
    let Some(flag) = value.as_bool() else {
        push_invalid("autoPairMarkdownSyntax", value, "布尔值", unmapped);
        return;
    };
    apply_option_field(
        existing.markdown_auto_pair.is_some(),
        options,
        vec!["autoPairMarkdownSyntax".to_owned()],
        "markdown.autoPair",
        flag.to_string(),
        flag.to_string(),
        MappingQuality::Exact,
        None,
        flag,
        |v| target.markdown_auto_pair = Some(v),
        mapped,
    );
}

fn map_tab_size(
    root: &Map<String, Value>,
    existing: &Config,
    options: &MigrateOptions,
    target: &mut Config,
    mapped: &mut Vec<MappedItem>,
    unmapped: &mut Vec<UnmappedItem>,
    handled: &mut HashSet<&str>,
) {
    let Some(value) = root.get("tabSize") else {
        return;
    };
    handled.insert("tabSize");
    let Some(raw) = value
        .as_f64()
        .filter(|v| v.is_finite() && v.fract() == 0.0 && *v >= 1.0)
    else {
        push_invalid("tabSize", value, "正整数（1–16）", unmapped);
        return;
    };
    let min = f64::from(*Config::TAB_WIDTH_RANGE.start());
    let max = f64::from(*Config::TAB_WIDTH_RANGE.end());
    let clamped = raw.clamp(min, max) as usize;
    let was_clamped = raw < min || raw > max;
    let (quality, note) = if was_clamped {
        (
            MappingQuality::Approximate,
            Some(format!(
                "1.x Tab 宽度 {raw:.0} 超出原生版范围 {min:.0}–{max:.0}，已钳制为 {clamped}"
            )),
        )
    } else {
        (MappingQuality::Exact, None)
    };
    apply_option_field(
        existing.tab_width.is_some(),
        options,
        vec!["tabSize".to_owned()],
        "editor.tabWidth",
        format!("{raw:.0}"),
        format!("{clamped}"),
        quality,
        note,
        clamped,
        |v| target.tab_width = Some(v),
        mapped,
    );
}

fn map_end_of_line(
    root: &Map<String, Value>,
    existing: &Config,
    options: &MigrateOptions,
    target: &mut Config,
    mapped: &mut Vec<MappedItem>,
    unmapped: &mut Vec<UnmappedItem>,
    handled: &mut HashSet<&str>,
) {
    let Some(value) = root.get("endOfLine") else {
        return;
    };
    handled.insert("endOfLine");
    let Some(raw) = value.as_str() else {
        push_invalid(
            "endOfLine",
            value,
            "\"default\"、\"lf\" 或 \"crlf\"",
            unmapped,
        );
        return;
    };
    let (eol, quality, note) = match raw {
        "lf" => (DefaultEol::Lf, MappingQuality::Exact, None),
        "crlf" => (DefaultEol::CrLf, MappingQuality::Exact, None),
        "default" => (
            options.platform_default_eol,
            MappingQuality::Exact,
            Some("按当前系统默认行尾风格展开".to_owned()),
        ),
        _ => {
            push_invalid(
                "endOfLine",
                value,
                "\"default\"、\"lf\" 或 \"crlf\"",
                unmapped,
            );
            return;
        }
    };
    apply_option_field(
        existing.default_line_ending.is_some(),
        options,
        vec!["endOfLine".to_owned()],
        "files.eol",
        raw.to_owned(),
        eol.name().to_owned(),
        quality,
        note,
        eol,
        |v| target.default_line_ending = Some(v),
        mapped,
    );
}

fn map_trim_trailing_newline(
    root: &Map<String, Value>,
    existing: &Config,
    options: &MigrateOptions,
    target: &mut Config,
    mapped: &mut Vec<MappedItem>,
    unmapped: &mut Vec<UnmappedItem>,
    handled: &mut HashSet<&str>,
) {
    let Some(value) = root.get("trimTrailingNewline") else {
        return;
    };
    handled.insert("trimTrailingNewline");
    let Some(code) = value.as_u64() else {
        push_invalid(
            "trimTrailingNewline",
            value,
            "枚举整数 0、1、2 或 3",
            unmapped,
        );
        return;
    };
    let (insert_final, quality, note) = match code {
        0 => (
            false,
            MappingQuality::Approximate,
            Some("1.x 选项 0（移除末尾全部换行）映射为不自动补齐末尾换行；原生版保存时不主动剥离已有末尾换行".to_owned()),
        ),
        1 => (true, MappingQuality::Exact, None),
        2 => (
            false,
            MappingQuality::Approximate,
            Some("1.x 选项 2（保留原文件末尾换行）映射为不强制插入末尾换行".to_owned()),
        ),
        3 => (
            false,
            MappingQuality::Approximate,
            Some("1.x 选项 3（不做处理）映射为不强制插入末尾换行".to_owned()),
        ),
        _ => {
            push_invalid("trimTrailingNewline", value, "枚举整数 0、1、2 或 3", unmapped);
            return;
        }
    };
    apply_option_field(
        existing.insert_final_newline.is_some(),
        options,
        vec!["trimTrailingNewline".to_owned()],
        "files.insertFinalNewline",
        code.to_string(),
        insert_final.to_string(),
        quality,
        note,
        insert_final,
        |v| target.insert_final_newline = Some(v),
        mapped,
    );
}
