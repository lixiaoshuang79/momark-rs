//! 「标注时 ↔ 现在」的纯数据比对与字符级差异（对应 1.x
//! `packages/muya/src/annotation/snapshotCompare.ts`）。
//!
//! 三个维度分开判定：
//! - `text`：渲染后纯文本（`plain`）发生变化（折叠空白后不等）；
//! - `format`：纯文本未变、源码（`text`）变了（加粗 / 行内代码 / 链接等行内标记）；
//! - `block`：块类型或其属性变了（标题级别、列表 ↔ 段落、有序 ↔ 无序、引用、代码语言、
//!   任务勾选、表头 ↔ 表体）。
//!
//! 仅标注段之外的上下文变了时算 `unchanged`，同时置 `context = true`。

use crate::types::{AnnotationSnapshot, InspectMatch, SnapshotKind};
use crate::utf16::utf16_len;
use serde::{Deserialize, Serialize};

/// 参与逐字比对的最大长度（UTF-16 码元，对应 1.x `DIFF_MAX`）。
const DIFF_MAX: usize = 4000;

/// 差异片段的操作类型（与 1.x `fast-diff` 的 `-1 | 0 | 1` 数值语义一致）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DiffOp {
    /// 删除（`-1`）。
    Delete,
    /// 相同（`0`）。
    Equal,
    /// 新增（`1`）。
    Insert,
}

impl DiffOp {
    /// 返回与 1.x JSON 一致的数字编码（`-1` / `0` / `1`）。
    pub fn as_i8(self) -> i8 {
        match self {
            Self::Delete => -1,
            Self::Equal => 0,
            Self::Insert => 1,
        }
    }
}

impl Serialize for DiffOp {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_i8(self.as_i8())
    }
}

impl<'de> Deserialize<'de> for DiffOp {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let v = i8::deserialize(deserializer)?;
        match v {
            -1 => Ok(Self::Delete),
            0 => Ok(Self::Equal),
            1 => Ok(Self::Insert),
            other => Err(serde::de::Error::custom(format!("invalid DiffOp: {other}"))),
        }
    }
}

/// 逐字差异的一个连续片段（对应 1.x `IDiffSegment`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffSegment {
    /// 操作类型：`-1` 删除、`0` 相同、`1` 新增。
    pub op: DiffOp,
    /// 片段文本。
    pub text: String,
}

/// 比对总状态（对应 1.x `TCompareStatus`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CompareStatus {
    /// 标注段本身未改动（可能带 `context = true` 表示周围上下文变了）。
    Unchanged,
    /// 标注段发生了文字、格式或块级变化。
    Changed,
    /// 原句被整句改写（段落级对应）。
    Rewritten,
    /// 原文已删除。
    Deleted,
}

/// 历史比对结果（对应 1.x `ISnapshotComparison`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapshotComparison {
    /// 总状态。
    pub status: CompareStatus,
    /// 纯文本是否变化。
    pub text: bool,
    /// 行内格式是否变化。
    pub format: bool,
    /// 块类型或属性是否变化。
    pub block: bool,
    /// 仅上下文变化标记。
    pub context: bool,
    /// 纯文本差异片段（仅文字变化且在长度上限内时给出）。
    pub diff: Option<Vec<DiffSegment>>,
}

