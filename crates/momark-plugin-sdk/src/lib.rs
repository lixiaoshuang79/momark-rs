//! 墨记 WebAssembly 插件开发 SDK（Rust）。
//!
//! 插件作者只需实现 [`Plugin`] trait 并在 `lib.rs` 顶部调用 [`export_plugin!`]，
//! 即可编译为可直接在墨记宿主沙箱中运行的 `.wasm` 插件，同时在宿主机上无缝运行 `cargo test`。
//!
//! ```ignore
//! use momark_plugin_sdk::{CommandRunPayload, CommandRunResult, Context, Plugin, PluginResult};
//!
//! #[derive(Default)]
//! struct WordCountPlugin;
//!
//! impl Plugin for WordCountPlugin {
//!     fn on_command(&self, _ctx: &Context, payload: CommandRunPayload) -> PluginResult<CommandRunResult> {
//!         let chars = payload.text.as_deref().map_or(0, |t| t.chars().count());
//!         Ok(CommandRunResult {
//!             edits: Vec::new(),
//!             notice: Some(format!("当前文档共 {chars} 个字符")),
//!         })
//!     }
//! }
//!
//! momark_plugin_sdk::export_plugin!(WordCountPlugin);
//! ```

pub mod ffi;
pub mod host;

pub use host::{HostError, HttpRequest, HttpResponse, LogLevel};
pub use momark_ext::protocol::{
    CommandRunPayload, CommandRunResult, ErrorInfo, FenceRenderPayload, FenceRenderResult,
    ImageUploadPayload, ImageUploadResult, PROTOCOL_VERSION, PublishExecutePayload,
    PublishExecuteResult, Request, Response, SelectionRange, TextEdit,
};
use serde::Serialize;
use serde_json::Value;

/// 插件处理函数的统一返回类型。
pub type PluginResult<T> = Result<T, ErrorInfo>;

/// 构造结构化业务错误 [`ErrorInfo`] 的便捷函数。
pub fn plugin_error(code: impl Into<String>, message: impl Into<String>) -> ErrorInfo {
    ErrorInfo {
        code: code.into(),
        message: message.into(),
    }
}

/// 单次调用的上下文元数据。
#[derive(Debug, Clone)]
pub struct Context {
    /// 协议版本号。
    pub protocol_version: u32,
    /// 当前插件 ID。
    pub extension_id: String,
    /// 当前生效的插件配置 JSON。
    pub config: Value,
}

/// 墨记 L1 插件核心接口：按需覆写清单中声明的能力方法即可。
pub trait Plugin: Default {
    /// 处理 `command.run` 命令面板或右键动作调用。
    ///
    /// # Errors
    ///
    /// 业务失败时返回 [`ErrorInfo`]。
    fn on_command(
        &self,
        _ctx: &Context,
        payload: CommandRunPayload,
    ) -> PluginResult<CommandRunResult> {
        Err(plugin_error(
            "unsupported_capability",
            format!("插件未实现命令 `{}`", payload.command_id),
        ))
    }

    /// 处理 `fence.render` 围栏代码块渲染（返回 SVG）。
    ///
    /// # Errors
    ///
    /// 渲染失败时返回 [`ErrorInfo`]。
    fn on_fence_render(
        &self,
        _ctx: &Context,
        payload: FenceRenderPayload,
    ) -> PluginResult<FenceRenderResult> {
        Err(plugin_error(
            "unsupported_capability",
            format!("插件不支持渲染 `{}` 代码块", payload.lang),
        ))
    }

    /// 处理 `image.upload` 图床上传。
    ///
    /// # Errors
    ///
    /// 上传失败时返回 [`ErrorInfo`]。
    fn on_image_upload(
        &self,
        _ctx: &Context,
        _payload: ImageUploadPayload,
    ) -> PluginResult<ImageUploadResult> {
        Err(plugin_error(
            "unsupported_capability",
            "插件未实现图床上传能力",
        ))
    }

    /// 处理 `publish.execute` 文档发布与导出。
    ///
    /// # Errors
    ///
    /// 发布失败时返回 [`ErrorInfo`]。
    fn on_publish(
        &self,
        _ctx: &Context,
        payload: PublishExecutePayload,
    ) -> PluginResult<PublishExecuteResult> {
        Err(plugin_error(
            "unsupported_capability",
            format!("插件未实现发布适配器 `{}`", payload.adapter_id),
        ))
    }

    /// 处理自定义或未来扩展的能力名称。
    ///
    /// # Errors
    ///
    /// 未识别或执行失败时返回 [`ErrorInfo`]。
    fn on_custom(&self, _ctx: &Context, capability: &str, _payload: Value) -> PluginResult<Value> {
        Err(plugin_error(
            "unsupported_capability",
            format!("插件未实现能力 `{capability}`"),
        ))
    }
}

