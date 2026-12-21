//! UTF-16 码元偏移与 UTF-8 字节偏移的互转工具。
//!
//! 墨记 1.x 基于 JavaScript 字符串，落盘 JSON 中的 `start`、`end`、`markStart`、
//! `markEnd` 均为 **UTF-16 码元偏移**（`string.length` 口径）。为了与 1.x
//! 写出的文件完全互操作，本 crate 的区间字段统一保持 UTF-16 码元语义，
//! 并通过本模块提供与 Rust 原生 UTF-8 字节偏移的无损互转。

use std::ops::Range;

/// 计算字符串的 UTF-16 码元长度，等价于 JavaScript 的 `s.length`。
#[inline]
pub fn utf16_len(s: &str) -> usize {
    if s.is_ascii() {
        return s.len();
    }
    s.chars().map(char::len_utf16).sum()
}

/// 将 UTF-16 码元偏移转换为 UTF-8 字节偏移。
///
/// 若 `utf16_offset` 超出字符串末尾，返回 `s.len()`；若恰好落在非 BMP
/// 字符（代理对）的第二个码元上，向后对齐到该字符之后的安全边界（保证返回合法
/// UTF-8 边界）。
pub fn utf16_to_byte_offset(s: &str, utf16_offset: usize) -> usize {
    if utf16_offset == 0 {
        return 0;
    }
    if s.is_ascii() {
        return utf16_offset.min(s.len());
    }
    let mut u16_pos = 0;
    for (byte_idx, ch) in s.char_indices() {
        if u16_pos >= utf16_offset {
            return byte_idx;
        }
        u16_pos += ch.len_utf16();
    }
    s.len()
}

/// 将 UTF-8 字节偏移转换为 UTF-16 码元偏移。
///
/// 若 `byte_offset` 超出末尾或未落在字符边界，会向下夹取到最近的合法字符边界。
pub fn byte_to_utf16_offset(s: &str, byte_offset: usize) -> usize {
    let clamped = byte_offset.min(s.len());
    if s.is_ascii() {
        return clamped;
    }
    let mut boundary = clamped;
    while boundary > 0 && !s.is_char_boundary(boundary) {
        boundary -= 1;
    }
    utf16_len(&s[..boundary])
}

/// 按 UTF-16 码元区间 `[start, end)` 切片，等价于 JavaScript 的 `s.slice(start, end)`。
pub fn slice_utf16(s: &str, start: usize, end: usize) -> &str {
    if start >= end {
        return "";
    }
    let b_start = utf16_to_byte_offset(s, start);
    let b_end = utf16_to_byte_offset(s, end);
    if b_start >= b_end {
        return "";
    }
    &s[b_start..b_end]
}

/// 将 UTF-16 码元区间转换为 UTF-8 字节区间。
pub fn utf16_range_to_byte_range(s: &str, start: usize, end: usize) -> Range<usize> {
    let b_start = utf16_to_byte_offset(s, start);
    let b_end = utf16_to_byte_offset(s, end.max(start));
    b_start..b_end
}

/// 从 `from_utf16` 起查找 `needle`，返回首次命中的 UTF-16 码元偏移。
///
/// 语义等价于 JavaScript 的 `haystack.indexOf(needle, from_utf16)`。
pub fn find_utf16(haystack: &str, needle: &str, from_utf16: usize) -> Option<usize> {
    let total_u16 = utf16_len(haystack);
    if from_utf16 > total_u16 {
        return None;
    }
    if needle.is_empty() {
        return Some(from_utf16);
    }
    let b_from = utf16_to_byte_offset(haystack, from_utf16);
    let rel = haystack[b_from..].find(needle)?;
    Some(byte_to_utf16_offset(haystack, b_from + rel))
}

/// 从末尾反向查找 `needle`，返回最后一次命中的 UTF-16 码元偏移。
///
/// 语义等价于 JavaScript 的 `haystack.lastIndexOf(needle)`。
pub fn rfind_utf16(haystack: &str, needle: &str) -> Option<usize> {
    if needle.is_empty() {
        return Some(utf16_len(haystack));
    }
    let byte_idx = haystack.rfind(needle)?;
    Some(byte_to_utf16_offset(haystack, byte_idx))
}

/// 取前 `max_utf16` 个 UTF-16 码元的子串，等价于 `s.slice(0, max_utf16)`。
pub fn take_prefix_utf16(s: &str, max_utf16: usize) -> &str {
    let end = utf16_to_byte_offset(s, max_utf16);
    &s[..end]
}

/// 取末尾最多 `max_utf16` 个 UTF-16 码元的子串，等价于 `s.slice(-max_utf16)`。
pub fn take_suffix_utf16(s: &str, max_utf16: usize) -> &str {
    let total = utf16_len(s);
    if total <= max_utf16 {
        return s;
    }
    let start = utf16_to_byte_offset(s, total - max_utf16);
    &s[start..]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf16_offsets_match_js_for_cjk_and_emoji() {
        // 'a' (1), '中' (1), '😀' (2), 'b' (1) -> total 5 UTF-16 code units
        let s = "a中😀b";
        assert_eq!(utf16_len(s), 5);
        assert_eq!(slice_utf16(s, 0, 2), "a中");
        assert_eq!(slice_utf16(s, 2, 4), "😀");
        assert_eq!(slice_utf16(s, 4, 5), "b");
        assert_eq!(find_utf16(s, "b", 0), Some(4));
        assert_eq!(rfind_utf16(s, "中"), Some(1));
        assert_eq!(take_prefix_utf16(s, 2), "a中");
        assert_eq!(take_suffix_utf16(s, 3), "😀b");
    }
}
