//! 墨记 L1 WebAssembly 插件示例模板。
//!
//! 展示如何用 `momark-plugin-sdk` 编写一个零 `unsafe`、支持本机 `cargo test`
//! 与 `wasm32-unknown-unknown` 沙箱执行的墨记插件。

use momark_plugin_sdk::host::{self, LogLevel};
use momark_plugin_sdk::{
    CommandRunPayload, CommandRunResult, Context, FenceRenderPayload, FenceRenderResult, Plugin,
    PluginResult, TextEdit, plugin_error,
};

/// 示例插件主体。
#[derive(Default)]
pub struct HelloWasmPlugin;

impl Plugin for HelloWasmPlugin {
    fn on_command(
        &self,
        ctx: &Context,
        payload: CommandRunPayload,
    ) -> PluginResult<CommandRunResult> {
        match payload.command_id.as_str() {
            "word-stats" => {
                let text = payload.text.as_deref().unwrap_or("");
                let chars = text.chars().filter(|c| !c.is_whitespace()).count();
                let lines = if text.is_empty() {
                    0
                } else {
                    text.lines().count()
                };

                // 在插件私有目录记录累计运行次数（容错：无权限或读盘失败时不影响主功能）
                let prev = host::storage_read("run_count")
                    .ok()
                    .flatten()
                    .and_then(|b| String::from_utf8(b).ok())
                    .and_then(|s| s.parse::<u64>().ok())
                    .unwrap_or(0);
                let next = prev + 1;
                let _ = host::storage_write("run_count", next.to_string().as_bytes());

                let prefix = ctx
                    .config
                    .get("prefix")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                    .unwrap_or("统计");

                let notice = format!("{prefix}：{chars} 字 / {lines} 行（累计运行 {next} 次）");
                host::log(LogLevel::Info, &notice);

                Ok(CommandRunResult {
                    edits: Vec::new(),
                    notice: Some(notice),
                })
            }
            "insert-frontmatter" => {
                let text = payload.text.as_deref().unwrap_or("");
                if text.starts_with("---\n") {
                    return Ok(CommandRunResult {
                        edits: Vec::new(),
                        notice: Some("文档已包含属性头，无需重复插入".to_owned()),
                    });
                }
                let edit = TextEdit {
                    start_char: 0,
                    end_char: 0,
                    text: "---\ntitle: 未命名\ntags: []\n---\n\n".to_owned(),
                };
                Ok(CommandRunResult {
                    edits: vec![edit],
                    notice: Some("已插入 YAML 属性头".to_owned()),
                })
            }
            other => Err(plugin_error("unknown_command", format!("未知命令：{other}"))),
        }
    }

    fn on_fence_render(
        &self,
        _ctx: &Context,
        payload: FenceRenderPayload,
    ) -> PluginResult<FenceRenderResult> {
        let trimmed = payload.source.trim();
        let (title, subtitle) = trimmed
            .split_once('|')
            .map(|(a, b)| (a.trim(), b.trim()))
            .unwrap_or((if trimmed.is_empty() { "MoMark" } else { trimmed }, "Wasm Plugin"));

        let (bg, border, fg, muted) = if payload.dark {
            ("#1f2430", "#3a4254", "#edf0f7", "#9aa4b2")
        } else {
            ("#f7f8fa", "#d8dee9", "#1f2328", "#656d76")
        };

        let title_esc = escape_xml(title);
        let sub_esc = escape_xml(subtitle);
        let svg = format!(
            concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="360" height="72" viewBox="0 0 360 72">"#,
                r#"<rect x="1" y="1" width="358" height="70" rx="10" fill="{bg}" stroke="{border}"/>"#,
                r#"<text x="18" y="32" font-size="15" font-weight="600" fill="{fg}">{title}</text>"#,
                r#"<text x="18" y="52" font-size="12" fill="{muted}">{sub}</text>"#,
                r#"</svg>"#,
            ),
            bg = bg,
            border = border,
            fg = fg,
            muted = muted,
            title = title_esc,
            sub = sub_esc,
        );

        Ok(FenceRenderResult {
            format: "svg".to_owned(),
            svg,
        })
    }
}

fn escape_xml(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
    out
}

momark_plugin_sdk::export_plugin!(HelloWasmPlugin);

#[cfg(test)]
mod tests {
    use super::*;
    use momark_plugin_sdk::{PROTOCOL_VERSION, Request, Response, dispatch};
    use serde_json::json;

    #[test]
    fn word_stats_command_counts_and_persists_runs() {
        host::reset_mock_host();
        let plugin = HelloWasmPlugin;
        let req = Request {
            protocol_version: PROTOCOL_VERSION,
            capability: "command.run".to_owned(),
            extension_id: "example.hello-wasm".to_owned(),
            config: json!({ "prefix": "字数" }),
            payload: CommandRunPayload {
                command_id: "word-stats".to_owned(),
                doc_path: Some("/tmp/demo.md".to_owned()),
                text: Some("你好 墨记\n第二行".to_owned()),
                selection: None,
            },
        };
        let bytes = dispatch(&plugin, &serde_json::to_vec(&req).unwrap());
        let resp: Response<serde_json::Value> = serde_json::from_slice(&bytes).unwrap();
        assert!(resp.ok);
        let result: CommandRunResult = serde_json::from_value(resp.result.unwrap()).unwrap();
        assert_eq!(
            result.notice.as_deref(),
            Some("字数：7 字 / 2 行（累计运行 1 次）")
        );
    }

    #[test]
    fn badge_fence_renders_svg_with_xml_escaping() {
        let plugin = HelloWasmPlugin;
        let req = Request {
            protocol_version: PROTOCOL_VERSION,
            capability: "fence.render".to_owned(),
            extension_id: "example.hello-wasm".to_owned(),
            config: json!({}),
            payload: FenceRenderPayload {
                lang: "badge".to_owned(),
                source: "A < B | Wasm & Rust".to_owned(),
                dark: true,
            },
        };
        let bytes = dispatch(&plugin, &serde_json::to_vec(&req).unwrap());
        let resp: Response<serde_json::Value> = serde_json::from_slice(&bytes).unwrap();
        assert!(resp.ok);
        let result: FenceRenderResult = serde_json::from_value(resp.result.unwrap()).unwrap();
        assert_eq!(result.format, "svg");
        assert!(result.svg.contains("A &lt; B"));
        assert!(result.svg.contains("Wasm &amp; Rust"));
    }
}
