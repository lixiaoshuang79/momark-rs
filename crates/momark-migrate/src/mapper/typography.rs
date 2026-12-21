//! 字体、字号、行高与正文宽度的映射。

use super::*;

pub(super) fn map_editor_font_family(
    root: &Map<String, Value>,
    existing: &Config,
    options: &MigrateOptions,
    target: &mut Config,
    mapped: &mut Vec<MappedItem>,
    unmapped: &mut Vec<UnmappedItem>,
    handled: &mut HashSet<&str>,
) {
    let Some(value) = root.get("editorFontFamily") else {
        return;
    };
    handled.insert("editorFontFamily");
    let Some(raw) = value.as_str() else {
        push_invalid("editorFontFamily", value, "字体名字符串", unmapped);
        return;
    };
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("Anthropic")
        || trimmed.eq_ignore_ascii_case("Default")
    {
        push_default_aligned(
            vec!["editorFontFamily".to_owned()],
            "markdown.bodyFont",
            trimmed.to_owned(),
            "跟随墨记主题默认（Anthropic Sans + PingFang SC）".to_owned(),
            "1.x 默认正文主体字体 `Anthropic` 已内置于原生版墨记主题字体栈，无需覆写 `markdown.bodyFont`",
            mapped,
        );
        return;
    }
    apply_option_field(
        existing.markdown_body_font.is_some(),
        options,
        vec!["editorFontFamily".to_owned()],
        "markdown.bodyFont",
        trimmed.to_owned(),
        trimmed.to_owned(),
        MappingQuality::Exact,
        None,
        trimmed.to_owned(),
        |v| target.markdown_body_font = Some(v),
        mapped,
    );
}

/// 迁移后的主题是否为墨记主题：1.x 的墨记主题（含遗留 light / dark）把正文钉在 15px / 1.58
/// （`claude-editor.css` 的 `.is-claude-theme .mu-container`），`fontSize` 与 `lineHeight`
/// 偏好在 1.x 中不生效，原生版同样沿用主题默认。
///
/// 只精确匹配墨记招牌外观：内置预设主题（`momark-day` 等）如今共用同一个 `momark-`/`momark.`
/// 产品命名空间前缀，按前缀判断会把它们也误判成墨记主题。`Config.light_theme`/`dark_theme`
/// 落盘用连字符 `momark-light`/`momark-dark`（迁移产出的就是这个格式，与 `momark-theme`
/// 内部 `Theme::meta.id` 用的带命名空间 `momark.light`/`momark.dark` 是同一主题的两种等价
/// 标识，参见 `momark_theme::is_signature_id`），两种都要认。
fn momark_theme(target: &Config, existing: &Config) -> bool {
    let is_signature = |t: &str| {
        matches!(
            t,
            "momark.light" | "momark.dark" | "momark-light" | "momark-dark"
        )
    };
    let theme = |c: &Config| {
        [&c.light_theme, &c.dark_theme]
            .into_iter()
            .flatten()
            .map(|t| is_signature(t))
            .collect::<Vec<_>>()
    };
    let chosen = theme(target);
    let chosen = if chosen.is_empty() {
        theme(existing)
    } else {
        chosen
    };
    chosen.is_empty() || chosen.iter().all(|m| *m)
}


fn push_ignored_by_theme(key: &str, value: &Value, unmapped: &mut Vec<UnmappedItem>) {
    unmapped.push(UnmappedItem {
        source_key: key.to_owned(),
        source_summary: summarize_value(value),
        reason: UnmappedReason::UnsupportedValue,
        detail: "1.x 墨记主题下正文固定 15px、行高 1.58，此偏好在 1.x 中不生效；原生版同样沿用墨记主题默认"
            .to_owned(),
    });
}

pub(super) fn map_font_size(
    root: &Map<String, Value>,
    existing: &Config,
    options: &MigrateOptions,
    target: &mut Config,
    mapped: &mut Vec<MappedItem>,
    unmapped: &mut Vec<UnmappedItem>,
    handled: &mut HashSet<&str>,
) {
    let Some(value) = root.get("fontSize") else {
        return;
    };
    handled.insert("fontSize");
    if momark_theme(target, existing) {
        push_ignored_by_theme("fontSize", value, unmapped);
        return;
    }
    let Some(raw) = value.as_f64().filter(|v| v.is_finite() && *v > 0.0) else {
        push_invalid("fontSize", value, "正数字号（px）", unmapped);
        return;
    };
    let min = f64::from(*Config::MARKDOWN_FONT_SIZE_RANGE.start());
    let max = f64::from(*Config::MARKDOWN_FONT_SIZE_RANGE.end());
    let clamped = raw.clamp(min, max) as f32;
    let was_clamped = (raw - f64::from(clamped)).abs() > 1e-3;
    let (quality, note) = if was_clamped {
        (
            MappingQuality::Approximate,
            Some(format!(
                "1.x 字号 {raw}px 超出原生版范围 {min}–{max}px，已钳制为 {clamped}px"
            )),
        )
    } else {
        (MappingQuality::Exact, None)
    };
    apply_option_field(
        existing.markdown_font_size.is_some(),
        options,
        vec!["fontSize".to_owned()],
        "markdown.fontSize",
        format!("{raw}px"),
        format!("{clamped}px"),
        quality,
        note,
        clamped,
        |v| {
            target.markdown_font_size = Some(v);
            if target.markdown_custom_font_size == Some(false) {
                target.markdown_custom_font_size = Some(true);
            }
        },
        mapped,
    );
}

