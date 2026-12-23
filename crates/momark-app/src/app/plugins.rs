//! 墨记插件宿主：登记内置官方插件，启动时读取插件状态，把开关落到各子系统。
//!
//! 内置官方插件（浏览器面板、标注、内嵌 HTML）和外部安装的插件共用 `momark-plugins` 的同一套
//! 状态与生命周期：都能在插件页里开关；内置插件不能卸载。
#![allow(
    clippy::disallowed_methods,
    reason = "插件目录、插件包与 1.x 设置都在本机，不经远端后端"
)]

use std::path::PathBuf;
use std::sync::Arc;

use momark_plugin_runtime::{CallContext, LocalHostServices, RuntimeError, WasmRuntime};
use momark_plugins::{Builtin, Manager, PluginInfo};
use momark_ext::protocol::{
    CommandRunPayload, CommandRunResult, FenceRenderPayload, FenceRenderResult,
};

use crate::app::App;

/// 内嵌 HTML。
pub(crate) const HTML_EMBED: &str = "momark.html-embed";
/// 浏览器面板。
pub(crate) const BROWSER: &str = "momark.browser";
/// 标注。
pub(crate) const ANNOTATIONS: &str = "momark.annotations";

/// 编进主程序的官方插件。
pub(crate) const BUILTINS: [Builtin; 3] = [
    Builtin {
        id: HTML_EMBED,
        manifest: include_str!("../plugins/html-embed.toml"),
        default_enabled: true,
    },
    Builtin {
        id: BROWSER,
        manifest: include_str!("../plugins/browser.toml"),
        default_enabled: true,
    },
    Builtin {
        id: ANNOTATIONS,
        manifest: include_str!("../plugins/annotations.toml"),
        default_enabled: true,
    },
];

/// 执行 `momark plugin …` 命令行，返回退出码。
pub(crate) fn run_cli(args: &[String]) -> i32 {
    let (Some(root), Some(data)) = (
        momark_config::files::plugins_dir(),
        momark_config::files::plugin_data_dir(),
    ) else {
        eprintln!("momark plugin：无法确定配置目录");
        return 1;
    };
    let mut manager = Manager::open(root, data, &BUILTINS);
    momark_plugins::cli::run(&mut manager, args)
}

/// 插件宿主状态。
#[derive(Default)]
pub(crate) struct PluginHost {
    /// 插件管理器；无法确定配置目录（极少见）时为 `None`，此时只按内置默认值运行。
    pub(crate) manager: Option<Manager>,
    /// 插件列表快照（插件页每帧读取；状态变化后由 [`Self::refresh`] 更新）。
    pub(crate) infos: Vec<PluginInfo>,
    /// L1 WebAssembly 沙箱运行时（含按修改时间自动失效的模块缓存）。
    pub(crate) wasm: Option<WasmRuntime>,
}

impl PluginHost {
    /// 打开插件目录。
    pub(crate) fn load() -> Self {
        let (Some(root), Some(data)) = (
            momark_config::files::plugins_dir(),
            momark_config::files::plugin_data_dir(),
        ) else {
            return Self {
                manager: None,
                infos: Vec::new(),
                wasm: None,
            };
        };
        let wasm = WasmRuntime::with_services(Arc::new(LocalHostServices::new(&data)));
        let manager = Manager::open(root, data, &BUILTINS);
        let infos = manager.list();
        Self {
            manager: Some(manager),
            infos,
            wasm: Some(wasm),
        }
    }

    /// 重新读取插件状态（命令行或其他窗口可能改过 `state.json`）并刷新列表快照。
    pub(crate) fn refresh(&mut self) {
        if let Some(wasm) = &self.wasm {
            wasm.clear_cache();
        }
        *self = Self::load();
    }

