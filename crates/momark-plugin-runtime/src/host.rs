//! 宿主服务抽象、权限门控与 `wasmi` 导入函数注册。
//!
//! 所有插件向宿主发起的调用都经过本模块的最小权限白名单二次校验：
//! - `log`：始终开放，受 [`crate::limits::SandboxLimits::max_log_bytes`] 限制；
//! - `storage_*`：需 `permissions.storage == Some(true)`，键值仅限安全文件名，隔离在插件私有目录；
//! - `sidecar_*`：需 `permissions.sidecar == Some(true)`，委托给宿主 [`HostServices`]；
//! - `http_request`：需 `permissions.network` 精确 `https://host[:port]` 白名单命中
//!   （支持 `{config.<key>}` 配置引用展开），委托给宿主 [`HostServices`]。

use crate::abi::{
    EXPORT_ALLOC, EXPORT_MEMORY, HOST_MODULE, HttpRequest, HttpResponse, LogEntry, LogLevel,
    RC_HOST_ERROR, RC_INVALID_ARGUMENT, RC_LIMIT_EXCEEDED, RC_NOT_FOUND, RC_OK,
    RC_PERMISSION_DENIED, pack_ptr_len,
};
use crate::limits::{SandboxLimiter, SandboxLimits};
use momark_ext::permissions::{Permissions, is_valid_https_origin};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use wasmi::{Caller, Linker, Memory, TypedFunc};

/// 宿主为 Wasm 插件提供的受控外部服务接口。
///
/// 由宿主按需实现并注入到 [`crate::WasmRuntime`]；本地实现 [`LocalHostServices`]
/// 仅提供基于本地文件系统的私有 `storage` 目录，不开放网络与 sidecar。
pub trait HostServices: Send + Sync {
    /// 读取插件私有存储键（已校验 `storage` 权限与安全键名）。
    ///
    /// # Errors
    ///
    /// 读盘失败时返回错误说明。
    fn storage_read(&self, plugin_id: &str, key: &str) -> Result<Option<Vec<u8>>, String> {
        let _ = (plugin_id, key);
        Err("宿主未配置私有存储服务".to_owned())
    }

    /// 写入插件私有存储键（已校验 `storage` 权限、安全键名与大小上限）。
    ///
    /// # Errors
    ///
    /// 写盘失败时返回错误说明。
    fn storage_write(&self, plugin_id: &str, key: &str, value: &[u8]) -> Result<(), String> {
        let _ = (plugin_id, key, value);
        Err("宿主未配置私有存储服务".to_owned())
    }

    /// 删除插件私有存储键（已校验 `storage` 权限与安全键名）。
    ///
    /// # Errors
    ///
    /// 删除失败时返回错误说明。
    fn storage_delete(&self, plugin_id: &str, key: &str) -> Result<bool, String> {
        let _ = (plugin_id, key);
        Err("宿主未配置私有存储服务".to_owned())
    }

    /// 读取文档附属文件（已校验 `sidecar` 权限）。
    ///
    /// # Errors
    ///
    /// 读取失败或宿主不支持时返回错误说明。
    fn sidecar_read(
        &self,
        plugin_id: &str,
        doc_path: &str,
        suffix: &str,
    ) -> Result<Option<Vec<u8>>, String> {
        let _ = (plugin_id, doc_path, suffix);
        Err("宿主未配置 sidecar 服务".to_owned())
    }

    /// 写入文档附属文件（已校验 `sidecar` 权限与大小上限）。
    ///
    /// # Errors
    ///
    /// 写入失败或宿主不支持时返回错误说明。
    fn sidecar_write(
        &self,
        plugin_id: &str,
        doc_path: &str,
        suffix: &str,
        value: &[u8],
    ) -> Result<(), String> {
        let _ = (plugin_id, doc_path, suffix, value);
        Err("宿主未配置 sidecar 服务".to_owned())
    }

    /// 代发 HTTP 请求（已校验 `network` 精确 origin 白名单）。
    ///
    /// # Errors
    ///
    /// 网络请求失败或宿主未配置网络代理时返回错误说明。
    fn http_request(&self, plugin_id: &str, request: &HttpRequest) -> Result<HttpResponse, String> {
        let _ = (plugin_id, request);
        Err("宿主未配置网络代理服务".to_owned())
    }
}

