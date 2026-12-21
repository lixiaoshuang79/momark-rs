//! 墨记「内嵌 HTML」：插件启用时，顶层 HTML 块不再按标签子集转成排版，而是整块作为一个嵌入块
//! （语言标记为 [`HTML_LANG`] 的代码块）交给插件在网页视图里运行。
//!
//! 与墨记 1.x 的约定保持一致：
//! - 尺寸注释 `<!--momark-frame w=<int> h=<int> z=<缩放，最多两位小数>-->` 写在块的前一行（CommonMark 会把它切成
//!   单独的 HTML 块，解析时并到下一个嵌入块开头）；
//! - 轻重分级：源码超过 256Ki 字符或单行超过 64Ki 字符为「重量」，只显示降级卡片，不建网页视图；
//!   `<script>` 不参与判定。

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

/// 嵌入块的语言标记（不会与真实的围栏语言重名）。
pub const HTML_LANG: &str = "momark-embed-html";

static HTML_ENABLED: AtomicBool = AtomicBool::new(false);

/// 打开或关闭「HTML 块作为嵌入块」。由宿主在「内嵌 HTML」插件启用状态变化时调用；
/// 变化后需要重新解析已打开的文档。
pub fn set_html_enabled(enabled: bool) {
    HTML_ENABLED.store(enabled, Ordering::Relaxed);
}

/// 当前是否把 HTML 块作为嵌入块。
pub fn html_enabled() -> bool {
    HTML_ENABLED.load(Ordering::Relaxed)
}

const META_PREFIX: &str = "<!--momark-frame";

/// 嵌入块登记表：排版时登记键对应的源码，宿主据此创建网页视图；宿主测得的内容高度也记在这里，
/// 排版时读回（见 `momark_typeset::ImageMetrics::embed_height`）。
#[derive(Default)]
struct Registry {
    sources: HashMap<u64, Arc<str>>,
    heights: HashMap<u64, f32>,
    /// 正在拖拽缩放的块的临时尺寸（宽, 高），松手写回尺寸注释后清除。
    dragging: HashMap<u64, (f32, f32)>,
}

fn registry() -> std::sync::MutexGuard<'static, Registry> {
    static REGISTRY: std::sync::LazyLock<Mutex<Registry>> =
        std::sync::LazyLock::new(Default::default);
    REGISTRY.lock().unwrap_or_else(PoisonError::into_inner)
}

/// 登记嵌入块的源码（排版时调用）。
///
/// 键只按 HTML 正文计算（见 [`key`]），改尺寸注释不换键、不重建网页视图；注释变化时更新登记的源码。
pub fn remember(key: u64, source: &str) {
    let mut r = registry();
    if r.sources.get(&key).is_none_or(|old| &**old != source) {
        r.sources.insert(key, Arc::from(source));
    }
}

/// 设置或清除拖拽中的临时尺寸；有变化时返回 `true`（需要重新排版）。
pub fn set_dragging(key: u64, size: Option<(f32, f32)>) -> bool {
    let mut r = registry();
    match size {
        Some(size) => r.dragging.insert(key, size) != Some(size),
        None => r.dragging.remove(&key).is_some(),
    }
}

/// 拖拽中的临时尺寸（宽, 高）。
pub fn dragging(key: u64) -> Option<(f32, f32)> {
    registry().dragging.get(&key).copied()
}

/// 嵌入块的源码。
pub fn source(key: u64) -> Option<Arc<str>> {
    registry().sources.get(&key).cloned()
}

/// 记下宿主测得的内容高度；与原值相差超过 1 像素时返回 `true`（需要重新排版）。
pub fn set_height(key: u64, height: f32) -> bool {
    let mut r = registry();
    let changed = r
        .heights
        .get(&key)
        .is_none_or(|old| (old - height).abs() > 1.0);
    if changed {
        r.heights.insert(key, height);
    }
    changed
}

/// 测得的内容高度。
pub fn height(key: u64) -> Option<f32> {
    registry().heights.get(&key).copied()
}

/// 只保留 `keep` 中的嵌入块（宿主回收长时间不可见的网页视图时调用，避免登记表无限增长）。
pub fn retain(keep: &std::collections::HashSet<u64>) {
    let mut r = registry();
    r.sources.retain(|k, _| keep.contains(k));
    r.heights.retain(|k, _| keep.contains(k));
}

