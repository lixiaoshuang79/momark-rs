//! `wasmi` 沙箱执行器、模块热重载缓存与强类型能力调用封装。

use crate::abi::{
    ABI_VERSION, EXPORT_ABI_VERSION, EXPORT_ALLOC, EXPORT_DEALLOC, EXPORT_HANDLE, EXPORT_MEMORY,
    LogEntry, unpack_ptr_len,
};
use crate::error::RuntimeError;
use crate::host::{HostServices, HostState, NullHostServices, register_host_functions};
use crate::limits::SandboxLimits;
use momark_ext::manifest::{Manifest, RunnerKind};
use momark_ext::permissions::{DocumentPermission, Permissions};
use momark_ext::protocol::{
    CommandRunPayload, CommandRunResult, FenceRenderPayload, FenceRenderResult, ImageUploadPayload,
    ImageUploadResult, PROTOCOL_VERSION, PublishExecutePayload, PublishExecuteResult, Request,
    Response,
};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;
use wasmi::{Config, Engine, Linker, Module, Store};

/// 单次调用的完整执行输出（结果 + 插件日志 + 消耗的 Fuel 统计）。
#[derive(Debug, Clone)]
pub struct CallOutput<T> {
    /// 反序列化后的能力结果。
    pub result: T,
    /// 本次调用中插件经 `momark::log` 输出的日志。
    pub logs: Vec<LogEntry>,
    /// 本次调用实际消耗的指令预算（Fuel）。
    pub fuel_consumed: u64,
}

/// 调用上下文：绑定插件身份、权限白名单、当前配置与可选资源预算覆写。
#[derive(Debug, Clone)]
pub struct CallContext {
    /// 插件 ID（`publisher.name`）。
    pub plugin_id: String,
    /// 插件清单声明并经用户授权的最小权限集合。
    pub permissions: Permissions,
    /// 当前生效的插件配置 JSON。
    pub config: Value,
    /// 可选覆写本次调用的沙箱预算。
    pub limits: Option<SandboxLimits>,
}