fn collapse_space(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// 块级「样子」指纹（对应 1.x `styleKeyOf`）。
///
/// 当 `coarse` 为 `true`（任一方为 v2 反推的 `legacy` 快照）时，将 `paragraph` / `list`
/// / `task` / `quote` / `footnote` 视为同一文本族，仅比较块族与标题级别。
pub fn style_key_of(snapshot: &AnnotationSnapshot, coarse: bool) -> String {
    let kind = snapshot.kind;
    if coarse {
        let family = match kind {
            SnapshotKind::Paragraph
            | SnapshotKind::List
            | SnapshotKind::Task
            | SnapshotKind::Quote
            | SnapshotKind::Footnote => "text",
            other => other.as_str(),
        };
        let level = if kind == SnapshotKind::Heading {
            snapshot.level.map(|l| l.to_string()).unwrap_or_default()
        } else {
            String::new()
        };
        return format!("{family}|{level}");
    }

    let list_type = if snapshot.trail.iter().any(|t| t == "order-list") {
        "ol"
    } else if snapshot.trail.iter().any(|t| t == "bullet-list") {
        "ul"
    } else if snapshot.trail.iter().any(|t| t == "task-list") {
        "task"
    } else {
        ""
    };

    let level = if kind == SnapshotKind::Heading {
        snapshot.level.map(|l| l.to_string()).unwrap_or_default()
    } else {
        String::new()
    };
    let lang = if kind == SnapshotKind::Code {
        snapshot.lang.as_deref().unwrap_or("")
    } else {
        ""
    };
    let checked = if kind == SnapshotKind::Task {
        if snapshot.checked.unwrap_or(false) {
            "true"
        } else {
            "false"
        }
    } else {
        ""
    };
    let table_role = if kind == SnapshotKind::Table {
        if snapshot.cell.is_some_and(|c| c.row == 0) {
            "th"
        } else {
            "td"
        }
    } else {
        ""
    };
    let quote = if snapshot.trail.iter().any(|t| t == "block-quote") {
        "quote"
    } else {
        ""
    };

    format!(
        "{}|{}|{}|{}|{}|{}|{}",
        kind.as_str(),
        level,
        lang,
        checked,
        table_role,
        quote,
        list_type
    )
}

/// 纯 Rust Myers O(ND) 字符级最小编辑脚本（前后公共前缀/后缀先剥离以加速）。
fn myers_char_diff(before: &[char], after: &[char]) -> Vec<DiffSegment> {
    let mut prefix = 0usize;
    let min_len = before.len().min(after.len());
    while prefix < min_len && before[prefix] == after[prefix] {
        prefix += 1;
    }

    let mut suffix = 0usize;
    while suffix < (min_len - prefix)
        && before[before.len() - 1 - suffix] == after[after.len() - 1 - suffix]
    {
        suffix += 1;
    }

    let mut out = Vec::new();
    if prefix > 0 {
        out.push(DiffSegment {
            op: DiffOp::Equal,
            text: before[..prefix].iter().collect(),
        });
    }

    let mid_a = &before[prefix..before.len() - suffix];
    let mid_b = &after[prefix..after.len() - suffix];

    if mid_a.is_empty() {
        if !mid_b.is_empty() {
            out.push(DiffSegment {
                op: DiffOp::Insert,
                text: mid_b.iter().collect(),
            });
        }
    } else if mid_b.is_empty() {
        out.push(DiffSegment {
            op: DiffOp::Delete,
            text: mid_a.iter().collect(),
        });
    } else {
        let mid_ops = myers_core(mid_a, mid_b);
        out.extend(mid_ops);
    }

    if suffix > 0 {
        out.push(DiffSegment {
            op: DiffOp::Equal,
            text: before[before.len() - suffix..].iter().collect(),
        });
    }

    out
}

fn myers_core(a: &[char], b: &[char]) -> Vec<DiffSegment> {
    let n = a.len();
    let m = b.len();
    let max = n + m;
    let offset = max as isize;
    let mut v = vec![0isize; 2 * max + 1];
    let mut trace: Vec<Vec<isize>> = Vec::new();

    'outer: for d in 0..=max {
        trace.push(v.clone());
        let d_i = d as isize;
        let mut k = -d_i;
        while k <= d_i {
            let idx = (k + offset) as usize;
            let mut x = if k == -d_i || (k != d_i && v[idx - 1] < v[idx + 1]) {
                v[idx + 1]
            } else {
                v[idx - 1] + 1
            };
            let mut y = x - k;
            while (x as usize) < n && (y as usize) < m && a[x as usize] == b[y as usize] {
                x += 1;
                y += 1;
            }
            v[idx] = x;
            if (x as usize) >= n && (y as usize) >= m {
                break 'outer;
            }
            k += 2;
        }
    }

    // 回溯编辑路径
    let mut rev_ops: Vec<(DiffOp, char)> = Vec::with_capacity(n + m);
    let mut x = n as isize;
    let mut y = m as isize;

    for (d, prev_v) in trace.iter().enumerate().rev() {
        let d_i = d as isize;
        let k = x - y;
        let idx = (k + offset) as usize;
        let prev_k = if k == -d_i || (k != d_i && prev_v[idx - 1] < prev_v[idx + 1]) {
            k + 1
        } else {
            k - 1
        };
        let prev_x = prev_v[(prev_k + offset) as usize];
        let prev_y = prev_x - prev_k;

        while x > prev_x && y > prev_y {
            x -= 1;
            y -= 1;
            rev_ops.push((DiffOp::Equal, a[x as usize]));
        }

        if d > 0 {
            if x == prev_x {
                y -= 1;
                rev_ops.push((DiffOp::Insert, b[y as usize]));
            } else {
                x -= 1;
                rev_ops.push((DiffOp::Delete, a[x as usize]));
            }
        }
    }

    rev_ops.reverse();

    // 合并相邻同类单字符为片段
    let mut segments: Vec<DiffSegment> = Vec::new();
    for (op, ch) in rev_ops {
        if let Some(last) = segments.last_mut()
            && last.op == op
        {
            last.text.push(ch);
        } else {
            segments.push(DiffSegment {
                op,
                text: ch.to_string(),
            });
        }
    }
    segments
}

