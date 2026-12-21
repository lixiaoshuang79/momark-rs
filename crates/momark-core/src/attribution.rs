//! AI 内容归属区间模型、编辑变换与外部修改重映射。
//!
//! 本模块不涉及任何 I/O，只维护按字符（`char`）偏移表示的左闭右开归属区间列表：
//! - 未被任何区间覆盖的文本默认为人类撰写（不额外存储 `human` 区间）；
//! - 编辑区每次应用 [`Change`] 时同步更新区间，手写插入自动将区间拆分为 `[AI][Human][AI]`；
//! - 外部工具直接修改文件后，优先复用 [`crate::diff`] 计算精确映射，在基线缺失时通过 [`TextQuote`]
//!   上下文锚点做降级对齐。

use std::ops::Range;

use crate::diff::{inline_changes, line_changes, line_hunks, map_positions};
use crate::editing::edit::Change;
use crate::hash::fnv;

/// `TextQuote` 精确片段的最大字符数。
const QUOTE_EXACT_LIMIT: usize = 64;
/// `TextQuote` 前后文锚点的最大字符数。
const QUOTE_CONTEXT_LIMIT: usize = 24;

/// 归属贡献者类别；未在 [`AttributionMap`] 中记录的区间视为人类撰写。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ContributorKind {
    /// 由 AI 生成或改写的内容。
    Ai,
    /// 从外部来源摘录的内容。
    Quote,
    /// 人类与 AI 混合改写的内容。
    Mixed,
}

impl ContributorKind {
    /// 返回写入 sidecar JSON 的标准类型名。
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ai => "ai",
            Self::Quote => "quote",
            Self::Mixed => "mixed",
        }
    }

    /// 从 sidecar JSON 中的类型字符串解析；不认识的类型返回 `None`。
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "ai" => Some(Self::Ai),
            "quote" => Some(Self::Quote),
            "mixed" => Some(Self::Mixed),
            _ => None,
        }
    }
}

/// 一段非人类独立撰写文本的来源元数据，字段语义对齐 `Agent Trace` 规范。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Contributor {
    /// 贡献者类别（`ai`、`quote`、`mixed`）。
    pub kind: ContributorKind,
    /// 工具或代理标识（如 `claude-code`、`codex`、`cursor`、`external-cli`）。
    pub agent: Option<String>,
    /// 模型标识（如 `claude-sonnet-4-5`、`gpt-5`）。
    pub model: Option<String>,
    /// 模型厂商标识（如 `anthropic`、`openai`、`google`、`deepseek`）。
    pub vendor: Option<String>,
}

impl Contributor {
    /// 构建指定类别的贡献者信息，其余字段为空。
    pub const fn new(kind: ContributorKind) -> Self {
        Self {
            kind,
            agent: None,
            model: None,
            vendor: None,
        }
    }

    /// 按 `model` 常见前缀推导厂商名称；未知模型返回 `None`。
    pub fn infer_vendor(model: &str) -> Option<&'static str> {
        let lower = model.trim().to_ascii_lowercase();
        if lower.is_empty() {
            return None;
        }
        // 兼容 `provider/model` 写法，先检查显式前缀，再检查模型名前缀。
        let (provider_part, model_part) = lower
            .split_once('/')
            .map_or((None, lower.as_str()), |(p, m)| (Some(p), m));
        if let Some(vendor) = match provider_part {
            Some("anthropic") => Some("anthropic"),
            Some("openai") => Some("openai"),
            Some("google" | "vertex" | "gemini") => Some("google"),
            Some("deepseek") => Some("deepseek"),
            Some("alibaba" | "qwen") => Some("alibaba"),
            Some("meta" | "meta-llama") => Some("meta"),
            Some("mistral" | "mistralai") => Some("mistral"),
            Some("xai" | "x-ai") => Some("xai"),
            Some("moonshot" | "moonshotai") => Some("moonshot"),
            Some("zhipu" | "zai") => Some("zhipu"),
            _ => None,
        } {
            return Some(vendor);
        }

