//! L1 外部子进程无状态 JSON 通信协议（`protocol_version = 1`）。

use serde::{Deserialize, Serialize};

/// L1 协议版本号，当前固定为 `1`。
pub const PROTOCOL_VERSION: u32 = 1;

/// L1 子进程 `stdout` 单次响应的最大字节上限（8 MiB）。
pub const MAX_STDOUT_BYTES: usize = 8 * 1024 * 1024;

/// 宿主写入子进程 `stdin` 的通用请求包裹体。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Request<T> {
    /// 协议版本号（`1`）。
    pub protocol_version: u32,
    /// 调用的能力名称（`fence.render`、`image.upload`、`command.run`、`publish.execute`）。
    pub capability: String,
    /// 目标扩展包 ID。
    pub extension_id: String,
    /// 当前生效的扩展配置（按字段过滤或注入）。
    pub config: serde_json::Value,
    /// 与具体能力对应的请求负载。
    pub payload: T,
}

/// 子进程通过 `stdout` 返回的通用响应包裹体。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Response<T> {
    /// 执行是否成功。
    pub ok: bool,
    /// 成功时的结果对象。
    #[serde(default)]
    pub result: Option<T>,
    /// 失败时的结构化错误信息。
    #[serde(default)]
    pub error: Option<ErrorInfo>,
}

/// 结构化协议错误信息。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorInfo {
    /// 机器可识别的错误代码（如 `tool_missing`）。
    pub code: String,
    /// 面向用户的可读错误说明。
    pub message: String,
}

/// `fence.render` 能力请求负载。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FenceRenderPayload {
    /// 代码块语言标签。
    pub lang: String,
    /// 代码块原始文本。
    pub source: String,
    /// 当前是否处于深色外观。
    pub dark: bool,
}

/// `fence.render` 能力成功响应结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FenceRenderResult {
    /// 渲染格式，目前期望为 `svg`。
    pub format: String,
    /// 标准 SVG 文档字符串。
    pub svg: String,
}

/// `image.upload` 能力请求负载。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageUploadPayload {
    /// 待上传图片的临时或本地绝对路径。
    pub file_path: String,
    /// 图片 MIME 类型。
    pub mime: String,
    /// 当前文档所在目录（若文档已保存）。
    #[serde(default)]
    pub doc_dir: Option<String>,
}

/// `image.upload` 能力成功响应结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageUploadResult {
    /// 上传后的图片地址。
    pub url: String,
    /// 可选替代文字。
    #[serde(default)]
    pub alt: Option<String>,
}

/// 文档选区字符范围（按 Unicode 标量值偏移）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SelectionRange {
    /// 起始字符偏移。
    pub start: usize,
    /// 结束字符偏移。
    pub end: usize,
}

/// `command.run` 能力请求负载（受 `permissions.document` 门控）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandRunPayload {
    /// 被触发的命令 ID。
    pub command_id: String,
    /// 当前文档路径（未保存文档为 `None`）。
    #[serde(default)]
    pub doc_path: Option<String>,
    /// 当前文档正文（未授予 `document` 权限时省略）。
    #[serde(default)]
    pub text: Option<String>,
    /// 当前选区范围（未授予 `document` 权限时省略）。
    #[serde(default)]
    pub selection: Option<SelectionRange>,
}

/// 针对文档的单段文本替换编辑。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextEdit {
    /// 替换起点（字符偏移）。
    pub start_char: usize,
    /// 替换终点（字符偏移）。
    pub end_char: usize,
    /// 替换后的文本。
    pub text: String,
}

/// `command.run` 能力成功响应结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandRunResult {
    /// 要应用到当前文档的文本编辑列表（需 `document = "write"`）。
    #[serde(default)]
    pub edits: Vec<TextEdit>,
    /// 可选状态栏提示文案。
    #[serde(default)]
    pub notice: Option<String>,
}

/// `publish.execute` 能力请求负载。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublishExecutePayload {
    /// 适配器 ID。
    pub adapter_id: String,
    /// 推导出的文档标题。
    pub title: String,
    /// Markdown 正文内容。
    pub markdown: String,
    /// 文档路径（未保存文档为 `None`）。
    #[serde(default)]
    pub doc_path: Option<String>,
    /// 是否推送为草稿。
    pub draft: bool,
}

/// `publish.execute` 能力成功响应结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublishExecuteResult {
    /// 发布后生成的可访问链接。
    #[serde(default)]
    pub url: Option<String>,
    /// 可选状态栏提示文案。
    #[serde(default)]
    pub notice: Option<String>,
}
