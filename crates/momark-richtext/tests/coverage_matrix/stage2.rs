//! 阶段 2 行为覆盖矩阵：多行行内格式、代码块缩进、中间态隔离、ZWJ Emoji 与 CRLF 组合回归。

use momark_core::{EditKind, Transaction, movement};

use super::*;

#[test]
fn m2_x_inline_format_handles_multiline_prose_and_rejects_code_or_tables() {
    let doc = "# 标题\n\n- 列表一\n- **列表二**\n\n```\ncode\n```";
    let rope = Rope::from_str(doc);
    let parsed = markdown::parse(doc);
    let start = 2; // "标题"
    let list_end = rope.byte_to_char(doc.find("**\n").unwrap() + "**".len());
    assert!(commands::inline_format_available_in(
        &rope,
        Selection::new(start, list_end),
        Some(&parsed),
        None
    ));
    let plan = commands::plan_inline_format_in(
        &rope,
        Selection::new(start, list_end),
        Some(&parsed),
        None,
        "**",
        false,
    )
    .expect("跨行纯正文与列表选区应支持行内格式统一加粗");
    let (r1, _) = apply_edit_plan(doc, &plan);
    assert_eq!(
        r1.to_string(),
        "# **标题**\n\n- **列表一**\n- **列表二**\n\n```\ncode\n```"
    );
    // 全都已加粗后再次切换应整段取消加粗。
    let plan_off = commands::plan_inline_format_in(
        &r1,
        plan.selection,
        Some(&markdown::parse(&r1.to_string())),
        None,
        "**",
        false,
    )
    .unwrap();
    let (r2, _) = apply_edit_plan(&r1.to_string(), &plan_off);
    assert_eq!(
        r2.to_string(),
        "# 标题\n\n- 列表一\n- 列表二\n\n```\ncode\n```"
    );

    // 跨入代码块时拒绝格式化。
    let code_end = rope.len_chars();
    assert!(!commands::inline_format_available_in(
        &rope,
        Selection::new(start, code_end),
        Some(&parsed),
        None
    ));
    assert!(
        commands::plan_inline_format_in(
            &rope,
            Selection::new(start, code_end),
            Some(&parsed),
            None,
            "**",
            false,
        )
        .is_none()
    );
}

#[test]
fn m1_x_fenced_enter_and_tab_indent_preserve_indent_crlf_and_protect_fences() {
    let doc = "```rust\n    fn main() {\n        let x = 1;\n    }\n```\n";
    let rope = Rope::from_str(doc);
    let parsed = markdown::parse(doc);
    let bridge = SourceBridge::new(&rope, &parsed, 1, Some(1));
    let caret_brace = rope.byte_to_char(doc.find('{').unwrap() + 1);
    let fenced = bridge.fenced_at(doc.find('{').unwrap()).unwrap();

    // Enter 在代码块内容行继承当前行 4 空格缩进。
    let enter_plan =
        commands::plan_fenced_enter(&rope, &fenced, Selection::point(caret_brace), false).unwrap();
    let (after_enter, enter_sel) = apply_edit_plan(doc, &enter_plan);
    assert_eq!(
        after_enter.to_string(),
        "```rust\n    fn main() {\n    \n        let x = 1;\n    }\n```\n"
    );
    assert_eq!(enter_sel, Selection::point(caret_brace + 5));

    // 多行 Tab 缩进 + ⇧Tab 减少缩进，不波及开闭围栏行。
    let a = rope.byte_to_char(doc.find("fn main").unwrap());
    let b = rope.byte_to_char(doc.find("let x = 1;").unwrap() + "let x = 1;".len());
    let indent_plan = commands::plan_fenced_indent(
        &rope,
        &fenced,
        Selection::new(a, b),
        false,
        "    ",
        4,
        false,
    )
    .unwrap()
    .unwrap();
    let (indented, indented_sel) = apply_edit_plan(doc, &indent_plan);
    assert_eq!(
        indented.to_string(),
        "```rust\n        fn main() {\n            let x = 1;\n    }\n```\n"
    );
    let p_indented = markdown::parse(&indented.to_string());
    let f_indented = SourceBridge::new(&indented, &p_indented, 1, Some(1))
        .fenced_at(10)
        .unwrap();
    let outdent_plan =
        commands::plan_fenced_indent(&indented, &f_indented, indented_sel, true, "    ", 4, false)
            .unwrap()
            .unwrap();
    let (restored, restored_sel) = apply_edit_plan(&indented.to_string(), &outdent_plan);
    assert_eq!(restored.to_string(), doc);
    assert_eq!(restored_sel, Selection::new(a, b));

    // 开闭围栏行上的 Tab 消费而不修改围栏本身。
    let close_caret = rope.byte_to_char(doc.rfind("```").unwrap());
    assert_eq!(
        commands::plan_fenced_indent(
            &rope,
            &fenced,
            Selection::point(close_caret),
            false,
            "    ",
            4,
            false,
        ),
        Some(None)
    );

    // 引用内代码块维持 `> ` 前缀，并在 CRLF 下保持行尾一致。
    let quoted = "> ```rust\r\n>     code\r\n> ```\r\n";
    let q_rope = Rope::from_str(quoted);
    let q_parsed = markdown::parse(quoted);
    let q_fenced = SourceBridge::new(&q_rope, &q_parsed, 1, Some(1))
        .fenced_at(quoted.find("code").unwrap())
        .unwrap();
    let q_end = line_end(&q_rope, 1);
    let q_enter =
        commands::plan_fenced_enter(&q_rope, &q_fenced, Selection::point(q_end), true).unwrap();
    assert_eq!(q_enter.insert, "\n>     ");
}

