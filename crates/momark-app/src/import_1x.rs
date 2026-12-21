//! `momark import-1x`：把墨记 1.x 的偏好（`preferences.json`）迁到原生版的 `config.json`。
//!
//! 默认只预览：列出会迁移的项与无法迁移的项，不写文件；加 `--apply` 才写入。只填充原生版还没
//! 设置的项，加 `--overwrite` 时用 1.x 的值覆盖已有设置。1.x 的文件只读，永不修改。
//! 首次启动（还没有原生版的 `config.json`）时自动导入一次，见 [`first_launch`]。
#![allow(
    clippy::disallowed_methods,
    reason = "1.x 偏好与原生版配置都在本机，不经远端后端"
)]

use std::path::PathBuf;

use momark_migrate::{MigrateOptions, plan_default_legacy, plan_from_file};
use momark_config::Config;

/// 执行命令，返回退出码。
pub fn run(args: &[String]) -> i32 {
    let apply = args.iter().any(|a| a == "--apply");
    let overwrite = args.iter().any(|a| a == "--overwrite");
    let from = args
        .iter()
        .position(|a| a == "--from")
        .and_then(|i| args.get(i + 1))
        .map(PathBuf::from);
    if args.iter().any(|a| a == "-h" || a == "--help") {
        println!(
            "用法：momark import-1x [--apply] [--overwrite] [--from <preferences.json>]\n\n  默认只预览；--apply 写入 config.json；--overwrite 覆盖原生版已有的设置。"
        );
        return 0;
    }
    let Some(target) = momark_config::config_path() else {
        eprintln!("momark import-1x：无法确定配置目录");
        return 1;
    };
    let (base, _) = Config::load_from(&target);
    let options = MigrateOptions {
        overwrite_existing: overwrite,
        ..MigrateOptions::default()
    };
    let plan = match &from {
        Some(path) => plan_from_file(path, &base, &options),
        None => plan_default_legacy(&base, &options),
    };
    let plan = match plan {
        Ok(plan) => plan,
        Err(error) => {
            eprintln!("momark import-1x：{error}");
            return 1;
        }
    };
    if let Some(source) = &plan.source_path {
        println!("来源：{}", source.display());
    }
    println!("目标：{}", target.display());
    println!();
    println!("会迁移 {} 项：", plan.write_count());
    for item in plan.mapped.iter().filter(|i| i.will_write) {
        println!(
            "  {} → {}：{}",
            item.source_keys.join(" + "),
            item.target_key,
            item.target_summary
        );
    }
    let kept: Vec<_> = plan.mapped.iter().filter(|i| !i.will_write).collect();
    if !kept.is_empty() {
        println!(
            "\n保留原生版已有设置 {} 项（加 --overwrite 覆盖）：",
            kept.len()
        );
        for item in kept {
            println!("  {}", item.target_key);
        }
    }
    if !plan.unmapped.is_empty() {
        println!("\n无法迁移 {} 项：", plan.unmapped.len());
        for item in &plan.unmapped {
            println!("  {}：{}", item.source_key, item.detail);
        }
    }
    if !apply {
        println!("\n以上为预览，未写入。加 --apply 写入。");
        return 0;
    }
    if !plan.has_changes(&base) {
        println!("\n没有需要写入的变化。");
        return 0;
    }
    match plan.apply_to(&target, &base) {
        Ok(_) => {
            println!("\n已写入 {}", target.display());
            0
        }
        Err(error) => {
            eprintln!("momark import-1x：{error}");
            1
        }
    }
}

/// 首次启动自动导入：原生版还没有 `config.json`、且本机有 1.x 的偏好时，静默写入可迁移的项。
/// 之后不再自动导入（`config.json` 已存在）；想重新导入用 `momark import-1x --apply`。
pub fn first_launch() {
    let Some(target) = momark_config::config_path() else {
        return;
    };
    if target.exists() {
        return;
    }
    let base = Config::default();
    let Ok(plan) = plan_default_legacy(&base, &MigrateOptions::default()) else {
        return;
    };
    if plan.has_changes(&base) && plan.apply_to(&target, &base).is_ok() {
        eprintln!(
            "momark: 已沿用墨记 1.x 的 {} 项偏好设置",
            plan.write_count()
        );
    }
}