        const PREFIXES: &[(&str, &str)] = &[
            ("claude", "anthropic"),
            ("gpt-", "openai"),
            ("o1", "openai"),
            ("o3", "openai"),
            ("o4", "openai"),
            ("codex", "openai"),
            ("chatgpt", "openai"),
            ("gemini", "google"),
            ("deepseek", "deepseek"),
            ("qwen", "alibaba"),
            ("llama", "meta"),
            ("mistral", "mistral"),
            ("codestral", "mistral"),
            ("grok", "xai"),
            ("kimi", "moonshot"),
            ("moonshot", "moonshot"),
            ("glm", "zhipu"),
        ];
        PREFIXES
            .iter()
            .find(|(prefix, _)| model_part.starts_with(prefix))
            .map(|(_, vendor)| *vendor)
    }

    /// 当 `vendor` 尚未设置且存在可识别的 `model` 时自动补全 `vendor`。
    pub fn with_inferred_vendor(mut self) -> Self {
        if self.vendor.is_none()
            && let Some(model) = self.model.as_deref()
        {
            self.vendor = Self::infer_vendor(model).map(str::to_owned);
        }
        self
    }

    /// 判断两个贡献者元数据是否完全一致，用于决定相邻区间能否合并。
    fn same_origin(&self, other: &Self) -> bool {
        self == other
    }
}

/// 用于本机基线丢失时的 `TextQuote` 上下文锚点。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextQuote {
    /// 区间开头的若干字符（最多 64 个）。
    pub exact: String,
    /// 区间起点的前文若干字符（最多 24 个）。
    pub prefix: String,
    /// 区间终点的后文若干字符（最多 24 个）。
    pub suffix: String,
}

impl TextQuote {
    /// 从 `text` 的字符区间 `range` 捕获上下文锚点；区间为空或越界时返回 `None`。
    pub fn capture(text: &str, range: Range<usize>) -> Option<Self> {
        let total = text.chars().count();
        if range.start >= range.end || range.end > total {
            return None;
        }
        let exact_end = range.end.min(range.start + QUOTE_EXACT_LIMIT);
        let prefix_start = range.start.saturating_sub(QUOTE_CONTEXT_LIMIT);
        let suffix_end = (range.end + QUOTE_CONTEXT_LIMIT).min(total);

        let exact = slice_chars(text, range.start..exact_end).to_owned();
        if exact.is_empty() {
            return None;
        }
        let prefix = slice_chars(text, prefix_start..range.start).to_owned();
        let suffix = slice_chars(text, range.end..suffix_end).to_owned();
        Some(Self {
            exact,
            prefix,
            suffix,
        })
    }
}

/// 一次归属标记或外部写入携带的来源上下文。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttributionSource {
    /// 贡献者元数据。
    pub contributor: Contributor,
    /// 关联的外部会话或对话标识。
    pub conversation_id: Option<String>,
    /// 最近更新时间的 RFC 3339 字符串。
    pub updated_at: Option<String>,
}

/// 单条内容归属区间，范围为文档中的字符（`char`）左闭右开区间 `[start, end)`。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttributionSpan {
    /// 起始字符偏移（含）。
    pub start: usize,
    /// 结束字符偏移（不含）。
    pub end: usize,
    /// 该区间的贡献者元数据。
    pub contributor: Contributor,
    /// 用于跨设备或缓存缺失时重定位的 `TextQuote` 锚点。
    pub quote: Option<TextQuote>,
    /// 关联的外部会话或对话标识。
    pub conversation_id: Option<String>,
    /// 最近更新时间的 RFC 3339 字符串。
    pub updated_at: Option<String>,
}