    /// 沙箱调用已启用且已授权的 Wasm 插件命令（`command.run`）。
    ///
    /// # Errors
    ///
    /// 插件未启用、未授权、无该命令或沙箱执行失败时返回错误说明（单个插件出错不影响宿主）。
    #[allow(dead_code)]
    pub(crate) fn run_wasm_command(
        &self,
        plugin_id: &str,
        payload: CommandRunPayload,
        config: serde_json::Value,
    ) -> Result<CommandRunResult, String> {
        let manager = self
            .manager
            .as_ref()
            .ok_or_else(|| "插件管理器未初始化".to_owned())?;
        let wasm = self
            .wasm
            .as_ref()
            .ok_or_else(|| "Wasm 运行时未初始化".to_owned())?;
        let (info, dir) = manager.runnable_plugin(plugin_id)?;
        let wasm_path = WasmRuntime::resolve_wasm_path(
            &info.manifest,
            &dir,
            "command.run",
            Some(&payload.command_id),
        )
        .map_err(|e| e.to_string())?;
        let ctx = CallContext::from_manifest(&info.manifest, config);
        wasm.invoke_command(&wasm_path, &ctx, payload)
            .map(|out| out.result)
            .map_err(|e| e.to_string())
    }

    /// 查找认领了 `lang` 的已启用已授权 Wasm 围栏渲染器并在沙箱中渲染 SVG。
    ///
    /// 没有匹配的 Wasm 插件时返回 `Ok(None)`；插件内部出错时返回 `Err`，由调用方降级回源码块。
    #[allow(dead_code)]
    pub(crate) fn render_wasm_fence(
        &self,
        lang: &str,
        source: &str,
        dark: bool,
    ) -> Result<Option<FenceRenderResult>, RuntimeError> {
        let (Some(manager), Some(wasm)) = (self.manager.as_ref(), self.wasm.as_ref()) else {
            return Ok(None);
        };
        let Some(info) = self.infos.iter().find(|p| {
            p.enabled
                && !p.needs_grant
                && p.dir.is_some()
                && p.manifest
                    .contributes
                    .fence_renderers
                    .iter()
                    .any(|r| r.langs.iter().any(|l| l.eq_ignore_ascii_case(lang)))
        }) else {
            return Ok(None);
        };
        let Ok((verified, dir)) = manager.runnable_plugin(&info.id) else {
            return Ok(None);
        };
        let wasm_path =
            WasmRuntime::resolve_wasm_path(&verified.manifest, &dir, "fence.render", Some(lang))?;
        let ctx = CallContext::from_manifest(&verified.manifest, serde_json::json!({}));
        let out = wasm.invoke_fence_render(
            &wasm_path,
            &ctx,
            FenceRenderPayload {
                lang: lang.to_owned(),
                source: source.to_owned(),
                dark,
            },
        )?;
        Ok(Some(out.result))
    }

    /// 外部安装的插件目录与启用状态，交给扩展注册表汇入主题、语言、片段等资源。
    pub(crate) fn external_dirs(&self) -> Vec<(PathBuf, bool)> {
        self.infos
            .iter()
            .filter_map(|p| p.dir.clone().map(|d| (d, p.enabled && !p.needs_grant)))
            .collect()
    }

    /// 插件是否启用。没有管理器时按内置默认值。
    pub(crate) fn enabled(&self, id: &str) -> bool {
        match &self.manager {
            Some(m) => m.state.plugins.get(id).is_some_and(|r| r.enabled),
            None => BUILTINS.iter().any(|b| b.id == id && b.default_enabled),
        }
    }
}

impl App {
    /// 启动时：读插件状态并把开关落到各子系统。
    pub(in crate::app) fn init_plugins(&mut self) {
        self.plugins = PluginHost::load();
        #[cfg(target_os = "macos")]
        if let Some(proxy) = self.link.proxy.clone() {
            crate::macos::webview::set_waker(move || {
                let _ = proxy.send_event(crate::app::UserEvent::EmbedResized);
            });
        }
        self.apply_plugin_states();
        // 自动化测试用：`MOMARK_OPEN_PANEL=<网址>` 启动即打开右栏网页档并载入该网址；
        // `MOMARK_OPEN_PANEL=annotations` 打开标注档。
        if std::env::var("MOMARK_OPEN_PANEL").as_deref() == Ok("annotations") {
            self.right_panel.tab = crate::app::right_panel::PanelTab::Annotations;
            self.right_panel.open = true;
        } else if let Ok(url) = std::env::var("MOMARK_OPEN_PANEL")
            && self.plugins.enabled(BROWSER)
        {
            self.right_panel
                .new_page(&crate::app::right_panel::address_to_url(&url));
            self.right_panel.open = true;
        }
    }

