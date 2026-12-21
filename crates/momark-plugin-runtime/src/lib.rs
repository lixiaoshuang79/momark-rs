//! 墨记 L1 WebAssembly 插件沙箱运行时。
//!
//! 基于纯 Rust 解释器 `wasmi` 执行符合 `momark-ext` L1 JSON 协议的 `.wasm` 插件：
//! - 零原生代码加载、零外部子进程、零文件系统直通；
//! - 指令预算（Fuel）防死循环、线性内存上限（16 MiB）防 OOM、输出字节上限（8 MiB）；
//! - 宿主导入函数（`momark::log`、`storage_*`、`sidecar_*`、`http_request`）全部按
//!   `momark-plugin.toml` 的 `[permissions]` 白名单二次门控；
//! - 内置按文件修改时间失效的模块编译缓存，支持开发模式热重载。

pub mod abi;
pub mod error;
pub mod host;
pub mod limits;
pub mod runtime;

pub use abi::{
    ABI_VERSION, EXPORT_ABI_VERSION, EXPORT_ALLOC, EXPORT_DEALLOC, EXPORT_HANDLE, EXPORT_MEMORY,
    HOST_MODULE, HttpRequest, HttpResponse, LogEntry, LogLevel, RC_HOST_ERROR, RC_INVALID_ARGUMENT,
    RC_LIMIT_EXCEEDED, RC_NOT_FOUND, RC_OK, RC_PERMISSION_DENIED, pack_ptr_len, unpack_ptr_len,
};
pub use error::RuntimeError;
pub use host::{
    HostServices, LocalHostServices, NullHostServices, extract_https_origin, is_url_allowed,
    is_valid_storage_key, resolve_allowed_origins,
};
pub use limits::{
    DEFAULT_FUEL_BUDGET, DEFAULT_MAX_LOG_BYTES, DEFAULT_MAX_MEMORY_BYTES,
    DEFAULT_MAX_RESPONSE_BYTES, DEFAULT_MAX_STORAGE_VALUE_BYTES, DEFAULT_MAX_TABLE_ELEMENTS,
    SandboxLimits,
};
pub use runtime::{CallContext, CallOutput, WasmRuntime};