impl AttributionSpan {
    /// 返回与另一条区间是否具有相同归属和会话元数据，便于合并相邻区间。
    fn can_merge_with(&self, other: &Self) -> bool {
        self.contributor.same_origin(&other.contributor)
            && self.conversation_id == other.conversation_id
    }
}

/// 一篇文档的归属统计摘要（按字符数计）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AttributionStats {
    /// 标为 AI 的字符数。
    pub ai_chars: usize,
    /// 标为外部摘录的字符数。
    pub quote_chars: usize,
    /// 标为混合改写的字符数。
    pub mixed_chars: usize,
    /// 其余视为人类撰写的字符数。
    pub human_chars: usize,
    /// 文档总字符数。
    pub total_chars: usize,
    /// 归属区间数量。
    pub span_count: usize,
}

/// 一篇文档的非人类归属区间集合，始终保持有序、不重叠且相邻同源区间已合并。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AttributionMap {
    spans: Vec<AttributionSpan>,
}

impl AttributionMap {
    /// 用一组区间构造 [`AttributionMap`]，自动过滤空区间、按位置排序并合并重叠/相邻区间。
    pub fn new(spans: Vec<AttributionSpan>) -> Self {
        let mut map = Self { spans };
        map.normalize();
        map
    }

    /// 返回按起点升序排列、互不重叠的区间切片。
    pub fn spans(&self) -> &[AttributionSpan] {
        &self.spans
    }

    /// 是否没有任何非人类归属区间。
    pub fn is_empty(&self) -> bool {
        self.spans.is_empty()
    }

    /// 清空全部归属记录（等价于整篇视为人类撰写）。
    pub fn clear(&mut self) {
        self.spans.clear();
    }

    /// 返回与 `range` 相交的全部归属区间。
    pub fn spans_in_range(&self, range: Range<usize>) -> Vec<&AttributionSpan> {
        if range.start >= range.end {
            return Vec::new();
        }
        self.spans
            .iter()
            .filter(|span| span.end > range.start && span.start < range.end)
            .collect()
    }

    /// 计算文本内容的 64 位 `FNV-1a` 指纹（16 位小写十六进制）。
    pub fn fingerprint(text: &str) -> String {
        format!("{:016x}", fnv(text.as_bytes().iter().copied()))
    }

    /// 统计文档各来源字符数与区间数。
    pub fn stats(&self, total_chars: usize) -> AttributionStats {
        let mut stats = AttributionStats {
            total_chars,
            span_count: self.spans.len(),
            ..AttributionStats::default()
        };
        let mut covered = 0usize;
        for span in &self.spans {
            let start = span.start.min(total_chars);
            let end = span.end.min(total_chars);
            if start >= end {
                continue;
            }
            let len = end - start;
            covered += len;
            match span.contributor.kind {
                ContributorKind::Ai => stats.ai_chars += len,
                ContributorKind::Quote => stats.quote_chars += len,
                ContributorKind::Mixed => stats.mixed_chars += len,
            }
        }
        stats.human_chars = total_chars.saturating_sub(covered);
        stats
    }

    /// 将字符区间 `range` 标记为指定贡献者；若覆盖已有区间，新标记优先。
    pub fn mark_range(
        &mut self,
        range: Range<usize>,
        contributor: Contributor,
        conversation_id: Option<String>,
        updated_at: Option<String>,
        text: Option<&str>,
    ) {
        if range.start >= range.end {
            return;
        }
        self.clear_range(range.clone());
        let contributor = contributor.with_inferred_vendor();
        let quote = text.and_then(|t| TextQuote::capture(t, range.clone()));
        self.spans.push(AttributionSpan {
            start: range.start,
            end: range.end,
            contributor,
            quote,
            conversation_id,
            updated_at,
        });
        self.normalize();
        if let Some(t) = text {
            self.refresh_quotes(t);
        }
    }