pub(super) fn map_line_height(
    root: &Map<String, Value>,
    existing: &Config,
    options: &MigrateOptions,
    target: &mut Config,
    mapped: &mut Vec<MappedItem>,
    unmapped: &mut Vec<UnmappedItem>,
    handled: &mut HashSet<&str>,
) {
    let Some(value) = root.get("lineHeight") else {
        return;
    };
    handled.insert("lineHeight");
    if momark_theme(target, existing) {
        push_ignored_by_theme("lineHeight", value, unmapped);
        return;
    }
    let Some(raw) = value.as_f64().filter(|v| v.is_finite() && *v > 0.0) else {
        push_invalid("lineHeight", value, "正数行高倍数", unmapped);
        return;
    };
    let min = f64::from(*Config::LINE_HEIGHT_RANGE.start());
    let max = f64::from(*Config::LINE_HEIGHT_RANGE.end());
    let rounded = ((raw.clamp(min, max)) * 1000.0).round() / 1000.0;
    let clamped = rounded as f32;
    let was_clamped = raw < min || raw > max;
    let (quality, note) = if was_clamped {
        (
            MappingQuality::Approximate,
            Some(format!(
                "1.x 行高 {raw} 超出原生版范围 {min}–{max}，已钳制为 {clamped}"
            )),
        )
    } else {
        (MappingQuality::Exact, None)
    };
    apply_option_field(
        existing.markdown_line_height.is_some(),
        options,
        vec!["lineHeight".to_owned()],
        "markdown.lineHeight",
        format!("{raw}"),
        format!("{clamped}"),
        quality,
        note,
        clamped,
        |v| target.markdown_line_height = Some(v),
        mapped,
    );
}

pub(super) fn map_editor_line_width(
    root: &Map<String, Value>,
    existing: &Config,
    options: &MigrateOptions,
    target: &mut Config,
    mapped: &mut Vec<MappedItem>,
    unmapped: &mut Vec<UnmappedItem>,
    handled: &mut HashSet<&str>,
) {
    let Some(value) = root.get("editorLineWidth") else {
        return;
    };
    handled.insert("editorLineWidth");
    let Some(raw) = value.as_str() else {
        push_invalid(
            "editorLineWidth",
            value,
            "字符串（空串或带 px/ch/% 后缀）",
            unmapped,
        );
        return;
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        push_default_aligned(
            vec!["editorLineWidth".to_owned()],
            "markdown.contentWidth",
            "\"\"".to_owned(),
            "跟随主题默认宽度".to_owned(),
            "1.x 未限制自定义编辑区宽度，保持原生版默认正文宽度",
            mapped,
        );
        return;
    }

    if trimmed == "100%" {
        let existing_set =
            existing.markdown_text_width.is_some() || existing.markdown_content_width.is_some();
        apply_option_field(
            existing_set,
            options,
            vec!["editorLineWidth".to_owned()],
            "markdown.textWidth",
            "100%".to_owned(),
            "full".to_owned(),
            MappingQuality::Exact,
            None,
            TextWidth::Full,
            |v| {
                target.markdown_text_width = Some(v);
                target.markdown_content_width = None;
            },
            mapped,
        );
        return;
    }

    if let Some(num_str) = trimmed
        .strip_suffix("px")
        .or_else(|| trimmed.strip_suffix("PX"))
    {
        let Ok(px) = num_str.trim().parse::<f64>() else {
            push_invalid(
                "editorLineWidth",
                value,
                "合法像素宽度（如 \"800px\"）",
                unmapped,
            );
            return;
        };
        if !px.is_finite() || px <= 0.0 {
            push_invalid("editorLineWidth", value, "正数像素宽度", unmapped);
            return;
        }
        let min = f64::from(*Config::CONTENT_WIDTH_RANGE.start());
        let max = f64::from(*Config::CONTENT_WIDTH_RANGE.end());
        let clamped = px.clamp(min, max).round() as u16;
        let was_clamped = px < min || px > max;
        let (quality, note) = if was_clamped {
            (
                MappingQuality::Approximate,
                Some(format!(
                    "1.x 编辑区宽度 `{trimmed}` 超出原生版范围 {min:.0}–{max:.0}px，已钳制为 {clamped}px"
                )),
            )
        } else {
            (MappingQuality::Exact, None)
        };
        let existing_set =
            existing.markdown_content_width.is_some() || existing.markdown_text_width.is_some();
        apply_option_field(
            existing_set,
            options,
            vec!["editorLineWidth".to_owned()],
            "markdown.contentWidth",
            trimmed.to_owned(),
            format!("{clamped}px"),
            quality,
            note,
            clamped,
            |v| {
                target.markdown_content_width = Some(v);
                target.markdown_text_width = None;
            },
            mapped,
        );
        return;
    }

    if let Some(num_str) = trimmed.strip_suffix('%') {
        let range = Config::CONTENT_WIDTH_PERCENT_RANGE;
        match num_str.trim().parse::<f64>() {
            Ok(pct) if pct.is_finite() && pct > 0.0 => {
                let clamped = pct
                    .clamp(f64::from(*range.start()), f64::from(*range.end()))
                    .round() as u8;
                let existing_set = existing.markdown_content_width.is_some()
                    || existing.markdown_text_width.is_some()
                    || existing.markdown_content_width_percent.is_some();
                apply_option_field(
                    existing_set,
                    options,
                    vec!["editorLineWidth".to_owned()],
                    "markdown.contentWidthPercent",
                    trimmed.to_owned(),
                    format!("{clamped}%"),
                    MappingQuality::Exact,
                    None,
                    clamped,
                    |v| {
                        target.markdown_content_width_percent = Some(v);
                        target.markdown_content_width = None;
                        target.markdown_text_width = None;
                    },
                    mapped,
                );
            }
            _ => push_invalid(
                "editorLineWidth",
                value,
                "合法百分比宽度（如 \"80%\"）",
                unmapped,
            ),
        }
        return;
    }

    if trimmed.ends_with("ch") || trimmed.ends_with("CH") {
        unmapped.push(UnmappedItem {
            source_key: "editorLineWidth".to_owned(),
            source_summary: trimmed.to_owned(),
            reason: UnmappedReason::UnsupportedValue,
            detail: format!(
                "原生版正文宽度仅支持固定逻辑像素（400–2400px）或全宽（100%），无法精确换算 `{trimmed}`"
            ),
        });
        return;
    }

    push_invalid(
        "editorLineWidth",
        value,
        "空串或带 px/ch/% 后缀的宽度字符串",
        unmapped,
    );
}

