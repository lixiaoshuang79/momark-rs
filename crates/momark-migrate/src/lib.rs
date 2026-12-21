//! 墨记 1.x（Electron / Muya）用户偏好向墨记原生版 `momark-config` 的迁移工具。
//!
//! 本 crate 不依赖任何界面层，职责限定为：
//! 1. **只读**解析 1.x 的 `preferences.json`（默认位置见 [`legacy_preferences_path`]）；
//! 2. 按字段映射表生成可供界面预览的 [`MigrationPlan`]（包含将写入的 [`MappedItem`] 与无法迁移的 [`UnmappedItem`]）；
//! 3. 在用户确认后，由调用方显式调用 [`MigrationPlan::apply_to`] 原子写出到原生版 `config.json`。
//!
//! 本 crate 绝不修改或删除 1.x 的偏好文件。

mod mapper;
mod types;

#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};

use momark_config::Config;
use serde_json::Value;

pub use mapper::KNOWN_LEGACY_KEYS;
pub use types::{
    MappedItem, MappingQuality, MigrateError, MigrateOptions, MigrationPlan, UnmappedItem,
    UnmappedReason,
};

/// 墨记 1.x 在系统配置根目录下的应用文件夹名。
pub const LEGACY_APP_DIR_NAME: &str = "墨记";

/// 墨记 1.x 偏好设置的文件名。
pub const LEGACY_PREFERENCES_FILE: &str = "preferences.json";

/// 返回墨记 1.x 的 userData 目录（Electron `app.getPath('userData')`）；无法确定时返回 `None`。
pub fn legacy_user_data_dir() -> Option<PathBuf> {
    Some(momark_config::files::user_config_root()?.join(LEGACY_APP_DIR_NAME))
}

/// 返回墨记 1.x 偏好文件的默认路径；无法确定用户配置根目录时返回 `None`。
///
/// - `macOS`：`~/Library/Application Support/墨记/preferences.json`
/// - `Windows`：`%APPDATA%\墨记\preferences.json`
/// - `Linux`：`$XDG_CONFIG_HOME/墨记/preferences.json`（未设置时为 `~/.config/墨记/preferences.json`）
pub fn legacy_preferences_path() -> Option<PathBuf> {
    let root = momark_config::files::user_config_root()?;
    Some(legacy_preferences_path_in(&root))
}

/// 返回指定配置根目录 `config_root` 下墨记 1.x 偏好文件的路径。
pub fn legacy_preferences_path_in(config_root: &Path) -> PathBuf {
    config_root
        .join(LEGACY_APP_DIR_NAME)
        .join(LEGACY_PREFERENCES_FILE)
}

/// 从 JSON 文本解析墨记 1.x 偏好并生成迁移计划。
///
/// `existing` 为当前原生版已有的 [`Config`]，结合 `options` 决定是否覆盖已有设置。
/// 返回的 [`MigrationPlan`] 仅存在于内存中，不会对磁盘执行任何写入。
///
/// # Errors
///
/// 当 `json_text` 不是合法 JSON 时返回 [`MigrateError::InvalidJson`]；
/// 当根节点不是 JSON 对象时返回 [`MigrateError::RootNotObject`]。
pub fn plan_from_str(
    json_text: &str,
    existing: &Config,
    options: &MigrateOptions,
) -> Result<MigrationPlan, MigrateError> {
    let stripped = json_text.strip_prefix('\u{feff}').unwrap_or(json_text);
    let value: Value =
        serde_json::from_str(stripped).map_err(|err| MigrateError::InvalidJson(err.to_string()))?;
    let Some(root) = value.as_object() else {
        return Err(MigrateError::RootNotObject);
    };
    Ok(mapper::build_plan(root, existing, options))
}

/// 以只读方式读取指定路径的 1.x `preferences.json` 并生成迁移计划。
///
/// # Errors
///
/// 当文件不存在时返回 [`MigrateError::SourceNotFound`]；读取失败返回 [`MigrateError::Io`]；
/// JSON 解析失败或根节点非对象时返回 [`MigrateError::InvalidJson`] 或 [`MigrateError::RootNotObject`]。
pub fn plan_from_file(
    path: &Path,
    existing: &Config,
    options: &MigrateOptions,
) -> Result<MigrationPlan, MigrateError> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return Err(MigrateError::SourceNotFound(path.to_path_buf()));
        }
        Err(source) => {
            return Err(MigrateError::Io {
                path: path.to_path_buf(),
                source,
            });
        }
    };
    let mut plan = plan_from_str(&text, existing, options)?;
    plan.source_path = Some(path.to_path_buf());
    Ok(plan)
}

/// 读取默认路径（[`legacy_preferences_path`]）的 1.x 偏好并生成迁移计划。
///
/// 本函数仅读取 1.x 文件，不修改任何磁盘内容。
///
/// # Errors
///
/// 无法确定默认路径或文件不存在时返回 [`MigrateError::SourceNotFound`]；
/// 读取或解析失败时返回对应的 [`MigrateError`]。
pub fn plan_default_legacy(
    existing: &Config,
    options: &MigrateOptions,
) -> Result<MigrationPlan, MigrateError> {
    let Some(path) = legacy_preferences_path() else {
        return Err(MigrateError::SourceNotFound(PathBuf::from(
            LEGACY_PREFERENCES_FILE,
        )));
    };
    plan_from_file(&path, existing, options)
}
