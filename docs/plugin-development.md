# 墨记插件开发指南（M3.5 · L0 声明式 & L1 WebAssembly）

墨记的插件体系分为两层：

- **L0 声明式插件**：零代码，仅包含主题、语言包、文档模板、`/` 斜杠片段、键位方案或 TeX 宏。
- **L1 可执行插件**：编译为 **WebAssembly（`.wasm`）**，在宿主内基于 `wasmi` 的沙箱中运行，零原生动态库、零外部子进程、只能通过受控的宿主 API 与权限白名单做事。

本文档覆盖：插件清单参考、权限与风险模型、Wasm ABI 与宿主 API 参考、Rust SDK 开发与热重载，以及打包与社区索引发布流程。

---

## 1. 插件包目录结构

插件包以 `.mmplugin`（zip 压缩包）或本地目录形式分发；目录名必须与清单中的 `id` 严格一致，且禁止符号链接，整包体积上限 **20 MiB**：

```text
author.my-plugin/
├── momark-plugin.toml   # 清单文件（兼容 Momark 的 momark-extension.toml）
├── plugin.wasm          # L1 WebAssembly 模块（L0 插件无需此文件）
├── assets/              # 可选：主题、模板、语言包、片段等声明式资源
└── SIGNATURE            # 可选：Ed25519 签名文件（官方插件由墨记私钥签名）
```

> 命名空间规则：`momark.*` 保留给官方插件（必须带有内置官方公钥可验证的 `SIGNATURE`），第三方插件请使用 `<publisher>.<name>`（全小写字母、数字和连字符，长度 ≤ 64）。

---

## 2. 清单参考（`momark-plugin.toml`）

```toml
schema_version = 1
id = "example.hello-wasm"
name = "示例 · Wasm 插件模板"
version = "0.1.0"
author = "example"
description = "统计文档字数并渲染自定义 badge 围栏代码块。"
tags = ["示例", "wasm"]

# 命令面板命令
[[contributes.commands]]
id = "word-stats"
title = "统计字数"
category = "示例"
runner = { kind = "wasm", program = "plugin.wasm" }

# 围栏代码块渲染器（输出 SVG）
[[contributes.fence_renderers]]
id = "badge-card"
langs = ["badge"]
title = "徽章卡片"
runner = { kind = "wasm", program = "plugin.wasm" }

# 自动生成设置页表单的配置模式
[contributes.configuration]
title = "示例插件设置"

[contributes.configuration.properties.prefix]
type = "string"
title = "提示前缀"
default = "统计"

# 最小权限声明（L0 插件必须省略此节）
[permissions]
document = "read"
storage = true
```

### 支持的贡献点（`[contributes]`）

| 类别 | 键名 | 层级 | 说明 |
|---|---|---|---|
| 主题 | `themes` | L0 | 含 `theme.toml` 的子目录列表 |
| 语言包 | `localizations` | L0 | Fluent `.ftl` 翻译目录 |
| 模板 / 片段 / 键位 / TeX 宏 | `templates`、`snippets`、`keymaps`、`tex_macros` | L0 | 声明式写作资产 |
| 命令 | `commands` | L1 | 命令面板文档命令，调用 `command.run` |
| 围栏渲染器 | `fence_renderers` | L1 | 认领指定语言的围栏代码块并输出 SVG，调用 `fence.render` |
| 块渲染器 | `block_renderers` | L1 | 认领 `html` 或指定语言 `fence` 块 |
| 图床上传 / 发布适配器 | `image_uploaders`、`publish_adapters` | L1 | 调用 `image.upload` / `publish.execute` |
| 面板 / 状态栏 / 右键动作 | `panels`、`status_items`、`context_actions` | L1 | 界面槽位扩展 |
| 配置模式 | `configuration` | L1 | 宿主自动渲染设置表单，运行时随 `request.config` 注入 |

> 第三方插件禁止声明 `runner = { kind = "builtin", ... }`，安装器会直接拒绝。

---

## 3. 权限模型与风险等级

所有权限采用**最小白名单**机制，安装时按权限计算确定性 SHA-256 指纹：

| 权限键 | 取值 | 风险等级 | 宿主强制边界 |
|---|---|---|---|
| `document` | `"read"` / `"write"` | High | 未声明时宿主剥离 `text` 和 `selection`；非 `"write"` 时返回非空 `edits` 会被宿主直接拦截 |
| `workspace` | `"read"` | High | 只读工作区目录 |
| `clipboard` | `true` | High | 读写剪贴板 |
| `network` | `["https://host[:port]", "{config.key}"]` | High | 精确源白名单，禁止通配符、HTTP 明文与路径；`{config.<key>}` 按配置项动态展开并校验 |
| `webview` | `true` | High | 申请系统网页视图（独立隔离存储） |
| `sidecar` | `true` | High | 经宿主读写文档旁附属文件 |
| `storage` | `true` | Medium | 隔离在 `<data_root>/<plugin_id>/kv/` 下，键值仅限安全文件名（禁止 `..` 与路径分隔符），单值上限 1 MiB |
| `decorations` | `true` | Medium | 在正文上绘制装饰高亮 |
| `process` | `["cmd"]` | Critical | 仅用于受控 CLI 子进程，Wasm 插件无需声明 |

- **提权重新授权**：插件升级后若权限指纹扩大（如 `document` 从 `read` 变为 `write`、新增 `network` 域名），自动更新会暂停，须用户重新 `grant` 后方可启用。
- **沙箱硬预算**：单次调用默认 Fuel 上限 `50,000,000`（防死循环）、线性内存上限 `16 MiB`（防 OOM）、响应上限 `8 MiB`、日志上限 `64 KiB`。单个插件崩溃或超时只降级其自身能力，不影响文档打开与保存。

