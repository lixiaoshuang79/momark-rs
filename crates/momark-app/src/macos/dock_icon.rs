//! macOS 旧系统（26 以前）的程序坞图标：冻结的 `AppIcon.icns` 是满幅不透明的方形图，
//! 由系统负责裁圆角；macOS 26 起系统会自动裁圆角并加留边与阴影，更早的系统按原样显示，
//! 程序坞里就是一个直角方块。
//!
//! 这里在旧系统上于运行时给应用图标换成按 macOS 大图标模板排好的版本：824/1024 见方的
//! 连续圆角底板，四周留边并加柔和阴影。冻结的图标资产不做任何改动；新系统继续交给系统处理。

use super::dialogs::{MenuIcon, icon_image};
use super::*;
use momark_preview::image::Pixels;

/// 冻结原图的 256 像素版本（与 `assets/AppIcon.icns` 中的 256 尺寸相同）。
const SOURCE_PNG: &[u8] = include_bytes!("../../assets/icon.png");

/// 画布边长（像素）：逻辑 128 pt 的 2 倍图。
const EDGE: u32 = 256;
/// 图标底板边长（像素）：按 macOS 大图标模板，1024 画布中底板 824 见方。
const TILE: u32 = 206;
/// 底板四周的留边（像素）。
const MARGIN: u32 = (EDGE - TILE) / 2;
/// 连续圆角的指数：超椭圆 `|x|^n + |y|^n = 1`，5 的弧度接近系统图标。
const CORNER: f64 = 5.0;
/// 阴影向下偏移（像素）。
const SHADOW_DY: f64 = 2.5;
/// 阴影模糊的标准差（像素）。
const SHADOW_SIGMA: f64 = 2.6;
/// 阴影最深处的黑度（0–1）。
const SHADOW_STRENGTH: f64 = 0.28;
/// 每个像素在每个方向上的抗锯齿采样数。
const SUBSAMPLES: u32 = 4;

/// 低于该主版本的系统不会为满幅图标自动裁圆角（macOS 26 起由系统统一处理）。
const AUTO_ROUNDED_SINCE: isize = 26;

/// 给应用图标套上圆角版本；只在主线程调用（事件循环建立之后、运行之前）。
///
/// 新系统上直接返回，什么都不做。旧系统换的是 `NSApplication.applicationIconImage`：程序坞、
/// `⌘Tab` 和强制退出窗口都读它。自动化测试可用 `MOMARK_LEGACY_DOCK_ICON=1` 在新系统上强制
/// 启用，便于核对效果。
pub fn install_legacy_dock_icon() {
    if !legacy_needed() {
        return;
    }
    let Some(icon) = rounded_icon_image() else {
        return;
    };
    // SAFETY: `sharedApplication` 和 `setApplicationIconImage:` 是 AppKit 的公开 API，只在主线程
    // 调用；`sharedApplication` 返回系统持有的单例，判空后把 `NSImage` 的引用传进去，AppKit
    // 持有它。`icon` 的 `NSImage` 由 [`icon_image`] 从像素拷贝而来，与来源位图无共享内存。
    unsafe {
        let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        if let Some(app) = app.as_ref() {
            let () = msg_send![app, setApplicationIconImage: &*icon];
        }
    }
}

/// 按系统主版本判断是否需要自行提供圆角图标；认不出版本时不替换，保持系统默认显示。
fn needs_rounded_icon(major: Option<isize>) -> bool {
    major.is_some_and(|major| major < AUTO_ROUNDED_SINCE)
}

fn legacy_needed() -> bool {
    if std::env::var_os("MOMARK_LEGACY_DOCK_ICON").is_some_and(|v| v == "1") {
        return true;
    }
    needs_rounded_icon(os_major_version())
}

