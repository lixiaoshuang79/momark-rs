//! 插件状态：开关、授权、来源、更新策略、版本锁定，落在 `<插件根>/state.json`。

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

/// 插件来源。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Source {
    /// 编进主程序的内置官方插件。
    Builtin,
    /// 插件索引（官方或社区）。
    Index {
        /// 索引地址。
        url: String,
    },
    /// git 仓库。
    Git {
        /// 仓库地址。
        url: String,
    },
    /// `.mmplugin` 文件。
    File {
        /// 安装时的文件路径。
        path: String,
    },
    /// 本地目录（开发模式：链接而非复制，改动即时生效）。
    Dev {
        /// 目录路径。
        path: String,
    },
}

/// 自动更新设置。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AutoUpdate {
    /// 按默认：官方认证插件自动更新，第三方不自动。
    #[default]
    Default,
    /// 总是自动更新。
    On,
    /// 从不自动更新。
    Off,
}

/// 单个插件的记录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginRecord {
    /// 是否启用。
    pub enabled: bool,
    /// 来源。
    pub source: Source,
    /// 当前版本。
    pub version: String,
    /// 是否官方认证（安装或更新时的验签结果）。
    #[serde(default)]
    pub official: bool,
    /// 用户授权时的权限指纹；与当前清单不一致时需重新授权才能启用 L1 能力。
    #[serde(default)]
    pub granted_hash: Option<String>,
    /// 自动更新设置。
    #[serde(default)]
    pub auto_update: AutoUpdate,
    /// 锁定在当前版本。
    #[serde(default)]
    pub pinned: bool,
    /// 上一版本号（可回退时存在）。
    #[serde(default)]
    pub previous: Option<String>,
}

impl PluginRecord {
    /// 按来源与认证结果判断是否应自动更新（magpie 规则：官方自动，第三方等用户确认）。
    pub fn should_auto_update(&self) -> bool {
        if self.pinned || matches!(self.source, Source::Builtin | Source::Dev { .. }) {
            return false;
        }
        match self.auto_update {
            AutoUpdate::On => true,
            AutoUpdate::Off => false,
            AutoUpdate::Default => self.official,
        }
    }
}

/// 全部插件的状态。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct State {
    /// 状态文件格式版本。
    #[serde(default = "one")]
    pub schema_version: u32,
    /// 按插件 id 记录。
    #[serde(default)]
    pub plugins: BTreeMap<String, PluginRecord>,
}

const fn one() -> u32 {
    1
}

impl State {
    /// 读取状态；文件不存在或损坏时返回空状态（损坏的文件另存为 `.bak` 以便排查）。
    pub fn load(path: &Path) -> Self {
        let Ok(text) = fs::read_to_string(path) else {
            return Self {
                schema_version: 1,
                ..Self::default()
            };
        };
        match serde_json::from_str(&text) {
            Ok(state) => state,
            Err(_) => {
                let _ = fs::copy(path, path.with_extension("json.bak"));
                Self {
                    schema_version: 1,
                    ..Self::default()
                }
            }
        }
    }

    /// 原子写回。
    ///
    /// # Errors
    ///
    /// 写盘失败时返回错误。
    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let tmp = path.with_extension("json.tmp");
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        fs::write(&tmp, json).map_err(|e| e.to_string())?;
        fs::rename(&tmp, path).map_err(|e| e.to_string())
    }
}