/// 默认宿主服务实现：为每个插件在 `<data_root>/<plugin_id>/kv/` 下提供隔离的键值存储。
#[derive(Debug, Clone)]
pub struct LocalHostServices {
    data_root: PathBuf,
}

impl LocalHostServices {
    /// 使用插件数据根目录构造本地宿主服务。
    pub fn new(data_root: impl Into<PathBuf>) -> Self {
        Self {
            data_root: data_root.into(),
        }
    }

    fn key_path(&self, plugin_id: &str, key: &str) -> PathBuf {
        self.data_root.join(plugin_id).join("kv").join(key)
    }

    /// 返回数据根目录。
    pub fn data_root(&self) -> &Path {
        &self.data_root
    }
}

impl HostServices for LocalHostServices {
    fn storage_read(&self, plugin_id: &str, key: &str) -> Result<Option<Vec<u8>>, String> {
        let path = self.key_path(plugin_id, key);
        if !path.exists() {
            return Ok(None);
        }
        fs::read(&path)
            .map(Some)
            .map_err(|e| format!("读取存储键 `{key}` 失败：{e}"))
    }

    fn storage_write(&self, plugin_id: &str, key: &str, value: &[u8]) -> Result<(), String> {
        let path = self.key_path(plugin_id, key);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("创建存储目录失败：{e}"))?;
        }
        fs::write(&path, value).map_err(|e| format!("写入存储键 `{key}` 失败：{e}"))
    }

    fn storage_delete(&self, plugin_id: &str, key: &str) -> Result<bool, String> {
        let path = self.key_path(plugin_id, key);
        if !path.exists() {
            return Ok(false);
        }
        fs::remove_file(&path)
            .map(|()| true)
            .map_err(|e| format!("删除存储键 `{key}` 失败：{e}"))
    }
}

/// 无外部服务的空实现（纯离线计算沙箱）。
#[derive(Debug, Default, Clone, Copy)]
pub struct NullHostServices;

impl HostServices for NullHostServices {}