fn encode_result<T: Serialize>(result: PluginResult<T>) -> Vec<u8> {
    let envelope: Response<Value> = match result {
        Ok(val) => match serde_json::to_value(val) {
            Ok(json) => Response {
                ok: true,
                result: Some(json),
                error: None,
            },
            Err(err) => Response {
                ok: false,
                result: None,
                error: Some(plugin_error("encode_error", err.to_string())),
            },
        },
        Err(error) => Response {
            ok: false,
            result: None,
            error: Some(error),
        },
    };
    serde_json::to_vec(&envelope).unwrap_or_else(|_| {
        br#"{"ok":false,"error":{"code":"encode_error","message":"failed to encode response"}}"#
            .to_vec()
    })
}

/// 纯 Rust 协议分发入口：把 JSON 请求路由到 [`Plugin`] 的对应方法并返回 JSON 响应字节。
///
/// 插件作者可直接在本机 `cargo test` 中调用本函数测试完整请求/响应流。
pub fn dispatch<P: Plugin>(plugin: &P, req_bytes: &[u8]) -> Vec<u8> {
    let req: Request<Value> = match serde_json::from_slice(req_bytes) {
        Ok(r) => r,
        Err(err) => {
            return encode_result::<Value>(Err(plugin_error(
                "invalid_request",
                format!("解析请求 JSON 失败：{err}"),
            )));
        }
    };

    if req.protocol_version != PROTOCOL_VERSION {
        return encode_result::<Value>(Err(plugin_error(
            "protocol_mismatch",
            format!(
                "不支持的协议版本 {}（当前支持 {PROTOCOL_VERSION}）",
                req.protocol_version
            ),
        )));
    }

    let ctx = Context {
        protocol_version: req.protocol_version,
        extension_id: req.extension_id,
        config: req.config,
    };

    match req.capability.as_str() {
        "command.run" => match serde_json::from_value::<CommandRunPayload>(req.payload) {
            Ok(payload) => encode_result(plugin.on_command(&ctx, payload)),
            Err(err) => {
                encode_result::<Value>(Err(plugin_error("invalid_payload", err.to_string())))
            }
        },
        "fence.render" => match serde_json::from_value::<FenceRenderPayload>(req.payload) {
            Ok(payload) => encode_result(plugin.on_fence_render(&ctx, payload)),
            Err(err) => {
                encode_result::<Value>(Err(plugin_error("invalid_payload", err.to_string())))
            }
        },
        "image.upload" => match serde_json::from_value::<ImageUploadPayload>(req.payload) {
            Ok(payload) => encode_result(plugin.on_image_upload(&ctx, payload)),
            Err(err) => {
                encode_result::<Value>(Err(plugin_error("invalid_payload", err.to_string())))
            }
        },
        "publish.execute" => match serde_json::from_value::<PublishExecutePayload>(req.payload) {
            Ok(payload) => encode_result(plugin.on_publish(&ctx, payload)),
            Err(err) => {
                encode_result::<Value>(Err(plugin_error("invalid_payload", err.to_string())))
            }
        },
        other => encode_result(plugin.on_custom(&ctx, other, req.payload)),
    }
}

/// 将实现了 [`Plugin`] 的类型导出为墨记 Wasm ABI v1 入口函数。
///
/// 仅在 `target_arch = "wasm32"` 编译时生成 `#[unsafe(no_mangle)]` 符号，
/// 避免在本机运行单元测试时污染符号表。
#[macro_export]
macro_rules! export_plugin {
    ($plugin_ty:ty) => {
        #[cfg(target_arch = "wasm32")]
        #[unsafe(no_mangle)]
        pub extern "C" fn momark_abi_version() -> i32 {
            $crate::ffi::ABI_VERSION
        }

        #[cfg(target_arch = "wasm32")]
        #[unsafe(no_mangle)]
        pub extern "C" fn momark_alloc(len: i32) -> i32 {
            $crate::ffi::alloc_buffer(len)
        }

        #[cfg(target_arch = "wasm32")]
        #[unsafe(no_mangle)]
        pub extern "C" fn momark_dealloc(ptr: i32, len: i32) {
            // SAFETY: 由宿主在释放通过 `momark_alloc` 或 `momark_handle` 分配的内存时调用。
            unsafe {
                $crate::ffi::dealloc_buffer(ptr, len);
            }
        }

        #[cfg(target_arch = "wasm32")]
        #[unsafe(no_mangle)]
        pub extern "C" fn momark_handle(req_ptr: i32, req_len: i32) -> i64 {
            // SAFETY: 宿主保证 `req_ptr..req_ptr+req_len` 为有效已初始化的 UTF-8 JSON 缓冲区。
            let input = unsafe { $crate::ffi::read_input(req_ptr, req_len) };
            let plugin = <$plugin_ty as Default>::default();
            let output = $crate::dispatch(&plugin, input);
            $crate::ffi::into_packed_output(output)
        }
    };
}
