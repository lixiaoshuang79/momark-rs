//! 插件索引：一个 JSON 文件，列出可安装的插件、版本、下载地址与摘要。
//!
//! 官方索引与社区索引格式相同；「官方」以包内签名为准，索引里的 `official` 字段只用于展示与筛选。

use serde::{Deserialize, Serialize};

/// 默认的官方插件索引地址。
pub const OFFICIAL_INDEX: &str =
    "https://raw.githubusercontent.com/lixiaoshuang79/momark-plugins/main/index.json";

/// 索引文件。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Index {
    /// 格式版本。
    pub schema_version: u32,
    /// 索引名称。
    pub name: String,
    /// 插件列表。
    pub plugins: Vec<IndexEntry>,
}

/// 索引中的一个插件版本。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexEntry {
    /// 插件 id。
    pub id: String,
    /// 展示名。
    pub name: String,
    /// 描述。
    #[serde(default)]
    pub description: String,
    /// 最新版本。
    pub version: String,
    /// `.mmplugin` 下载地址。
    pub url: String,
    /// 包的 SHA-256（十六进制）。
    pub sha256: String,
    /// 是否官方（展示用；以签名为准）。
    #[serde(default)]
    pub official: bool,
    /// 最低兼容的墨记版本。
    #[serde(default)]
    pub min_momark_version: Option<String>,
    /// 更新日志（简短）。
    #[serde(default)]
    pub changelog: Option<String>,
}

/// 解析索引。
///
/// # Errors
///
/// JSON 不合法时返回错误。
pub fn parse(text: &str) -> Result<Index, String> {
    serde_json::from_str(text).map_err(|e| format!("插件索引格式不对：{e}"))
}

/// 下载地址的内容：`file://` 直接读，`https://` 走系统 curl（与 Momark 的网络请求方式一致，不引入 HTTP 库）。
///
/// # Errors
///
/// 地址不支持、读取或下载失败时返回错误。
pub fn fetch(url: &str) -> Result<Vec<u8>, String> {
    if let Some(path) = url.strip_prefix("file://") {
        return std::fs::read(path).map_err(|e| format!("{path}: {e}"));
    }
    if !url.starts_with("https://") {
        return Err(format!("只支持 https:// 与 file:// 地址：{url}"));
    }
    let output = std::process::Command::new("curl")
        .args(["-fsSL", "--proto", "=https", "--max-time", "60", "--"])
        .arg(url)
        .output()
        .map_err(|e| format!("无法运行 curl：{e}"))?;
    if !output.status.success() {
        return Err(format!("下载失败：{url}"));
    }
    Ok(output.stdout)
}

/// `a` 是否比 `b` 新（按 `SemVer` 的主、次、修订号比较，预发布后缀视为更旧）。
pub fn newer(a: &str, b: &str) -> bool {
    fn parts(v: &str) -> (Vec<u64>, bool) {
        let (core, pre) = match v.split_once('-') {
            Some((c, _)) => (c, true),
            None => (v, false),
        };
        (
            core.split('.').map(|x| x.parse().unwrap_or(0)).collect(),
            pre,
        )
    }
    let (pa, prea) = parts(a);
    let (pb, preb) = parts(b);
    match pa.cmp(&pb) {
        std::cmp::Ordering::Greater => true,
        std::cmp::Ordering::Less => false,
        std::cmp::Ordering::Equal => preb && !prea,
    }
}