/// 校验存储键名是否安全（仅允许 ASCII 字母数字及 `-` `_` `.`，长度 `1..=128`，禁止 `..`）。
pub fn is_valid_storage_key(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= 128
        && !key.starts_with('.')
        && !key.contains("..")
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

/// 从完整 URL 中提取规范 `https://host[:port]` origin。
pub fn extract_https_origin(url: &str) -> Option<String> {
    let rest = url.strip_prefix("https://")?;
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let origin = format!("https://{}", &rest[..authority_end]);
    if is_valid_https_origin(&origin) {
        Some(origin)
    } else {
        None
    }
}

/// 根据插件清单的 `permissions.network` 与当前生效配置 `config` 展开允许访问的精确 origin 集合。
pub fn resolve_allowed_origins(permissions: &Permissions, config: &Value) -> Vec<String> {
    let mut out = Vec::new();
    for entry in &permissions.network {
        if let Some(rest) = entry.strip_prefix("{config.")
            && let Some(key) = rest.strip_suffix('}')
        {
            if let Some(val) = config.get(key).and_then(Value::as_str)
                && is_valid_https_origin(val)
                && !out.iter().any(|s| s == val)
            {
                out.push(val.to_owned());
            }
            continue;
        }
        if is_valid_https_origin(entry) && !out.iter().any(|s| s == entry) {
            out.push(entry.clone());
        }
    }
    out
}

/// 判断目标 URL 是否命中已解析的 `https://host[:port]` 白名单。
pub fn is_url_allowed(url: &str, allowed_origins: &[String]) -> bool {
    let Some(origin) = extract_https_origin(url) else {
        return false;
    };
    allowed_origins.iter().any(|allowed| allowed == &origin)
}

/// 单次 Wasm 调用的 Store 内部状态。
pub(crate) struct HostState {
    pub(crate) plugin_id: String,
    pub(crate) permissions: Permissions,
    pub(crate) allowed_origins: Vec<String>,
    pub(crate) limits: SandboxLimits,
    pub(crate) limiter: SandboxLimiter,
    pub(crate) services: Arc<dyn HostServices>,
    pub(crate) logs: Vec<LogEntry>,
    pub(crate) log_bytes: usize,
}

impl HostState {
    pub(crate) fn new(
        plugin_id: String,
        permissions: Permissions,
        config: &Value,
        limits: SandboxLimits,
        services: Arc<dyn HostServices>,
    ) -> Self {
        let allowed_origins = resolve_allowed_origins(&permissions, config);
        Self {
            plugin_id,
            permissions,
            allowed_origins,
            limits,
            limiter: SandboxLimiter::new(&limits),
            services,
            logs: Vec::new(),
            log_bytes: 0,
        }
    }
}

fn get_memory(caller: &mut Caller<'_, HostState>) -> Option<Memory> {
    caller.get_export(EXPORT_MEMORY)?.into_memory()
}

fn get_alloc(caller: &mut Caller<'_, HostState>) -> Option<TypedFunc<i32, i32>> {
    caller
        .get_export(EXPORT_ALLOC)?
        .into_func()?
        .typed::<i32, i32>(caller)
        .ok()
}

fn read_guest_bytes(
    caller: &mut Caller<'_, HostState>,
    ptr: i32,
    len: i32,
    max_len: usize,
) -> Result<Vec<u8>, i32> {
    if ptr < 0 || len < 0 {
        return Err(RC_INVALID_ARGUMENT);
    }
    let len = len as usize;
    if len > max_len {
        return Err(RC_LIMIT_EXCEEDED);
    }
    let Some(memory) = get_memory(caller) else {
        return Err(RC_HOST_ERROR);
    };
    let mut buf = vec![0u8; len];
    memory
        .read(caller, ptr as usize, &mut buf)
        .map_err(|_| RC_INVALID_ARGUMENT)?;
    Ok(buf)
}

fn read_guest_str(
    caller: &mut Caller<'_, HostState>,
    ptr: i32,
    len: i32,
    max_len: usize,
) -> Result<String, i32> {
    let bytes = read_guest_bytes(caller, ptr, len, max_len)?;
    String::from_utf8(bytes).map_err(|_| RC_INVALID_ARGUMENT)
}

/// 调用插件的 `momark_alloc` 并把响应字节写入插件线性内存，返回打包后的 `(ptr << 32) | len`。
fn write_guest_bytes(caller: &mut Caller<'_, HostState>, bytes: &[u8]) -> i64 {
    if bytes.is_empty() {
        return 0;
    }
    let Ok(len_i32) = i32::try_from(bytes.len()) else {
        return i64::from(RC_LIMIT_EXCEEDED);
    };
    let Some(alloc) = get_alloc(caller) else {
        return i64::from(RC_HOST_ERROR);
    };
    let Ok(ptr) = alloc.call(&mut *caller, len_i32) else {
        return i64::from(RC_HOST_ERROR);
    };
    if ptr <= 0 {
        return i64::from(RC_LIMIT_EXCEEDED);
    }
    let Some(memory) = get_memory(caller) else {
        return i64::from(RC_HOST_ERROR);
    };
    if memory.write(caller, ptr as usize, bytes).is_err() {
        return i64::from(RC_HOST_ERROR);
    }
    pack_ptr_len(ptr as u32, bytes.len() as u32)
}

/// 将所有受控宿主函数注册到 `wasmi::Linker`。
pub(crate) fn register_host_functions(linker: &mut Linker<HostState>) -> Result<(), String> {
    linker
        .func_wrap(
            HOST_MODULE,
            "log",
            |mut caller: Caller<'_, HostState>, level: i32, ptr: i32, len: i32| {
                let remaining = caller
                    .data()
                    .limits
                    .max_log_bytes
                    .saturating_sub(caller.data().log_bytes);
                if remaining == 0 {
                    return;
                }
                if let Ok(message) = read_guest_str(&mut caller, ptr, len, remaining) {
                    let state = caller.data_mut();
                    state.log_bytes = state.log_bytes.saturating_add(message.len());
                    state.logs.push(LogEntry {
                        level: LogLevel::from_i32(level),
                        message,
                    });
                }
            },
        )
        .map_err(|e| e.to_string())?;

    linker
        .func_wrap(
            HOST_MODULE,
            "storage_read",
            |mut caller: Caller<'_, HostState>, key_ptr: i32, key_len: i32| -> i64 {
                if caller.data().permissions.storage != Some(true) {
                    return i64::from(RC_PERMISSION_DENIED);
                }
                let key = match read_guest_str(&mut caller, key_ptr, key_len, 256) {
                    Ok(k) if is_valid_storage_key(&k) => k,
                    Ok(_) => return i64::from(RC_INVALID_ARGUMENT),
                    Err(code) => return i64::from(code),
                };
                let plugin_id = caller.data().plugin_id.clone();
                let services = Arc::clone(&caller.data().services);
                let max_bytes = caller.data().limits.max_storage_value_bytes;
                match services.storage_read(&plugin_id, &key) {
                    Ok(Some(bytes)) if bytes.len() <= max_bytes => {
                        write_guest_bytes(&mut caller, &bytes)
                    }
                    Ok(Some(_)) => i64::from(RC_LIMIT_EXCEEDED),
                    Ok(None) => i64::from(RC_NOT_FOUND),
                    Err(_) => i64::from(RC_HOST_ERROR),
                }
            },
        )
        .map_err(|e| e.to_string())?;

    linker
        .func_wrap(
            HOST_MODULE,
            "storage_write",
            |mut caller: Caller<'_, HostState>,
             key_ptr: i32,
             key_len: i32,
             val_ptr: i32,
             val_len: i32|
             -> i32 {
                if caller.data().permissions.storage != Some(true) {
                    return RC_PERMISSION_DENIED;
                }
                let key = match read_guest_str(&mut caller, key_ptr, key_len, 256) {
                    Ok(k) if is_valid_storage_key(&k) => k,
                    Ok(_) => return RC_INVALID_ARGUMENT,
                    Err(code) => return code,
                };
                let max_bytes = caller.data().limits.max_storage_value_bytes;
                let value = match read_guest_bytes(&mut caller, val_ptr, val_len, max_bytes) {
                    Ok(v) => v,
                    Err(code) => return code,
                };
                let plugin_id = caller.data().plugin_id.clone();
                let services = Arc::clone(&caller.data().services);
                match services.storage_write(&plugin_id, &key, &value) {
                    Ok(()) => RC_OK,
                    Err(_) => RC_HOST_ERROR,
                }
            },
        )
        .map_err(|e| e.to_string())?;

    linker
        .func_wrap(
            HOST_MODULE,
            "storage_delete",
            |mut caller: Caller<'_, HostState>, key_ptr: i32, key_len: i32| -> i32 {
                if caller.data().permissions.storage != Some(true) {
                    return RC_PERMISSION_DENIED;
                }
                let key = match read_guest_str(&mut caller, key_ptr, key_len, 256) {
                    Ok(k) if is_valid_storage_key(&k) => k,
                    Ok(_) => return RC_INVALID_ARGUMENT,
                    Err(code) => return code,
                };
                let plugin_id = caller.data().plugin_id.clone();
                let services = Arc::clone(&caller.data().services);
                match services.storage_delete(&plugin_id, &key) {
                    Ok(true) => RC_OK,
                    Ok(false) => RC_NOT_FOUND,
                    Err(_) => RC_HOST_ERROR,
                }
            },
        )
        .map_err(|e| e.to_string())?;

    linker
        .func_wrap(
            HOST_MODULE,
            "sidecar_read",
            |mut caller: Caller<'_, HostState>,
             doc_ptr: i32,
             doc_len: i32,
             suffix_ptr: i32,
             suffix_len: i32|
             -> i64 {
                if caller.data().permissions.sidecar != Some(true) {
                    return i64::from(RC_PERMISSION_DENIED);
                }
                let doc = match read_guest_str(&mut caller, doc_ptr, doc_len, 4096) {
                    Ok(s) if !s.trim().is_empty() => s,
                    Ok(_) => return i64::from(RC_INVALID_ARGUMENT),
                    Err(code) => return i64::from(code),
                };
                let suffix = match read_guest_str(&mut caller, suffix_ptr, suffix_len, 128) {
                    Ok(s) if is_valid_storage_key(&s) => s,
                    Ok(_) => return i64::from(RC_INVALID_ARGUMENT),
                    Err(code) => return i64::from(code),
                };
                let plugin_id = caller.data().plugin_id.clone();
                let services = Arc::clone(&caller.data().services);
                let max_bytes = caller.data().limits.max_storage_value_bytes;
                match services.sidecar_read(&plugin_id, &doc, &suffix) {
                    Ok(Some(bytes)) if bytes.len() <= max_bytes => {
                        write_guest_bytes(&mut caller, &bytes)
                    }
                    Ok(Some(_)) => i64::from(RC_LIMIT_EXCEEDED),
                    Ok(None) => i64::from(RC_NOT_FOUND),
                    Err(_) => i64::from(RC_HOST_ERROR),
                }
            },
        )
        .map_err(|e| e.to_string())?;

    linker
        .func_wrap(
            HOST_MODULE,
            "sidecar_write",
            |mut caller: Caller<'_, HostState>,
             doc_ptr: i32,
             doc_len: i32,
             suffix_ptr: i32,
             suffix_len: i32,
             val_ptr: i32,
             val_len: i32|
             -> i32 {
                if caller.data().permissions.sidecar != Some(true) {
                    return RC_PERMISSION_DENIED;
                }
                let doc = match read_guest_str(&mut caller, doc_ptr, doc_len, 4096) {
                    Ok(s) if !s.trim().is_empty() => s,
                    Ok(_) => return RC_INVALID_ARGUMENT,
                    Err(code) => return code,
                };
                let suffix = match read_guest_str(&mut caller, suffix_ptr, suffix_len, 128) {
                    Ok(s) if is_valid_storage_key(&s) => s,
                    Ok(_) => return RC_INVALID_ARGUMENT,
                    Err(code) => return code,
                };
                let max_bytes = caller.data().limits.max_storage_value_bytes;
                let value = match read_guest_bytes(&mut caller, val_ptr, val_len, max_bytes) {
                    Ok(v) => v,
                    Err(code) => return code,
                };
                let plugin_id = caller.data().plugin_id.clone();
                let services = Arc::clone(&caller.data().services);
                match services.sidecar_write(&plugin_id, &doc, &suffix, &value) {
                    Ok(()) => RC_OK,
                    Err(_) => RC_HOST_ERROR,
                }
            },
        )
        .map_err(|e| e.to_string())?;

    linker
        .func_wrap(
            HOST_MODULE,
            "http_request",
            |mut caller: Caller<'_, HostState>, req_ptr: i32, req_len: i32| -> i64 {
                if caller.data().allowed_origins.is_empty() {
                    return i64::from(RC_PERMISSION_DENIED);
                }
                let max_req = caller.data().limits.max_storage_value_bytes;
                let raw = match read_guest_bytes(&mut caller, req_ptr, req_len, max_req) {
                    Ok(b) => b,
                    Err(code) => return i64::from(code),
                };
                let Ok(req) = serde_json::from_slice::<HttpRequest>(&raw) else {
                    return i64::from(RC_INVALID_ARGUMENT);
                };
                if !is_url_allowed(&req.url, &caller.data().allowed_origins) {
                    return i64::from(RC_PERMISSION_DENIED);
                }
                let plugin_id = caller.data().plugin_id.clone();
                let services = Arc::clone(&caller.data().services);
                let max_resp = caller.data().limits.max_response_bytes;
                match services.http_request(&plugin_id, &req) {
                    Ok(resp) => {
                        let Ok(bytes) = serde_json::to_vec(&resp) else {
                            return i64::from(RC_HOST_ERROR);
                        };
                        if bytes.len() > max_resp {
                            return i64::from(RC_LIMIT_EXCEEDED);
                        }
                        write_guest_bytes(&mut caller, &bytes)
                    }
                    Err(_) => i64::from(RC_HOST_ERROR),
                }
            },
        )
        .map_err(|e| e.to_string())?;

    Ok(())
}
