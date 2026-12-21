//! `momark plugin …` 命令行：与设置页的插件管理共用 [`Manager`]。
//!
//! 子命令：
//!
//! - `list`：列出插件（官方徽章、启用状态、风险等级、来源）；
//! - `info <id>`：单个插件的详情与权限；
//! - `install <路径|URL|git 地址>`：安装 `.mmplugin` 包、目录（`--dev` 链接开发目录）或 git 仓库；
//! - `enable <id>` / `disable <id>`、`grant <id>`、`rollback <id>`、`uninstall <id> [--keep-data]`；
//! - `updates [索引地址]`：对照插件索引列出可更新的插件；`update [索引地址]` 安装其中自动更新的；
//! - `pack <目录> [输出文件]`：打成 `.mmplugin` 包；
//! - `sign <目录> --key <私钥文件> [--key-id <标识>]`：用私钥签名目录（官方发布流程用）；
//! - `keygen <私钥输出文件>`：生成 ed25519 密钥对，公钥打印到标准输出。

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use crate::index::{self, Index};
use crate::manager::{InstallReport, Manager, PluginInfo};
use crate::signature::{self, Verification};
use crate::state::Source;

/// 默认的官方插件索引地址。
pub const OFFICIAL_INDEX_URL: &str = "https://plugins.momark.app/index.json";

/// 命令行用法。
pub fn usage() -> &'static str {
    "用法：momark plugin <子命令> [参数]

  list                              列出已安装的插件
  info <id>                         查看插件详情与权限
  install <文件|目录|git地址> [--dev]  安装插件（--dev：链接开发目录，改动即时生效）
  dev <目录>                        以开发模式链接插件目录（支持 .wasm 热重载）
  init <目录> [--id <作者.名>] [--name <名称>]  生成 Rust Wasm 插件模板脚手架
  run <id> <能力> [载荷JSON] [--item <项id>] [--config <JSON>]  在沙箱中试跑 Wasm 插件
  enable <id> | disable <id>        开关插件
  grant <id>                        授权插件申请的权限并启用
  rollback <id>                     回退到上一版本
  uninstall <id> [--keep-data]      卸载（内置插件只能关闭）
  updates [索引地址]                列出可更新的插件
  update [索引地址] [--all]         安装可更新的插件（默认只装自动更新的，--all 全部）
  pack <目录> [输出.mmplugin]       打包
  sign <目录> --key <私钥文件> [--key-id <标识>]  签名
  keygen <私钥输出文件>             生成签名密钥对
"
}

/// 执行一条 `plugin` 子命令，返回进程退出码。输出写到标准输出与标准错误。
pub fn run(manager: &mut Manager, args: &[String]) -> i32 {
    match execute(manager, args) {
        Ok(text) => {
            print!("{text}");
            0
        }
        Err(message) => {
            eprintln!("momark plugin：{message}");
            1
        }
    }
}