    /// 清除字符区间 `range` 内的非人类归属标记（等价于标为人类撰写）。
    pub fn clear_range(&mut self, range: Range<usize>) {
        if range.start >= range.end {
            return;
        }
        let mut next = Vec::with_capacity(self.spans.len() + 1);
        for span in self.spans.drain(..) {
            if span.end <= range.start || span.start >= range.end {
                next.push(span);
                continue;
            }
            if span.start < range.start {
                next.push(AttributionSpan {
                    start: span.start,
                    end: range.start,
                    contributor: span.contributor.clone(),
                    quote: None,
                    conversation_id: span.conversation_id.clone(),
                    updated_at: span.updated_at.clone(),
                });
            }
            if span.end > range.end {
                next.push(AttributionSpan {
                    start: range.end,
                    end: span.end,
                    contributor: span.contributor,
                    quote: None,
                    conversation_id: span.conversation_id,
                    updated_at: span.updated_at,
                });
            }
        }
        self.spans = next;
    }

    /// 编辑器内部应用单次 [`Change`] 后同步更新归属区间。
    ///
    /// - 编辑点之前区间不动；
    /// - 编辑点之后区间按净增减字符数平移；
    /// - 在 AI 区间中间插入字符时，自动拆分为 `[AI][Human][AI]`，保证手写内容立即转为人类归属。
    pub fn apply_change(&mut self, change: &Change, new_text: Option<&str>) {
        self.apply_edit(
            change.start,
            change.removed.chars().count(),
            change.inserted.chars().count(),
        );
        if let Some(t) = new_text {
            self.refresh_quotes(t);
        }
    }

    /// 根据单次替换的字符偏移与长度同步更新归属区间（零额外字符串分配，供底层缓冲区实时调用）。
    pub fn apply_edit(&mut self, start: usize, removed_chars: usize, inserted_chars: usize) {
        if self.spans.is_empty() {
            return;
        }
        let old_end = start + removed_chars;
        let delta = inserted_chars as isize - removed_chars as isize;

        let mut next = Vec::with_capacity(self.spans.len() + 1);
        for mut span in self.spans.drain(..) {
            if span.end <= start {
                next.push(span);
            } else if span.start >= old_end {
                span.start = span.start.saturating_add_signed(delta);
                span.end = span.end.saturating_add_signed(delta);
                next.push(span);
            } else {
                if span.start < start {
                    next.push(AttributionSpan {
                        start: span.start,
                        end: start,
                        contributor: span.contributor.clone(),
                        quote: None,
                        conversation_id: span.conversation_id.clone(),
                        updated_at: span.updated_at.clone(),
                    });
                }
                if span.end > old_end {
                    let right_start = old_end.saturating_add_signed(delta);
                    let right_end = span.end.saturating_add_signed(delta);
                    if right_start < right_end {
                        next.push(AttributionSpan {
                            start: right_start,
                            end: right_end,
                            contributor: span.contributor,
                            quote: None,
                            conversation_id: span.conversation_id,
                            updated_at: span.updated_at,
                        });
                    }
                }
            }
        }
        self.spans = next;
        self.normalize();
    }

