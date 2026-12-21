//! 常用语（Quick Phrases）纯函数与常量（对应 1.x `packages/muya/src/annotation/quickPhrase.ts`）。
//!
//! 判定、写入、回推三处共用同一套规范化规则（含中文输入法常见的全角空格 `U+3000`）。

/// 单条常用语的长度上限（规范化后按 Unicode 码点数计，与 1.x `[...text].length` 一致）。
pub const QUICK_PHRASE_MAX_LEN: usize = 24;
/// 常用语条数上限。
pub const QUICK_PHRASE_MAX_COUNT: usize = 9;

/// 常用语规范化：折叠所有 Unicode 空白（含全角空格 `U+3000`）为单个半角空格，再去除首尾空白。
pub fn normalize_phrase(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut in_space = false;

    for ch in value.chars() {
        if ch.is_whitespace() {
            if !out.is_empty() {
                in_space = true;
            }
        } else {
            if in_space {
                out.push(' ');
                in_space = false;
            }
            out.push(ch);
        }
    }

    out
}

/// 将一条常用语并进备注（对应 1.x `composeNote`）：
///
/// - 空输入框 → 直接返回该常用语；
/// - 任一行规范化后与该常用语全等 → 已包含，原样返回；
/// - 其余情况 → 去掉尾部所有空白与换行后换行追加。
pub fn compose_note(value: &str, phrase: &str) -> String {
    if value.trim().is_empty() {
        return phrase.to_string();
    }

    let target = normalize_phrase(phrase);
    if value
        .split('\n')
        .any(|line| normalize_phrase(line) == target)
    {
        return value.to_string();
    }

    format!("{}\n{phrase}", value.trim_end())
}

/// 「＋ 存为常用语」的可采集判定（对应 1.x `collectablePhrase`）。
///
/// 通过则返回规范化后的常用语；列表已满 / 空值 / 含换行 / 超出码点上限 / 与现有重复时返回 `None`。
pub fn collectable_phrase<S: AsRef<str>>(
    value: &str,
    phrases: &[S],
    max_len: usize,
    max_count: usize,
) -> Option<String> {
    if phrases.len() >= max_count {
        return None;
    }

    let trimmed = value.trim();
    // 换行判断必须先于规范化（规范化会把换行折叠成空格）
    if trimmed.is_empty() || trimmed.contains('\n') {
        return None;
    }

    let text = normalize_phrase(value);
    if text.is_empty() {
        return None;
    }
    if text.chars().count() > max_len {
        return None;
    }
    if phrases.iter().any(|p| normalize_phrase(p.as_ref()) == text) {
        return None;
    }

    Some(text)
}

/// 使用默认上限（[`QUICK_PHRASE_MAX_LEN`]、[`QUICK_PHRASE_MAX_COUNT`]）的可采集判定。
pub fn collectable_phrase_default<S: AsRef<str>>(value: &str, phrases: &[S]) -> Option<String> {
    collectable_phrase(value, phrases, QUICK_PHRASE_MAX_LEN, QUICK_PHRASE_MAX_COUNT)
}

/// 整表规范化（对应 1.x `normalizePhraseList`）：逐条规范化、丢弃空值与超长项、
/// 保序去重、按上限截断。
pub fn normalize_phrase_list<S: AsRef<str>>(list: &[S], max_count: usize) -> Vec<String> {
    let mut out = Vec::new();
    for item in list {
        let phrase = normalize_phrase(item.as_ref());
        if phrase.is_empty() || phrase.chars().count() > QUICK_PHRASE_MAX_LEN {
            continue;
        }
        if out.contains(&phrase) {
            continue;
        }
        out.push(phrase);
        if out.len() >= max_count {
            break;
        }
    }
    out
}