/// 逐字差异 + 轻量语义清理（对应 1.x `snapshotCompare.ts:diffText`）。
///
/// 夹在两处改动之间、码点数 `< 2` 的「相同」碎片会并进改动区，避免中文改写被切成
/// 一字一段的斑马纹；随后合并连续改动区（删在前、增在后）与相邻相同段。
pub fn diff_text(before: &str, after: &str) -> Vec<DiffSegment> {
    let before_chars: Vec<char> = before.chars().collect();
    let after_chars: Vec<char> = after.chars().collect();
    let raw = myers_char_diff(&before_chars, &after_chars);

    let mut segments: Vec<DiffSegment> = Vec::with_capacity(raw.len());
    for (index, segment) in raw.iter().enumerate() {
        let is_gap = segment.op == DiffOp::Equal
            && index > 0
            && index + 1 < raw.len()
            && segment.text.chars().count() < 2
            && raw[index - 1].op != DiffOp::Equal
            && raw[index + 1].op != DiffOp::Equal;
        if is_gap {
            segments.push(DiffSegment {
                op: DiffOp::Delete,
                text: segment.text.clone(),
            });
            segments.push(DiffSegment {
                op: DiffOp::Insert,
                text: segment.text.clone(),
            });
        } else {
            segments.push(segment.clone());
        }
    }

    let mut merged: Vec<DiffSegment> = Vec::new();
    let mut removed = String::new();
    let mut added = String::new();
    let flush = |merged: &mut Vec<DiffSegment>, removed: &mut String, added: &mut String| {
        if !removed.is_empty() {
            merged.push(DiffSegment {
                op: DiffOp::Delete,
                text: std::mem::take(removed),
            });
        }
        if !added.is_empty() {
            merged.push(DiffSegment {
                op: DiffOp::Insert,
                text: std::mem::take(added),
            });
        }
    };

    for segment in segments {
        match segment.op {
            DiffOp::Equal => {
                flush(&mut merged, &mut removed, &mut added);
                if let Some(prev) = merged.last_mut()
                    && prev.op == DiffOp::Equal
                {
                    prev.text.push_str(&segment.text);
                } else if !segment.text.is_empty() {
                    merged.push(segment);
                }
            }
            DiffOp::Delete => removed.push_str(&segment.text),
            DiffOp::Insert => added.push_str(&segment.text),
        }
    }
    flush(&mut merged, &mut removed, &mut added);

    merged.retain(|s| !s.text.is_empty());
    merged
}

/// 比对一条历史标注的「标注时」与「现在」（对应 1.x `compareSnapshots`）。
pub fn compare_snapshots(
    origin: &AnnotationSnapshot,
    inspect_match: InspectMatch,
    now: Option<&AnnotationSnapshot>,
) -> SnapshotComparison {
    let mut result = SnapshotComparison {
        status: CompareStatus::Deleted,
        text: false,
        format: false,
        block: false,
        context: false,
        diff: None,
    };

    let Some(now) = now else {
        return result;
    };
    if inspect_match == InspectMatch::Missing {
        return result;
    }

    let coarse = origin.legacy.unwrap_or(false) || now.legacy.unwrap_or(false);
    result.block = style_key_of(origin, coarse) != style_key_of(now, coarse);

    let before = &origin.plain;
    let after = &now.plain;
    let before_len = utf16_len(before);
    let after_len = utf16_len(after);
    let diffable = before_len <= DIFF_MAX && after_len <= DIFF_MAX;

    if inspect_match == InspectMatch::Block {
        result.status = CompareStatus::Rewritten;
        result.text = true;
        if diffable && (after_len as f64) <= (before_len as f64) * 1.5 + 8.0 {
            result.diff = Some(diff_text(before, after));
        }
        return result;
    }

    result.text = collapse_space(before) != collapse_space(after);
    result.format = !result.text && origin.text != now.text;
    result.context = !result.text
        && !result.format
        && !result.block
        && !coarse
        && origin.markdown != now.markdown;
    result.status = if result.text || result.format || result.block {
        CompareStatus::Changed
    } else {
        CompareStatus::Unchanged
    };

    if result.text && diffable {
        result.diff = Some(diff_text(before, after));
    }

    result
}
