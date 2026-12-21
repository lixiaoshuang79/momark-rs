//! 宿主能力调用封装（日志、插件私有存储、文档附属文件、受控 HTTP）。
//!
//! 在 `wasm32` 目标上直连宿主 `momark` 模块导出的沙箱函数；
//! 在原生目标（如 `cargo test`）上落到线程局部内存模拟实现，方便插件作者直接做单元测试。

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;

/// 日志级别（与宿主 `momark-plugin-runtime` ABI v1 一致）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    /// 调试（`0`）。
    Debug,
    /// 信息（`1`）。
    Info,
    /// 警告（`2`）。
    Warn,
    /// 错误（`3`）。
    Error,
}

impl LogLevel {
    fn as_i32(self) -> i32 {
        match self {
            Self::Debug => 0,
            Self::Info => 1,
            Self::Warn => 2,
            Self::Error => 3,
        }
    }
}

/// 宿主调用错误。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostError {
    /// 插件未获得该能力所需的清单权限或用户授权。
    PermissionDenied,
    /// 参数不合法（如键名包含路径分隔符或非 UTF-8）。
    InvalidArgument,
    /// 数据体积超出宿主限制。
    LimitExceeded,
    /// 宿主侧 I/O 或网络调用失败。
    HostFailure,
    /// 未知错误码。
    Unknown(i32),
}

impl HostError {
    #[cfg(target_arch = "wasm32")]
    fn from_code(code: i32) -> Self {
        match code {
            -1 => Self::PermissionDenied,
            -2 => Self::InvalidArgument,
            -3 => Self::LimitExceeded,
            -4 => Self::HostFailure,
            other => Self::Unknown(other),
        }
    }
}

impl fmt::Display for HostError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PermissionDenied => write!(f, "未授予宿主能力权限"),
            Self::InvalidArgument => write!(f, "参数不合法"),
            Self::LimitExceeded => write!(f, "超出宿主大小限制"),
            Self::HostFailure => write!(f, "宿主服务调用失败"),
            Self::Unknown(c) => write!(f, "未知宿主错误码 {c}"),
        }
    }
}

impl std::error::Error for HostError {}

/// 受控 HTTP 请求（仅允许访问 `permissions.network` 白名单内的 `https://host[:port]`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HttpRequest {
    /// HTTP 方法（如 `"GET"`、`"POST"`）。
    pub method: String,
    /// 完整 `https://` URL。
    pub url: String,
    /// 可选请求头。
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    /// 可选请求体。
    #[serde(default)]
    pub body: Option<String>,
}

/// 受控 HTTP 响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HttpResponse {
    /// HTTP 状态码。
    pub status: u16,
    /// 响应头。
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    /// 响应正文。
    pub body: String,
}

#[cfg(target_arch = "wasm32")]
mod imp {
    use super::{HostError, HttpRequest, HttpResponse, LogLevel};

    #[link(wasm_import_module = "momark")]
    unsafe extern "C" {
        fn log(level: i32, ptr: i32, len: i32);
        fn storage_read(key_ptr: i32, key_len: i32) -> i64;
        fn storage_write(key_ptr: i32, key_len: i32, val_ptr: i32, val_len: i32) -> i32;
        fn storage_delete(key_ptr: i32, key_len: i32) -> i32;
        fn sidecar_read(doc_ptr: i32, doc_len: i32, suffix_ptr: i32, suffix_len: i32) -> i64;
        fn sidecar_write(
            doc_ptr: i32,
            doc_len: i32,
            suffix_ptr: i32,
            suffix_len: i32,
            val_ptr: i32,
            val_len: i32,
        ) -> i32;
        fn http_request(req_ptr: i32, req_len: i32) -> i64;
    }

    fn take_guest_buffer(packed: i64) -> Result<Option<Vec<u8>>, HostError> {
        if packed == -5 {
            return Ok(None);
        }
        if packed < 0 {
            return Err(HostError::from_code(packed as i32));
        }
        if packed == 0 {
            return Ok(Some(Vec::new()));
        }
        let raw = packed as u64;
        let ptr = (raw >> 32) as usize as *mut u8;
        let len = (raw & 0xffff_ffff) as usize;
        // SAFETY: 宿主通过调用本模块导出的 `momark_alloc(len)` 分配了容量为 `len`
        // 的字节块并完整写入了 `len` 字节，此处收回所有权并按原大小释放。
        let bytes = unsafe { Vec::from_raw_parts(ptr, len, len) };
        Ok(Some(bytes))
    }

