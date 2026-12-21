//! GUI 无关的 Momark 扩展清单、权限模型、状态存储与 L1 JSON 协议数据层。

pub mod manifest;
pub mod permissions;
pub mod protocol;
pub mod state;
pub mod validate;

#[cfg(test)]
mod tests;

pub use manifest::*;
pub use permissions::*;
pub use protocol::*;
pub use state::*;
pub use validate::*;

/// 墨记插件清单文件名。
pub const MANIFEST_FILE: &str = "momark-plugin.toml";
/// 兼容的 Momark 扩展清单文件名。
pub const LEGACY_MANIFEST_FILE: &str = "momark-extension.toml";

/// 校验扩展包 ID 是否符合 `author.name` 规范（小写字母/数字/连字符分段，总长不超过 64 字节）。
pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_ID_LEN
        && id.contains('.')
        && id.split('.').all(|part| {
            let alnum = |c: u8| c.is_ascii_lowercase() || c.is_ascii_digit();
            part.bytes().next().is_some_and(alnum) && part.bytes().all(|b| alnum(b) || b == b'-')
        })
}

/// 解析 `momark-extension.toml` 文本；仅检查 TOML 语法与严格字段（`deny_unknown_fields`）。
///
/// # Errors
///
/// 当 TOML 语法或字段类型不合法时返回错误说明。
pub fn parse_manifest(toml_str: &str) -> Result<Manifest, String> {
    toml::from_str(toml_str).map_err(|err| err.to_string())
}