#[test]
fn m6_1_zwj_emoji_grapheme_boundaries_never_split_across_movement_and_editing() {
    let text = "甲👨‍👩‍👧‍👦乙👩‍💻🇨🇳👍🏽\n";
    let rope = Rope::from_str(text);
    let mut expected_boundaries = vec![0usize];
    let mut char_acc = 0usize;
    for (_, g) in movement::grapheme_indices(text) {
        char_acc += g.chars().count();
        expected_boundaries.push(char_acc);
    }

    // 正反字素步进必须严格落在字素簇边界。
    let mut forward = vec![0usize];
    let mut cur = 0usize;
    while cur < rope.len_chars() {
        cur = movement::next_grapheme(&rope, cur);
        forward.push(cur);
    }
    assert_eq!(forward, expected_boundaries);

    let mut backward = vec![cur];
    while cur > 0 {
        cur = movement::prev_grapheme(&rope, cur);
        backward.push(cur);
    }
    backward.reverse();
    assert_eq!(backward, expected_boundaries);

    // 落入任何 ZWJ/肤色/旗帜簇内部的字符偏移必须捕捉回簇起点，绝不切裂。
    for pos in 0..=rope.len_chars() {
        let snapped = movement::snap_rope_to_grapheme(&rope, pos);
        assert!(
            expected_boundaries.contains(&snapped),
            "pos={pos} snapped={snapped} not in {expected_boundaries:?}"
        );
    }

    // visible_position 同样守住字素簇边界。
    let bold_zwj = "**👨‍👩‍👧‍👦**";
    let bw_rope = Rope::from_str(bold_zwj);
    let bw_parsed = markdown::parse(bold_zwj);
    let mid_zwj = 2 + 3; // `**` 之后落入 👨‍👩‍👧‍👦 内部
    let settled = visible_position(&bw_rope, Some(&bw_parsed), None, true, mid_zwj, true, 0);
    assert_eq!(settled, 2, "不应落在 ZWJ 内部: {settled}");

    // 退格与向前删除整簇原子删去，不残留零宽连接符 `\u{200D}`。
    let family_end = expected_boundaries[2]; // `甲👨‍👩‍👧‍👦` 之后
    let opts = momark_core::edit::EditOptions {
        tab_width: 4,
        indent_unit: "    ",
        line_ending: "\n",
        indent_after: &[],
        tag_indent: false,
        line_comment: None,
        block_comment: None,
        single_quote_string: false,
    };
    let bs_tx =
        momark_core::edit::backspace(&rope, Selection::point(family_end), false, &opts).unwrap();
    let mut r_bs = rope.clone();
    bs_tx.apply(&mut r_bs);
    assert_eq!(r_bs.to_string(), "甲乙👩‍💻🇨🇳👍🏽\n");
    assert!(!r_bs.to_string().starts_with("甲\u{200D}"));

    let del_tx = momark_core::edit::delete_forward(&rope, Selection::point(1), false).unwrap();
    let mut r_del = rope.clone();
    del_tx.apply(&mut r_del);
    assert_eq!(r_del.to_string(), "甲乙👩‍💻🇨🇳👍🏽\n");
}