    pub fn do_log(level: LogLevel, message: &str) {
        // SAFETY: `message` 是有效只读字节切片，宿主仅在调用期间读取。
        unsafe {
            log(
                level.as_i32(),
                message.as_ptr() as i32,
                message.len() as i32,
            );
        }
    }

    pub fn do_storage_read(key: &str) -> Result<Option<Vec<u8>>, HostError> {
        // SAFETY: `key` 在本次宿主调用期间保持有效。
        let packed = unsafe { storage_read(key.as_ptr() as i32, key.len() as i32) };
        take_guest_buffer(packed)
    }

    pub fn do_storage_write(key: &str, value: &[u8]) -> Result<(), HostError> {
        // SAFETY: `key` 与 `value` 在本次宿主调用期间保持有效。
        let rc = unsafe {
            storage_write(
                key.as_ptr() as i32,
                key.len() as i32,
                value.as_ptr() as i32,
                value.len() as i32,
            )
        };
        if rc == 0 {
            Ok(())
        } else {
            Err(HostError::from_code(rc))
        }
    }

    pub fn do_storage_delete(key: &str) -> Result<bool, HostError> {
        // SAFETY: `key` 在本次宿主调用期间保持有效。
        let rc = unsafe { storage_delete(key.as_ptr() as i32, key.len() as i32) };
        match rc {
            0 => Ok(true),
            -5 => Ok(false),
            other => Err(HostError::from_code(other)),
        }
    }

    pub fn do_sidecar_read(doc_path: &str, suffix: &str) -> Result<Option<Vec<u8>>, HostError> {
        // SAFETY: `doc_path` 与 `suffix` 在本次宿主调用期间保持有效。
        let packed = unsafe {
            sidecar_read(
                doc_path.as_ptr() as i32,
                doc_path.len() as i32,
                suffix.as_ptr() as i32,
                suffix.len() as i32,
            )
        };
        take_guest_buffer(packed)
    }

    pub fn do_sidecar_write(doc_path: &str, suffix: &str, value: &[u8]) -> Result<(), HostError> {
        // SAFETY: 所有切片在本次宿主调用期间保持有效。
        let rc = unsafe {
            sidecar_write(
                doc_path.as_ptr() as i32,
                doc_path.len() as i32,
                suffix.as_ptr() as i32,
                suffix.len() as i32,
                value.as_ptr() as i32,
                value.len() as i32,
            )
        };
        if rc == 0 {
            Ok(())
        } else {
            Err(HostError::from_code(rc))
        }
    }