    /// 执行「粘贴来自 AI 的修改（Paste Edits From AI）」：
    /// 用 [`inline_changes`] 对比被替换原文 `old_slice` 与粘贴文本 `pasted`，仅将 AI 新增或
    /// 改写的词区间标为 `source`，未改动的词保持人类（或原有）归属。
    pub fn apply_paste_edits(
        &mut self,
        base_range: Range<usize>,
        old_slice: &str,
        pasted: &str,
        source: AttributionSource,
        full_new_text: Option<&str>,
    ) {
        let pasted_chars = pasted.chars().count();
        let inserted_end = base_range.start + pasted_chars;
        let (_, right_ranges) = inline_changes(old_slice, pasted);

        // 先按普通替换应用几何位移与原有区间拆分/平移。
        let change = Change {
            start: base_range.start,
            removed: old_slice.to_owned(),
            inserted: pasted.to_owned(),
        };
        // 如果整个粘贴是未改变已有词、仅小范围修改的场景，先保留替换区间之外的原有归属。
        // 注意：若旧区间完全在 `base_range` 内且对应文本未被修改，需要从替换前的快照中保留未改部分。
        let prior_inside: Vec<AttributionSpan> = self
            .spans
            .iter()
            .filter(|s| s.end > base_range.start && s.start < base_range.end)
            .cloned()
            .collect();
        self.apply_change(&change, None);

        // 仅恢复“原文已有归属且本次完全未改动”的旧词，避免把原本属于 AI 的未改词洗白，也不误标人类词。
        if !prior_inside.is_empty() {
            let (left_changed, right_changed) = inline_changes(old_slice, pasted);
            let old_len = old_slice.chars().count();
            if left_changed.is_empty() && right_changed.is_empty() && old_len == pasted_chars {
                for mut span in prior_inside {
                    span.start = span.start.max(base_range.start);
                    span.end = span.end.min(base_range.end);
                    if span.start < span.end {
                        self.spans.push(span);
                    }
                }
            }
        }

        let contributor = source.contributor.with_inferred_vendor();
        for range in right_ranges {
            let start = (base_range.start + range.start).min(inserted_end);
            let end = (base_range.start + range.end).min(inserted_end);
            if start < end {
                self.spans.push(AttributionSpan {
                    start,
                    end,
                    contributor: contributor.clone(),
                    quote: None,
                    conversation_id: source.conversation_id.clone(),
                    updated_at: source.updated_at.clone(),
                });
            }
        }
        self.normalize();
        if let Some(t) = full_new_text {
            self.refresh_quotes(t);
        }
    }

    /// 已知旧版基线文本 `old_text` 与当前文本 `new_text` 时，利用 [`line_changes`] 与
    /// [`map_positions`] 将所有归属区间平滑重映射到最新偏移。
    ///
    /// 若改动过大导致逐行差分退化为整篇替换，且现有区间带有 [`TextQuote`] 锚点，则自动降级为
    /// [`Self::remap_with_quotes`]。
    pub fn remap_from_baseline(&mut self, old_text: &str, new_text: &str) {
        if self.spans.is_empty() || old_text == new_text {
            self.clamp_and_refresh(new_text);
            return;
        }
        let changes = line_changes(old_text, new_text);
        if changes.is_empty() {
            self.clamp_and_refresh(new_text);
            return;
        }

        let old_chars = old_text.chars().count();
        let collapsed_to_whole = changes.len() == 1
            && changes[0].start == 0
            && changes[0].removed.chars().count() == old_chars
            && old_chars > 0;
        if collapsed_to_whole && self.spans.iter().any(|s| s.quote.is_some()) {
            self.remap_with_quotes(new_text);
            return;
        }

        let mut positions = Vec::with_capacity(self.spans.len() * 2);
        for span in &self.spans {
            positions.push(span.start);
            positions.push(span.end);
        }
        let mapped = map_positions(&changes, &positions);
        let new_chars = new_text.chars().count();

        let mut next = Vec::with_capacity(self.spans.len());
        for (idx, mut span) in self.spans.drain(..).enumerate() {
            let start = mapped[idx * 2].min(new_chars);
            let end = mapped[idx * 2 + 1].min(new_chars);
            if start < end {
                span.start = start;
                span.end = end;
                next.push(span);
            }
        }
        self.spans = next;
        self.normalize();
        self.refresh_quotes(new_text);
    }