/// 读取 `kern.osproductversion` 的主版本号（如 macOS 15.6 返回 15）；读取或解析失败时返回 `None`。
fn os_major_version() -> Option<isize> {
    let name = c"kern.osproductversion";
    // SAFETY: `sysctlbyname` 是 libc 的公开接口；两次调用分别查询所需长度和读入该长度的缓冲，
    // 缓冲由本次调用的局部变量持有，长度由其实际写入值更新。
    unsafe {
        let mut len: libc::size_t = 0;
        if libc::sysctlbyname(
            name.as_ptr(),
            std::ptr::null_mut(),
            &mut len,
            std::ptr::null_mut(),
            0,
        ) != 0
            || len == 0
        {
            return None;
        }
        let mut buf = vec![0u8; len];
        if libc::sysctlbyname(
            name.as_ptr(),
            buf.as_mut_ptr().cast(),
            &mut len,
            std::ptr::null_mut(),
            0,
        ) != 0
        {
            return None;
        }
        let text = std::str::from_utf8(&buf[..len]).ok()?;
        text.trim_end_matches('\0').split('.').next()?.parse().ok()
    }
}

/// 生成圆角图标：解码冻结原图，铺进底板按比例缩到 [`TILE`] 见方，再加圆角、留边和阴影。
fn rounded_icon_image() -> Option<Retained<AnyObject>> {
    let picture = momark_preview::image::load_bytes(SOURCE_PNG).ok()?;
    let art = picture.render(TILE, TILE);
    let image = legacy_dock_icon(&art);
    icon_image(&MenuIcon {
        image: &image,
        size: (EDGE as f32 / 2.0, EDGE as f32 / 2.0),
    })
}

/// 把 `TILE × TILE` 的满幅图案排进带圆角、留边和阴影的 `EDGE × EDGE` 画布，返回 `NSImage`
/// 位图表示用的预乘 alpha `0xAARRGGBB` 像素。
fn legacy_dock_icon(art: &Pixels) -> Image {
    assert_eq!((art.width, art.height), (TILE, TILE));
    let edge = EDGE as usize;
    let tile = TILE as usize;
    let half = f64::from(TILE) / 2.0;
    // 每个像素的底板覆盖度（0–1）：按 4×4 亚像素采样超椭圆内部比例，边缘因此带抗锯齿。
    let columns: Vec<[f64; SUBSAMPLES as usize]> = (0..edge)
        .map(|i| {
            std::array::from_fn(|s| {
                let offset =
                    i as f64 + (s as f64 + 0.5) / f64::from(SUBSAMPLES) - f64::from(EDGE) / 2.0;
                (offset.abs() / half).powf(CORNER)
            })
        })
        .collect();
    let mut coverage = vec![0f64; edge * edge];
    for y in 0..edge {
        for x in 0..edge {
            let mut inside = 0u32;
            for dy in columns[y] {
                for dx in columns[x] {
                    if dx + dy <= 1.0 {
                        inside += 1;
                    }
                }
            }
            coverage[y * edge + x] = f64::from(inside) / f64::from(SUBSAMPLES * SUBSAMPLES);
        }
    }
    let shadow = blur(&coverage, edge, SHADOW_SIGMA);
    let to8 = |v: f64| (v.clamp(0.0, 255.0) + 0.5) as u32;
    let mut pixels = vec![0u32; edge * edge];
    for y in 0..edge {
        for x in 0..edge {
            let c = coverage[y * edge + x];
            // 阴影是向下偏移并模糊的底板外轮廓；落在底板下面的部分被不透明的底板盖住。
            let s = shadow_at(&shadow, edge, x, y) * SHADOW_STRENGTH;
            let alpha = c + s * (1.0 - c);
            if alpha <= 0.0 {
                continue;
            }
            let mut rgb = [0f64; 3];
            if c > 0.0 {
                // 底板像素 (x, y) 对应图案中的 (x - MARGIN, y - MARGIN)。
                let ax = x.saturating_sub(MARGIN as usize).min(tile - 1);
                let ay = y.saturating_sub(MARGIN as usize).min(tile - 1);
                let at = (ay * tile + ax) * 4;
                for (channel, value) in rgb.iter_mut().zip(&art.rgba[at..at + 3]) {
                    *channel = f64::from(*value) * c;
                }
            }
            pixels[y * edge + x] =
                (to8(alpha * 255.0) << 24) | (to8(rgb[0]) << 16) | (to8(rgb[1]) << 8) | to8(rgb[2]);
        }
    }
    Image {
        pixels,
        width: EDGE,
        height: EDGE,
    }
}