impl CallContext {
    /// 从已校验的清单与当前配置构造调用上下文。
    pub fn from_manifest(manifest: &Manifest, config: Value) -> Self {
        Self {
            plugin_id: manifest.id.clone(),
            permissions: manifest.permissions.clone().unwrap_or_default(),
            config,
            limits: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct FileStamp {
    len: u64,
    modified: Option<SystemTime>,
}

struct CachedModule {
    stamp: FileStamp,
    module: Module,
}

/// 基于 `wasmi` 的墨记 L1 WebAssembly 插件沙箱运行时。
///
/// 内部持有共享 [`wasmi::Engine`] 与按文件元数据（长度 + 修改时间）失效的已编译模块缓存，
/// 因此开发模式下重新编译 `.wasm` 后无需重启宿主即可自动热重载。
pub struct WasmRuntime {
    engine: Engine,
    limits: SandboxLimits,
    services: Arc<dyn HostServices>,
    cache: Mutex<HashMap<PathBuf, CachedModule>>,
}

impl WasmRuntime {
    /// 使用默认限制与空外部服务构造纯离线沙箱运行时。
    pub fn new() -> Self {
        Self::with_services(Arc::new(NullHostServices))
    }

    /// 使用指定宿主服务与默认限制构造运行时。
    pub fn with_services(services: Arc<dyn HostServices>) -> Self {
        Self::with_config(SandboxLimits::default(), services)
    }

    /// 使用自定义沙箱限制与宿主服务构造运行时。
    pub fn with_config(limits: SandboxLimits, services: Arc<dyn HostServices>) -> Self {
        let mut cfg = Config::default();
        cfg.consume_fuel(true);
        let engine = Engine::new(&cfg);
        Self {
            engine,
            limits,
            services,
            cache: Mutex::new(HashMap::new()),
        }
    }

    /// 返回默认沙箱资源限制。
    pub fn limits(&self) -> SandboxLimits {
        self.limits
    }

    /// 清空已编译模块缓存（例如插件卸载或回退版本后调用）。
    pub fn clear_cache(&self) {
        if let Ok(mut guard) = self.cache.lock() {
            guard.clear();
        }
    }

    /// 驱逐指定路径的模块缓存。
    pub fn invalidate_path(&self, wasm_path: &Path) {
        if let Ok(mut guard) = self.cache.lock() {
            guard.remove(wasm_path);
        }
    }

    /// 加载并编译 `.wasm` 文件（命中缓存且文件未变化时直接复用）。
    fn load_module_from_file(&self, wasm_path: &Path) -> Result<Module, RuntimeError> {
        let meta = fs::metadata(wasm_path)
            .map_err(|e| RuntimeError::Io(format!("{}: {e}", wasm_path.display())))?;
        let stamp = FileStamp {
            len: meta.len(),
            modified: meta.modified().ok(),
        };

        if let Ok(guard) = self.cache.lock()
            && let Some(cached) = guard.get(wasm_path)
            && cached.stamp == stamp
        {
            return Ok(cached.module.clone());
        }

        let bytes = fs::read(wasm_path)
            .map_err(|e| RuntimeError::Io(format!("{}: {e}", wasm_path.display())))?;
        let module = Module::new(&self.engine, bytes)
            .map_err(|e| RuntimeError::Compile(format!("{}: {e}", wasm_path.display())))?;

        if let Ok(mut guard) = self.cache.lock() {
            guard.insert(
                wasm_path.to_path_buf(),
                CachedModule {
                    stamp,
                    module: module.clone(),
                },
            );
        }
        Ok(module)
    }

    /// 从磁盘 `.wasm` 文件调用通用能力（自动按修改时间缓存/热重载）。
    ///
    /// # Errors
    ///
    /// 模块读取、编译、ABI 校验、权限门控、资源超限或插件执行失败时返回 [`RuntimeError`]。
    pub fn invoke_file<Req, Res>(
        &self,
        wasm_path: &Path,
        ctx: &CallContext,
        capability: &str,
        payload: Req,
    ) -> Result<CallOutput<Res>, RuntimeError>
    where
        Req: Serialize,
        Res: DeserializeOwned,
    {
        let module = self.load_module_from_file(wasm_path)?;
        self.invoke_module(&module, ctx, capability, payload)
    }

    /// 直接从内存 `.wasm` 字节调用通用能力（适合单元测试或预加载场景）。
    ///
    /// # Errors
    ///
    /// 编译、ABI 校验、资源超限或插件执行失败时返回 [`RuntimeError`]。
    pub fn invoke_bytes<Req, Res>(
        &self,
        wasm_bytes: &[u8],
        ctx: &CallContext,
        capability: &str,
        payload: Req,
    ) -> Result<CallOutput<Res>, RuntimeError>
    where
        Req: Serialize,
        Res: DeserializeOwned,
    {
        let module = Module::new(&self.engine, wasm_bytes)
            .map_err(|e| RuntimeError::Compile(e.to_string()))?;
        self.invoke_module(&module, ctx, capability, payload)
    }

    /// 执行已编译模块。
    fn invoke_module<Req, Res>(
        &self,
        module: &Module,
        ctx: &CallContext,
        capability: &str,
        payload: Req,
    ) -> Result<CallOutput<Res>, RuntimeError>
    where
        Req: Serialize,
        Res: DeserializeOwned,
    {
        let limits = ctx.limits.unwrap_or(self.limits);
        let request = Request {
            protocol_version: PROTOCOL_VERSION,
            capability: capability.to_owned(),
            extension_id: ctx.plugin_id.clone(),
            config: ctx.config.clone(),
            payload,
        };
        let req_bytes =
            serde_json::to_vec(&request).map_err(|e| RuntimeError::Protocol(e.to_string()))?;

        let host_state = HostState::new(
            ctx.plugin_id.clone(),
            ctx.permissions.clone(),
            &ctx.config,
            limits,
            Arc::clone(&self.services),
        );
        let mut store = Store::new(&self.engine, host_state);
        store.limiter(|state| &mut state.limiter);
        store
            .set_fuel(limits.fuel)
            .map_err(|e| RuntimeError::Trap(e.to_string()))?;

        let mut linker = Linker::new(&self.engine);
        register_host_functions(&mut linker).map_err(RuntimeError::Abi)?;

        let instance = linker
            .instantiate_and_start(&mut store, module)
            .map_err(|e| classify_wasmi_error(&store, e))?;

        // 可选校验 ABI 版本号
        if let Ok(abi_fn) = instance.get_typed_func::<(), i32>(&store, EXPORT_ABI_VERSION) {
            let ver = abi_fn
                .call(&mut store, ())
                .map_err(|e| classify_wasmi_error(&store, e))?;
            if ver != ABI_VERSION {
                return Err(RuntimeError::Abi(format!(
                    "插件 ABI 版本为 {ver}，宿主期望 {ABI_VERSION}"
                )));
            }
        }

        let memory = instance
            .get_memory(&store, EXPORT_MEMORY)
            .ok_or_else(|| RuntimeError::Abi(format!("缺少导出内存 `{EXPORT_MEMORY}`")))?;
        let alloc = instance
            .get_typed_func::<i32, i32>(&store, EXPORT_ALLOC)
            .map_err(|_| RuntimeError::Abi(format!("缺少导出函数 `{EXPORT_ALLOC}`")))?;
        let handle = instance
            .get_typed_func::<(i32, i32), i64>(&store, EXPORT_HANDLE)
            .map_err(|_| RuntimeError::Abi(format!("缺少导出函数 `{EXPORT_HANDLE}`")))?;
        let dealloc = instance
            .get_typed_func::<(i32, i32), ()>(&store, EXPORT_DEALLOC)
            .ok();

        let req_len_i32 = i32::try_from(req_bytes.len())
            .map_err(|_| RuntimeError::Protocol("请求体超过 i32 长度上限".to_owned()))?;
        let req_ptr = alloc
            .call(&mut store, req_len_i32)
            .map_err(|e| classify_wasmi_error(&store, e))?;
        if req_ptr <= 0 && !req_bytes.is_empty() {
            return Err(if store.data().limiter.memory_limit_hit {
                RuntimeError::MemoryLimitExceeded
            } else {
                RuntimeError::Protocol("插件 momark_alloc 返回空指针".to_owned())
            });
        }
        memory
            .write(&mut store, req_ptr as usize, &req_bytes)
            .map_err(|e| RuntimeError::Protocol(format!("写入请求到插件内存失败：{e}")))?;

        let packed = handle
            .call(&mut store, (req_ptr, req_len_i32))
            .map_err(|e| classify_wasmi_error(&store, e))?;

        if let Some(dealloc_fn) = &dealloc {
            let _ = dealloc_fn.call(&mut store, (req_ptr, req_len_i32));
        }

        let (res_ptr, res_len) = unpack_ptr_len(packed)
            .map_err(|code| RuntimeError::Protocol(format!("插件返回负错误码 {code}")))?;
        if res_len == 0 {
            return Err(RuntimeError::Protocol("插件返回了空响应".to_owned()));
        }
        if (res_len as usize) > limits.max_response_bytes {
            return Err(RuntimeError::Protocol(format!(
                "插件响应体积 {} 字节超过上限 {}",
                res_len, limits.max_response_bytes
            )));
        }

        let mut res_bytes = vec![0u8; res_len as usize];
        memory
            .read(&store, res_ptr as usize, &mut res_bytes)
            .map_err(|e| RuntimeError::Protocol(format!("从插件内存读取响应失败：{e}")))?;
        if let Some(dealloc_fn) = &dealloc {
            let _ = dealloc_fn.call(&mut store, (res_ptr as i32, res_len as i32));
        }

        let remaining_fuel = store.get_fuel().unwrap_or(0);
        let fuel_consumed = limits.fuel.saturating_sub(remaining_fuel);
        let logs = std::mem::take(&mut store.data_mut().logs);

        let envelope: Response<Value> = serde_json::from_slice(&res_bytes)
            .map_err(|e| RuntimeError::Protocol(format!("响应 JSON 非法：{e}")))?;
        if !envelope.ok {
            let err = envelope
                .error
                .unwrap_or_else(|| momark_ext::protocol::ErrorInfo {
                    code: "plugin_error".to_owned(),
                    message: "插件返回失败但未附带错误信息".to_owned(),
                });
            return Err(RuntimeError::Plugin(err));
        }
        let raw_result = envelope.result.ok_or_else(|| {
            RuntimeError::Protocol("插件响应 ok=true 但缺少 result 字段".to_owned())
        })?;
        let result: Res = serde_json::from_value(raw_result)
            .map_err(|e| RuntimeError::Protocol(format!("响应 result 结构不匹配：{e}")))?;

        Ok(CallOutput {
            result,
            logs,
            fuel_consumed,
        })
    }

    /// 强类型调用 `command.run` 能力，并强制执行 `permissions.document` 读写门控。
    ///
    /// - 未授予 `document` 权限时，自动剥离 `payload.text` 与 `payload.selection`；
    /// - 若插件返回了非空 `edits` 但权限不是 [`DocumentPermission::Write`]，拒绝并返回
    ///   [`RuntimeError::PermissionDenied`]。
    ///
    /// # Errors
    ///
    /// 权限门控失败或沙箱调用失败时返回 [`RuntimeError`]。
    pub fn invoke_command(
        &self,
        wasm_path: &Path,
        ctx: &CallContext,
        mut payload: CommandRunPayload,
    ) -> Result<CallOutput<CommandRunResult>, RuntimeError> {
        if ctx.permissions.document.is_none() {
            payload.text = None;
            payload.selection = None;
        }
        let output: CallOutput<CommandRunResult> =
            self.invoke_file(wasm_path, ctx, "command.run", payload)?;
        if !output.result.edits.is_empty()
            && ctx.permissions.document != Some(DocumentPermission::Write)
        {
            return Err(RuntimeError::PermissionDenied(format!(
                "插件 `{}` 尝试修改文档但未获得 document = \"write\" 权限",
                ctx.plugin_id
            )));
        }
        Ok(output)
    }

    /// 强类型调用 `fence.render` 能力（围栏代码块源码 → SVG）。
    ///
    /// # Errors
    ///
    /// 沙箱调用失败或响应格式不是 `svg` 时返回 [`RuntimeError`]。
    pub fn invoke_fence_render(
        &self,
        wasm_path: &Path,
        ctx: &CallContext,
        payload: FenceRenderPayload,
    ) -> Result<CallOutput<FenceRenderResult>, RuntimeError> {
        let output: CallOutput<FenceRenderResult> =
            self.invoke_file(wasm_path, ctx, "fence.render", payload)?;
        if output.result.format != "svg" {
            return Err(RuntimeError::Protocol(format!(
                "fence.render 期望 format = \"svg\"，实际收到 `{}`",
                output.result.format
            )));
        }
        Ok(output)
    }

    /// 强类型调用 `image.upload` 能力。
    ///
    /// # Errors
    ///
    /// 沙箱调用失败时返回 [`RuntimeError`]。
    pub fn invoke_image_upload(
        &self,
        wasm_path: &Path,
        ctx: &CallContext,
        payload: ImageUploadPayload,
    ) -> Result<CallOutput<ImageUploadResult>, RuntimeError> {
        self.invoke_file(wasm_path, ctx, "image.upload", payload)
    }

    /// 强类型调用 `publish.execute` 能力。
    ///
    /// # Errors
    ///
    /// 沙箱调用失败时返回 [`RuntimeError`]。
    pub fn invoke_publish(
        &self,
        wasm_path: &Path,
        ctx: &CallContext,
        payload: PublishExecutePayload,
    ) -> Result<CallOutput<PublishExecuteResult>, RuntimeError> {
        self.invoke_file(wasm_path, ctx, "publish.execute", payload)
    }

    /// 从清单与插件目录解析指定能力的 `.wasm` 文件绝对路径。
    ///
    /// 支持的能力：
    /// - `"command.run"` + `id`（匹配 `contributes.commands`）
    /// - `"fence.render"` + `id`（匹配 `contributes.fence_renderers` 或 `contributes.block_renderers`）
    /// - `"image.upload"` + `id`（匹配 `contributes.image_uploaders`）
    /// - `"publish.execute"` + `id`（匹配 `contributes.publish_adapters`）
    ///
    /// # Errors
    ///
    /// 插件未声明该能力、执行器不是 `wasm` 或相对路径不合法时返回 [`RuntimeError`]。
    pub fn resolve_wasm_path(
        manifest: &Manifest,
        plugin_dir: &Path,
        capability: &str,
        item_id: Option<&str>,
    ) -> Result<PathBuf, RuntimeError> {
        let c = &manifest.contributes;
        let runner = match capability {
            "command.run" => c
                .commands
                .iter()
                .find(|x| item_id.is_none_or(|id| x.id == id))
                .map(|x| &x.runner),
            "fence.render" => c
                .fence_renderers
                .iter()
                .find(|x| item_id.is_none_or(|id| x.id == id || x.langs.iter().any(|l| l == id)))
                .map(|x| &x.runner)
                .or_else(|| {
                    c.block_renderers
                        .iter()
                        .find(|x| {
                            item_id.is_none_or(|id| x.id == id || x.langs.iter().any(|l| l == id))
                        })
                        .map(|x| &x.runner)
                }),
            "image.upload" => c
                .image_uploaders
                .iter()
                .find(|x| item_id.is_none_or(|id| x.id == id))
                .map(|x| &x.runner),
            "publish.execute" => c
                .publish_adapters
                .iter()
                .find(|x| item_id.is_none_or(|id| x.id == id))
                .map(|x| &x.runner),
            _ => None,
        };

        let Some(runner) = runner else {
            return Err(RuntimeError::PermissionDenied(format!(
                "插件 `{}` 未声明能力 `{capability}`",
                manifest.id
            )));
        };
        if runner.kind != RunnerKind::Wasm {
            return Err(RuntimeError::Abi(format!(
                "插件 `{}` 的 `{capability}` 执行器不是 wasm（实际为 {:?}）",
                manifest.id, runner.kind
            )));
        }
        let rel = runner
            .program
            .as_deref()
            .ok_or_else(|| RuntimeError::Abi("wasm runner 缺少 program 路径".to_owned()))?;
        let safe_rel = momark_ext::validate::relative_path(rel).map_err(RuntimeError::Abi)?;
        Ok(plugin_dir.join(safe_rel))
    }
}

impl Default for WasmRuntime {
    fn default() -> Self {
        Self::new()
    }
}

fn classify_wasmi_error(store: &Store<HostState>, err: wasmi::Error) -> RuntimeError {
    if store.data().limiter.memory_limit_hit {
        return RuntimeError::MemoryLimitExceeded;
    }
    if let Some(trap) = err.as_trap_code()
        && trap == wasmi::TrapCode::OutOfFuel
    {
        return RuntimeError::FuelExhausted;
    }
    let msg = err.to_string();
    if msg.contains("out of fuel") || msg.contains("OutOfFuel") {
        RuntimeError::FuelExhausted
    } else {
        RuntimeError::Trap(msg)
    }
}