    /// 插件开关变化后调用：同步各子系统，必要时重新解析当前文档。
    ///
    /// `pub(crate)`（而不是只在 `app` 模块内）：设置是独立窗口（独立 `App`），
    /// `crate::momark::Momark::sync_plugins` 要在别的窗口插件状态变了之后，跨窗口调用这个
    /// 函数让其他窗口也应用新状态。
    pub(crate) fn apply_plugin_states(&mut self) {
        let html = self.plugins.enabled(HTML_EMBED);
        if momark_preview::markdown::embed::html_enabled() != html {
            momark_preview::markdown::embed::set_html_enabled(html);
            self.force_markdown_reparse();
        }
        self.request_redraw();
    }

    /// 解析规则变化（如插件接管了 HTML 块）后，丢弃当前预览的解析结果，下一帧重新解析。
    pub(in crate::app) fn force_markdown_reparse(&mut self) {
        self.preview.markdown.invalidate_for_rules();
    }

    /// 网页回报了新的内容高度：让排版重新读取高度。
    pub(in crate::app) fn embeds_resized(&mut self) {
        self.preview.markdown.images.embeds_resized();
        self.request_redraw();
    }

    /// 每帧绘制后：按本帧画到的嵌入块摆放原生网页视图；右栏网页同理。
    pub(in crate::app) fn sync_native_embeds(&mut self, _renderer: &mut momark_render::Renderer) {
        #[cfg(target_os = "macos")]
        if let Some(window) = self.window.handle.clone() {
            let enabled = self.plugins.enabled(HTML_EMBED);
            crate::macos::webview::sync(&window, &self.hits.markdown_embeds, enabled);
            for edit in crate::macos::webview::take_edits() {
                self.apply_embed_meta(edit.key, edit.meta);
            }
            if self.plugins.enabled(BROWSER) {
                // 网页视图盖在面板内容区上：只在面板完全展开、停在网页档时显示。
                let content = self.hits.right_panel_web.filter(|_| {
                    self.right_panel.motion.is_none()
                        && self.right_panel.tab == crate::app::right_panel::PanelTab::Web

                });
                let overlay = content.and_then(|_| crate::macos::browser::native_overlay(self, _renderer));
                let active = self.right_panel.active;
                let before: Vec<(String, String, bool)> = self
                    .right_panel
                    .pages
                    .iter()
                    .map(|p| (p.url.clone(), p.title.clone(), p.loading))
                    .collect();
                let divider = self.layout.right_panel_divider;
                crate::macos::browser::sync(
                    &window,
                    &mut self.right_panel.pages,
                    active,
                    content,
                    divider,
                    overlay.as_ref(),
                );
                let after: Vec<(String, String, bool)> = self
                    .right_panel
                    .pages
                    .iter()
                    .map(|p| (p.url.clone(), p.title.clone(), p.loading))
                    .collect();
                if before != after {
                    self.request_redraw();
                }
            } else {
                crate::macos::browser::clear();
            }
        }
    }
}

/// 插件卡片上的操作按钮。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PluginOp {
    /// 授权申请的权限并启用。
    Grant,
    /// 回退到上一版本。
    Rollback,
    /// 卸载（内置插件没有这个按钮）。
    Uninstall,
}

impl App {
    /// 对插件管理器做一次修改，成功后同步各子系统并刷新插件页；失败时提示原因。
    fn with_plugin_manager(&mut self, change: impl FnOnce(&mut Manager) -> Result<String, String>) {
        let Some(manager) = self.plugins.manager.as_mut() else {
            self.notify(crate::app::NoticeKind::Error, "无法打开插件目录");
            return;
        };
        match change(manager) {
            Ok(message) => {
                self.sync_extensions();
                self.apply_plugin_states();
                // 设置是独立窗口：标一下版本号，让 `Momark::sync_plugins` 把这次开关/授权/
                // 回退/卸载广播给其他窗口（含编辑窗口），它们各自重新从磁盘读一遍插件状态。
                self.plugins_rev = self.plugins_rev.wrapping_add(1);
                if !message.is_empty() {
                    self.notify(crate::app::NoticeKind::Done, message);
                }
            }
            Err(error) => self.notify(crate::app::NoticeKind::Error, error),
        }
    }