/// 取阴影在像素 `(x, y)` 处的覆盖度：读取向下偏移 [`SHADOW_DY`] 像素处的模糊结果，小数部分线性插值。
fn shadow_at(blurred: &[f64], edge: usize, x: usize, y: usize) -> f64 {
    let sy = y as f64 - SHADOW_DY;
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
    let radius = (3.0 * sigma).ceil() as isize;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::macos::tests::method_encoding;

    fn sample_art() -> Pixels {
        momark_preview::image::load_bytes(SOURCE_PNG)
            .unwrap()
            .render(TILE, TILE)
    }

    fn alpha(icon: &Image, x: u32, y: u32) -> u32 {
        (icon.pixels[(y * EDGE + x) as usize] >> 24) & 0xff
    }

    #[test]
    fn rounded_icon_follows_the_macos_tile_template() {
        let art = sample_art();
        let icon = legacy_dock_icon(&art);
        assert_eq!((icon.width, icon.height), (EDGE, EDGE));
        // 四角与侧面留白完全透明；底板中心不透明，颜色取自原图。
        for (x, y) in [
            (0, 0),
            (EDGE - 1, 0),
            (0, EDGE - 1),
            (EDGE - 1, EDGE - 1),
            (2, EDGE / 2),
            (EDGE - 3, EDGE / 2),
        ] {
            assert_eq!(alpha(&icon, x, y), 0, "({x},{y})");
        }
        let center = icon.pixels[(EDGE / 2 * EDGE + EDGE / 2) as usize];
        assert_eq!(center >> 24, 255);
        let half = (TILE / 2) as usize;
        let src = &art.rgba[(half * TILE as usize + half) * 4..][..3];
        assert_eq!(
            [(center >> 16) & 0xff, (center >> 8) & 0xff, center & 0xff],
            [u32::from(src[0]), u32::from(src[1]), u32::from(src[2])]
        );
        // 底板上边中点不透明；圆角内侧的不透明像素在留边以内。
        assert_eq!(alpha(&icon, EDGE / 2, MARGIN), 255);
        assert!(alpha(&icon, MARGIN + 1, MARGIN + 1) < 20);
    }

    #[test]
    fn rounded_icon_edge_is_antialiased() {
        let art = sample_art();
        let icon = legacy_dock_icon(&art);
        // 左上圆角的弧线上应当有一批半透明像素（既有覆盖度又不是完全覆盖），不是硬阶梯。
        let partial = (MARGIN..MARGIN + 40)
            .flat_map(|y| (MARGIN..MARGIN + 40).map(move |x| (x, y)))
            .filter(|&(x, y)| (40..240).contains(&alpha(&icon, x, y)))
            .count();
        assert!(partial >= 10, "{partial}");
    }

    #[test]
    fn rounded_icon_has_a_shadow_below_the_tile() {
        let art = sample_art();
        let icon = legacy_dock_icon(&art);
        let below = alpha(&icon, EDGE / 2, MARGIN + TILE + 1);
        let above = alpha(&icon, EDGE / 2, MARGIN - 1);
        assert!(below > 15, "下方阴影 {below}");
        assert!(below > above + 20, "上方 {above}，下方 {below}");
    }

    #[test]
    fn only_systems_before_macos_26_need_the_runtime_icon() {
        for major in [13, 14, 15] {
            assert!(needs_rounded_icon(Some(major)), "macOS {major}");
        }
        for major in [26, 27] {
            assert!(!needs_rounded_icon(Some(major)), "macOS {major}");
        }
        assert!(!needs_rounded_icon(None));
        let major = os_major_version().expect("macOS 提供 kern.osproductversion");
        assert!(major >= 13, "{major}");
    }

    #[test]
    fn dock_icon_messages_match_appkit_signatures() {
        let encoding = method_encoding;
        assert_eq!(
            encoding(c"NSApplication", sel!(sharedApplication), false),
            "@@:"
        );
        assert_eq!(
            encoding(c"NSApplication", sel!(setApplicationIconImage:), true),
            "v@:@"
        );
    }
}
