//! 扩展启用状态、权限授权快照与扩展配置状态（`extensions-state.json`）。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// 持久化在配置目录 `extensions-state.json` 中的扩展运行状态。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExtensionsState {
    /// 状态文件模式版本（当前为 `1`）。
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    /// 各扩展的显式启停状态（L0 默认启用，L1 默认停用）。
    #[serde(default)]
    pub enabled: BTreeMap<String, bool>,
    /// 已获用户确认授权的 L1 权限快照，按扩展 ID 索引。
    #[serde(default)]
    pub grants: BTreeMap<String, PermissionGrant>,
    /// 各扩展非密钥字段的配置值，按扩展 ID 和字段名索引。
    #[serde(default)]
    pub config: BTreeMap<String, BTreeMap<String, serde_json::Value>>,
    /// 当前启用的外部语言包标识（`"<ext_id>:<locale>"`）。
    #[serde(default)]
    pub active_locale: Option<String>,
    /// 当前启用的外部键位方案标识（`"<ext_id>:<keymap_id>"`）。
    #[serde(default)]
    pub active_keymap: Option<String>,
}

/// 单条 L1 扩展授权记录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermissionGrant {
    /// 用户授权时权限声明的 SHA-256 指纹。
    pub permissions_hash: String,
}

const fn default_schema_version() -> u32 {
    1
}

impl Default for ExtensionsState {
    fn default() -> Self {
        Self {
            schema_version: 1,
            enabled: BTreeMap::new(),
            grants: BTreeMap::new(),
            config: BTreeMap::new(),
            active_locale: None,
            active_keymap: None,
        }
    }
}

impl ExtensionsState {
    /// 从 JSON 文本解析状态文件；格式损坏时回退为默认空状态，不阻塞启动。
    pub fn parse(text: &str) -> Self {
        serde_json::from_str(text).unwrap_or_default()
    }

    /// 序列化为带缩进的 JSON 文本。
    ///
    /// # Errors
    ///
    /// 序列化失败时返回 `serde_json::Error`。
    pub fn to_json_pretty(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }

    /// 判断 L0 扩展当前是否启用；未记录时默认启用。
    pub fn is_l0_enabled(&self, id: &str) -> bool {
        self.enabled.get(id).copied().unwrap_or(true)
    }

    /// 判断 L1 扩展当前是否启用，且权限指纹与已授权快照一致。
    pub fn is_l1_enabled(&self, id: &str, current_hash: &str) -> bool {
        self.enabled.get(id).copied().unwrap_or(false)
            && self
                .grants
                .get(id)
                .is_some_and(|grant| grant.permissions_hash == current_hash)
    }

    /// 设置扩展启停状态。
    pub fn set_enabled(&mut self, id: &str, enabled: bool) {
        self.enabled.insert(id.to_owned(), enabled);
    }
}
