//! 内置主题目录：浅色与深色各保留三套精选 Momark 配色。

use super::*;

/// 一个可以选的主题：配置文件中的 id 与对应的配色。
///
/// `id` 是配置文件中的稳定标识，改名时保持不变；配色由本项目定义，并按需要的对比度调整过。
pub struct ThemeEntry {
    /// 配置文件中的主题 id（如 `momark-night`）。
    pub id: &'static str,
    /// 带官方命名空间的配置标识。
    pub canonical_id: &'static str,
    /// 主题的展示名称。
    pub name: &'static str,
    /// 主题的配色。
    pub palette: &'static Palette,
}

const fn entry(
    id: &'static str,
    canonical_id: &'static str,
    name: &'static str,
    palette: &'static Palette,
) -> ThemeEntry {
    ThemeEntry {
        id,
        canonical_id,
        name,
        palette,
    }
}

/// 可选的浅色主题，第一个是默认的：墨记浅色、晴昼、宣纸、晨雾。
pub static LIGHT_THEMES: [ThemeEntry; 4] = [
    entry("momark-light", "momark.light", "墨记 · 浅色", &MOMARK_LIGHT),
    entry("momark-day", "momark.day", "Momark Day", &MOMARK_DAY),
    entry(
        "momark-paper",
        "momark.paper",
        "Momark Paper",
        &MOMARK_PAPER,
    ),
    entry("momark-mist", "momark.mist", "Momark Mist", &MOMARK_MIST),
];

/// 可选的深色主题，第一个是默认的：墨记深色、夜航、远山、墨砚。
pub static DARK_THEMES: [ThemeEntry; 4] = [
    entry("momark-dark", "momark.dark", "墨记 · 深色", &MOMARK_DARK),
    entry(
        "momark-night",
        "momark.night",
        "Momark Night",
        &MOMARK_NIGHT,
    ),
    entry(
        "momark-slate",
        "momark.slate",
        "Momark Slate",
        &MOMARK_SLATE,
    ),
    entry("momark-ink", "momark.ink", "Momark Ink", &MOMARK_INK),
];

/// 深色（`dark`）或浅色主题的列表。
pub fn themes(dark: bool) -> &'static [ThemeEntry] {
    if dark { &DARK_THEMES } else { &LIGHT_THEMES }
}

/// 名为 `id` 的深色（`dark`）或浅色主题在列表里的位置；没写或不认识时是默认的（0）。
pub fn theme_index(dark: bool, id: Option<&str>) -> usize {
    let Some(id) = id else {
        return 0;
    };
    if let Some(index) = themes(dark)
        .iter()
        .position(|t| t.id == id || t.canonical_id == id)
    {
        return index;
    }
    match (dark, id) {
        (false, "momark.momark-paper" | "paper") => 2,
        (false, "mist" | "vermilion" | "momark.vermilion") => 3,
        (true, "dusk" | "momark.dusk") => 2,
        (true, "ink" | "ember" | "momark.ember") => 3,
        _ => 0,
    }
}
