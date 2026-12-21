//! 端到端测试：真实 Rust Wasm 插件模板（`examples/plugin-template`）编译 → 打包 → 安装
//! → 未授权拒绝 → 授权 → `momark plugin run` 沙箱执行（命令、私有存储、SVG 围栏渲染）
//! → 开发模式 `dev` 与 `init` 脚手架 → 卸载保留数据。

use momark_plugins::{Manager, cli};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

static SEQ: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> Self {
        let id = SEQ.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("momark-e2e-{tag}-{}-{id}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates/")
        .parent()
        .expect("repo root")
        .to_path_buf()
}

/// 获取（或按需编译）`examples/plugin-template` 的真实 `.wasm` 产物。
fn compiled_template_wasm() -> PathBuf {
    let tpl_dir = repo_root().join("examples/plugin-template");
    let wasm = tpl_dir.join("target/wasm32-unknown-unknown/release/momark_plugin_template.wasm");
    if !wasm.is_file() {
        let status = Command::new("cargo")
            .args([
                "build",
                "--release",
                "--target",
                "wasm32-unknown-unknown",
                "--manifest-path",
            ])
            .arg(tpl_dir.join("Cargo.toml"))
            .status()
            .expect("invoke cargo build for wasm32 template");
        assert!(
            status.success(),
            "building plugin-template for wasm32 failed"
        );
    }
    assert!(wasm.is_file(), "expected wasm output at {}", wasm.display());
    wasm
}

fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn cli_init_generates_valid_scaffold_and_rejects_official_namespace() {
    let dir = TempDir::new("init");
    let mut manager = Manager::open(dir.path.join("plugins"), dir.path.join("data"), &[]);

    let err = cli::execute(
        &mut manager,
        &args(&[
            "init",
            &dir.path.join("bad").to_string_lossy(),
            "--id",
            "momark.fake",
        ]),
    )
    .expect_err("momark.* must be rejected");
    assert!(err.contains("保留"));

    let out_dir = dir.path.join("demo.starter");
    let msg = cli::execute(
        &mut manager,
        &args(&["init", &out_dir.to_string_lossy(), "--name", "起步示例"]),
    )
    .expect("init succeeds");
    assert!(msg.contains("已生成插件模板"));
    assert!(out_dir.join("momark-plugin.toml").is_file());
    assert!(out_dir.join("Cargo.toml").is_file());
    assert!(out_dir.join("src/lib.rs").is_file());

    let manifest_text = fs::read_to_string(out_dir.join("momark-plugin.toml")).expect("read");
    let manifest = momark_ext::parse_manifest(&manifest_text).expect("valid manifest");
    assert_eq!(manifest.id, "demo.starter");
    assert!(momark_ext::validate_manifest(&manifest).passed());
}

#[test]
fn real_rust_wasm_plugin_pack_install_grant_run_and_keep_data() {
    let wasm_src = compiled_template_wasm();
    let tpl_manifest = repo_root().join("examples/plugin-template/momark-plugin.toml");

    let work = TempDir::new("real-wasm");
    let pkg_dir = work.path.join("example.hello-wasm");
    fs::create_dir_all(&pkg_dir).expect("mkdir");
    fs::copy(&tpl_manifest, pkg_dir.join("momark-plugin.toml")).expect("copy manifest");
    fs::copy(&wasm_src, pkg_dir.join("plugin.wasm")).expect("copy wasm");

    let mmplugin = work.path.join("example.hello-wasm.mmplugin");
    let mut manager = Manager::open(work.path.join("plugins"), work.path.join("data"), &[]);

    // 1. 打包 .mmplugin
    let pack_out = cli::execute(
        &mut manager,
        &args(&[
            "pack",
            &pkg_dir.to_string_lossy(),
            &mmplugin.to_string_lossy(),
        ]),
    )
    .expect("pack succeeds");
    assert!(pack_out.contains("已打包"));
    assert!(mmplugin.is_file());

    // 2. 从 .mmplugin 安装（第三方 L1 必须待授权）
    let install_out = cli::execute(
        &mut manager,
        &args(&["install", &mmplugin.to_string_lossy()]),
    )
    .expect("install succeeds");
    assert!(install_out.contains("example.hello-wasm"));
    assert!(install_out.contains("授权"));

    // 3. 未授权前禁止运行
    let denied = cli::execute(
        &mut manager,
        &args(&[
            "run",
            "example.hello-wasm",
            "command.run",
            r#"{"command_id":"word-stats","text":"你好 墨记"}"#,
        ]),
    )
    .expect_err("must require grant");
    assert!(denied.contains("尚未完成权限授权"));

    // 4. 授权后运行 word-stats 两次：验证日志、配置覆盖与私有存储计数持久化 1 -> 2
    cli::execute(&mut manager, &args(&["grant", "example.hello-wasm"])).expect("grant");

    let run1 = cli::execute(
        &mut manager,
        &args(&[
            "run",
            "example.hello-wasm",
            "command.run",
            r#"{"command_id":"word-stats","text":"你好 墨记\n第二行"}"#,
            "--config",
            r#"{"prefix":"字数"}"#,
        ]),
    )
    .expect("run 1");
    assert!(run1.contains("字数：7 字 / 2 行（累计运行 1 次）"));
    assert!(run1.contains("[Info]"));

    let run2 = cli::execute(
        &mut manager,
        &args(&[
            "run",
            "example.hello-wasm",
            "command.run",
            r#"{"command_id":"word-stats","text":"abc"}"#,
        ]),
    )
    .expect("run 2");
    assert!(run2.contains("统计：3 字 / 1 行（累计运行 2 次）"));

    // 5. 运行写文档命令 insert-frontmatter：验证 TextEdit 返回
    let edit_run = cli::execute(
        &mut manager,
        &args(&[
            "run",
            "example.hello-wasm",
            "command.run",
            r##"{"command_id":"insert-frontmatter","text":"# 标题"}"##,
            "--item",
            "insert-frontmatter",
        ]),
    )
    .expect("insert-frontmatter");
    assert!(edit_run.contains("title: 未命名"));
    assert!(edit_run.contains("已插入 YAML 属性头"));

    // 6. 运行 fence.render：验证 badge SVG 输出与 XML 转义
    let fence_run = cli::execute(
        &mut manager,
        &args(&[
            "run",
            "example.hello-wasm",
            "fence.render",
            r#"{"lang":"badge","source":"Rust < Wasm | 沙箱 & 隔离","dark":true}"#,
            "--item",
            "badge",
        ]),
    )
    .expect("fence.render");
    assert!(fence_run.contains(r#""format": "svg""#));
    assert!(fence_run.contains("Rust &lt; Wasm"));
    assert!(fence_run.contains("沙箱 &amp; 隔离"));

    // 7. 卸载并保留数据：确认私有存储文件 run_count 仍在
    cli::execute(
        &mut manager,
        &args(&["uninstall", "example.hello-wasm", "--keep-data"]),
    )
    .expect("uninstall keep data");
    assert_eq!(
        fs::read_to_string(work.path.join("data/example.hello-wasm/kv/run_count")).expect("kept"),
        "2"
    );

    // 8. 开发模式 `momark plugin dev <目录>` 挂载
    let dev_out =
        cli::execute(&mut manager, &args(&["dev", &pkg_dir.to_string_lossy()])).expect("dev mount");
    assert!(dev_out.contains("热重载"));
}