---

## 4. Wasm ABI v1 与宿主 API 参考

协议沿用 `momark-ext` 的 L1 无状态 JSON 信封（`protocol_version = 1`），语言无关（Rust、AssemblyScript、Zig、TinyGo、C 等均可实现）。

### 插件必须导出的符号

| 符号 | 签名 | 说明 |
|---|---|---|
| `memory` | 线性内存 | 与宿主交换 UTF-8 JSON 字节 |
| `momark_alloc` | `(len: i32) -> i32` | 在插件线性内存中分配 `len` 字节并返回首地址 |
| `momark_handle` | `(req_ptr: i32, req_len: i32) -> i64` | 接收 `Request<T>` JSON，返回 `(res_ptr << 32) \| res_len` 指向 `Response<T>` JSON |
| `momark_dealloc`（可选） | `(ptr: i32, len: i32)` | 释放宿主分配的缓冲区 |
| `momark_abi_version`（可选） | `() -> i32` | 返回 `1` |

### 宿主导入函数（模块名 `"momark"`）

| 函数 | 签名 | 所需权限 | 返回约定 |
|---|---|---|---|
| `log` | `(level: i32, ptr: i32, len: i32)` | 无 | `0=Debug, 1=Info, 2=Warn, 3=Error` |
| `storage_read` | `(key_ptr, key_len) -> i64` | `storage = true` | `>= 0` 为 `(ptr << 32) \| len`；`-5` 不存在；`-1` 无权限 |
| `storage_write` | `(key_ptr, key_len, val_ptr, val_len) -> i32` | `storage = true` | `0` 成功；`-1` 无权限；`-2` 键名非法；`-3` 超 1 MiB |
| `storage_delete` | `(key_ptr, key_len) -> i32` | `storage = true` | `0` 已删除；`-5` 不存在 |
| `sidecar_read` | `(doc_ptr, doc_len, suf_ptr, suf_len) -> i64` | `sidecar = true` | 同 `storage_read` |
| `sidecar_write` | `(doc_ptr, doc_len, suf_ptr, suf_len, val_ptr, val_len) -> i32` | `sidecar = true` | 同 `storage_write` |
| `http_request` | `(req_ptr, req_len) -> i64` | `network` 命中 | 传入 `HttpRequest` JSON，返回 `HttpResponse` JSON 打包指针 |

### Rust SDK 快速编写

使用 `momark-plugin-sdk` 可完全免写 `unsafe` 与 ABI 胶水，参见 [`examples/plugin-template/`](../examples/plugin-template/)：

```rust
use momark_plugin_sdk::{CommandRunPayload, CommandRunResult, Context, Plugin, PluginResult};

#[derive(Default)]
pub struct MyPlugin;

impl Plugin for MyPlugin {
    fn on_command(&self, _ctx: &Context, payload: CommandRunPayload) -> PluginResult<CommandRunResult> {
        let chars = payload.text.as_deref().map_or(0, |t| t.chars().count());
        Ok(CommandRunResult {
            edits: Vec::new(),
            notice: Some(format!("当前文档共 {chars} 个字符")),
        })
    }
}

momark_plugin_sdk::export_plugin!(MyPlugin);
```

---

## 5. 本地开发、热重载与测试命令

```bash
# 1. 生成脚手架
momark plugin init ./example.my-plugin --name "我的插件"

# 2. 编译为 wasm32 并放进插件目录
cd example.my-plugin
rustup target add wasm32-unknown-unknown
cargo build --release --target wasm32-unknown-unknown
cp target/wasm32-unknown-unknown/release/example_my_plugin.wasm plugin.wasm

# 3. 开发模式挂载（修改重新编译 plugin.wasm 后下次调用自动热重载）
momark plugin dev ./example.my-plugin
momark plugin grant example.my-plugin

# 4. 沙箱直接试跑验证
momark plugin run example.my-plugin command.run '{"command_id":"hello","text":"你好，墨记"}'
```

---

## 6. 打包与发布到社区索引

1. **打包**：
   ```bash
   momark plugin pack ./example.my-plugin example.my-plugin-0.1.0.mmplugin
   ```
2. **计算包摘要**：
   ```bash
   shasum -a 256 example.my-plugin-0.1.0.mmplugin
   ```
3. **发布到 GitHub Release / 静态托管**，然后向社区插件索引仓库提交 PR，在 `index.json` 中登记一条记录：
   ```json
   {
     "id": "example.my-plugin",
     "name": "我的插件",
     "version": "0.1.0",
     "description": "一句话说明功能",
     "author": "example",
     "official": false,
     "url": "https://github.com/example/my-plugin/releases/download/v0.1.0/example.my-plugin-0.1.0.mmplugin",
     "sha256": "<64 位小写十六进制 SHA-256>",
     "changelog": "首个版本"
   }
   ```
4. 用户可通过以下任意方式安装：
   - 索引 / 网址：`momark plugin install https://.../example.my-plugin-0.1.0.mmplugin`
   - Git 仓库：`momark plugin install https://github.com/example/my-plugin.git`
   - 本地文件或目录：`momark plugin install ./example.my-plugin-0.1.0.mmplugin` 或在「设置 → 插件 → 安装插件」里选取。
5. **版本回退**：更新后若发现问题，可随时运行 `momark plugin rollback <id>` 或在设置页点击「回退上一版」。
