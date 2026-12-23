//! `macos_icon` 的测试：生成的应用包图标带圆角、留边和阴影，图案仍取自冻结原图。

use super::*;

/// 构造 1024×1024 的纯色满幅图案。
fn solid_master(rgb: [u8; 3]) -> Pixels {
    let mut rgba = Vec::with_capacity(1024 * 1024 * 4);
    for _ in 0..1024 * 1024 {
        rgba.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
    }
    Pixels {
        width: 1024,
        height: 1024,
        rgba,
    }
}

fn alpha_at(icon: &Pixels, x: u32, y: u32) -> u8 {
    icon.rgba[((y * icon.width + x) * 4 + 3) as usize]
}

#[test]
fn rounded_icon_follows_the_macos_tile_template() {
    let master = solid_master([250, 240, 220]);
    let icon = rounded_icon(&master, 256);
    assert_eq!((icon.width, icon.height), (256, 256));
    // 四角与侧面留白完全透明。
    for (x, y) in [(0, 0), (255, 0), (0, 255), (255, 255), (2, 128), (253, 128)] {
        assert_eq!(alpha_at(&icon, x, y), 0, "({x},{y})");
    }
    // 底板中心不透明，颜色取自原图。
    let center = ((128 * 256 + 128) * 4) as usize;
    assert_eq!(&icon.rgba[center..center + 3], &[250, 240, 220]);
    assert_eq!(icon.rgba[center + 3], 255);
    // 底板上边中点不透明；圆角内侧靠近留边的点已透明。
    assert_eq!(alpha_at(&icon, 128, 25), 255);
    assert!(alpha_at(&icon, 26, 26) < 20);
}

#[test]
fn rounded_icon_edge_is_antialiased() {
    let master = solid_master([250, 240, 220]);
    let icon = rounded_icon(&master, 256);
    // 左上圆角的弧线上应当有一批半透明像素，不是硬阶梯。
    let partial = (25..65)
        .flat_map(|y| (25..65).map(move |x| (x, y)))
        .filter(|&(x, y)| (40..240).contains(&alpha_at(&icon, x, y)))
        .count();
    assert!(partial >= 10, "{partial}");
}

#[test]
fn rounded_icon_has_a_shadow_below_the_tile() {
    let master = solid_master([250, 240, 220]);
    let icon = rounded_icon(&master, 256);
    let below = alpha_at(&icon, 128, 231);
    let above = alpha_at(&icon, 128, 24);
    assert!(below > 15, "下方阴影 {below}");
    assert!(below > above + 20, "上方 {above}，下方 {below}");
}

#[test]
fn small_sizes_keep_the_same_proportions() {
    let master = solid_master([250, 240, 220]);
    for edge in [16, 32, 64, 128, 512, 1024] {
        let icon = rounded_icon(&master, edge);
        assert_eq!((icon.width, icon.height), (edge, edge));
        assert_eq!(alpha_at(&icon, 0, 0), 0, "edge {edge} 左上角");
        let mid = edge / 2;
        let center = ((mid * edge + mid) * 4) as usize;
        assert_eq!(icon.rgba[center + 3], 255, "edge {edge} 中心");
    }
}

/// 用 `iconutil` 把生成的 `.icns` 拆回图标集，读回 256 像素的 PNG。
#[cfg(target_os = "macos")]
fn extracted_256(icns: &Path) -> Pixels {
    let work = std::env::temp_dir().join(format!("momark-icon-check-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).unwrap();
    iconutil("iconset", icns, &work.join("out.iconset")).unwrap();
    let names: Vec<_> = std::fs::read_dir(work.join("out.iconset"))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(names.len(), ICON_SIZES.len(), "{names:?}");
    let bytes = std::fs::read(work.join("out.iconset/icon_256x256.png")).unwrap();
    let pixels = load_bytes(&bytes).unwrap().render(256, 256);
    let _ = std::fs::remove_dir_all(&work);
    pixels
}

#[cfg(target_os = "macos")]
#[test]
fn generated_bundle_icon_is_rounded_and_differs_from_frozen_source() {
    let out = std::env::temp_dir().join(format!("momark-round-icon-{}.icns", std::process::id()));
    let _ = std::fs::remove_file(&out);
    app_icon(&out).unwrap();
    let generated = std::fs::read(&out).unwrap();
    let pixels = extracted_256(&out);
    std::fs::remove_file(&out).unwrap();
    let frozen = std::fs::read(root().join("assets/AppIcon.icns")).unwrap();
    assert_ne!(
        generated, frozen,
        "生成的图标应当带圆角，与冻结满幅原图不同"
    );
    assert_eq!(alpha_at(&pixels, 0, 0), 0, "左上角透明");
    assert_eq!(alpha_at(&pixels, 255, 255), 0, "右下角透明");
    assert_eq!(alpha_at(&pixels, 128, 128), 255, "中心不透明");
}