#[test]
fn m7_3_transient_unclosed_fence_and_dollar_isolation_in_editing() {
    let cases = [
        "前段\n\n```rust\n\n## 后续标题\n\n- 后续列表\n",
        "前段\n\n~~~\n\n正文不会被吞掉。\n",
        "$$\n\n普通正文。\n\n$$\na^2 + b^2 = c^2\n$$\n",
    ];
    for doc in cases {
        let md = markdown::parse(doc);
        assert!(
            md.blocks.len() >= 3,
            "中间态未闭合围栏或 $$ 不应吞没后续多块结构: {doc:?} -> {:?}",
            md.blocks
        );
        // 在后续段落末尾增量输入必须与全文重解析一致，不崩溃、不错位。
        let tail_at = doc.len().saturating_sub(4);
        let mut next = doc.to_owned();
        next.insert_str(tail_at, "补充");
        let line_of_byte = |b: usize| next.as_bytes()[..b].iter().filter(|&&c| c == b'\n').count();
        if let Some(inc) = reparse_local(
            &md,
            tail_at..tail_at,
            tail_at..tail_at + "补充".len(),
            next.len(),
            line_of_byte,
            |r| next[r].to_owned(),
        ) {
            assert_eq!(inc, markdown::parse(&next));
        }
    }
}

#[test]
fn m7_5_zwj_emoji_and_crlf_list_table_combo_workflow() {
    let initial = "- 甲👨‍👩‍👧‍👦\r\n- 乙👩‍💻\r\n\r\n| 旗 | 手势 |\r\n| --- | --- |\r\n| 🇨🇳 | 👍🏽 |\r\n";
    let mut rope = Rope::from_str(initial);
    let mut history = History::default();

    let assert_crlf_and_clean = |buf: &Rope| {
        let s = buf.to_string();
        assert!(
            !s.replace("\r\n", "").contains('\n'),
            "不得混入孤立 LF: {s:?}"
        );
        for (i, ch) in s.chars().enumerate() {
            if ch == '\u{200D}' {
                assert!(i > 0, "孤立 ZWJ 不得出现在开头: {s:?}");
            }
        }
    };

    // 1. 第二列表项按 Tab 缩进为子项，再在结尾回车续出一项。
    {
        let doc = rope.to_string();
        let parsed = markdown::parse(&doc);
        let at = doc.find("乙").unwrap();
        let leaf = SourceBridge::new(&rope, &parsed, 1, Some(1)).leaf_at(at);
        let plan = commands::plan_list_shift(
            &rope,
            Selection::point(rope.byte_to_char(at)),
            leaf.as_ref(),
            false,
        )
        .unwrap()
        .unwrap();
        let tx = Transaction::new(
            vec![Change {
                start: plan.replace.start,
                removed: rope.slice(plan.replace.clone()).to_string(),
                inserted: plan.insert.replace('\n', "\r\n"),
            }],
            Selection::point(rope.byte_to_char(at)),
            plan.selection,
            EditKind::Other,
        );
        tx.apply(&mut rope);
        history.push(tx);
        assert_crlf_and_clean(&rope);
    }

    // 2. 在表格末尾增加一行并确认 CRLF。
    {
        let doc = rope.to_string();
        let parsed = markdown::parse(&doc);
        let at = doc.find("👍🏽").unwrap();
        let leaf = SourceBridge::new(&rope, &parsed, 1, Some(1))
            .leaf_at(at)
            .unwrap();
        let step =
            commands::plan_table_step(&rope, &leaf, at + "👍🏽".len(), markdown::cells::Step::Down)
                .unwrap();
        let (tx, sel) = step.into_transaction(
            &rope,
            Selection::point(rope.byte_to_char(at)),
            LineEnding::CrLf,
        );
        let tx = tx.unwrap();
        tx.apply(&mut rope);
        history.push(tx);
        assert_eq!(sel.head, movement::snap_rope_to_grapheme(&rope, sel.head));
        assert_crlf_and_clean(&rope);
    }

    // 3. 选区删除第一项中的 👨‍👩‍👧‍👦 并确保包含完整簇，随后连续 Undo 无损回到初始文档。
    {
        let doc = rope.to_string();
        let start = rope.byte_to_char(doc.find("👨‍👩‍👧‍👦").unwrap());
        let end = movement::next_grapheme(&rope, start);
        let tx = Transaction::new(
            vec![Change {
                start,
                removed: rope.slice(start..end).to_string(),
                inserted: String::new(),
            }],
            Selection::new(start, end),
            Selection::point(start),
            EditKind::Other,
        );
        tx.apply(&mut rope);
        history.push(tx);
        assert!(!rope.to_string().contains("👨‍👩‍👧‍👦"));
        assert_crlf_and_clean(&rope);
    }

    while history.undo(&mut rope).is_some() {}
    assert_eq!(rope.to_string(), initial);
}
