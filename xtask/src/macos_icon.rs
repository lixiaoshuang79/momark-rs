//! macOS 应用包图标：冻结的 `assets/AppIcon.icns` 是满幅不透明的方形图，由 macOS 26 及之后的系统
//! 自动裁圆角并加阴影；macOS 13–15 的启动台、访达和程序坞按原样显示，会出现直角方块。
//!
//! 打包时从冻结原图生成一份派生图标放进应用包：图案缩进 824/1024 见方的连续圆角底板，四周留边
//! 并加柔和阴影（macOS 大图标模板）。macOS 26 及之后对这份图标按同一模板处理，显示与满幅原图
//! 一致；冻结的 `assets/AppIcon.icns` 本身不改动。

use std::fs::File;
use std::io::BufWriter;
use std::path::Path;
use std::process::Command;

use momark_preview::image::{Pixels, load_bytes, resize};

use crate::root;

/// 图标底板占画布的比例：按 macOS 大图标模板，1024 画布中底板 824 见方。
const TILE_RATIO: f64 = 824.0 / 1024.0;
/// 连续圆角的指数：超椭圆 `|x|^n + |y|^n = 1`，5 的弧度接近系统图标。
const CORNER: f64 = 5.0;
/// 阴影向下偏移（以 256 像素画布计）。
const SHADOW_DY: f64 = 2.5;
/// 阴影模糊的标准差（以 256 像素画布计）。
const SHADOW_SIGMA: f64 = 2.6;
/// 阴影最深处的黑度（0–1）。
const SHADOW_STRENGTH: f64 = 0.28;
/// 每个像素在每个方向上的抗锯齿采样数。
const SUBSAMPLES: u32 = 4;

/// `iconutil` 要求的图标尺寸：（文件名中的尺寸，倍率）。
const ICON_SIZES: [(u32, u32); 10] = [
    (16, 1),
    (16, 2),
    (32, 1),
    (32, 2),
    (128, 1),
    (128, 2),
    (256, 1),
    (256, 2),
    (512, 1),
    (512, 2),
];

/// 从冻结的 `assets/AppIcon.icns` 生成带圆角的派生图标，写成 `.icns` 到 `output`。
///
/// 冻结原图先用 `iconutil` 取出 1024 像素的图案；各尺寸直接从图案绘制，不从上一级缩图放大。
///
/// # Errors
///
/// 读不到冻结图标、`iconutil` 失败、PNG 编解码失败或写入失败时返回原因。
pub(crate) fn app_icon(output: &Path) -> Result<(), String> {
    let source = root().join("assets/AppIcon.icns");
    let work = std::env::temp_dir().join(format!("momark-macos-icon-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let result = (|| {
        let source_set = work.join("source.iconset");
        iconutil("iconset", &source, &source_set)?;
        let master =
            std::fs::read(source_set.join("icon_512x512@2x.png")).map_err(|e| e.to_string())?;
        let master = load_bytes(&master)?.render(1024, 1024);
        let iconset = work.join("momark.iconset");
        std::fs::create_dir_all(&iconset).map_err(|e| e.to_string())?;
        for (size, scale) in ICON_SIZES {
            let name = match scale {
                1 => format!("icon_{size}x{size}.png"),
                _ => format!("icon_{size}x{size}@{scale}x.png"),
            };
            write_png(&iconset.join(name), &rounded_icon(&master, size * scale))?;
        }
        if let Some(parent) = output.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let _ = std::fs::remove_file(output);
        iconutil("icns", &iconset, output)
    })();
    let _ = std::fs::remove_dir_all(&work);
    result
}