    pub fn do_http_request(req: &HttpRequest) -> Result<HttpResponse, HostError> {
        let bytes = serde_json::to_vec(req).map_err(|_| HostError::InvalidArgument)?;
        // SAFETY: `bytes` 在本次宿主调用期间保持有效。
        let packed = unsafe { http_request(bytes.as_ptr() as i32, bytes.len() as i32) };
        let Some(resp_bytes) = take_guest_buffer(packed)? else {
            return Err(HostError::HostFailure);
        };
        serde_json::from_slice(&resp_bytes).map_err(|_| HostError::HostFailure)
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod imp {
    use super::{HostError, HttpRequest, HttpResponse, LogLevel};
    use std::cell::RefCell;
    use std::collections::BTreeMap;

    #[derive(Default)]
    struct MockState {
        logs: Vec<(LogLevel, String)>,
        storage: BTreeMap<String, Vec<u8>>,
        sidecar: BTreeMap<(String, String), Vec<u8>>,
    }

    thread_local! {
        static MOCK: RefCell<MockState> = RefCell::new(MockState::default());
    }

    pub fn reset_mock() {
        MOCK.with(|cell| *cell.borrow_mut() = MockState::default());
    }

    pub fn mock_logs() -> Vec<(LogLevel, String)> {
        MOCK.with(|cell| cell.borrow().logs.clone())
    }

    pub fn do_log(level: LogLevel, message: &str) {
        let _ = level.as_i32();
        MOCK.with(|cell| cell.borrow_mut().logs.push((level, message.to_owned())));
    }

    pub fn do_storage_read(key: &str) -> Result<Option<Vec<u8>>, HostError> {
        Ok(MOCK.with(|cell| cell.borrow().storage.get(key).cloned()))
    }

    pub fn do_storage_write(key: &str, value: &[u8]) -> Result<(), HostError> {
        MOCK.with(|cell| {
            cell.borrow_mut()
                .storage
                .insert(key.to_owned(), value.to_vec());
        });
        Ok(())
    }

    pub fn do_storage_delete(key: &str) -> Result<bool, HostError> {
        Ok(MOCK.with(|cell| cell.borrow_mut().storage.remove(key).is_some()))
    }

    pub fn do_sidecar_read(doc_path: &str, suffix: &str) -> Result<Option<Vec<u8>>, HostError> {
        Ok(MOCK.with(|cell| {
            cell.borrow()
                .sidecar
                .get(&(doc_path.to_owned(), suffix.to_owned()))
                .cloned()
        }))
    }

    pub fn do_sidecar_write(doc_path: &str, suffix: &str, value: &[u8]) -> Result<(), HostError> {
        MOCK.with(|cell| {
            cell.borrow_mut()
                .sidecar
                .insert((doc_path.to_owned(), suffix.to_owned()), value.to_vec());
        });
        Ok(())
    }

    pub fn do_http_request(_req: &HttpRequest) -> Result<HttpResponse, HostError> {
        Err(HostError::HostFailure)
    }
}

/// 向宿主输出一条结构化日志。
pub fn log(level: LogLevel, message: &str) {
    imp::do_log(level, message);
}

/// 读取插件私有存储键（需在清单声明 `permissions.storage = true`）。
///
/// # Errors
///
/// 未授权、键名非法或宿主读盘失败时返回 [`HostError`]。
pub fn storage_read(key: &str) -> Result<Option<Vec<u8>>, HostError> {
    imp::do_storage_read(key)
}

/// 写入插件私有存储键（需在清单声明 `permissions.storage = true`）。
///
/// # Errors
///
/// 未授权、键名非法、超出 1 MiB 限制或写盘失败时返回 [`HostError`]。
pub fn storage_write(key: &str, value: &[u8]) -> Result<(), HostError> {
    imp::do_storage_write(key, value)
}

/// 删除插件私有存储键（返回是否原本存在）。
///
/// # Errors
///
/// 未授权、键名非法或宿主删除失败时返回 [`HostError`]。
pub fn storage_delete(key: &str) -> Result<bool, HostError> {
    imp::do_storage_delete(key)
}

/// 读取文档附属文件（需在清单声明 `permissions.sidecar = true`）。
///
/// # Errors
///
/// 未授权、参数非法或宿主读取失败时返回 [`HostError`]。
pub fn sidecar_read(doc_path: &str, suffix: &str) -> Result<Option<Vec<u8>>, HostError> {
    imp::do_sidecar_read(doc_path, suffix)
}

/// 写入文档附属文件（需在清单声明 `permissions.sidecar = true`）。
///
/// # Errors
///
/// 未授权、参数非法、超限或宿主写入失败时返回 [`HostError`]。
pub fn sidecar_write(doc_path: &str, suffix: &str, value: &[u8]) -> Result<(), HostError> {
    imp::do_sidecar_write(doc_path, suffix, value)
}

/// 通过宿主代理发起受控 HTTP 请求（目标源必须在 `permissions.network` 白名单内）。
///
/// # Errors
///
/// 未授权、URL 不在白名单内或请求失败时返回 [`HostError`]。
pub fn http_request(req: &HttpRequest) -> Result<HttpResponse, HostError> {
    imp::do_http_request(req)
}

/// 在本机单元测试中清空模拟宿主状态。
#[cfg(not(target_arch = "wasm32"))]
pub fn reset_mock_host() {
    imp::reset_mock();
}

/// 在本机单元测试中读取已记录的模拟宿主日志。
#[cfg(not(target_arch = "wasm32"))]
pub fn mock_logs() -> Vec<(LogLevel, String)> {
    imp::mock_logs()
}
