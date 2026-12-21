//! 官方认证：插件包内容摘要与 ed25519 签名。
//!
//! 摘要按包内每个文件（除签名文件本身）的「相对路径 + SHA-256」排序后拼成一段确定的文本：
//!
//! ```text
//! momark-plugin-digest-v1
//! <sha256>  <相对路径>
//! ...
//! ```
//!
//! 签名就签这段文本。签名文件 `SIGNATURE` 是 JSON：`{"key_id": "...", "signature": "<十六进制>"}`。
//! 宿主内置官方公钥（[`OFFICIAL_KEYS`]）；验签通过、且 `key_id` 属于官方的包才算「官方认证」。

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use momark_ext::permissions::sha256_hex;
use serde::{Deserialize, Serialize};

/// 签名文件名。
pub const SIGNATURE_FILE: &str = "SIGNATURE";
const DIGEST_HEADER: &str = "momark-plugin-digest-v1";

/// 一把官方公钥：标识与 32 字节公钥（十六进制）。
pub struct OfficialKey {
    /// 密钥标识，写在签名文件里。
    pub key_id: &'static str,
    /// ed25519 公钥（十六进制，64 字符）。
    pub public_hex: &'static str,
}

/// 内置的官方公钥。私钥不在仓库里（见 `docs/plugins/signing.md`）；轮换密钥时追加新公钥，旧公钥保留到其签过的包全部过期。
pub const OFFICIAL_KEYS: &[OfficialKey] = &[OfficialKey {
    key_id: "momark-official-2026",
    public_hex: include_str!("../keys/momark-official-2026.pub").trim_ascii(),
}];

/// 签名文件内容。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignatureFile {
    /// 签名所用密钥的标识。
    pub key_id: String,
    /// ed25519 签名（十六进制，128 字符）。
    pub signature: String,
}

/// 包的认证结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verification {
    /// 官方密钥签名，且内容未被改动。
    Official {
        /// 密钥标识。
        key_id: String,
    },
    /// 没有签名文件。
    Unsigned,
    /// 有签名，但不是官方密钥（第三方自签名）。签名本身不被信任，等同未认证，只做展示。
    ThirdPartySigned {
        /// 声明的密钥标识。
        key_id: String,
    },
    /// 签名与内容不符（包被改动过），或签名文件损坏。
    Invalid(String),
}

impl Verification {
    /// 是否官方认证。
    pub fn is_official(&self) -> bool {
        matches!(self, Self::Official { .. })
    }
}

/// 计算目录（插件包解开后的根目录）的内容摘要文本。
///
/// # Errors
///
/// 读目录或文件失败时返回错误；遇到符号链接视为错误（包内不允许符号链接）。
pub fn digest_dir(root: &Path) -> Result<String, String> {
    let mut files = BTreeMap::new();
    collect(root, root, &mut files)?;
    let mut text = String::from(DIGEST_HEADER);
    text.push('\n');
    for (rel, hash) in files {
        text.push_str(&hash);
        text.push_str("  ");
        text.push_str(&rel);
        text.push('\n');
    }
    Ok(text)
}

fn collect(root: &Path, dir: &Path, out: &mut BTreeMap<String, String>) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        let meta = fs::symlink_metadata(&path).map_err(|e| e.to_string())?;
        if meta.file_type().is_symlink() {
            return Err(format!("{}: 插件包内不允许符号链接", path.display()));
        }
        if meta.is_dir() {
            collect(root, &path, out)?;
            continue;
        }
        let rel = relative(root, &path);
        if rel == SIGNATURE_FILE {
            continue;
        }
        let bytes = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        out.insert(rel, sha256_hex(&bytes));
    }
    Ok(())
}

fn relative(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex<const N: usize>(text: &str) -> Option<[u8; N]> {
    let text = text.trim();
    if text.len() != N * 2 {
        return None;
    }
    let mut out = [0u8; N];
    for (i, chunk) in text.as_bytes().chunks(2).enumerate() {
        let s = std::str::from_utf8(chunk).ok()?;
        out[i] = u8::from_str_radix(s, 16).ok()?;
    }
    Some(out)
}

/// 生成一把新的签名私钥（32 字节种子，十六进制）及其公钥（十六进制）。
///
/// # Errors
///
/// 系统随机数不可用时返回错误。
pub fn generate_keypair() -> Result<(String, String), String> {
    let mut seed = [0u8; 32];
    getrandom::getrandom(&mut seed).map_err(|e| e.to_string())?;
    let key = SigningKey::from_bytes(&seed);
    Ok((hex(&seed), hex(key.verifying_key().as_bytes())))
}

/// 用私钥（十六进制种子）给目录签名，写入 `SIGNATURE`。
///
/// # Errors
///
/// 私钥格式不对、算摘要或写文件失败时返回错误。
pub fn sign_dir(root: &Path, key_id: &str, secret_hex: &str) -> Result<PathBuf, String> {
    let seed: [u8; 32] = unhex(secret_hex).ok_or("私钥格式不对：应为 64 位十六进制")?;
    let key = SigningKey::from_bytes(&seed);
    let digest = digest_dir(root)?;
    let signature = key.sign(digest.as_bytes());
    let file = SignatureFile {
        key_id: key_id.to_owned(),
        signature: hex(&signature.to_bytes()),
    };
    let path = root.join(SIGNATURE_FILE);
    let json = serde_json::to_string_pretty(&file).map_err(|e| e.to_string())?;
    fs::write(&path, json).map_err(|e| e.to_string())?;
    Ok(path)
}

/// 用给定的公钥表核验目录。
pub fn verify_dir_with(root: &Path, keys: &[(&str, &str)]) -> Verification {
    let sig_path = root.join(SIGNATURE_FILE);
    let Ok(text) = fs::read_to_string(&sig_path) else {
        return Verification::Unsigned;
    };
    let Ok(file) = serde_json::from_str::<SignatureFile>(&text) else {
        return Verification::Invalid("签名文件损坏".to_owned());
    };
    let Some((_, public_hex)) = keys.iter().find(|(id, _)| *id == file.key_id) else {
        return Verification::ThirdPartySigned {
            key_id: file.key_id,
        };
    };
    let Some(public) = unhex::<32>(public_hex) else {
        return Verification::Invalid("内置公钥格式不对".to_owned());
    };
    let Ok(verifying) = VerifyingKey::from_bytes(&public) else {
        return Verification::Invalid("内置公钥无效".to_owned());
    };
    let Some(sig_bytes) = unhex::<64>(&file.signature) else {
        return Verification::Invalid("签名格式不对".to_owned());
    };
    let signature = Signature::from_bytes(&sig_bytes);
    let digest = match digest_dir(root) {
        Ok(d) => d,
        Err(e) => return Verification::Invalid(e),
    };
    match verifying.verify(digest.as_bytes(), &signature) {
        Ok(()) => Verification::Official {
            key_id: file.key_id,
        },
        Err(_) => Verification::Invalid("签名与包内容不符（包可能被改动过）".to_owned()),
    }
}

/// 用内置官方公钥核验目录。
pub fn verify_dir(root: &Path) -> Verification {
    let keys: Vec<(&str, &str)> = OFFICIAL_KEYS
        .iter()
        .map(|k| (k.key_id, k.public_hex))
        .collect();
    verify_dir_with(root, &keys)
}