/// 执行命令，返回要打印的文本（便于测试）。
///
/// # Errors
///
/// 参数不对或操作失败时返回面向用户的说明。
pub fn execute(manager: &mut Manager, args: &[String]) -> Result<String, String> {
    let (command, rest) = args.split_first().ok_or_else(|| usage().to_owned())?;
    let flag = |name: &str| rest.iter().any(|a| a == name);
    let positional: Vec<&String> = {
        let mut out = Vec::new();
        let mut skip = false;
        for a in rest {
            if skip {
                skip = false;
                continue;
            }
            if matches!(
                a.as_str(),
                "--key" | "--key-id" | "--id" | "--name" | "--item" | "--config"
            ) {
                skip = true;
                continue;
            }
            if !a.starts_with("--") {
                out.push(a);
            }
        }
        out
    };
    let value = |name: &str| {
        rest.iter()
            .position(|a| a == name)
            .and_then(|i| rest.get(i + 1))
            .cloned()
    };
    let need = |i: usize, what: &str| {
        positional
            .get(i)
            .map(|s| s.as_str())
            .ok_or_else(|| format!("缺少{what}\n\n{}", usage()))
    };

    match command.as_str() {
        "list" | "ls" => Ok(list(manager)),
        "info" => {
            let id = need(0, "插件 id")?;
            manager
                .get(id)
                .map(|p| info(&p))
                .ok_or_else(|| format!("没有插件 {id}"))
        }
        "install" => {
            let target = need(0, "要安装的文件、目录或 git 地址")?;
            let report = install(manager, target, flag("--dev"))?;
            Ok(describe_install(&report))
        }
        "dev" => {
            let dir = need(0, "开发插件目录")?;
            let path = Path::new(dir);
            if !path.is_dir() {
                return Err(format!("{dir} 不是有效目录"));
            }
            let report = manager.install_dir(path, true)?;
            let mut out = describe_install(&report);
            let _ = writeln!(
                out,
                "开发模式已就绪：重新编译替换目录内的 .wasm 文件后，下次调用将自动热重载"
            );
            Ok(out)
        }
        "init" => {
            let dir = PathBuf::from(need(0, "插件输出目录")?);
            let id = value("--id");
            let name = value("--name");
            scaffold_plugin(&dir, id.as_deref(), name.as_deref())
        }
        "run" => {
            let id = need(0, "插件 id")?;
            let capability = need(1, "能力名（如 command.run / fence.render）")?;
            let payload_str = positional.get(2).map_or("{}", |s| s.as_str());
            let item_id = value("--item");
            let config_str = value("--config");
            run_wasm_plugin(
                manager,
                id,
                capability,
                payload_str,
                item_id.as_deref(),
                config_str.as_deref(),
            )
        }
        "enable" => {
            let id = need(0, "插件 id")?;
            manager.set_enabled(id, true)?;
            Ok(format!("已启用 {id}\n"))
        }
        "disable" => {
            let id = need(0, "插件 id")?;
            manager.set_enabled(id, false)?;
            Ok(format!("已关闭 {id}\n"))
        }
        "grant" => {
            let id = need(0, "插件 id")?;
            manager.grant(id)?;
            Ok(format!("已授权并启用 {id}\n"))
        }
        "rollback" => {
            let id = need(0, "插件 id")?;
            let version = manager.rollback(id)?;
            Ok(format!(
                "{id} 已回退到 {version}（已停止自动更新，再次回退可换回）\n"
            ))
        }
        "uninstall" | "remove" => {
            let id = need(0, "插件 id")?;
            manager.uninstall(id, flag("--keep-data"))?;
            Ok(format!("已卸载 {id}\n"))
        }
        "updates" => {
            let url = positional
                .first()
                .map_or(OFFICIAL_INDEX_URL, |s| s.as_str());
            let index = load_index(url)?;
            let found = manager.updates(&index);
            if found.is_empty() {
                return Ok("所有插件都是最新的\n".to_owned());
            }
            let mut out = String::new();
            for (id, entry, auto) in found {
                let current = manager.get(&id).map(|p| p.version).unwrap_or_default();
                let mode = if auto { "自动更新" } else { "需确认" };
                let _ = writeln!(out, "{id}  {current} → {}  [{mode}]", entry.version);
            }
            Ok(out)
        }
        "update" | "upgrade" => {
            let url = positional
                .first()
                .map_or(OFFICIAL_INDEX_URL, |s| s.as_str());
            let index = load_index(url)?;
            let all = flag("--all");
            let mut out = String::new();
            for (id, entry, auto) in manager.updates(&index) {
                if !(auto || all) {
                    let _ = writeln!(out, "跳过 {id}：第三方插件更新需确认（加 --all 安装）");
                    continue;
                }
                match manager.install_from_index(&entry, url) {
                    Ok(report) => out.push_str(&describe_install(&report)),
                    Err(e) => {
                        let _ = writeln!(out, "{id} 更新失败：{e}");
                    }
                }
            }
            if out.is_empty() {
                out.push_str("没有需要更新的插件\n");
            }
            Ok(out)
        }
        "pack" => {
            let dir = PathBuf::from(need(0, "插件目录")?);
            let bytes = crate::package::pack_dir(&dir)?;
            let out = positional
                .get(1)
                .map_or_else(|| default_package_name(&dir), PathBuf::from);
            fs::write(&out, &bytes).map_err(|e| format!("写入 {} 失败：{e}", out.display()))?;
            Ok(format!(
                "已打包 {}（{} 字节）\n",
                out.display(),
                bytes.len()
            ))
        }
        "sign" => {
            let dir = PathBuf::from(need(0, "插件目录")?);
            let key_path =
                value("--key").ok_or_else(|| format!("缺少 --key 私钥文件\n\n{}", usage()))?;
            let secret = fs::read_to_string(&key_path).map_err(|e| format!("读取私钥失败：{e}"))?;
            let key_id = value("--key-id").unwrap_or_else(|| {
                Path::new(&key_path)
                    .file_stem()
                    .map_or_else(|| "key".to_owned(), |s| s.to_string_lossy().into_owned())
            });
            let path = signature::sign_dir(&dir, &key_id, secret.trim())?;
            Ok(format!("已签名：{}（密钥 {key_id}）\n", path.display()))
        }
        "keygen" => {
            let out = PathBuf::from(need(0, "私钥输出文件")?);
            if out.exists() {
                return Err(format!("{} 已存在，不覆盖", out.display()));
            }
            let (secret, public) = signature::generate_keypair()?;
            write_private(&out, &secret)?;
            Ok(format!(
                "私钥已写入 {}（权限 600）\n公钥：{public}\n",
                out.display()
            ))
        }
        "help" | "-h" | "--help" => Ok(usage().to_owned()),
        other => Err(format!("未知子命令 {other}\n\n{}", usage())),
    }
}

