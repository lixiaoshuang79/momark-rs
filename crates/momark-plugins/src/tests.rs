use std::fs;
use std::path::{Path, PathBuf};

use crate::index::{Index, IndexEntry, newer};
use crate::manager::{Builtin, Manager};
use crate::package::{pack_dir, safe_relative, unpack};
use crate::signature::{Verification, generate_keypair, sign_dir, verify_dir_with};
use crate::state::{AutoUpdate, Source};

fn tmp(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("momark-plugins-test-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// 写一个插件目录。`l1` 为真时声明 webview 权限和一个 wasm 块渲染器。
fn make_plugin(parent: &Path, id: &str, version: &str, l1: bool, network: bool) -> PathBuf {
    let dir = parent.join(id);
    fs::create_dir_all(dir.join("snippets")).unwrap();
    let mut toml = format!(
        r#"schema_version = 1
id = "{id}"
name = "测试插件"
version = "{version}"
author = "tester"
description = "用于测试"

[contributes]
snippets = "snippets/snippets.toml"
"#
    );
    if l1 {
        toml.push_str(
            r#"
[[contributes.block_renderers]]
id = "html"
kind = "html"
title = "HTML"
runner = { kind = "wasm", program = "plugin.wasm" }
"#,
        );
        let net = if network {
            r#"network = ["https://example.com"]"#
        } else {
            ""
        };
        toml.push_str(&format!("\n[permissions]\nwebview = true\n{net}\n"));
        fs::write(dir.join("plugin.wasm"), b"\0asm\x01\0\0\0").unwrap();
    }
    fs::write(dir.join("momark-plugin.toml"), toml).unwrap();
    fs::write(
        dir.join("snippets/snippets.toml"),
        "[[snippets]]\nid = \"hi\"\ntitle = \"问候\"\nbody = \"你好\"\n",
    )
    .unwrap();
    dir
}

fn keys(public: &str) -> Vec<(String, String)> {
    vec![("test-key".to_owned(), public.to_owned())]
}

#[test]
fn sign_and_verify_detects_tampering() {
    let root = tmp("sign");
    let dir = make_plugin(&root, "momark.sample", "1.0.0", false, false);
    let (secret, public) = generate_keypair().unwrap();
    let keyring = [("test-key", public.as_str())];
    assert_eq!(verify_dir_with(&dir, &keyring), Verification::Unsigned);
    sign_dir(&dir, "test-key", &secret).unwrap();
    assert!(verify_dir_with(&dir, &keyring).is_official());
    // 改动任意文件，签名失效。
    fs::write(
        dir.join("snippets/snippets.toml"),
        "[[snippets]]\nid = \"x\"\ntitle = \"x\"\nbody = \"被改了\"\n",
    )
    .unwrap();
    assert!(matches!(
        verify_dir_with(&dir, &keyring),
        Verification::Invalid(_)
    ));
    // 别的密钥签的：不是官方。
    let (other_secret, _) = generate_keypair().unwrap();
    sign_dir(&dir, "someone", &other_secret).unwrap();
    assert!(matches!(
        verify_dir_with(&dir, &keyring),
        Verification::ThirdPartySigned { .. }
    ));
}

#[test]
fn package_roundtrip_and_path_safety() {
    let root = tmp("pack");
    let dir = make_plugin(&root, "alice.sample", "1.0.0", true, false);
    let bytes = pack_dir(&dir).unwrap();
    let out = root.join("out");
    unpack(&bytes, &out).unwrap();
    assert_eq!(
        fs::read(out.join("snippets/snippets.toml")).unwrap(),
        fs::read(dir.join("snippets/snippets.toml")).unwrap()
    );
    for bad in ["../evil", "/etc/passwd", "a/../../b", "a\\b", ""] {
        assert!(safe_relative(bad).is_err(), "{bad}");
    }
    let evil = crate::package::build(&[("../escape.txt", b"x")], false);
    assert!(unpack(&evil, &root.join("evil")).is_err());
    assert!(!root.join("escape.txt").exists());
}

#[test]
fn install_upgrade_rollback_uninstall() {
    let root = tmp("lifecycle");
    let src = root.join("src");
    let mut m = Manager::open(root.join("plugins"), root.join("data"), &[]);
    let v1 = make_plugin(&src, "alice.sample", "1.0.0", false, false);
    let report = m.install_dir(&v1, false).unwrap();
    assert_eq!(report.version, "1.0.0");
    assert_eq!(report.verification, Verification::Unsigned);
    let info = m.get("alice.sample").unwrap();
    assert!(info.enabled, "L0 插件装上即启用");
    assert!(!info.official);

    fs::remove_dir_all(&src).unwrap();
    let v2 = make_plugin(&src, "alice.sample", "1.1.0", false, false);
    let report = m.install_dir(&v2, false).unwrap();
    assert_eq!(report.upgraded_from.as_deref(), Some("1.0.0"));
    assert_eq!(
        m.get("alice.sample").unwrap().previous.as_deref(),
        Some("1.0.0")
    );

    assert_eq!(m.rollback("alice.sample").unwrap(), "1.0.0");
    assert_eq!(m.get("alice.sample").unwrap().version, "1.0.0");
    assert!(
        m.state.plugins["alice.sample"].pinned,
        "回退后锁定版本，避免被自动更新再升回去"
    );

    // 数据目录：保留与清理。
    fs::write(m.data_dir("alice.sample").join("x"), "1").unwrap();
    m.uninstall("alice.sample", true).unwrap();
    assert!(root.join("data/alice.sample/x").exists());
    assert!(m.get("alice.sample").is_none());

    // 状态落盘后可重新打开。
    let reopened = Manager::open(root.join("plugins"), root.join("data"), &[]);
    assert!(reopened.state.plugins.is_empty());
}

#[test]
fn official_namespace_requires_official_signature() {
    let root = tmp("namespace");
    let (secret, public) = generate_keypair().unwrap();
    let mut m =
        Manager::open(root.join("plugins"), root.join("data"), &[]).with_keys(keys(&public));
    let dir = make_plugin(&root.join("src"), "momark.fake", "1.0.0", false, false);
    let err = m.install_dir(&dir, false).unwrap_err();
    assert!(err.contains("命名空间"), "{err}");
    sign_dir(&dir, "test-key", &secret).unwrap();
    let report = m.install_dir(&dir, false).unwrap();
    assert!(report.verification.is_official());
    assert!(m.get("momark.fake").unwrap().official);
}

#[test]
fn l1_requires_grant_and_regrant_when_permissions_expand() {
    let root = tmp("grant");
    let mut m = Manager::open(root.join("plugins"), root.join("data"), &[]);
    let src = root.join("src");
    let dir = make_plugin(&src, "alice.embed", "1.0.0", true, false);
    let report = m.install_dir(&dir, false).unwrap();
    assert!(report.needs_grant);
    assert!(!m.get("alice.embed").unwrap().enabled);
    assert!(m.set_enabled("alice.embed", true).is_err());
    m.grant("alice.embed").unwrap();
    assert!(m.get("alice.embed").unwrap().enabled);

    // 同样权限的新版本：保持启用。
    fs::remove_dir_all(&src).unwrap();
    let dir = make_plugin(&src, "alice.embed", "1.0.1", true, false);
    assert!(!m.install_dir(&dir, false).unwrap().needs_grant);
    assert!(m.get("alice.embed").unwrap().enabled);

    // 权限扩大（新增网络）：暂停，等用户重新授权。
    fs::remove_dir_all(&src).unwrap();
    let dir = make_plugin(&src, "alice.embed", "1.1.0", true, true);
    assert!(m.install_dir(&dir, false).unwrap().needs_grant);
    let info = m.get("alice.embed").unwrap();
    assert!(!info.enabled && info.needs_grant);
}

#[test]
fn builtins_are_listed_toggleable_and_not_uninstallable() {
    const MANIFEST: &str = r#"schema_version = 1
id = "momark.html-embed"
name = "内嵌 HTML"
version = "1.0.0"
author = "墨记"
description = "在文档里运行 HTML"

[[contributes.block_renderers]]
id = "html"
kind = "html"
title = "HTML"
runner = { kind = "builtin", program = "html-embed" }

[permissions]
webview = true
"#;
    let builtins = [Builtin {
        id: "momark.html-embed",
        manifest: MANIFEST,
        default_enabled: true,
    }];
    let root = tmp("builtin");
    let mut m = Manager::open(root.join("plugins"), root.join("data"), &builtins);
    let info = m.get("momark.html-embed").unwrap();
    assert!(info.official && info.enabled && !info.needs_grant);
    assert!(matches!(info.source, Source::Builtin));
    m.set_enabled("momark.html-embed", false).unwrap();
    assert!(!m.get("momark.html-embed").unwrap().enabled);
    assert!(m.uninstall("momark.html-embed", true).is_err());
    // 外部包不能冒用内置插件 id，也不能使用 builtin 执行器。
    let src = root.join("src");
    let dir = src.join("alice.trick");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("momark-plugin.toml"),
        MANIFEST.replace("momark.html-embed", "alice.trick"),
    )
    .unwrap();
    assert!(m.install_dir(&dir, false).unwrap_err().contains("builtin"));
}

#[test]
fn update_policy_and_version_order() {
    assert!(newer("1.2.0", "1.1.9"));
    assert!(newer("1.0.0", "1.0.0-beta"));
    assert!(!newer("1.0.0-beta", "1.0.0"));
    assert!(!newer("1.0.0", "1.0.0"));
    assert!(newer("2.0", "1.99.99"));

    let root = tmp("updates");
    let (secret, public) = generate_keypair().unwrap();
    let mut m =
        Manager::open(root.join("plugins"), root.join("data"), &[]).with_keys(keys(&public));
    let official = make_plugin(&root.join("a"), "momark.extra", "1.0.0", false, false);
    sign_dir(&official, "test-key", &secret).unwrap();
    m.install_dir(&official, false).unwrap();
    let third = make_plugin(&root.join("b"), "bob.tool", "1.0.0", false, false);
    m.install_dir(&third, false).unwrap();
    let entry = |id: &str| IndexEntry {
        id: id.to_owned(),
        name: id.to_owned(),
        description: String::new(),
        version: "1.1.0".to_owned(),
        url: "file:///nonexistent".to_owned(),
        sha256: String::new(),
        official: false,
        min_momark_version: None,
        changelog: None,
    };
    let index = Index {
        schema_version: 1,
        name: "t".into(),
        plugins: vec![entry("momark.extra"), entry("bob.tool")],
    };
    let mut ups = m.updates(&index);
    ups.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(ups.len(), 2);
    assert_eq!(
        (ups[0].0.as_str(), ups[0].2),
        ("bob.tool", false),
        "第三方默认不自动更新"
    );
    assert_eq!(
        (ups[1].0.as_str(), ups[1].2),
        ("momark.extra", true),
        "官方默认自动更新"
    );
    m.state.plugins.get_mut("bob.tool").unwrap().auto_update = AutoUpdate::On;
    assert!(m.updates(&index).iter().any(|u| u.0 == "bob.tool" && u.2));
}

#[test]
fn install_from_index_checks_digest() {
    let root = tmp("index");
    let dir = make_plugin(&root.join("src"), "alice.sample", "2.0.0", false, false);
    let pkg = root.join("alice.sample-2.0.0.mmplugin");
    fs::write(&pkg, pack_dir(&dir).unwrap()).unwrap();
    let mut entry = IndexEntry {
        id: "alice.sample".into(),
        name: "s".into(),
        description: String::new(),
        version: "2.0.0".into(),
        url: format!("file://{}", pkg.display()),
        sha256: "00".repeat(32),
        official: false,
        min_momark_version: None,
        changelog: None,
    };
    let mut m = Manager::open(root.join("plugins"), root.join("data"), &[]);
    assert!(
        m.install_from_index(&entry, "file://index.json")
            .unwrap_err()
            .contains("摘要")
    );
    entry.sha256 = momark_ext::permissions::sha256_hex(&fs::read(&pkg).unwrap());
    assert_eq!(
        m.install_from_index(&entry, "file://index.json")
            .unwrap()
            .version,
        "2.0.0"
    );
}

#[test]
fn official_key_is_embedded() {
    let key = &crate::signature::OFFICIAL_KEYS[0];
    assert_eq!(key.public_hex.len(), 64);
    assert!(key.public_hex.bytes().all(|b| b.is_ascii_hexdigit()));
}

#[test]
fn packages_are_standard_zips() {
    // 系统 unzip 能校验 CRC 并解开，说明包是标准 zip。
    if std::process::Command::new("unzip")
        .arg("-v")
        .output()
        .is_err()
    {
        return;
    }
    let root = tmp("stdzip");
    let dir = make_plugin(&root, "alice.sample", "1.0.0", true, false);
    let pkg = root.join("p.mmplugin");
    fs::write(&pkg, pack_dir(&dir).unwrap()).unwrap();
    let ok = std::process::Command::new("unzip")
        .arg("-tq")
        .arg(&pkg)
        .output()
        .unwrap();
    assert!(
        ok.status.success(),
        "{}",
        String::from_utf8_lossy(&ok.stdout)
    );
}

#[test]
fn cli_round_trip() {
    let root = tmp("cli");
    let src = make_plugin(&root.join("src"), "acme.cli", "1.0.0", true, false);
    let builtins = [Builtin {
        id: "momark.browser",
        manifest: include_str!("../../momark-app/src/plugins/browser.toml"),
        default_enabled: true,
    }];
    let mut m = Manager::open(root.join("plugins"), root.join("data"), &builtins);
    let run = |m: &mut Manager, args: &[&str]| {
        crate::cli::execute(m, &args.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    };

    let out = run(&mut m, &["install", src.to_str().unwrap()]).unwrap();
    assert!(out.contains("已安装 acme.cli 1.0.0"), "{out}");
    assert!(
        out.contains("grant acme.cli"),
        "高风险插件安装后提示授权：{out}"
    );
    assert!(
        run(&mut m, &["enable", "acme.cli"]).is_err(),
        "未授权不能启用"
    );
    let info = run(&mut m, &["info", "acme.cli"]).unwrap();
    assert!(
        info.contains("系统网页视图") && info.contains("第三方"),
        "{info}"
    );
    run(&mut m, &["grant", "acme.cli"]).unwrap();
    let list = run(&mut m, &["list"]).unwrap();
    assert!(
        list.lines()
            .any(|l| l.starts_with("acme.cli") && l.contains("已启用")),
        "{list}"
    );
    assert!(
        list.lines()
            .any(|l| l.starts_with("momark.browser") && l.contains("官方") && l.contains("内置")),
        "{list}"
    );
    run(&mut m, &["disable", "acme.cli"]).unwrap();
    assert!(
        run(&mut m, &["uninstall", "momark.browser"]).is_err(),
        "内置插件不能卸载"
    );
    run(&mut m, &["uninstall", "acme.cli"]).unwrap();
    assert!(m.get("acme.cli").is_none());

    let pkg = root.join("out.mmplugin");
    run(
        &mut m,
        &["pack", src.to_str().unwrap(), pkg.to_str().unwrap()],
    )
    .unwrap();
    let out = run(&mut m, &["install", pkg.to_str().unwrap()]).unwrap();
    assert!(out.contains("已安装 acme.cli"), "{out}");
    assert!(run(&mut m, &["frobnicate"]).is_err());
}