    /// 插件页：开关第 `index` 个插件。
    pub(in crate::app) fn toggle_plugin(&mut self, index: usize) {
        let Some(info) = self.plugins.infos.get(index) else {
            return;
        };
        let (id, next) = (info.id.clone(), !info.enabled);
        self.with_plugin_manager(|m| m.set_enabled(&id, next).map(|()| String::new()));
    }

    /// 插件页：卡片按钮。
    pub(in crate::app) fn plugin_op(&mut self, index: usize, op: PluginOp) {
        let Some(info) = self.plugins.infos.get(index) else {
            return;
        };
        let id = info.id.clone();
        let name = info.name.clone();
        self.with_plugin_manager(|m| match op {
            PluginOp::Grant => m.grant(&id).map(|()| format!("已授权并启用「{name}」")),
            PluginOp::Rollback => m.rollback(&id).map(|v| format!("「{name}」已回退到 {v}")),
            PluginOp::Uninstall => m
                .uninstall(&id, true)
                .map(|()| format!("已卸载「{name}」（数据已保留）")),
        });
    }

    /// 从文件选择面板安装插件：`.mmplugin` 包或插件目录。
    #[cfg(not(target_arch = "wasm32"))]
    pub(in crate::app) fn install_plugin_path(&mut self, path: &std::path::Path) {
        let path = path.to_path_buf();
        self.with_plugin_manager(|m| {
            let report = if path.is_dir() {
                m.install_dir(&path, false)?
            } else {
                let bytes = std::fs::read(&path).map_err(|e| format!("读取插件包失败：{e}"))?;
                m.install_package(
                    &bytes,
                    momark_plugins::Source::File {
                        path: path.display().to_string(),
                    },
                )?
            };
            let verb = if report.upgraded_from.is_some() {
                "已更新"
            } else {
                "已安装"
            };
            let tail = if report.needs_grant {
                "，授权后才能启用"
            } else {
                ""
            };
            Ok(format!("{verb}插件 {} {}{tail}", report.id, report.version))
        });
    }
}

/// 命令面板里的一条插件命令。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PluginCommand {
    pub(crate) plugin_id: String,
    pub(crate) plugin_name: String,
    pub(crate) command_id: String,
    pub(crate) title: String,
}

impl PluginHost {
    /// 已启用、已授权的外部插件提供的 wasm 命令。
    pub(crate) fn commands(&self) -> Vec<PluginCommand> {
        let mut out = Vec::new();
        for p in &self.infos {
            if !p.enabled || p.needs_grant || p.dir.is_none() {
                continue;
            }
            for c in &p.manifest.contributes.commands {
                if c.runner.kind == momark_ext::manifest::RunnerKind::Wasm {
                    out.push(PluginCommand {
                        plugin_id: p.id.clone(),
                        plugin_name: p.name.clone(),
                        command_id: c.id.clone(),
                        title: c.title.clone(),
                    });
                }
            }
        }
        out
    }
}

impl App {
    /// 运行插件命令：把当前文档（按权限）交给沙箱，结果里的编辑作为一次可撤销修改写回。
    pub(in crate::app) fn run_plugin_command(&mut self, command: &PluginCommand) {
        let Some(doc) = self.editor.active() else {
            self.flash("没有打开的文档");
            return;
        };
        let text = doc.text().rope().map(ToString::to_string);
        let payload = CommandRunPayload {
            command_id: command.command_id.clone(),
            doc_path: doc.path.as_ref().map(|p| p.to_string_lossy().into_owned()),
            text,
            selection: Some(momark_ext::protocol::SelectionRange {
                start: doc.selection.from(),
                end: doc.selection.to(),
            }),
        };
        let result =
            self.plugins
                .run_wasm_command(&command.plugin_id, payload, serde_json::json!({}));
        match result {
            Ok(out) => {
                if !out.edits.is_empty() {
                    self.apply_plugin_edits(&out.edits);
                }
                match out.notice {
                    Some(n) if !n.is_empty() => self.flash(n),
                    _ => self.flash_done(format!("已运行「{}」", command.title)),
                }
            }
            Err(error) => self.notify(
                crate::app::NoticeKind::Error,
                format!("{}：{error}", command.plugin_name),
            ),
        }
        self.request_redraw();
    }

