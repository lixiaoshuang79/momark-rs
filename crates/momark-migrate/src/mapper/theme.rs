//! 1.x 主题与明暗偏好的映射。

use super::*;

/// 将 1.x 主题名映射到原生版内置主题 ID。
///
/// 返回 `Some((target_id, quality, optional_note))`；若无内置对应主题返回 `None`。
pub(super) fn map_legacy_theme_name(
    name: &str,
    expect_dark: bool,
) -> Option<(&'static str, MappingQuality, Option<&'static str>)> {
    match (name, expect_dark) {
        ("claude-light", false) => Some(("momark-light", MappingQuality::Exact, None)),
        ("claude-dark", true) => Some(("momark-dark", MappingQuality::Exact, None)),
        // 1.x 把遗留的 light / dark 一律渲染为墨记设计主题（`util/theme.ts` 的 `addThemeStyle`）。
        ("light", false) => Some(("momark-light", MappingQuality::Exact, None)),
        ("dark", true) => Some(("momark-dark", MappingQuality::Exact, None)),
        _ => None,
    }
}

/// 判定 1.x 主题名的明暗极性：`Some(true)` 为深色，`Some(false)` 为浅色，`None` 未知。
pub(super) fn classify_theme_polarity(name: &str) -> Option<bool> {
    if LEGACY_DARK_THEMES.contains(&name) {
        Some(true)
    } else if LEGACY_LIGHT_THEMES.contains(&name) {
        Some(false)
    } else {
        None
    }
}

