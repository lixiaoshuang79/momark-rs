//! 「复制全部标注」交给 agent 的文本（移植自 1.x `store/annotation.ts` 的 `buildCopyText`，
//! 模板逐字一致）。
//!
//! 截断阈值按字符计（1.x 按 JS 字符串长度即 UTF-16 码元计；两者只在 BMP 以外的字符上有差别）。

use crate::types::AnnotationExportItem;

/// 条目之间的分隔线（32 个 U+2500）。
const SEPARATOR: &str = "────────────────────────────────";
const QUOTE_LIMIT: usize = 500;
const QUOTE_HEAD: usize = 240;
const QUOTE_TAIL: usize = 240;
const BLOCK_LIMIT: usize = 300;
const BLOCK_HEAD: usize = 150;
const BLOCK_TAIL: usize = 150;

/// 围栏长度自适应：`max(3, 内容中最长连续反引号串 + 1)`。
pub fn fence_for(content: &str) -> String {
    let mut longest = 0;
    let mut run = 0;
    for c in content.chars() {
        if c == '`' {
            run += 1;
            longest = longest.max(run);
        } else {
            run = 0;
        }
    }
    "`".repeat((longest + 1).max(3))
}

fn head(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

fn tail(s: &str, n: usize) -> String {
    let count = s.chars().count();
    s.chars().skip(count.saturating_sub(n)).collect()
}

fn truncate_quote(quote: &str) -> (String, bool) {
    let len = quote.chars().count();
    if len <= QUOTE_LIMIT {
        return (quote.to_owned(), false);
    }
    (
        format!(
            "{}…（中间省略 {} 字）…{}",
            head(quote, QUOTE_HEAD),
            len - QUOTE_HEAD - QUOTE_TAIL,
            tail(quote, QUOTE_TAIL)
        ),
        true,
    )
}

fn truncate_block(block: &str) -> String {
    if block.chars().count() <= BLOCK_LIMIT {
        return block.to_owned();
    }
    format!("{}…{}", head(block, BLOCK_HEAD), tail(block, BLOCK_TAIL))
}

fn headline(item: &AnnotationExportItem, order: usize) -> String {
    if item.global {
        return format!("[{order}] 全局备注");
    }
    let section = if item.heading_path.is_empty() {
        "（无章节）".to_owned()
    } else {
        item.heading_path.join(" › ")
    };
    let line = match (item.line_start, item.line_end) {
        (Some(a), Some(b)) if a == b => format!(" ｜ L{a}"),
        (Some(a), Some(b)) => format!(" ｜ L{a}–L{b}"),
        (Some(a), None) => format!(" ｜ L{a}"),
        _ => String::new(),
    };
    format!("[{order}] {section}{line}")
}

/// 生成复制文本。`pathname` 为空表示未保存的文档。
pub fn build_copy_text(items: &[AnnotationExportItem], pathname: &str) -> String {
    let main: Vec<&AnnotationExportItem> = items.iter().filter(|i| !i.orphaned).collect();
    let orphaned: Vec<&AnnotationExportItem> = items.iter().filter(|i| i.orphaned).collect();
    let mut out: Vec<String> = Vec::new();
    out.push("【文档标注】".to_owned());
    out.push(if pathname.is_empty() {
        "文件：（未保存文档，尚未落盘）".to_owned()
    } else {
        format!("文件：{pathname}")
    });
    out.push(format!("共 {} 条", main.len()));
    out.push("定位以「原文」为准；行号基于复制时的版本，可能已偏移。".to_owned());

    for (index, item) in main.iter().enumerate() {
        out.push(String::new());
        out.push(SEPARATOR.to_owned());
        out.push(headline(item, index + 1));
        if item.global {
            out.push(format!("修改要求：{}", item.note));
            continue;
        }
        let (quote, truncated) = truncate_quote(&item.quote);
        let fence = fence_for(&quote);
        out.push("原文：".to_owned());
        out.push(format!("{fence}text"));
        out.push(quote);
        out.push(fence);
        if truncated && let (Some(a), Some(b)) = (item.line_start, item.line_end) {
            out.push(format!("完整范围：L{a}–L{b}（共 {} 行）", b - a + 1));
        }
        let block = &item.block_text;
        if !block.is_empty() && *block != item.quote {
            let shown = truncate_block(block);
            let fence = fence_for(&shown);
            out.push("所在段落：".to_owned());
            out.push(format!("{fence}markdown"));
            out.push(shown);
            out.push(fence);
        }
        if item.fragment {
            out.push("引文为片段，以所在段落为准。".to_owned());
        }
        out.push(format!("修改要求：{}", item.note));
    }

    if !orphaned.is_empty() {
        out.push(String::new());
        out.push(format!(
            "（另有 {} 条标注的原文已不存在，见文末附录）",
            orphaned.len()
        ));
        out.push(String::new());
        out.push(SEPARATOR.to_owned());
        out.push("附录：原文已删除的标注".to_owned());
        for (index, item) in orphaned.iter().enumerate() {
            let (quote, _) = truncate_quote(&item.quote);
            let fence = fence_for(&quote);
            let letter = char::from(b'A' + (index % 26) as u8);
            let section = if item.heading_path.is_empty() {
                String::new()
            } else {
                format!("{} ｜ ", item.heading_path.join(" › "))
            };
            out.push(format!("[{letter}] {section}原引文："));
            out.push(format!("{fence}text"));
            out.push(quote);
            out.push(fence);
            out.push(format!("修改要求：{}", item.note));
        }
    }
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(quote: &str, note: &str) -> AnnotationExportItem {
        AnnotationExportItem {
            id: "a".into(),
            index: 0,
            heading_path: vec!["第一章 概述".into()],
            line_start: Some(3),
            line_end: Some(3),
            quote: quote.into(),
            block_text: "用户可以在任意页面切换角色，系统根据当前角色实时刷新权限。".into(),
            note: note.into(),
            orphaned: false,
            fragment: false,
            global: false,
        }
    }

    #[test]
    fn template_matches_1x() {
        let text = build_copy_text(
            &[item("用户可以在任意页面切换角色", "改成「随时」")],
            "/tmp/a.md",
        );
        let expected = [
            "【文档标注】",
            "文件：/tmp/a.md",
            "共 1 条",
            "定位以「原文」为准；行号基于复制时的版本，可能已偏移。",
            "",
            SEPARATOR,
            "[1] 第一章 概述 ｜ L3",
            "原文：",
            "```text",
            "用户可以在任意页面切换角色",
            "```",
            "所在段落：",
            "```markdown",
            "用户可以在任意页面切换角色，系统根据当前角色实时刷新权限。",
            "```",
            "修改要求：改成「随时」",
        ]
        .join("\n");
        assert_eq!(text, expected);
    }

    #[test]
    fn fences_grow_past_backticks_and_long_quotes_are_cut() {
        assert_eq!(fence_for("a ``` b"), "````");
        assert_eq!(fence_for("plain"), "```");
        let long = "字".repeat(600);
        let (cut, truncated) = truncate_quote(&long);
        assert!(truncated && cut.contains("（中间省略 120 字）"));
        let mut orphan = item("旧句子", "删掉");
        orphan.orphaned = true;
        let text = build_copy_text(&[orphan], "");
        assert!(text.contains("文件：（未保存文档，尚未落盘）"));
        assert!(text.contains("共 0 条"));
        assert!(text.contains("[A] 第一章 概述 ｜ 原引文："));
    }
}