pub(super) fn map_code_font_family(
    root: &Map<String, Value>,
    existing: &Config,
    options: &MigrateOptions,
    target: &mut Config,
    mapped: &mut Vec<MappedItem>,
    unmapped: &mut Vec<UnmappedItem>,
    handled: &mut HashSet<&str>,
) {
    let Some(value) = root.get("codeFontFamily") else {
        return;
    };
    handled.insert("codeFontFamily");
    let Some(raw) = value.as_str() else {
        push_invalid("codeFontFamily", value, "等宽字体名字符串", unmapped);
        return;
    };
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("ui-monospace")
        || trimmed.eq_ignore_ascii_case("monospace")
        || trimmed.eq_ignore_ascii_case("Default")
    {
        push_default_aligned(
            vec!["codeFontFamily".to_owned()],
            "editor.font",
            trimmed.to_owned(),
            "跟随系统默认等宽字体".to_owned(),
            "1.x 使用通用 CSS 等宽族关键词，原生版留空将自动使用系统等宽字体栈",
            mapped,
        );
        return;
    }
    apply_option_field(
        existing.editor_font.is_some(),
        options,
        vec!["codeFontFamily".to_owned()],
        "editor.font",
        trimmed.to_owned(),
        trimmed.to_owned(),
        MappingQuality::Approximate,
        Some("在原生版中 `editor.font` 同时作为源码模式与 Markdown 代码块的等宽字体".to_owned()),
        trimmed.to_owned(),
        |v| target.editor_font = Some(v),
        mapped,
    );
}

pub(super) fn map_code_font_size(
    root: &Map<String, Value>,
    existing: &Config,
    options: &MigrateOptions,
    target: &mut Config,
    mapped: &mut Vec<MappedItem>,
    unmapped: &mut Vec<UnmappedItem>,
    handled: &mut HashSet<&str>,
) {
    let Some(value) = root.get("codeFontSize") else {
        return;
    };
    handled.insert("codeFontSize");
    let Some(raw) = value.as_f64().filter(|v| v.is_finite() && *v > 0.0) else {
        push_invalid("codeFontSize", value, "正数字号（12–28）", unmapped);
        return;
    };
    let min = f64::from(*Config::EDITOR_SIZE_RANGE.start());
    let max = f64::from(*Config::EDITOR_SIZE_RANGE.end());
    let clamped = raw.clamp(min, max) as f32;
    let was_clamped = raw < min || raw > max;
    let note = if was_clamped {
        format!(
            "1.x 代码字号 {raw} 超出原生版范围 {min}–{max}，已钳制为 {clamped}；原生版中 `editor.size` 同时影响源码模式字号"
        )
    } else {
        "在原生版中 `editor.size` 同时控制源码模式与等宽编辑字号".to_owned()
    };
    apply_option_field(
        existing.editor_size.is_some(),
        options,
        vec!["codeFontSize".to_owned()],
        "editor.size",
        format!("{raw}"),
        format!("{clamped}"),
        MappingQuality::Approximate,
        Some(note),
        clamped,
        |v| target.editor_size = Some(v),
        mapped,
    );
}