fn install(manager: &mut Manager, target: &str, dev: bool) -> Result<InstallReport, String> {
    let path = Path::new(target);
    if path.is_dir() {
        return manager.install_dir(path, dev);
    }
    if path.is_file() {
        let bytes = fs::read(path).map_err(|e| format!("读取 {target} 失败：{e}"))?;
        return manager.install_package(
            &bytes,
            Source::File {
                path: target.to_owned(),
            },
        );
    }
    if target.ends_with(".git") || target.starts_with("git@") || target.contains("github.com/") {
        return manager.install_git(target);
    }
    if target.starts_with("https://") || target.starts_with("http://") {
        let bytes = index::fetch(target)?;
        return manager.install_package(
            &bytes,
            Source::File {
                path: target.to_owned(),
            },
        );
    }
    Err(format!("找不到 {target}"))
}

fn load_index(url: &str) -> Result<Index, String> {
    let bytes = index::fetch(url)?;
    index::parse(&String::from_utf8_lossy(&bytes))
}

fn default_package_name(dir: &Path) -> PathBuf {
    let name = dir
        .file_name()
        .map_or_else(|| "plugin".to_owned(), |n| n.to_string_lossy().into_owned());
    PathBuf::from(format!("{name}.mmplugin"))
}

fn write_private(path: &Path, text: &str) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::io::Write as _;
        use std::os::unix::fs::OpenOptionsExt as _;
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)
            .map_err(|e| format!("写入 {} 失败：{e}", path.display()))?;
        file.write_all(text.as_bytes()).map_err(|e| e.to_string())
    }
    #[cfg(not(unix))]
    {
        fs::write(path, text).map_err(|e| e.to_string())
    }
}

/// 来源的简短说明。
pub fn source_label(source: &Source) -> String {
    match source {
        Source::Builtin => "内置".to_owned(),
        Source::Index { url } => format!("索引 {url}"),
        Source::Git { url } => format!("git {url}"),
        Source::File { path } => format!("文件 {path}"),
        Source::Dev { path } => format!("开发目录 {path}"),
    }
}

fn list(manager: &Manager) -> String {
    let plugins = manager.list();
    if plugins.is_empty() {
        return "没有插件\n".to_owned();
    }
    let mut out = String::new();
    for p in plugins {
        let state = if p.needs_grant {
            "待授权"
        } else if p.enabled {
            "已启用"
        } else {
            "已关闭"
        };
        let badge = if p.official { "官方" } else { "第三方" };
        let _ = writeln!(
            out,
            "{:<28} {:<10} {:<6} {:<6} 风险:{:<6} {}",
            p.id,
            p.version,
            badge,
            state,
            format!("{:?}", p.risk),
            source_label(&p.source)
        );
    }
    out
}

fn info(p: &PluginInfo) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "{}（{}）", p.name, p.id);
    let _ = writeln!(out, "版本：{}", p.version);
    if !p.author.is_empty() {
        let _ = writeln!(out, "作者：{}", p.author);
    }
    if !p.description.is_empty() {
        let _ = writeln!(out, "说明：{}", p.description);
    }
    let _ = writeln!(
        out,
        "认证：{}",
        if p.official {
            "官方"
        } else {
            "第三方（未认证）"
        }
    );
    let _ = writeln!(out, "来源：{}", source_label(&p.source));
    let _ = writeln!(out, "风险：{:?}（{:?}）", p.risk, p.tier);
    let _ = writeln!(
        out,
        "状态：{}",
        if p.needs_grant {
            "待授权"
        } else if p.enabled {
            "已启用"
        } else {
            "已关闭"
        }
    );
    if let Some(prev) = &p.previous {
        let _ = writeln!(out, "可回退到：{prev}");
    }
    let perms = permission_lines(&p.manifest);
    if !perms.is_empty() {
        let _ = writeln!(out, "权限：");
        for line in perms {
            let _ = writeln!(out, "  - {line}");
        }
    }
    out
}

