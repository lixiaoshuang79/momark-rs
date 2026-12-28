//! 配图主题预设：从 merman v0.14.0 内置主题移植的类别强调色。
//!
//! 色值取自 Latias94/merman `v0.14.0`（commit `79b822aa`）仓库
//! `crates/merman-theme-contract/assets/presets/<id>.theme.json` 各外观下的
//! `appearances.<light|dark>.data.ink`，顺序与色值照搬；每套主题的取舍或衍生见下方各常量注释。
//! 这些素材以 MIT 许可授权（Copyright (c) 2026 merman contributors），
//! 许可全文与来源清单见仓库根部 `NOTICE-MERMAN.md`。

/// 主题预设的类别强调色：按上游 merman 主题 id（不区分大小写）与明暗外观取 8 个 `0xRRGGBB`，
/// 供节点、扇区、分支等按序轮流取用；未知名称返回 `None`。
pub(super) fn preset(name: &str, dark: bool) -> Option<[u32; 8]> {
    let pair = match name.to_ascii_lowercase().as_str() {
        "studio" => STUDIO,
        "monograph" => MONOGRAPH,
        "prism" => PRISM,
        "swiss" => SWISS,
        "tokyo" => TOKYO,
        "gruvbox" => GRUVBOX,
        "high-contrast" => HIGH_CONTRAST,
        "aurora" => AURORA,
        _ => return None,
    };
    Some(pair[usize::from(dark)])
}

/// Studio（`studio.theme.json`）。上游 `data.ink` 有 10 色，按序取原下标 0–4、7–9 共 8 色：
/// 舍去与紫接近的靛 `#4338CA`（5）与与蓝接近的天蓝 `#0369A1`（6），保留 8 个相远色相
/// （蓝、青绿、紫、琥珀、玫红、黄绿、品红、橙）。
const STUDIO: [[u32; 8]; 2] = [
    // light：原序 0,1,2,3,4,7,8,9
    [
        0x2563eb, 0x0f766e, 0x7c3aed, 0xb45309, 0xbe123c, 0x4d7c0f, 0xa21caf, 0x9a3412,
    ],
    // dark：原序 0,1,2,3,4,7,8,9
    [
        0x60a5fa, 0x2dd4bf, 0xa78bfa, 0xfbbf24, 0xfb7185, 0xa3e635, 0xe879f9, 0xfb923c,
    ],
];

/// Monograph（`monograph.theme.json`）。上游 `data.ink` 只有 6 个中性灰阶，前 6 项原样照搬；
/// 后 2 项按原有灰阶的等差跨度向外延伸补足 8 色（保持单色印刷主题的灰阶语汇）：
/// - light：六阶由暗到亮为 `#111111`(17)…`#6E6E6E`(110)，步长 `round((110-17)/5)=19`，
///   向更亮端续 `#818181`(129)、`#949494`(148)；
/// - dark：六阶为 `#9C9C9C`(156)…`#F2F2F2`(242)，步长 `round((242-156)/5)=17`，
///   向更暗端（保留深底上的可读对比）续 `#8B8B8B`(139)、`#7A7A7A`(122)。
const MONOGRAPH: [[u32; 8]; 2] = [
    // light：前 6 项为上游 ink，后 2 项为等差衍生
    [
        0x111111, 0x383838, 0x555555, 0x6e6e6e, 0x262626, 0x484848, 0x818181, 0x949494,
    ],
    // dark：前 6 项为上游 ink，后 2 项为等差衍生
    [
        0xf2f2f2, 0xd4d4d4, 0xb8b8b8, 0x9c9c9c, 0xe3e3e3, 0xc4c4c4, 0x8b8b8b, 0x7a7a7a,
    ],
];

/// Prism（`prism.theme.json`），`data.ink` 8 色原样照搬。
const PRISM: [[u32; 8]; 2] = [
    [
        0x00518f, 0x862c18, 0x1e6e53, 0x9f457d, 0x7b6c00, 0x1f7293, 0x864c00, 0x30313a,
    ],
    [
        0x68aff1, 0xfb8e68, 0x63cca7, 0xdf89bc, 0xf0e442, 0x84d5f7, 0xf4af2b, 0xd0d4d8,
    ],
];

/// Swiss（`swiss.theme.json`），`data.ink` 8 色原样照搬。
const SWISS: [[u32; 8]; 2] = [
    [
        0xb83508, 0x0f4c99, 0x0d6959, 0x7a5400, 0x3d3d42, 0x9a1c5b, 0x0b6687, 0x533a94,
    ],
    [
        0xff6a2b, 0x66b2ff, 0x40dfc0, 0xf7ce46, 0xd4d4d8, 0xf472b6, 0x38bdf8, 0xc084fc,
    ],
];

/// Tokyo（`tokyo.theme.json`），`data.ink` 8 色原样照搬。
const TOKYO: [[u32; 8]; 2] = [
    [
        0x2e59b8, 0x0e6c64, 0x702fc9, 0xab4208, 0xbb1947, 0x0b657e, 0x416611, 0x6d28d9,
    ],
    [
        0x7aa2f7, 0x73daca, 0xbb9af7, 0xff9e64, 0xf7768e, 0x2ac3de, 0x9ece6a, 0xe0af68,
    ],
];

/// Gruvbox（`gruvbox.theme.json`），`data.ink` 8 色原样照搬。
const GRUVBOX: [[u32; 8]; 2] = [
    [
        0x076678, 0x9d0006, 0x60610d, 0x8f3f71, 0xaf3a03, 0x356847, 0x85550d, 0x3c3836,
    ],
    [
        0x83a598, 0xfb4934, 0xb8bb26, 0xd3869b, 0xfe8019, 0x8ec07c, 0xfabd2f, 0xd5c4a1,
    ],
];

/// High Contrast（`high-contrast.theme.json`），`data.ink` 8 色原样照搬。
const HIGH_CONTRAST: [[u32; 8]; 2] = [
    [
        0x004799, 0x9e3b00, 0x006346, 0x8a1759, 0x4b2e94, 0x000000, 0x005e7d, 0x6e5200,
    ],
    [
        0x6cc5ff, 0xffb347, 0x4ee6b8, 0xff94cc, 0xfce85c, 0xffffff, 0xc7a6ff, 0xff8f70,
    ],
];

/// Aurora（`aurora.theme.json`），`data.ink` 8 色原样照搬。
const AURORA: [[u32; 8]; 2] = [
    [
        0x4338ca, 0x0a7368, 0xb34109, 0xb01757, 0x036499, 0x7c5200, 0x6b21a8, 0x334155,
    ],
    [
        0x818cf8, 0x2dd4bf, 0xfbbf24, 0xfb7185, 0x38bdf8, 0xe879f9, 0xfb923c, 0xcbd5e1,
    ],
];
