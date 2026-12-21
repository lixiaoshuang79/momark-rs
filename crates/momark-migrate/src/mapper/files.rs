//! 图片保存位置与文件树排除规则的映射。

use super::*;

pub(super) fn map_image_folder_group(
    root: &Map<String, Value>,
    existing: &Config,
    options: &MigrateOptions,
    target: &mut Config,
    mapped: &mut Vec<MappedItem>,
    unmapped: &mut Vec<UnmappedItem>,
    handled: &mut HashSet<&str>,
) {
    let prefer_val = root.get("imagePreferRelativeDirectory");
    let name_val = root.get("imageRelativeDirectoryName");
    let action_val = root.get("imageInsertAction");

    let prefer_relative = match prefer_val {
        Some(v) => {
            handled.insert("imagePreferRelativeDirectory");
            match v.as_bool() {
                Some(b) => Some(b),
                None => {
                    push_invalid("imagePreferRelativeDirectory", v, "布尔值", unmapped);
                    None
                }
            }
        }
        None => None,
    };

    let folder_name = match name_val {
        Some(v) => {
            handled.insert("imageRelativeDirectoryName");
            match v.as_str() {
                Some(s) => Some(s.trim()),
                None => {
                    push_invalid(
                        "imageRelativeDirectoryName",
                        v,
                        "相对目录名字符串",
                        unmapped,
                    );
                    None
                }
            }
        }
        None => None,
    };

    let insert_action = match action_val {
        Some(v) => {
            handled.insert("imageInsertAction");
            match v.as_str() {
                Some(s @ ("upload" | "folder" | "path")) => Some(s),
                _ => {
                    push_invalid(
                        "imageInsertAction",
                        v,
                        "\"upload\"、\"folder\" 或 \"path\"",
                        unmapped,
                    );
                    None
                }
            }
        }
        None => None,
    };

    if let Some(action) = insert_action {
        match action {
            "upload" => unmapped.push(UnmappedItem {
                source_key: "imageInsertAction".to_owned(),
                source_summary: "upload".to_owned(),
                reason: UnmappedReason::PluginFeature,
                detail:
                    "自动上传图片至图床已规划由插件（`image.upload` 能力）承载，核心配置不直接接管"
                        .to_owned(),
            }),
            "path" => unmapped.push(UnmappedItem {
                source_key: "imageInsertAction".to_owned(),
                source_summary: "path".to_owned(),
                reason: UnmappedReason::UnsupportedSetting,
                detail:
                    "原生版插入图片默认按 `markdown.imageFolder` 归档，暂无“仅引用原绝对路径”模式"
                        .to_owned(),
            }),
            "folder" => {
                // 由下方相对目录映射承接
            }
            _ => {}
        }
    }

    let wants_relative_folder = prefer_relative == Some(true) || insert_action == Some("folder");
    if wants_relative_folder {
        let resolved = folder_name.filter(|s| !s.is_empty()).unwrap_or("assets");
        let mut src_keys = Vec::new();
        if prefer_relative == Some(true) {
            src_keys.push("imagePreferRelativeDirectory".to_owned());
        }
        if insert_action == Some("folder") {
            src_keys.push("imageInsertAction".to_owned());
        }
        if name_val.is_some() {
            src_keys.push("imageRelativeDirectoryName".to_owned());
        }
        apply_option_field(
            existing.markdown_image_folder.is_some(),
            options,
            src_keys,
            "markdown.imageFolder",
            resolved.to_owned(),
            resolved.to_owned(),
            MappingQuality::Exact,
            Some("同样支持 `${filename}` 占位符，固定相对于当前文档所在目录".to_owned()),
            resolved.to_owned(),
            |v| target.markdown_image_folder = Some(v),
            mapped,
        );
    } else if prefer_val.is_some() || name_val.is_some() {
        let mut src_keys = Vec::new();
        if prefer_val.is_some() {
            src_keys.push("imagePreferRelativeDirectory".to_owned());
        }
        if name_val.is_some() {
            src_keys.push("imageRelativeDirectoryName".to_owned());
        }
        push_default_aligned(
            src_keys,
            "markdown.imageFolder",
            "未启用相对图片目录".to_owned(),
            "未设置（默认存于文档同级目录）".to_owned(),
            "1.x 未开启相对图片子目录，未覆写 `markdown.imageFolder`",
            mapped,
        );
    }
}

pub(super) fn map_files_exclude_group(
    root: &Map<String, Value>,
    existing: &Config,
    options: &MigrateOptions,
    target: &mut Config,
    mapped: &mut Vec<MappedItem>,
    unmapped: &mut Vec<UnmappedItem>,
    handled: &mut HashSet<&str>,
) {
    let mut combined: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut source_keys: Vec<String> = Vec::new();
    let mut saw_any = false;

    for key in ["treePathExcludePatterns", "searchExclusions"] {
        let Some(value) = root.get(key) else {
            continue;
        };
        handled.insert(key);
        saw_any = true;
        let Some(arr) = value.as_array() else {
            push_invalid(key, value, "字符串数组", unmapped);
            continue;
        };
        let mut valid_array = true;
        for item in arr {
            let Some(pattern) = item.as_str() else {
                valid_array = false;
                continue;
            };
            let trimmed = pattern.trim();
            if !trimmed.is_empty() && seen.insert(trimmed.to_owned()) {
                combined.push(trimmed.to_owned());
            }
        }
        if !valid_array {
            push_invalid(key, value, "全部元素为字符串的 glob 规则数组", unmapped);
        }
        source_keys.push(key.to_owned());
    }

    if !saw_any || source_keys.is_empty() {
        return;
    }

    if combined.is_empty() {
        push_default_aligned(
            source_keys,
            "files.exclude",
            "[]".to_owned(),
            "[]（默认）".to_owned(),
            "1.x 排除规则列表为空，无需写入",
            mapped,
        );
        return;
    }

    let summary = format!("[{}]", combined.join(", "));
    let note = if source_keys.len() > 1 {
        Some("原生版将文件树与全局搜索的排除规则合并为 `files.exclude`（已自动去重）".to_owned())
    } else {
        None
    };
    apply_option_field(
        !existing.files_exclude.is_empty(),
        options,
        source_keys,
        "files.exclude",
        summary.clone(),
        summary,
        MappingQuality::Exact,
        note,
        combined,
        |v| target.files_exclude = v,
        mapped,
    );
}