    /// 本机基线缺失时，利用每条区间携带的 [`TextQuote`] 锚点在 `new_text` 中重新定位。
    pub fn remap_with_quotes(&mut self, new_text: &str) {
        if self.spans.is_empty() {
            return;
        }
        let total = new_text.chars().count();
        let mut next = Vec::with_capacity(self.spans.len());
        for mut span in self.spans.drain(..) {
            let original_len = span.end.saturating_sub(span.start);
            if original_len == 0 {
                continue;
            }
            let Some(quote) = span.quote.as_ref() else {
                continue;
            };
            let Some(start) = locate_quote(new_text, quote, span.start) else {
                continue;
            };
            let end = (start + original_len).min(total);
            if start < end {
                span.start = start;
                span.end = end;
                next.push(span);
            }
        }
        self.spans = next;
        self.normalize();
        self.refresh_quotes(new_text);
    }

    /// 记录一次外部写入（例如 CLI 或 Agent Hook）：先将已有区间从 `old_text` 映射到 `new_text`，
    /// 再结合 [`line_hunks`] 与 [`inline_changes`] 为本次新增或修改的片段写入 `contributor`。
    pub fn record_external_diff(
        &mut self,
        old_text: &str,
        new_text: &str,
        contributor: Contributor,
        conversation_id: Option<String>,
        updated_at: Option<String>,
    ) {
        if old_text == new_text {
            self.clamp_and_refresh(new_text);
            return;
        }
        self.remap_from_baseline(old_text, new_text);

        let old_lines = split_lines_with_eol(old_text);
        let new_lines = split_lines_with_eol(new_text);
        let new_line_offsets = line_char_starts(&new_lines);
        let hunks = line_hunks(old_text, new_text);
        let contributor = contributor.with_inferred_vendor();

        for hunk in hunks {
            if hunk.new.is_empty() {
                continue;
            }
            let new_start = new_line_offsets[hunk.new.start];
            let new_end = new_line_offsets[hunk.new.end];
            if new_start >= new_end {
                continue;
            }
            if hunk.old.is_empty() {
                self.mark_range(
                    new_start..new_end,
                    contributor.clone(),
                    conversation_id.clone(),
                    updated_at.clone(),
                    None,
                );
            } else {
                let old_slice = old_lines[hunk.old.clone()].concat();
                let new_slice = new_lines[hunk.new.clone()].concat();
                let (_, right_ranges) = inline_changes(&old_slice, &new_slice);
                for range in right_ranges {
                    let start = (new_start + range.start).min(new_end);
                    let end = (new_start + range.end).min(new_end);
                    if start < end {
                        self.mark_range(
                            start..end,
                            contributor.clone(),
                            conversation_id.clone(),
                            updated_at.clone(),
                            None,
                        );
                    }
                }
            }
        }
        self.refresh_quotes(new_text);
    }

    /// 为全部区间刷新 [`TextQuote`] 上下文锚点并截断至 `text` 长度。
    pub fn refresh_quotes(&mut self, text: &str) {
        let total = text.chars().count();
        self.spans.retain_mut(|span| {
            span.start = span.start.min(total);
            span.end = span.end.min(total);
            if span.start >= span.end {
                return false;
            }
            span.quote = TextQuote::capture(text, span.start..span.end);
            true
        });
    }

    /// 截断越界区间并刷新锚点。
    fn clamp_and_refresh(&mut self, text: &str) {
        self.normalize();
        self.refresh_quotes(text);
    }

    /// 规范化内部区间列表：过滤空区间、按起点排序、解决残余重叠并合并相邻同源区间。
    fn normalize(&mut self) {
        self.spans.retain(|s| s.start < s.end);
        self.spans.sort_by_key(|s| (s.start, s.end));

        let mut merged: Vec<AttributionSpan> = Vec::with_capacity(self.spans.len());
        for mut span in self.spans.drain(..) {
            if let Some(last) = merged.last_mut() {
                if span.start < last.end {
                    if last.can_merge_with(&span) {
                        last.end = last.end.max(span.end);
                        if span.updated_at.is_some() {
                            last.updated_at = span.updated_at;
                        }
                        last.quote = None;
                        continue;
                    }
                    span.start = last.end;
                    if span.start >= span.end {
                        continue;
                    }
                }
                if span.start == last.end && last.can_merge_with(&span) {
                    last.end = span.end;
                    if span.updated_at.is_some() {
                        last.updated_at = span.updated_at;
                    }
                    last.quote = None;
                    continue;
                }
            }
            merged.push(span);
        }
        self.spans = merged;
    }
}