/// 清单申请的权限，逐条转成用户能读懂的说明。
pub fn permission_lines(manifest: &momark_ext::manifest::Manifest) -> Vec<String> {
    let mut out = Vec::new();
    let Some(perms) = &manifest.permissions else {
        return out;
    };
    if let Some(doc) = &perms.document {
        out.push(format!("当前文档：{doc:?}"));
    }
    if let Some(ws) = &perms.workspace {
        out.push(format!("工作区：{ws:?}"));
    }
    if perms.clipboard == Some(true) {
        out.push("读写剪贴板".to_owned());
    }
    if !perms.network.is_empty() {
        out.push(format!("访问网络：{}", perms.network.join("、")));
    }
    if !perms.process.is_empty() {
        out.push(format!("运行命令：{}", perms.process.join("、")));
    }
    if perms.webview == Some(true) {
        out.push("显示网页内容（系统网页视图）".to_owned());
    }
    if perms.storage == Some(true) {
        out.push("在插件自己的数据目录里保存数据".to_owned());
    }
    if perms.sidecar == Some(true) {
        out.push("读写文档旁的附属文件（如标注数据）".to_owned());
    }
    if perms.decorations == Some(true) {
        out.push("在正文上绘制高亮、角标与卡片".to_owned());
    }
    out
}

fn describe_install(report: &InstallReport) -> String {
    let mut out = String::new();
    match &report.upgraded_from {
        Some(old) => {
            let _ = writeln!(out, "已更新 {} {old} → {}", report.id, report.version);
        }
        None => {
            let _ = writeln!(out, "已安装 {} {}", report.id, report.version);
        }
    }
    let verification = match &report.verification {
        Verification::Official { key_id } => format!("官方签名（{key_id}）"),
        Verification::Unsigned => "未签名（第三方）".to_owned(),
        Verification::ThirdPartySigned { key_id } => format!("第三方签名 {key_id}（不作认证）"),
        Verification::Invalid(e) => format!("签名无效：{e}"),
    };
    let _ = writeln!(out, "认证：{verification}；风险：{:?}", report.risk);
    if report.needs_grant {
        let _ = writeln!(
            out,
            "该插件申请的权限需要你确认：运行 `momark plugin info {0}` 查看，`momark plugin grant {0}` 授权",
            report.id
        );
    }
    out
}

/// 在指定目录生成 Rust Wasm 插件脚手架（`momark plugin init`）。
fn scaffold_plugin(dir: &Path, id: Option<&str>, name: Option<&str>) -> Result<String, String> {
    let plugin_id = match id {
        Some(v) => v.to_owned(),
        None => dir
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|s| momark_ext::valid_id(s))
            .map_or_else(|| "example.my-plugin".to_owned(), ToOwned::to_owned),
    };
    if !momark_ext::valid_id(&plugin_id) {
        return Err(format!(
            "插件 id `{plugin_id}` 不合法，应形如 `author.name`"
        ));
    }
    if plugin_id.split('.').next() == Some(crate::manager::OFFICIAL_NAMESPACE) {
        return Err("`momark.*` 命名空间保留给官方插件，请使用自己的作者前缀".to_owned());
    }
    let target_dir = if dir.file_name().and_then(|s| s.to_str()) == Some(plugin_id.as_str()) {
        dir.to_path_buf()
    } else {
        dir.join(&plugin_id)
    };
    if target_dir.join("momark-plugin.toml").exists() {
        return Err(format!(
            "{} 已包含 momark-plugin.toml，不覆盖",
            target_dir.display()
        ));
    }
    let author = plugin_id.split('.').next().unwrap_or("author");
    let display_name = name.unwrap_or(&plugin_id);
    let crate_name = plugin_id.replace('.', "-");

    fs::create_dir_all(target_dir.join("src"))
        .map_err(|e| format!("创建目录 {} 失败：{e}", target_dir.display()))?;

    let manifest = format!(
        r#"schema_version = 1
id = "{plugin_id}"
name = "{display_name}"
version = "0.1.0"
author = "{author}"
description = "自定义墨记 WebAssembly 插件。"
tags = ["wasm"]

[[contributes.commands]]
id = "hello"
title = "运行 {display_name}"
runner = {{ kind = "wasm", program = "plugin.wasm" }}

[permissions]
document = "read"
storage = true
"#
    );

    let cargo_toml = format!(
        r#"[workspace]

[package]
name = "{crate_name}"
version = "0.1.0"
edition = "2024"
license = "Apache-2.0"

[lib]
crate-type = ["cdylib", "rlib"]

[dependencies]
# 本地开发时请指向墨记仓库中的 crates/momark-plugin-sdk，或发布后的 crates.io 版本。
momark-plugin-sdk = "0.1"
serde_json = "1"

[profile.release]
opt-level = "s"
lto = true
codegen-units = 1
strip = true
panic = "abort"
"#
    );

    let lib_rs = r#"use momark_plugin_sdk::host::{self, LogLevel};