    /// 把内嵌 HTML 块的缩放、尺寸写回块前一行的尺寸注释（同 1.x 的 `<!--momark-frame …-->`）：
    /// 已有注释就替换，没有就插入，`meta` 全空时删掉注释。作为一次可撤销的编辑，光标不动。
    pub(in crate::app) fn apply_embed_meta(
        &mut self,
        key: u64,
        meta: momark_preview::markdown::embed::FrameMeta,
    ) {
        use momark_core::{Change, EditKind, Transaction};
        use momark_preview::markdown::embed;
        let done = |_: ()| {
            embed::set_dragging(key, None);
        };
        let Some(source) = embed::source(key) else {
            return done(());
        };
        let (_, html) = embed::FrameMeta::split(&source);
        let body = html.trim_end_matches(['\r', '\n']);
        let Some(doc) = self.editor.active_mut() else {
            return done(());
        };
        if doc.readonly_reason().is_some() || body.is_empty() {
            return done(());
        }
        let Some(rope) = doc.text().rope() else {
            return done(());
        };
        let text = rope.to_string();
        let Some(at) = text.find(body) else {
            return done(());
        };
        // 块前一行若是尺寸注释，一并替换。
        let line_start = text[..at].rfind('\n').map_or(0, |i| i + 1);
        let prev_start = text[..line_start.saturating_sub(1)]
            .rfind('\n')
            .map_or(0, |i| i + 1);
        let prev = &text[prev_start..line_start.saturating_sub(1).max(prev_start)];
        let (start, end) = if line_start > 0 && embed::is_frame_comment(prev) {
            (prev_start, line_start)
        } else {
            (line_start, line_start)
        };
        let inserted = if meta.is_empty() {
            String::new()
        } else {
            format!("{}\n", meta.to_comment())
        };
        if text[start..end] == inserted {
            return done(());
        }
        let (start, end) = (rope.byte_to_char(start), rope.byte_to_char(end));
        let removed = rope.slice(start..end).to_string();
        let delta = inserted.chars().count() as isize - (end - start) as isize;
        let shift = |pos: usize| {
            if pos >= end {
                pos.saturating_add_signed(delta)
            } else {
                pos
            }
        };
        let before = doc.selection;
        let after = momark_core::Selection {
            anchor: shift(before.anchor),
            head: shift(before.head),
        };
        doc.apply(Transaction::new(
            vec![Change {
                start,
                removed,
                inserted,
            }],
            before,
            after,
            EditKind::Other,
        ));
        done(());
        self.request_redraw();
    }

    fn apply_plugin_edits(&mut self, edits: &[momark_ext::protocol::TextEdit]) {
        use momark_core::{Change, EditKind, Lines, Transaction};
        let Some(doc) = self.editor.active_mut() else {
            return;
        };
        if let Some(reason) = doc.readonly_reason() {
            self.flash(reason);
            return;
        }
        let mut sorted: Vec<&momark_ext::protocol::TextEdit> = edits.iter().collect();
        sorted.sort_by_key(|e| std::cmp::Reverse(e.start_char));
        let end = doc.text().end_pos();
        let mut changes = Vec::new();
        let mut last_start = usize::MAX;
        for e in sorted {
            let (start, stop) = (
                e.start_char.min(end),
                e.end_char.min(end).max(e.start_char.min(end)),
            );
            if stop > last_start {
                continue; // 重叠的编辑丢弃
            }
            let Some(removed) = doc.text_range(start, stop) else {
                continue;
            };
            changes.push(Change {
                start,
                removed,
                inserted: e.text.clone(),
            });
            last_start = start;
        }
        if changes.is_empty() {
            return;
        }
        let before = doc.selection;
        let after = momark_core::Selection::point(
            changes
                .last()
                .map_or(0, |c| c.start + c.inserted.chars().count()),
        );
        doc.apply(Transaction::new(changes, before, after, EditKind::Other));
    }
}