/// 是否交给网页视图运行：与墨记 1.x 一致，块内含 `<script>`（1.x 的 `/<script[\s>/]/i`）或
/// `<iframe>` 时整块进网页视图；其余 HTML 仍按标签子集原生排版。
pub fn wants_frame(html: &str) -> bool {
    let lower = html.to_ascii_lowercase();
    let tag = |name: &str| {
        lower.match_indices(name).any(|(i, _)| {
            matches!(
                lower.as_bytes().get(i + name.len()),
                Some(b' ' | b'\t' | b'\n' | b'\r' | b'>' | b'/')
            )
        })
    };
    tag("<script") || tag("<iframe")
}

/// 这段 HTML 是否只有一条尺寸注释。
pub fn is_frame_comment(html: &str) -> bool {
    let t = html.trim();
    t.starts_with(META_PREFIX) && t.ends_with("-->") && t.matches("-->").count() == 1
}

/// 尺寸注释。
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct FrameMeta {
    /// 宽（像素）。
    pub w: Option<u32>,
    /// 高（像素）。
    pub h: Option<u32>,
    /// 缩放比例（1.25 即 125%），与 1.x 相同最多两位小数。
    pub z: Option<f32>,
}

impl FrameMeta {
    /// 拆出块首的尺寸注释，返回（注释, 余下 HTML）。
    pub fn split(source: &str) -> (Option<Self>, &str) {
        let trimmed = source.trim_start();
        if !trimmed.starts_with(META_PREFIX) {
            return (None, source);
        }
        let Some(end) = trimmed.find("-->") else {
            return (None, source);
        };
        let mut meta = Self::default();
        for part in trimmed[META_PREFIX.len()..end].split_whitespace() {
            if let Some((k, v)) = part.split_once('=') {
                match k {
                    "w" => meta.w = v.parse().ok(),
                    "h" => meta.h = v.parse().ok(),
                    "z" => meta.z = v.parse().ok().filter(|z: &f32| z.is_finite() && *z > 0.0),
                    _ => {}
                }
            }
        }
        (
            Some(meta),
            trimmed[end + 3..].trim_start_matches(['\r', '\n']),
        )
    }

    /// 写回注释文本。
    pub fn to_comment(self) -> String {
        let mut s = String::from(META_PREFIX);
        if let Some(w) = self.w {
            s.push_str(&format!(" w={w}"));
        }
        if let Some(h) = self.h {
            s.push_str(&format!(" h={h}"));
        }
        if let Some(z) = self.z {
            // 同 1.x：最多两位小数（1 → `1`，1.1 → `1.1`，0.826 → `0.83`）。
            let z = (z * 100.0).round() / 100.0;
            s.push_str(&format!(" z={z}"));
        }
        s.push_str("-->");
        s
    }

    /// 是否一项都没有（这时不写注释）。
    pub fn is_empty(self) -> bool {
        self.w.is_none() && self.h.is_none() && self.z.is_none()
    }
}

/// 「重量」阈值：总字符数。
pub const HEAVY_TOTAL_CHARS: usize = 256 * 1024;
/// 「重量」阈值：单行字符数。
pub const HEAVY_LINE_CHARS: usize = 64 * 1024;

/// 一段 HTML 的体量。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Weight {
    /// 字符数。
    pub chars: usize,
    /// 最长一行的字符数。
    pub longest_line: usize,
    /// 是否含脚本。
    pub has_script: bool,
    /// 是否「重量」（只显示降级卡片）。
    pub heavy: bool,
}

impl Weight {
    /// 量一段 HTML。
    pub fn of(html: &str) -> Self {
        let chars = html.chars().count();
        let longest_line = html.lines().map(|l| l.chars().count()).max().unwrap_or(0);
        Self {
            chars,
            longest_line,
            has_script: html.to_ascii_lowercase().contains("<script"),
            heavy: chars > HEAVY_TOTAL_CHARS || longest_line > HEAVY_LINE_CHARS,
        }
    }
}

