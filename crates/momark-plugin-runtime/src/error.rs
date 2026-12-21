//! Wasm 插件运行时错误类型。

use momark_ext::protocol::ErrorInfo;
use std::fmt;

/// Wasm 插件加载、校验与沙箱调用错误。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuntimeError {
    /// 读取 `.wasm` 文件失败。
    Io(String),
    /// `.wasm` 字节码校验或编译失败。
    Compile(String),
    /// 缺少必需导出（`memory`、`momark_alloc`、`momark_handle`）或 ABI 版本不兼容。
    Abi(String),
    /// 权限不足（如未授权、尝试在只读文档权限下返回编辑列表、或请求未声明能力）。
    PermissionDenied(String),
    /// 燃料耗尽（执行超时或死循环）。
    FuelExhausted,
    /// 超出线性内存上限。
    MemoryLimitExceeded,
    /// 插件运行时陷阱（panic / unreachable / 越界访问等）。
    Trap(String),
    /// 协议编解码错误或响应超出大小上限。
    Protocol(String),
    /// 插件正常返回了 `ok: false` 的结构化业务错误。
    Plugin(ErrorInfo),
}

impl fmt::Display for RuntimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(msg) => write!(f, "读取插件模块失败：{msg}"),
            Self::Compile(msg) => write!(f, "编译 wasm 模块失败：{msg}"),
            Self::Abi(msg) => write!(f, "插件 ABI 不兼容：{msg}"),
            Self::PermissionDenied(msg) => write!(f, "权限不足：{msg}"),
            Self::FuelExhausted => write!(f, "插件执行超出指令预算（可能陷入死循环）"),
            Self::MemoryLimitExceeded => write!(f, "插件超出沙箱内存上限"),
            Self::Trap(msg) => write!(f, "插件运行异常：{msg}"),
            Self::Protocol(msg) => write!(f, "插件协议错误：{msg}"),
            Self::Plugin(info) => write!(f, "插件返回错误 [{}]：{}", info.code, info.message),
        }
    }
}

impl std::error::Error for RuntimeError {}
