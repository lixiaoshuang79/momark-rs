//! 墨记 L1 WebAssembly 插件 ABI v1 契约常量与宿主通信数据结构。
//!
//! 本协议语言无关：任何可编译为 `wasm32` 的语言（Rust、AssemblyScript、Zig、TinyGo、C 等）
//! 只要导出 `memory`、`momark_alloc`、`momark_handle` 并按本模块约定读写 UTF-8 JSON，
//! 即可在墨记宿主沙箱中运行。

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// 当前宿主支持的 Wasm 插件 ABI 版本号。
pub const ABI_VERSION: i32 = 1;

/// 宿主导入模块名。
pub const HOST_MODULE: &str = "momark";

/// 插件必须导出的线性内存名。
pub const EXPORT_MEMORY: &str = "memory";
/// 插件必须导出的内存分配函数：`fn(len: i32) -> i32`。
pub const EXPORT_ALLOC: &str = "momark_alloc";
/// 插件可选导出的内存释放函数：`fn(ptr: i32, len: i32)`。
pub const EXPORT_DEALLOC: &str = "momark_dealloc";
/// 插件必须导出的主入口函数：`fn(req_ptr: i32, req_len: i32) -> i64`。
pub const EXPORT_HANDLE: &str = "momark_handle";
/// 插件可选导出的 ABI 版本查询函数：`fn() -> i32`。
pub const EXPORT_ABI_VERSION: &str = "momark_abi_version";

/// 宿主函数返回码：成功。
pub const RC_OK: i32 = 0;
/// 宿主函数返回码：未授予对应权限。
pub const RC_PERMISSION_DENIED: i32 = -1;
/// 宿主函数返回码：参数非法（如空键、路径穿越、非 UTF-8）。
pub const RC_INVALID_ARGUMENT: i32 = -2;
/// 宿主函数返回码：超出大小限制。
pub const RC_LIMIT_EXCEEDED: i32 = -3;
/// 宿主函数返回码：宿主 I/O 或外部服务失败。
pub const RC_HOST_ERROR: i32 = -4;
/// 宿主函数返回码：目标不存在。
pub const RC_NOT_FOUND: i32 = -5;

/// 将 `(ptr, len)` 打包为 `i64`（高 32 位为指针，低 32 位为字节长度）。
#[inline]
pub fn pack_ptr_len(ptr: u32, len: u32) -> i64 {
    ((u64::from(ptr) << 32) | u64::from(len)) as i64
}

/// 解包由插件或宿主返回的 `i64` 为 `(ptr, len)`；负数表示错误码。
///
/// # Errors
///
/// 当 `packed < 0` 时返回对应的负错误码。
#[inline]
pub fn unpack_ptr_len(packed: i64) -> Result<(u32, u32), i32> {
    if packed < 0 {
        return Err(packed as i32);
    }
    let raw = packed as u64;
    let ptr = (raw >> 32) as u32;
    let len = (raw & 0xffff_ffff) as u32;
    Ok((ptr, len))
}

/// 插件日志级别。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    /// 调试信息（`0`）。
    Debug,
    /// 普通信息（`1`）。
    Info,
    /// 警告（`2`）。
    Warn,
    /// 错误（`3`）。
    Error,
}

impl LogLevel {
    /// 从 ABI 整数编码转换。
    pub fn from_i32(code: i32) -> Self {
        match code {
            0 => Self::Debug,
            1 => Self::Info,
            2 => Self::Warn,
            _ => Self::Error,
        }
    }

    /// 转为 ABI 整数编码。
    pub fn as_i32(self) -> i32 {
        match self {
            Self::Debug => 0,
            Self::Info => 1,
            Self::Warn => 2,
            Self::Error => 3,
        }
    }
}

/// 插件在单次调用中输出的一条宿主日志。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogEntry {
    /// 日志级别。
    pub level: LogLevel,
    /// 日志文本。
    pub message: String,
}

/// 插件向宿主发起的受控 HTTP 请求（需 `permissions.network` 精确源白名单放行）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HttpRequest {
    /// HTTP 方法（如 `"GET"`、`"POST"`）。
    pub method: String,
    /// 完整 `https://` 目标地址。
    pub url: String,
    /// 请求头映射。
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    /// 可选请求体（UTF-8 字符串）。
    #[serde(default)]
    pub body: Option<String>,
}

/// 宿主返回给插件的 HTTP 响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HttpResponse {
    /// HTTP 状态码。
    pub status: u16,
    /// 响应头映射。
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    /// 响应正文（UTF-8 文本）。
    pub body: String,
}
