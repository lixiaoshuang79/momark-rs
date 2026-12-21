//! 文档级检索索引（对应 1.x `packages/muya/src/annotation/docIndex.ts`）。
//!
//! 历史检视要对几十到几百条归档标注逐条重定位：每条都会走「全文精确 → 全文模糊
//! → 段落级相似度」。本模块把与单条标注无关的预计算（内容块列表、路径索引、
//! 归一化文本、2-gram 计数、前 [`BLOCK_COMPARE_MAX`] 字特征与前后邻接块文本）
//! 惰性缓存，同一版本文档内所有条目共用。

use crate::anchor::{Bigram, NormalizedText, gram_counts, gram_intersection, normalize_text};
use crate::markdown::{ContentBlock, MarkdownDoc};
use crate::utf16::take_prefix_utf16;
use std::cell::OnceCell;
use std::collections::HashMap;

/// 段落级兜底比对（原句被整句改写）：块文本参与比对的最大长度（UTF-16 码元）。
pub const BLOCK_COMPARE_MAX: usize = 2000;

/// 预计算好的 2-gram 特征包（用于 [`dice_from_grams`]）。
#[derive(Debug, Clone)]
pub struct GramProfile {
    /// 归一化后的字符序列。
    pub chars: Vec<char>,
    /// 2-gram 多重集计数。
    pub grams: HashMap<Bigram, usize>,
}

impl GramProfile {
    /// 从归一化后的字符序列构造 2-gram 特征。
    pub fn from_chars(chars: Vec<char>) -> Self {
        let grams = gram_counts(&chars);
        Self { chars, grams }
    }

    /// 归一化字符长度。
    #[inline]
    pub fn len(&self) -> usize {
        self.chars.len()
    }

    /// 是否为空。
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.chars.is_empty()
    }
}

/// 索引中的单个内容块条目（惰性缓存归一化、2-gram 与段落头特征）。
#[derive(Debug)]
pub struct IndexedBlock {
    /// 在 [`MarkdownDoc::blocks`] 中的序号（0-based）。
    pub ordinal: usize,
    /// 块路径的字符串键。
    pub key: String,
    /// 块名（如 `"paragraph.content"`）。
    pub block_name: String,
    /// 块内源码文本副本。
    pub text: String,
    normalized: OnceCell<NormalizedText>,
    grams: OnceCell<HashMap<Bigram, usize>>,
    head: OnceCell<GramProfile>,
}

impl IndexedBlock {
    fn new(block: &ContentBlock) -> Self {
        Self {
            ordinal: block.ordinal,
            key: block.path_key.clone(),
            block_name: block.block_name.clone(),
            text: block.text.clone(),
            normalized: OnceCell::new(),
            grams: OnceCell::new(),
            head: OnceCell::new(),
        }
    }

    /// 整块文本的归一化结果与偏移映射（惰性计算）。
    pub fn normalized(&self) -> &NormalizedText {
        self.normalized.get_or_init(|| normalize_text(&self.text))
    }

    /// 整块归一化文本的 2-gram 计数（模糊匹配上界剪枝用）。
    pub fn grams(&self) -> &HashMap<Bigram, usize> {
        self.grams
            .get_or_init(|| gram_counts(&self.normalized().chars))
    }

    /// 块文本前 [`BLOCK_COMPARE_MAX`] 字的归一化文本与 2-gram（段落级比对用）。
    pub fn head(&self) -> &GramProfile {
        self.head.get_or_init(|| {
            let prefix = take_prefix_utf16(&self.text, BLOCK_COMPARE_MAX);
            let norm = normalize_text(prefix);
            GramProfile::from_chars(norm.chars)
        })
    }
}

/// 文档级共享检索索引（只读，对应 1.x `DocIndex`）。
#[derive(Debug)]
pub struct DocIndex {
    blocks: Vec<IndexedBlock>,
    by_key: HashMap<String, usize>,
}

impl DocIndex {
    /// 从已解析的 [`MarkdownDoc`] 构建共享索引。
    pub fn new(doc: &MarkdownDoc) -> Self {
        let doc_blocks = doc.blocks();
        let mut blocks = Vec::with_capacity(doc_blocks.len());
        let mut by_key = HashMap::with_capacity(doc_blocks.len());
        for block in doc_blocks {
            let idx = blocks.len();
            by_key.insert(block.path_key.clone(), idx);
            blocks.push(IndexedBlock::new(block));
        }
        Self { blocks, by_key }
    }

    /// 所有索引条目（按文档顺序）。
    pub fn blocks(&self) -> &[IndexedBlock] {
        &self.blocks
    }

    /// 按路径键查索引条目。
    pub fn entry(&self, key: &str) -> Option<&IndexedBlock> {
        self.by_key.get(key).and_then(|&i| self.blocks.get(i))
    }

    /// 按路径键查内容块序号。
    pub fn ordinal_of(&self, key: &str) -> Option<usize> {
        self.by_key.get(key).copied()
    }

    /// 某内容块在文档上下文中的前 / 后一个内容块文本（无则 `None`）。
    pub fn neighbors(&self, ordinal: usize) -> (Option<&str>, Option<&str>) {
        let prev = ordinal
            .checked_sub(1)
            .and_then(|i| self.blocks.get(i))
            .map(|b| b.text.as_str());
        let next = self.blocks.get(ordinal + 1).map(|b| b.text.as_str());
        (prev, next)
    }
}

/// 与 [`crate::anchor::dice_coefficient`] 逐分支等价的预计算版本
/// （对应 1.x `docIndex.ts:diceFromGrams`）。
pub fn dice_from_grams(a: &GramProfile, b: &GramProfile) -> f64 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    if a.len() < 2 || b.len() < 2 {
        return if a.chars == b.chars { 1.0 } else { 0.0 };
    }
    let inter = gram_intersection(&a.grams, &b.grams);
    (2 * inter) as f64 / ((a.len() - 1) + (b.len() - 1)) as f64
}

/// Dice 系数仅由长度决定的上界：交集不会超过较短一方的 2-gram 总数
/// （对应 1.x `docIndex.ts:diceUpperBound`）。
pub fn dice_upper_bound(length_a: usize, length_b: usize) -> f64 {
    if length_a < 2 || length_b < 2 {
        return if length_a > 0 && length_b > 0 {
            1.0
        } else {
            0.0
        };
    }
    let a = length_a - 1;
    let b = length_b - 1;
    (2 * a.min(b)) as f64 / (a + b) as f64
}