/// 按字符偏移区间切片字符串。
fn slice_chars(text: &str, range: Range<usize>) -> &str {
    if range.start >= range.end {
        return "";
    }
    let start_byte = char_to_byte(text, range.start);
    let end_byte = char_to_byte(text, range.end);
    &text[start_byte..end_byte]
}

/// 将 `char` 偏移转换为 UTF-8 字节偏移（超出范围时返回字符串总字节数）。
fn char_to_byte(text: &str, char_offset: usize) -> usize {
    if char_offset == 0 {
        return 0;
    }
    text.char_indices()
        .nth(char_offset)
        .map_or(text.len(), |(byte, _)| byte)
}

/// 在 `text` 中搜索 `quote.exact`，按前后文匹配度与到 `hint_start` 的距离选出最佳起始字符偏移。
fn locate_quote(text: &str, quote: &TextQuote, hint_start: usize) -> Option<usize> {
    if quote.exact.is_empty() {
        return None;
    }
    let mut best: Option<(usize, usize, usize)> = None;
    let exact_chars = quote.exact.chars().count();
    let mut search_from = 0usize;

    while let Some(rel_byte) = text[search_from..].find(&quote.exact) {
        let match_byte = search_from + rel_byte;
        let start_char = text[..match_byte].chars().count();
        let end_char = start_char + exact_chars;

        let prefix_score = common_suffix_chars(
            &quote.prefix,
            slice_chars(
                text,
                start_char.saturating_sub(QUOTE_CONTEXT_LIMIT)..start_char,
            ),
        );
        let suffix_score = common_prefix_chars(
            &quote.suffix,
            slice_chars(
                text,
                end_char..(end_char + QUOTE_CONTEXT_LIMIT).min(text.chars().count()),
            ),
        );
        let score = prefix_score + suffix_score;
        let dist = start_char.abs_diff(hint_start);

        let better = match best {
            None => true,
            Some((best_score, best_dist, _)) => {
                score > best_score || (score == best_score && dist < best_dist)
            }
        };
        if better {
            best = Some((score, dist, start_char));
        }

        let Some(first) = text[match_byte..].chars().next() else {
            break;
        };
        search_from = match_byte + first.len_utf8();
    }

    best.map(|(_, _, start)| start)
}

fn common_prefix_chars(a: &str, b: &str) -> usize {
    a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count()
}

fn common_suffix_chars(a: &str, b: &str) -> usize {
    a.chars()
        .rev()
        .zip(b.chars().rev())
        .take_while(|(x, y)| x == y)
        .count()
}

/// 按 LF / CRLF / CR 切分各行，保留每行末尾的换行符（与 `diff.rs` 的规则一致）。
fn split_lines_with_eol(text: &str) -> Vec<&str> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut start = 0;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\n' => {
                out.push(&text[start..=i]);
                i += 1;
                start = i;
            }
            b'\r' => {
                if bytes.get(i + 1) == Some(&b'\n') {
                    i += 2;
                } else {
                    i += 1;
                }
                out.push(&text[start..i]);
                start = i;
            }
            _ => i += 1,
        }
    }
    if start < bytes.len() {
        out.push(&text[start..]);
    }
    out
}

/// 返回每一行的起始字符偏移，末尾附带总字符数，便于将行区间直接转为字符区间。
fn line_char_starts(lines: &[&str]) -> Vec<usize> {
    let mut starts = Vec::with_capacity(lines.len() + 1);
    let mut acc = 0usize;
    starts.push(0);
    for line in lines {
        acc += line.chars().count();
        starts.push(acc);
    }
    starts
}

#[cfg(test)]
mod tests;