use momark_plugin_sdk::{CommandRunPayload, CommandRunResult, Context, Plugin, PluginResult};

#[derive(Default)]
pub struct MyPlugin;

impl Plugin for MyPlugin {
    fn on_command(
        &self,
        _ctx: &Context,
        payload: CommandRunPayload,
    ) -> PluginResult<CommandRunResult> {
        let chars = payload.text.as_deref().map_or(0, |t| t.chars().count());
        let notice = format!("命令 {} 已执行，当前文档共 {} 个字符", payload.command_id, chars);
        host::log(LogLevel::Info, &notice);
        Ok(CommandRunResult {
            edits: Vec::new(),
            notice: Some(notice),
        })
    }
}

momark_plugin_sdk::export_plugin!(MyPlugin);
"#;

    fs::write(target_dir.join("momark-plugin.toml"), manifest).map_err(|e| e.to_string())?;
    fs::write(target_dir.join("Cargo.toml"), cargo_toml).map_err(|e| e.to_string())?;
    fs::write(target_dir.join("src/lib.rs"), lib_rs).map_err(|e| e.to_string())?;

    Ok(format!(
        "已生成插件模板：{}\n下一步：\n  1. 编写 src/lib.rs 并运行 `cargo build --release --target wasm32-unknown-unknown`\n  2. 将产物复制为 `{}/plugin.wasm`\n  3. 运行 `momark plugin dev {}` 并 `momark plugin grant {plugin_id}`\n",
        target_dir.display(),
        target_dir.display(),
        target_dir.display()
    ))
}

/// 在沙箱中执行已安装并授权的 Wasm 插件（`momark plugin run`）。
fn run_wasm_plugin(
    manager: &Manager,
    id: &str,
    capability: &str,
    payload_str: &str,
    item_id: Option<&str>,
    config_str: Option<&str>,
) -> Result<String, String> {
    use momark_plugin_runtime::{CallContext, LocalHostServices, WasmRuntime};
    use std::sync::Arc;

    let (info, dir) = manager.runnable_plugin(id)?;
    let wasm_path = WasmRuntime::resolve_wasm_path(&info.manifest, &dir, capability, item_id)
        .map_err(|e| e.to_string())?;
    let payload: serde_json::Value =
        serde_json::from_str(payload_str).map_err(|e| format!("载荷 JSON 语法错误：{e}"))?;
    let config: serde_json::Value = match config_str {
        Some(s) => serde_json::from_str(s).map_err(|e| format!("配置 JSON 语法错误：{e}"))?,
        None => serde_json::json!({}),
    };

    let services = Arc::new(LocalHostServices::new(manager.data_root()));
    let runtime = WasmRuntime::with_services(services);
    let ctx = CallContext::from_manifest(&info.manifest, config);

    let (result_json, logs, fuel) = match capability {
        "command.run" => {
            let typed: momark_ext::protocol::CommandRunPayload = serde_json::from_value(payload)
                .map_err(|e| format!("command.run 载荷无效：{e}"))?;
            let out = runtime
                .invoke_command(&wasm_path, &ctx, typed)
                .map_err(|e| e.to_string())?;
            (
                serde_json::to_string_pretty(&out.result).map_err(|e| e.to_string())?,
                out.logs,
                out.fuel_consumed,
            )
        }
        "fence.render" => {
            let typed: momark_ext::protocol::FenceRenderPayload =
                serde_json::from_value(payload)
                    .map_err(|e| format!("fence.render 载荷无效：{e}"))?;
            let out = runtime
                .invoke_fence_render(&wasm_path, &ctx, typed)
                .map_err(|e| e.to_string())?;
            (
                serde_json::to_string_pretty(&out.result).map_err(|e| e.to_string())?,
                out.logs,
                out.fuel_consumed,
            )
        }
        other => {
            let out: momark_plugin_runtime::CallOutput<serde_json::Value> = runtime
                .invoke_file(&wasm_path, &ctx, other, payload)
                .map_err(|e| e.to_string())?;
            (
                serde_json::to_string_pretty(&out.result).map_err(|e| e.to_string())?,
                out.logs,
                out.fuel_consumed,
            )
        }
    };

    let mut out = String::new();
    for entry in logs {
        let _ = writeln!(out, "[{:?}] {}", entry.level, entry.message);
    }
    let _ = writeln!(out, "{result_json}");
    let _ = writeln!(out, "（消耗燃料：{fuel}）");
    Ok(out)
}