pub(super) fn map_theme_group(
    root: &Map<String, Value>,
    existing: &Config,
    options: &MigrateOptions,
    target: &mut Config,
    mapped: &mut Vec<MappedItem>,
    unmapped: &mut Vec<UnmappedItem>,
    handled: &mut HashSet<&str>,
) {
    let follow_val = root.get("followSystemTheme");
    let theme_val = root.get("theme");
    let light_val = root.get("lightModeTheme");
    let dark_val = root.get("darkModeTheme");

    let follow_system = match follow_val {
        Some(v) => {
            handled.insert("followSystemTheme");
            match v.as_bool() {
                Some(b) => Some(b),
                None => {
                    push_invalid("followSystemTheme", v, "布尔值", unmapped);
                    None
                }
            }
        }
        None => None,
    };

    let active_theme = match theme_val {
        Some(v) => {
            handled.insert("theme");
            match v.as_str() {
                Some(s) if !s.trim().is_empty() => Some(s.trim()),
                _ => {
                    push_invalid("theme", v, "非空主题名字符串", unmapped);
                    None
                }
            }
        }
        None => None,
    };

    // 1. 决定 `theme`（Auto / Light / Dark）
    match follow_system {
        Some(true) => {
            let mut src_keys = vec!["followSystemTheme".to_owned()];
            let mut note = None;
            if active_theme.is_some() {
                src_keys.push("theme".to_owned());
                note = Some(
                    "已启用跟随系统深浅外观，具体配色改由 `lightModeTheme` 与 `darkModeTheme` 分别决定"
                        .to_owned(),
                );
            }
            apply_option_field(
                existing.theme.is_some(),
                options,
                src_keys,
                "theme",
                "followSystemTheme=true".to_owned(),
                "auto".to_owned(),
                MappingQuality::Exact,
                note,
                ThemeChoice::Auto,
                |v| target.theme = Some(v),
                mapped,
            );
        }
        Some(false) | None => {
            if let Some(theme_name) = active_theme {
                match classify_theme_polarity(theme_name) {
                    Some(is_dark) => {
                        let choice = if is_dark {
                            ThemeChoice::Dark
                        } else {
                            ThemeChoice::Light
                        };
                        let label = if is_dark { "dark" } else { "light" };
                        let mut src_keys = Vec::new();
                        if follow_system == Some(false) {
                            src_keys.push("followSystemTheme".to_owned());
                        }
                        src_keys.push("theme".to_owned());
                        apply_option_field(
                            existing.theme.is_some(),
                            options,
                            src_keys,
                            "theme",
                            theme_name.to_owned(),
                            label.to_owned(),
                            MappingQuality::Exact,
                            None,
                            choice,
                            |v| target.theme = Some(v),
                            mapped,
                        );
                    }
                    None => {
                        unmapped.push(UnmappedItem {
                            source_key: "theme".to_owned(),
                            source_summary: theme_name.to_owned(),
                            reason: UnmappedReason::UnsupportedValue,
                            detail: format!(
                                "未识别的 1.x 主题名 `{theme_name}`，无法判断明暗极性与对应配色"
                            ),
                        });
                    }
                }
            } else if follow_system == Some(false) {
                // 仅给出了 followSystemTheme: false 但未给出 theme，默认浅色
                apply_option_field(
                    existing.theme.is_some(),
                    options,
                    vec!["followSystemTheme".to_owned()],
                    "theme",
                    "followSystemTheme=false".to_owned(),
                    "light".to_owned(),
                    MappingQuality::Approximate,
                    Some("未提供具体 `theme` 字段，按 1.x 默认浅色外观映射为 `light`".to_owned()),
                    ThemeChoice::Light,
                    |v| target.theme = Some(v),
                    mapped,
                );
            }
        }
    }

    // 2. 决定浅色主题 `lightTheme` 与深色主题 `darkTheme`
    // 若未开启跟随系统，优先用 `theme` 填充对应极性的槽位；另一个极性继续参考 lightModeTheme / darkModeTheme。
    let mut light_slot_set = false;
    let mut dark_slot_set = false;

    if follow_system != Some(true)
        && let Some(theme_name) = active_theme
        && let Some(is_dark) = classify_theme_polarity(theme_name)
    {
        if is_dark {
            dark_slot_set = true;
            map_single_theme_slot(
                "theme",
                theme_name,
                true,
                existing.dark_theme.is_some(),
                options,
                |v| target.dark_theme = Some(v),
                mapped,
                unmapped,
            );
        } else {
            light_slot_set = true;
            map_single_theme_slot(
                "theme",
                theme_name,
                false,
                existing.light_theme.is_some(),
                options,
                |v| target.light_theme = Some(v),
                mapped,
                unmapped,
            );
        }
    }

    if let Some(v) = light_val {
        handled.insert("lightModeTheme");
        match v.as_str().map(str::trim).filter(|s| !s.is_empty()) {
            Some(name) => {
                if light_slot_set {
                    push_default_aligned(
                        vec!["lightModeTheme".to_owned()],
                        "lightTheme",
                        name.to_owned(),
                        "以当前固定主题 `theme` 为准".to_owned(),
                        "未启用跟随系统主题时，浅色主题槽位已优先采用当前 `theme` 的值",
                        mapped,
                    );
                } else {
                    map_single_theme_slot(
                        "lightModeTheme",
                        name,
                        false,
                        existing.light_theme.is_some(),
                        options,
                        |id| target.light_theme = Some(id),
                        mapped,
                        unmapped,
                    );
                }
            }
            None => push_invalid("lightModeTheme", v, "非空主题名字符串", unmapped),
        }
    }

    if let Some(v) = dark_val {
        handled.insert("darkModeTheme");
        match v.as_str().map(str::trim).filter(|s| !s.is_empty()) {
            Some(name) => {
                if dark_slot_set {
                    push_default_aligned(
                        vec!["darkModeTheme".to_owned()],
                        "darkTheme",
                        name.to_owned(),
                        "以当前固定主题 `theme` 为准".to_owned(),
                        "未启用跟随系统主题时，深色主题槽位已优先采用当前 `theme` 的值",
                        mapped,
                    );
                } else {
                    map_single_theme_slot(
                        "darkModeTheme",
                        name,
                        true,
                        existing.dark_theme.is_some(),
                        options,
                        |id| target.dark_theme = Some(id),
                        mapped,
                        unmapped,
                    );
                }
            }
            None => push_invalid("darkModeTheme", v, "非空主题名字符串", unmapped),
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn map_single_theme_slot(
    source_key: &str,
    theme_name: &str,
    dark: bool,
    existing_has_value: bool,
    options: &MigrateOptions,
    write: impl FnOnce(String),
    mapped: &mut Vec<MappedItem>,
    unmapped: &mut Vec<UnmappedItem>,
) {
    let target_key = if dark { "darkTheme" } else { "lightTheme" };
    let fallback_name = if dark { "momark-dark" } else { "momark-light" };
    match map_legacy_theme_name(theme_name, dark) {
        Some((target_id, quality, note)) => {
            apply_option_field(
                existing_has_value,
                options,
                vec![source_key.to_owned()],
                target_key,
                theme_name.to_owned(),
                target_id.to_owned(),
                quality,
                note.map(str::to_owned),
                target_id.to_owned(),
                write,
                mapped,
            );
        }
        None => {
            unmapped.push(UnmappedItem {
                source_key: source_key.to_owned(),
                source_summary: theme_name.to_owned(),
                reason: UnmappedReason::UnsupportedValue,
                detail: format!(
                    "原生版未内置 1.x 主题 `{theme_name}`，将回退使用默认主题 `{fallback_name}`（后续可通过自定义 theme.toml 扩展安装）"
                ),
            });
        }
    }
}