/// 运行 `iconutil -c <format> <input> -o <output>`。
fn iconutil(format: &str, input: &Path, output: &Path) -> Result<(), String> {
    let status = Command::new("iconutil")
        .args(["-c", format])
        .arg(input)
        .arg("-o")
        .arg(output)
        .status()
        .map_err(|e| format!("运行 iconutil 失败：{e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("iconutil -c {format} 失败：{status}"))
    }
}

/// 把 `1024 × 1024` 的满幅图案排进边长 `edge` 的圆角图标：按比例缩到底板后套上连续圆角，四周
/// 留边，并在底板下方加柔和阴影。返回非预乘 RGBA8 像素。
pub(crate) fn rounded_icon(master: &Pixels, edge: u32) -> Pixels {
    let margin = ((f64::from(edge) * (1.0 - TILE_RATIO) / 2.0).round() as u32).min(edge / 4);
    let tile = edge - 2 * margin;
    let art = resize(master, tile, tile);
    let n = edge as usize;
    let tile_px = tile as usize;
    let half = f64::from(tile) / 2.0;
    // 每个像素的底板覆盖度（0–1）：按 4×4 亚像素采样超椭圆内部比例，边缘因此带抗锯齿。
    let columns: Vec<[f64; SUBSAMPLES as usize]> = (0..n)
        .map(|i| {
            std::array::from_fn(|s| {
                let offset =
                    i as f64 + (s as f64 + 0.5) / f64::from(SUBSAMPLES) - f64::from(edge) / 2.0;
                (offset.abs() / half).powf(CORNER)
            })
        })
        .collect();
    let mut coverage = vec![0f64; n * n];
    for y in 0..n {
        for x in 0..n {
            let mut inside = 0u32;
            for dy in columns[y] {
                for dx in columns[x] {
                    if dx + dy <= 1.0 {
                        inside += 1;
                    }
                }
            }
            coverage[y * n + x] = f64::from(inside) / f64::from(SUBSAMPLES * SUBSAMPLES);
        }
    }
    // 阴影与底板按画布大小等比缩放，各尺寸的比例与模板一致。
    let scale = f64::from(edge) / 256.0;
    let shadow = blur(&coverage, n, SHADOW_SIGMA * scale);
    let dy = SHADOW_DY * scale;
    let to8 = |v: f64| (v.clamp(0.0, 255.0) + 0.5) as u8;
    let mut rgba = vec![0u8; n * n * 4];
    for y in 0..n {
        for x in 0..n {
            let c = coverage[y * n + x];
            // 阴影是向下偏移并模糊的底板外轮廓；落在底板下面的部分被不透明的底板盖住。
            let s = shadow_at(&shadow, n, x, y, dy) * SHADOW_STRENGTH;
            let alpha = c + s * (1.0 - c);
            if alpha <= 0.0 {
                continue;
            }
            let out = (y * n + x) * 4;
            if c > 0.0 {
                // 底板像素 (x, y) 对应图案中的 (x - margin, y - margin)。
                let ax = x.saturating_sub(margin as usize).min(tile_px - 1);
                let ay = y.saturating_sub(margin as usize).min(tile_px - 1);
                let at = (ay * tile_px + ax) * 4;
                for (channel, value) in art.rgba[at..at + 3].iter().enumerate() {
                    rgba[out + channel] = to8(f64::from(*value) * c / alpha);
                }
            }
            rgba[out + 3] = to8(alpha * 255.0);
        }
    }
    Pixels {
        width: edge,
        height: edge,
        rgba,
    }
}

/// 取阴影在像素 `(x, y)` 处的覆盖度：读取向下偏移 `dy` 像素处的模糊结果，小数部分线性插值。
fn shadow_at(blurred: &[f64], edge: usize, x: usize, y: usize, dy: f64) -> f64 {
    let sy = y as f64 - dy;
    if sy < 0.0 {
        return 0.0;
    }
    let row = sy.floor() as usize;
    let frac = sy - row as f64;
    let at = |row: usize| blurred[row.min(edge - 1) * edge + x];
    at(row) * (1.0 - frac) + at(row + 1) * frac
}

/// 对边长 `edge` 的方阵做标准差 `sigma` 的高斯模糊，返回同尺寸的结果；越界按 0 处理。
fn blur(src: &[f64], edge: usize, sigma: f64) -> Vec<f64> {
    let radius = (3.0 * sigma).ceil().max(1.0) as isize;
    let raw: Vec<f64> = (-radius..=radius)
        .map(|i| (-(i * i) as f64 / (2.0 * sigma * sigma)).exp())
        .collect();
    let total: f64 = raw.iter().sum();
    let kernel: Vec<f64> = raw.into_iter().map(|w| w / total).collect();
    let pass = |from: &[f64], horizontal: bool| -> Vec<f64> {
        let mut to = vec![0f64; from.len()];
        for y in 0..edge {
            for x in 0..edge {
                let mut sum = 0.0;
                for (k, &w) in kernel.iter().enumerate() {
                    let d = k as isize - radius;
                    let (nx, ny) = if horizontal {
                        (x as isize + d, y as isize)
                    } else {
                        (x as isize, y as isize + d)
                    };
                    if nx >= 0 && nx < edge as isize && ny >= 0 && ny < edge as isize {
                        sum += from[ny as usize * edge + nx as usize] * w;
                    }
                }
                to[y * edge + x] = sum;
            }
        }
        to
    };
    let horizontal = pass(src, true);
    pass(&horizontal, false)
}

/// 把 RGBA 像素（未预乘）写成 PNG。
fn write_png(path: &Path, pixels: &Pixels) -> Result<(), String> {
    let file = File::create(path).map_err(|e| format!("{}：{e}", path.display()))?;
    let mut encoder = png::Encoder::new(BufWriter::new(file), pixels.width, pixels.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .and_then(|mut writer| writer.write_image_data(&pixels.rgba))
        .map_err(|e| format!("{}：{e}", path.display()))
}

#[cfg(test)]
mod tests;
