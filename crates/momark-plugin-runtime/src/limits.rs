//! Wasm 插件沙箱资源上限与预算控制。

use momark_ext::protocol::MAX_STDOUT_BYTES;
use wasmi::ResourceLimiter;
use wasmi::errors::LimiterError;

/// 单次调用的默认指令预算（Fuel）：足够普通文档转换与 SVG 渲染，可拦截死循环。
pub const DEFAULT_FUEL_BUDGET: u64 = 50_000_000;
/// 单实例线性内存默认上限（16 MiB）。
pub const DEFAULT_MAX_MEMORY_BYTES: usize = 16 * 1024 * 1024;
/// 单实例函数表元素上限。
pub const DEFAULT_MAX_TABLE_ELEMENTS: usize = 4096;
/// 单次调用单条响应的最大字节数（沿用 `momark_ext::protocol::MAX_STDOUT_BYTES` = 8 MiB）。
pub const DEFAULT_MAX_RESPONSE_BYTES: usize = MAX_STDOUT_BYTES;
/// 单次调用日志累计字节上限（64 KiB）。
pub const DEFAULT_MAX_LOG_BYTES: usize = 64 * 1024;
/// 插件私有存储单键值上限（1 MiB）。
pub const DEFAULT_MAX_STORAGE_VALUE_BYTES: usize = 1024 * 1024;

/// 沙箱资源限制配置。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SandboxLimits {
    /// 指令预算（Fuel），耗尽时立即中断执行并返回超时/耗尽错误。
    pub fuel: u64,
    /// 线性内存字节上限。
    pub max_memory_bytes: usize,
    /// 表元素上限。
    pub max_table_elements: usize,
    /// 单次调用响应 JSON 最大字节数。
    pub max_response_bytes: usize,
    /// 单次调用日志总字节上限。
    pub max_log_bytes: usize,
    /// `storage_write` / `sidecar_write` 单值上限。
    pub max_storage_value_bytes: usize,
}

impl Default for SandboxLimits {
    fn default() -> Self {
        Self {
            fuel: DEFAULT_FUEL_BUDGET,
            max_memory_bytes: DEFAULT_MAX_MEMORY_BYTES,
            max_table_elements: DEFAULT_MAX_TABLE_ELEMENTS,
            max_response_bytes: DEFAULT_MAX_RESPONSE_BYTES,
            max_log_bytes: DEFAULT_MAX_LOG_BYTES,
            max_storage_value_bytes: DEFAULT_MAX_STORAGE_VALUE_BYTES,
        }
    }
}

/// 接入 `wasmi::Store::limiter` 的内存与表增长限制器。
#[derive(Debug, Clone)]
pub(crate) struct SandboxLimiter {
    max_memory_bytes: usize,
    max_table_elements: usize,
    /// 若触发过内存上限，记录下来便于生成更清晰的报错。
    pub(crate) memory_limit_hit: bool,
}

impl SandboxLimiter {
    pub(crate) fn new(limits: &SandboxLimits) -> Self {
        Self {
            max_memory_bytes: limits.max_memory_bytes,
            max_table_elements: limits.max_table_elements,
            memory_limit_hit: false,
        }
    }
}

impl ResourceLimiter for SandboxLimiter {
    fn memory_growing(
        &mut self,
        _current: usize,
        desired: usize,
        maximum: Option<usize>,
    ) -> Result<bool, LimiterError> {
        let cap = maximum.map_or(self.max_memory_bytes, |m| m.min(self.max_memory_bytes));
        if desired > cap {
            self.memory_limit_hit = true;
            return Ok(false);
        }
        Ok(true)
    }

    fn table_growing(
        &mut self,
        _current: usize,
        desired: usize,
        maximum: Option<usize>,
    ) -> Result<bool, LimiterError> {
        let cap = maximum.map_or(self.max_table_elements, |m| m.min(self.max_table_elements));
        Ok(desired <= cap)
    }

    fn instances(&self) -> usize {
        4
    }

    fn tables(&self) -> usize {
        4
    }

    fn memories(&self) -> usize {
        2
    }
}