/// 嵌入块的稳定键：同一段源码得到同一个键，网页视图得以复用。
pub fn key(source: &str) -> u64 {
    // FNV-1a：跨进程稳定（不用 std 的随机种子哈希），尺寸缓存可以落盘复用。
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in source.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// 写回 Markdown 的 HTML 必须满足的形态（1.x `insertHtmlBlock` 同款规则）：
/// 剥掉 `<!DOCTYPE>`、压掉块内空行——两者都会让 `CommonMark` 把一个 HTML 块拆成两个。
pub fn normalize_for_block(html: &str) -> String {
    let mut s = html.trim();
    if s.len() >= 9
        && s[..9].eq_ignore_ascii_case("<!doctype")
        && let Some(end) = s.find('>')
    {
        s = s[end + 1..].trim_start();
    }
    s.lines()
        .filter(|l| !l.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Block, parse};

    /// 开关是进程级的：改动它的测试串行执行。
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn top_codes(md: &str) -> Vec<(String, String)> {
        parse(md)
            .blocks
            .iter()
            .filter_map(|b| match b {
                Block::Code { lang, text, .. } => Some((lang.clone(), text.clone())),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn html_blocks_become_embeds_only_when_enabled() {
        let _guard = LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let md = "段落\n\n<!--momark-frame w=600 h=300-->\n<div id=\"c\">\n<script>draw()</script>\n</div>\n\n尾\n";
        set_html_enabled(false);
        assert!(top_codes(md).is_empty());
        set_html_enabled(true);
        let codes = top_codes(md);
        set_html_enabled(false);
        assert_eq!(codes.len(), 1);
        assert_eq!(codes[0].0, HTML_LANG);
        let (meta, rest) = FrameMeta::split(&codes[0].1);
        assert_eq!(
            meta,
            Some(FrameMeta {
                w: Some(600),
                h: Some(300),
                z: None
            })
        );
        assert!(rest.starts_with("<div id=\"c\">") && rest.contains("<script>draw()</script>"));
    }

    #[test]
    fn only_script_or_iframe_blocks_go_to_the_web_view() {
        let _guard = LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        set_html_enabled(true);
        // 普通 HTML（details、图片、对齐段落）照旧原生排版；尺寸注释后跟普通 HTML 时作废。
        let plain = "<details>\n<summary>更多</summary>\n\n正文\n\n</details>\n\n<p align=\"center\"><img src=\"a.png\"></p>\n\n<!--momark-frame h=300-->\n<div>x</div>\n";
        let plain_codes = top_codes(plain);
        let iframe = top_codes("<iframe src=\"https://example.com\"></iframe>\n");
        let scripted = top_codes("<div>\n<SCRIPT type=\"module\">go()</SCRIPT>\n</div>\n");
        let lookalike = top_codes("<scripts>不是脚本</scripts>\n");
        set_html_enabled(false);
        assert!(plain_codes.is_empty(), "{plain_codes:?}");
        assert_eq!(iframe.len(), 1);
        assert_eq!(scripted.len(), 1);
        assert!(lookalike.is_empty());
        assert!(
            wants_frame("<script>") && wants_frame("<script\nsrc=x>") && !wants_frame("<scriptx>")
        );
    }

    #[test]
    fn frame_meta_and_weight() {
        let m = FrameMeta {
            w: Some(720),
            h: Some(480),
            z: Some(1.1),
        };
        assert_eq!(m.to_comment(), "<!--momark-frame w=720 h=480 z=1.1-->");
        // 与 1.x 互通：读 `z=1.25`，写回最多两位小数。
        let (read, _) = FrameMeta::split("<!--momark-frame w=960 h=436 z=1.25-->\n<p>x</p>");
        assert_eq!(read.and_then(|m| m.z), Some(1.25));
        let odd = FrameMeta {
            z: Some(0.826_446),
            ..FrameMeta::default()
        };
        assert_eq!(odd.to_comment(), "<!--momark-frame z=0.83-->");
        assert_eq!(
            FrameMeta::split(&format!("{}\n<p>x</p>", m.to_comment())).0,
            Some(m)
        );
        assert!(is_frame_comment("<!--momark-frame h=1-->\n"));
        assert!(!is_frame_comment("<!--momark-frame h=1--><div></div>"));
        let w = Weight::of("<div><script>1</script></div>");
        assert!(w.has_script && !w.heavy);
        assert!(Weight::of(&"a".repeat(HEAVY_LINE_CHARS + 1)).heavy);
        assert_eq!(key("abc"), key("abc"));
        assert_ne!(key("abc"), key("abd"));
    }

    #[test]
    fn normalize_keeps_one_block() {
        let _guard = LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let raw = "<!DOCTYPE html>\n<html>\n<body>\n\n<div>a</div>\n\n<script>let x=1</script>\n</body>\n</html>";
        let norm = normalize_for_block(raw);
        assert!(!norm.to_ascii_lowercase().contains("doctype"));
        set_html_enabled(true);
        let codes = top_codes(&norm);
        set_html_enabled(false);
        assert_eq!(codes.len(), 1);
    }
}