impl App {
    /// 登记已启用、已授权的 wasm 代码块渲染器：排版遇到它们认领的语言时调用，渲染结果（SVG）
    /// 缓存在插件私有数据目录的 `fence-cache/` 下，按源码、深浅色与插件版本区分。
    pub(in crate::app) fn register_fence_renderers(&mut self) {
        // 测试里由用例自己调用 `register_fence_renderers_in`：登记表是全局的，别的用例启动应用时
        // 不能把它清掉。
        if cfg!(test) {
            return;
        }
        let Some(data_root) = momark_config::files::plugin_data_dir() else {
            return;
        };
        self.register_fence_renderers_in(data_root);
    }

    /// 同 [`Self::register_fence_renderers`]，缓存放在 `data_root`（测试用临时目录）。
    pub(in crate::app) fn register_fence_renderers_in(&mut self, data_root: std::path::PathBuf) {
        let mut claims: Vec<(
            String,
            String,
            std::path::PathBuf,
            momark_ext::manifest::Manifest,
        )> = Vec::new();
        if let Some(manager) = self.plugins.manager.as_ref() {
            for p in &self.plugins.infos {
                if !p.enabled || p.needs_grant || p.dir.is_none() {
                    continue;
                }
                let Ok((verified, dir)) = manager.runnable_plugin(&p.id) else {
                    continue;
                };
                for r in &verified.manifest.contributes.fence_renderers {
                    for lang in &r.langs {
                        let Ok(wasm) = WasmRuntime::resolve_wasm_path(
                            &verified.manifest,
                            &dir,
                            "fence.render",
                            Some(lang),
                        ) else {
                            continue;
                        };
                        claims.push((
                            lang.to_ascii_lowercase(),
                            p.version.clone(),
                            wasm,
                            verified.manifest.clone(),
                        ));
                    }
                }
            }
        }
        let langs: Vec<String> = claims.iter().map(|c| c.0.clone()).collect();
        if langs.is_empty() {
            momark_preview::markdown::fence_plugins::set(Vec::new(), None);
            self.force_markdown_reparse();
            return;
        }
        let runtime = Arc::new(WasmRuntime::with_services(Arc::new(
            LocalHostServices::new(&data_root),
        )));
        let renderer: momark_preview::markdown::fence_plugins::Renderer =
            Arc::new(move |lang: &str, source: &str, dark: bool| {
                use std::hash::{Hash, Hasher};
                let lang = lang.to_ascii_lowercase();
                let (_, version, wasm, manifest) = claims.iter().find(|c| c.0 == lang)?;
                let mut h = std::collections::hash_map::DefaultHasher::new();
                (&lang, source, dark, version).hash(&mut h);
                let dir = data_root.join(&manifest.id).join("fence-cache");
                let file = dir.join(format!("{:016x}.svg", h.finish()));
                if file.is_file() {
                    return Some(file);
                }
                let ctx = CallContext::from_manifest(manifest, serde_json::json!({}));
                let out = runtime
                    .invoke_fence_render(
                        wasm,
                        &ctx,
                        FenceRenderPayload {
                            lang: lang.clone(),
                            source: source.to_owned(),
                            dark,
                        },
                    )
                    .ok()?;
                if !out.result.format.eq_ignore_ascii_case("svg") || out.result.svg.is_empty() {
                    return None;
                }
                std::fs::create_dir_all(&dir).ok()?;
                std::fs::write(&file, out.result.svg.as_bytes()).ok()?;
                Some(file)
            });
        momark_preview::markdown::fence_plugins::set(langs, Some(renderer));
        self.force_markdown_reparse();
    }
}
