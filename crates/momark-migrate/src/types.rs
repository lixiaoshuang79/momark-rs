//! 迁移计划、映射结果与错误类型定义。

use std::fmt;
use std::path::{Path, PathBuf};

use momark_config::{Config, DefaultEol, Saved};

/// 迁移过程可能返回的错误。
#[derive(Debug)]
pub enum MigrateError {
    /// 指定的 1.x 偏好文件不存在。
    SourceNotFound(PathBuf),
    /// 读取来源文件或写入目标配置文件时发生 I/O 错误。
    Io {
        /// 发生错误的文件路径。
        path: PathBuf,
        /// 底层 I/O 错误。
        source: std::io::Error,
    },
    /// 来源文件不是合法的 JSON 文本。
    InvalidJson(String),
    /// 来源 JSON 的根节点不是对象（`{ ... }`）。
    RootNotObject,
}

impl fmt::Display for MigrateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SourceNotFound(path) => {
                write!(f, "未找到墨记 1.x 偏好文件：{}", path.display())
            }
            Self::Io { path, source } => {
                write!(f, "读写配置文件失败（{}）：{source}", path.display())
            }
            Self::InvalidJson(detail) => write!(f, "1.x 偏好文件 JSON 解析失败：{detail}"),
            Self::RootNotObject => write!(f, "1.x 偏好文件根节点必须是 JSON 对象"),
        }
    }
}

impl std::error::Error for MigrateError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}

/// 生成迁移计划时的行为选项。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MigrateOptions {
    /// 当目标 `Config` 中某字段已存在用户设置时，是否用 1.x 的值覆盖。
    ///
    /// 默认为 `false`：仅填充原生版尚未设置的项，避免覆盖用户在新版中已经调好的配置。
    pub overwrite_existing: bool,
    /// 当 1.x 的 `endOfLine` 为 `"default"` 时，按哪个平台默认行尾映射。
    ///
    /// 默认按当前编译平台决定（Windows 为 [`DefaultEol::CrLf`]，其余为 [`DefaultEol::Lf`]）。
    pub platform_default_eol: DefaultEol,
}

impl Default for MigrateOptions {
    fn default() -> Self {
        Self {
            overwrite_existing: false,
            platform_default_eol: if cfg!(windows) {
                DefaultEol::CrLf
            } else {
                DefaultEol::Lf
            },
        }
    }
}

/// 单条已映射配置项的保真度等级。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MappingQuality {
    /// 语义与取值完全等价的无损映射。
    Exact,
    /// 存在近似语义、数值钳制或部分能力差异的映射（详情见 [`MappedItem::note`]）。
    Approximate,
    /// 1.x 的值已与原生版默认行为对齐（如默认字体 `"Anthropic"`），无需额外写入覆写。
    DefaultAligned,
}

/// 迁移计划中的一条可映射项，用于界面向用户展示“将写入什么”。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MappedItem {
    /// 来源的 1.x 偏好键名（单键或联合决策的多键）。
    pub source_keys: Vec<String>,
    /// 目标 `momark-config` 的 JSON 键路径（如 `editor.autoSave`、`markdown.fontSize`、`theme`）。
    pub target_key: String,
    /// 来源值的可读摘要。
    pub source_summary: String,
    /// 目标值的可读摘要。
    pub target_summary: String,
    /// 映射保真度等级。
    pub quality: MappingQuality,
    /// 面向用户的补充说明（如范围钳制、近似语义或默认对齐说明）。
    pub note: Option<String>,
    /// 该项在执行迁移时是否实际写入目标 `Config`。
    ///
    /// 当 [`MappingQuality::DefaultAligned`] 或目标已有值且 `overwrite_existing == false` 时为 `false`。
    pub will_write: bool,
    /// 目标 `existing` 配置中该字段是否已经存在用户设置。
    pub existing_conflict: bool,
}

/// 1.x 偏好项无法迁移到核心 `Config` 的原因分类。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UnmappedReason {
    /// 对应能力已规划由插件承载（标注、浏览器面板、内嵌 HTML、图床上传、图表扩展等）。
    PluginFeature,
    /// 原生版 `momark-config` 暂无对应的配置项。
    UnsupportedSetting,
    /// 原生版存在对应配置项，但当前 1.x 取值暂不受支持或无法精确换算（如非内置主题/语言、`ch` 单位）。
    UnsupportedValue,
    /// 属于运行态或临时界面布局状态，不属于静态偏好配置。
    RuntimeState,
    /// 1.x 偏好文件中的字段类型或值格式无效。
    InvalidValue,
    /// 未在 1.x `schema.json` 或 `static/preference.json` 中定义的未知键。
    UnknownKey,
}

/// 迁移计划中的一条无法迁移项，供界面向用户如实告知。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnmappedItem {
    /// 来源的 1.x 偏好键名。
    pub source_key: String,
    /// 来源值的可读摘要。
    pub source_summary: String,
    /// 无法迁移的原因分类。
    pub reason: UnmappedReason,
    /// 面向用户的中文说明。
    pub detail: String,
}

/// 墨记 1.x 偏好向原生版 `momark-config` 的完整迁移计划。
///
/// 由 [`crate::plan_from_str`]、[`crate::plan_from_file`] 或 [`crate::plan_default_legacy`] 生成，
/// 界面可先将 [`Self::mapped`] 与 [`Self::unmapped`] 展示给用户确认，再调用 [`Self::apply_to`] 落盘。
#[derive(Debug, Clone, PartialEq)]
pub struct MigrationPlan {
    /// 来源 1.x 偏好文件路径（从内存文本解析时为 `None`）。
    pub source_path: Option<PathBuf>,
    /// 合并映射结果后的目标配置；执行 [`Self::apply_to`] 时将写出该配置。
    pub target_config: Config,
    /// 已识别并映射的配置项列表（按稳定顺序排列）。
    pub mapped: Vec<MappedItem>,
    /// 无法迁移的配置项列表（按稳定顺序排列）。
    pub unmapped: Vec<UnmappedItem>,
}

impl MigrationPlan {
    /// 计划中是否包含相对 `base` 真正发生变动的配置。
    pub fn has_changes(&self, base: &Config) -> bool {
        self.target_config != *base
    }

    /// 将实际写入目标 `Config` 的映射项条数（即 `will_write == true` 的项）。
    pub fn write_count(&self) -> usize {
        self.mapped.iter().filter(|item| item.will_write).count()
    }

    /// 无法迁移项的条数。
    pub fn unmapped_count(&self) -> usize {
        self.unmapped.len()
    }

    /// 按迁移计划将 [`Self::target_config`] 原子写入目标配置文件 `target_path`。
    ///
    /// 底层复用 [`Config::save_to`]，自动保留原文件未修改的项、未知键并在含注释或损坏时备份 `.json.bak`。
    /// 本方法只写目标路径，绝不修改任何 1.x 偏好文件。
    ///
    /// # Errors
    ///
    /// 当目标文件无法读取、备份或原子写入失败时返回 [`MigrateError::Io`]。
    pub fn apply_to(&self, target_path: &Path, base: &Config) -> Result<Saved, MigrateError> {
        self.target_config
            .save_to(target_path, base)
            .map_err(|source| MigrateError::Io {
                path: target_path.to_path_buf(),
                source,
            })
    }
}
