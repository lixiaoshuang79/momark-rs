//! 标注档的「历史」视图（1.x `annotationMode.vue` 的历史分组与 `annotationHistoryItem.vue`）。

use std::ops::Range;

use super::*;

/// 历史视图：按轮次分组。返回内容末尾 y。
pub(super) fn draw_history(
    app: &mut App,
    frame: &mut Frame<'_>,
    list: Rect,
    mut y: f32,
    clip: Rect,
) -> f32 {
    let c = app.ui_tokens.colors;
    let groups = app.annotation_history();
    if groups.is_empty() {
        let lh = 12.5 * 1.8;
        for (i, line) in ["历史里还没有内容，", "归档后的标注会按轮次收在这里"]
            .iter()
            .enumerate()
        {
            let row = Rect::new(list.x, y + 34.0 + lh * i as f32, list.w, lh);
            let w = frame.measure(FontKind::Ui, 12.5, line);
            txt(
                frame,
                app,
                (FontKind::Ui, 12.5, None),
                (row.x + (row.w - w) / 2.0).round(),
                row,
                line,
                c.muted,
                clip,
            );
        }
        return y + 38.0 * 2.0 + lh * 2.0;
    }
    y = draw_only_changed_toggle(app, frame, list, y, clip);
    let only_changed = app.annotations.ui.only_changed;
    let latest = groups.first().map(|g| g.round);
    for group in &groups {
        let open = app.history_round_open(group.round, latest);
        let head = Rect::new(list.x, y, list.w, 10.0 * 2.0 + 18.0);
        let hit = PanelHit::AnnRound(group.round);
        let del_hit = PanelHit::AnnRoundDelete(group.round);
        let hov = hovered(app, hit) || hovered(app, del_hit);
        if hov {
            frame.rect_clipped(head, c.hover, 0.0, clip);
        }
        svg_icon(
            frame,
            if open { &I_CHEV_OPEN } else { &I_CHEV },
            (head.x + 12.0, head.y + (head.h - 12.0) / 2.0),
            12.0,
            c.muted,
            clip,
        );
        let name = if group.round > 0 {
            format!("第 {} 轮", group.round)
        } else {
            "早期标注".to_owned()
        };
        let mut x = head.x + 12.0 + 12.0 + 5.0;
        x = txt(
            frame,
            app,
            (FontKind::Ui, 12.0, Some(W500)),
            x,
            head,
            &name,
            c.ink,
            clip,
        );
        let meta = format!(" · {} · {} 条", format_time(group.at), group.items.len());
        txt(
            frame,
            app,
            (FontKind::Ui, 11.5, None),
            x + 5.0,
            head,
            &meta,
            c.muted,
            clip,
        );
        if hov {
            let label = "整组删除";
            let w = frame.measure(FontKind::Ui, 11.0, label);
            let r = Rect::new(head.right() - 12.0 - w, head.y, w, head.h);
            let color = if hovered(app, del_hit) {
                c.danger
            } else {
                c.faint
            };
            txt(
                frame,
                app,
                (FontKind::Ui, 11.0, None),
                r.x,
                r,
                label,
                color,
                clip,
            );
            app.hits.right_panel.push((r.intersect(clip), del_hit));
        }
        app.hits.right_panel.push((head.intersect(clip), hit));
        y = head.bottom();

        // 每轮摘要：改 n · 改写 n · 未改 n · 删 n。
        let mut summary: Vec<(String, Color)> = Vec::new();
        for (status, label, color) in [
            (HistoryStatus::Changed, "改", c.success),
            (HistoryStatus::Rewritten, "改写", c.success),
            (HistoryStatus::Unchanged, "未改", c.warn),
            (HistoryStatus::Deleted, "删", c.danger),
        ] {
            let n = group.items.iter().filter(|i| i.status == status).count();
            if n > 0 {
                summary.push((format!("{label} {n}"), color));
            }
        }
        if !summary.is_empty() {
            let row = Rect::new(list.x + 28.0, y - 4.0, list.w - 40.0, 16.0);
            let mut sx = row.x;
            for (text, dot) in &summary {
                let cy = row.y + row.h / 2.0;
                frame.rect_clipped(Rect::new(sx, cy - 3.0, 6.0, 6.0), *dot, 3.0, clip);
                sx = txt(
                    frame,
                    app,
                    (FontKind::Ui, 11.0, None),
                    sx + 10.0,
                    row,
                    text,
                    c.muted,
                    clip,
                ) + 10.0;
            }
            y = row.bottom() + 8.0;
        }
        if open {
            // 「只看有变化」隐藏的是「未改动」——删除、改写、待比对都要留着（1.x
            // `visibleItems`）。
            let visible: Vec<&crate::app::annotations::HistoryItem> = group
                .items
                .iter()
                .filter(|i| !only_changed || i.status != HistoryStatus::Unchanged)
                .collect();
            if visible.is_empty() {
                let text = "这一轮没有变化的条目";
                let row = Rect::new(list.x + 26.0, y + 4.0, list.w - 38.0, 12.0 * 1.7);
                txt(
                    frame,
                    app,
                    (FontKind::Ui, 12.0, None),
                    row.x,
                    row,
                    text,
                    c.faint,
                    clip,
                );
                y = row.bottom() + 8.0;
            } else {
                for (i, item) in visible.iter().enumerate() {
                    if i > 0 {
                        frame.rect_clipped(Rect::new(list.x, y, list.w, 1.0), c.line, 0.0, clip);
                    }
                    y = draw_history_item(app, frame, list, y, item, clip);
                }
            }
        }
        frame.rect_clipped(Rect::new(list.x, y - 1.0, list.w, 1.0), c.line, 0.0, clip);
    }
    // 保留说明。
    let text = "历史保留最近 20 轮 / 500 条，超出的自动清理";
    let row = Rect::new(list.x, y + 12.0, list.w, 11.0 * 1.7);
    let w = frame.measure(FontKind::Ui, 11.0, text);
    txt(
        frame,
        app,
        (FontKind::Ui, 11.0, None),
        (row.x + (row.w - w) / 2.0).round(),
        row,
        text,
        c.faint,
        clip,
    );
    row.bottom() + 12.0
}

/// 「只看有变化」开关（1.x `.hist-filter`）：小漏斗图标 + 文字，打开时淡强调色底。
fn draw_only_changed_toggle(app: &mut App, frame: &mut Frame<'_>, list: Rect, y: f32, clip: Rect) -> f32 {
    use crate::app::right_panel::PanelHit;
    const FUNNEL: SvgIcon = SvgIcon {
        stroke_width: 1.3,
        shapes: &[Shape::Path("M2.5 3.5h11l-4.2 5v4l-2.6 1.2V8.5z")],
    };
    let c = app.ui_tokens.colors;
    let on = app.annotations.ui.only_changed;
    let hit = PanelHit::AnnOnlyChanged;
    let hov = hovered(app, hit);
    let label = "只看有变化";
    let w = frame.measure(FontKind::Ui, 11.5, label) + 12.0 + 14.0 + 6.0;
    let r = Rect::new(list.x, y, w, 22.0);
    if on {
        frame.rect_clipped(r, mix(c.accent, 0.14), 6.0, clip);
    } else if hov {
        frame.rect_clipped(r, c.hover, 6.0, clip);
    }
    outline(frame, r, 6.0, if on { mix(c.accent, 0.4) } else { c.line }, clip);
    let fg = if on { c.accent } else { c.muted };
    svg_icon(frame, &FUNNEL, (r.x + 12.0, r.y + r.h / 2.0), 11.0, fg, clip);
    txt(
        frame,
        app,
        (FontKind::Ui, 11.5, None),
        r.x + 20.0,
        r,
        label,
        fg,
        clip,
    );
    app.hits.right_panel.push((r.intersect(clip), hit));
    r.bottom() + 8.0
}

fn format_time(ms: u64) -> String {
    if ms == 0 {
        return String::new();
    }
    let secs = (ms / 1000) as i64;
    #[cfg(unix)]
    let (_, mo, d, h, m, _) = crate::system::local_time_from_secs(secs);
    #[cfg(not(unix))]
    let (mo, d, h, m) = {
        let days = secs.div_euclid(86_400);
        let rem = secs.rem_euclid(86_400);
        let z = days + 719_468;
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let mo = if mp < 10 { mp + 3 } else { mp - 9 };
        (mo, d, rem / 3600, (rem % 3600) / 60)
    };
    format!("{mo:02}-{d:02} {h:02}:{m:02}")
}

/// 「现在」一侧面板的内容：原文已删除时是固定提示文字，否则是带样式的对照片段。
enum NowPane<'a> {
    Deleted,
    Snippet(Vec<Range<usize>>, &'a HistorySnippet),
}

/// 一条历史（1.x `.hc-item`）。返回底 y。
fn draw_history_item(
    app: &mut App,
    frame: &mut Frame<'_>,
    list: Rect,
    y: f32,
    item: &crate::app::annotations::HistoryItem,
    clip: Rect,
) -> f32 {
    let c = app.ui_tokens.colors;
    let index = u16::try_from(app.annotations.ui.ids.len()).unwrap_or(u16::MAX);
    app.annotations.ui.ids.push(item.annotation.id.clone());
    let x = list.x + 26.0;
    let w = (list.right() - 12.0 - x).max(10.0);
    let hov = matches!(
        app.pointer.hover,
        Hover::RightPanel(
            PanelHit::AnnHistory(i)
                | PanelHit::AnnHistoryLocate(i)
                | PanelHit::AnnHistoryRestore(i)
                | PanelHit::AnnHistoryDelete(i)
        ) if i == index
    );
    let global = item.status == HistoryStatus::Global;
    // 量高度。
    let note_lh = (12.5_f32 * 1.6).round();
    let note = wrap(frame, FontKind::Ui, 12.5, &item.annotation.note, w, 6);
    let two = list.w >= 460.0 && item.now.is_some() && item.status != HistoryStatus::Unchanged;
    let pane_w = if two { (w - 6.0) / 2.0 } else { w };
    let pane_lh = (12.5_f32 * 1.6).round();
    let pane_lines = |frame: &mut Frame<'_>, snippet: &HistorySnippet| {
        wrap_snippet(frame, &snippet.inline.text, pane_w - 16.0, 6)
    };
    let before = item
        .before
        .as_ref()
        .map(|s| (pane_lines(frame, s), s));
    let single = item.status == HistoryStatus::Unchanged || item.status == HistoryStatus::Pending;
    let now: Option<NowPane<'_>> = if global || single {
        None
    } else if item.status == HistoryStatus::Deleted {
        Some(NowPane::Deleted)
    } else {
        item.now
            .as_ref()
            .map(|s| NowPane::Snippet(pane_lines(frame, s), s))
    };
    let pane_h = |lines: usize| 21.0 + 12.0 + lines as f32 * pane_lh;
    let mut h = 10.0 + 18.0 + 4.0 + note.len() as f32 * note_lh + 7.0;
    if !global {
        let bh = before.as_ref().map_or(0.0, |(l, _)| pane_h(l.len()));
        let nh = match &now {
            Some(NowPane::Deleted) => pane_h(1),
            Some(NowPane::Snippet(l, _)) => pane_h(l.len()),
            None => 0.0,
        };
        h += if two {
            bh.max(nh)
        } else {
            bh + if now.is_some() { 6.0 + nh } else { 0.0 }
        } + 6.0;
    }
    let diff = item
        .comparison
        .as_ref()
        .and_then(|cmp| cmp.diff.clone())
        .filter(|d| !d.is_empty());
    let diff_lines = diff.as_ref().map(|segs| {
        let text: String = segs.iter().map(|s| s.text.as_str()).collect();
        wrap(frame, FontKind::Ui, 12.0, &format!("改动  {text}"), w, 4).len()
    });
    if let Some(n) = diff_lines {
        h += n as f32 * (12.0_f32 * 1.7).round() + 6.0;
    }
    h += 21.0 + 10.0;
    let rect = Rect::new(list.x, y, list.w, h.round());
    if rect.bottom() < clip.y || rect.y > clip.bottom() {
        return rect.bottom();
    }
    if hov && !global {
        frame.rect_clipped(rect, mix(c.hover, 0.6), 0.0, clip);
    }
    // 顶行：[n]、状态。
    let top = Rect::new(x, y + 10.0, w, 18.0);
    let mut tx = x;
    if let Some(n) = item.annotation.sent_index {
        tx = txt(
            frame,
            app,
            (FontKind::Ui, 11.0, None),
            tx,
            top,
            &format!("[{n}]"),
            c.faint,
            clip,
        ) + 6.0;
    }
    let (dot, color) = match item.status {
        HistoryStatus::Changed | HistoryStatus::Rewritten => (c.success, c.ink),
        HistoryStatus::Unchanged => (c.warn, c.muted),
        HistoryStatus::Deleted => (c.danger, c.danger),
        HistoryStatus::Global => (c.accent, c.muted),
        HistoryStatus::Pending => (c.faint, c.muted),
    };
    let cy = top.y + top.h / 2.0;
    frame.rect_clipped(Rect::new(tx, cy - 3.0, 6.0, 6.0), dot, 3.0, clip);
    tx = txt(
        frame,
        app,
        (FontKind::Ui, 11.0, Some(W500)),
        tx + 10.0,
        top,
        item.status.label(),
        color,
        clip,
    ) + 6.0;
    if let Some(cmp) = &item.comparison {
        let mut facets: Vec<String> = Vec::new();
        if cmp.text {
            facets.push("文字".to_owned());
        }
        if cmp.format {
            facets.push("格式".to_owned());
        }
        if cmp.block
            && let (Some(from), Some(to)) = (&item.before, &item.now)
        {
            facets.push(format!("{} → {}", from.kind, to.kind));
        }
        if cmp.context && item.status == HistoryStatus::Unchanged {
            facets.push("仅上下文有改动".to_owned());
        }
        for f in facets {
            let fw = frame.measure(FontKind::Ui, 11.0, &f) + 12.0;
            let r = Rect::new(tx, top.y, fw, 18.0);
            frame.rect_clipped(r, c.hover, 4.0, clip);
            txt(
                frame,
                app,
                (FontKind::Ui, 11.0, None),
                tx + 6.0,
                r,
                &f,
                c.muted,
                clip,
            );
            tx += fw + 6.0;
        }
    }
    let mut ny = top.bottom() + 4.0;
    for line in &note {
        let row = Rect::new(x, ny, w, note_lh);
        txt(
            frame,
            app,
            (FontKind::Ui, 12.5, None),
            x,
            row,
            line,
            c.muted,
            clip,
        );
        ny += note_lh;
    }
    ny += 7.0;
    if !global {
        let draw_shell = |app: &mut App,
                          frame: &mut Frame<'_>,
                          r: Rect,
                          label: &str,
                          kind: &str,
                          gone: bool,
                          now_pane: bool| {
            if !gone {
                frame.rect_clipped(r, c.surface_2, 7.0, clip);
            }
            outline(
                frame,
                r,
                7.0,
                if gone { c.line_strong } else { c.line },
                clip,
            );
            if now_pane && !gone {
                outline(frame, r, 7.0, mix(c.accent, 0.28), clip);
            }
            let lab = Rect::new(r.x + 1.0, r.y + 1.0, r.w - 2.0, 20.0);
            frame.rect_clipped(lab, c.hover, 0.0, clip);
            frame.rect_clipped(
                Rect::new(lab.x, lab.bottom(), lab.w, 1.0),
                c.line,
                0.0,
                clip,
            );
            txt(
                frame,
                app,
                (FontKind::Ui, 10.5, None),
                lab.x + 8.0,
                lab,
                label,
                c.faint,
                clip,
            );
            if !kind.is_empty() {
                let kw = frame.measure(FontKind::Ui, 10.5, kind);
                txt(
                    frame,
                    app,
                    (FontKind::Ui, 10.5, None),
                    lab.right() - 8.0 - kw,
                    lab,
                    kind,
                    c.muted,
                    clip,
                );
            }
            Rect::new(r.x + 8.0, lab.bottom() + 6.0, r.w - 16.0, r.h)
        };
        let before_label = if now.is_none() {
            "标注时 = 现在"
        } else {
            "标注时"
        };
        let mut px = x;
        let mut py = ny;
        let mut bottom = ny;
        if let Some((lines, snippet)) = &before {
            let r = Rect::new(px, py, pane_w, pane_h(lines.len()));
            let content = draw_shell(app, frame, r, before_label, &snippet.kind, false, false);
            let mut ly = content.y;
            for range in lines {
                let row = Rect::new(content.x, ly, content.w, pane_lh);
                draw_snippet_row(app, frame, row, range.clone(), snippet, false, clip);
                ly += pane_lh;
            }
            bottom = r.bottom();
            if two {
                px += pane_w + 6.0;
            } else {
                py = r.bottom() + 6.0;
            }
        }
        match &now {
            Some(NowPane::Deleted) => {
                let r = Rect::new(px, py, pane_w, pane_h(1));
                let content = draw_shell(app, frame, r, "现在", "", true, true);
                txt(
                    frame,
                    app,
                    (FontKind::Ui, 12.5, None),
                    content.x,
                    Rect::new(content.x, content.y, content.w, pane_lh),
                    "这段原文已从文档中删除",
                    c.faint,
                    clip,
                );
                bottom = bottom.max(r.bottom());
            }
            Some(NowPane::Snippet(lines, snippet)) => {
                let label = if item.block_match {
                    "现在 · 原位置的段落"
                } else {
                    "现在"
                };
                let r = Rect::new(px, py, pane_w, pane_h(lines.len()));
                let content = draw_shell(app, frame, r, label, &snippet.kind, false, true);
                let mut ly = content.y;
                for range in lines {
                    let row = Rect::new(content.x, ly, content.w, pane_lh);
                    draw_snippet_row(app, frame, row, range.clone(), snippet, false, clip);
                    ly += pane_lh;
                }
                bottom = bottom.max(r.bottom());
            }
            None => {}
        }
        ny = bottom + 6.0;
    }
    if let Some(segs) = diff {
        let lh = (12.0_f32 * 1.7).round();
        let mut row = Rect::new(x, ny, w, lh);
        let mut cx = txt(
            frame,
            app,
            (FontKind::Ui, 10.5, None),
            x,
            row,
            "改动",
            c.faint,
            clip,
        ) + 6.0;
        for seg in segs {
            let (fg, bg) = match seg.op.as_i8() {
                -1 => (c.danger, Some(mix(c.danger, 0.10))),
                1 => (c.ink, Some(mix(c.success, 0.20))),
                _ => (c.muted, None),
            };
            for ch in seg.text.chars() {
                let s = ch.to_string();
                let cw = frame.measure(FontKind::Ui, 12.0, &s);
                if cx + cw > x + w {
                    row.y += lh;
                    cx = x;
                }
                if let Some(bg) = bg {
                    frame.rect_clipped(Rect::new(cx, row.y + 2.0, cw, lh - 4.0), bg, 2.0, clip);
                }
                txt(
                    frame,
                    app,
                    (FontKind::Ui, 12.0, None),
                    cx,
                    row,
                    &s,
                    fg,
                    clip,
                );
                if seg.op.as_i8() == -1 {
                    frame.rect_clipped(
                        Rect::new(cx, row.y + lh / 2.0, cw, 1.0),
                        mix(c.danger, 0.7),
                        0.0,
                        clip,
                    );
                }
                cx += cw;
            }
        }
        ny = row.bottom() + 6.0;
    }
    // 底部按钮：定位、恢复、删除。
    let mut bx = x;
    let mut buttons: Vec<(&str, PanelHit)> = Vec::new();
    if !global {
        buttons.push(("定位", PanelHit::AnnHistoryLocate(index)));
    }
    buttons.push(("恢复", PanelHit::AnnHistoryRestore(index)));
    buttons.push(("删除", PanelHit::AnnHistoryDelete(index)));
    for (label, hit) in buttons {
        let bw = mini_w(frame, label);
        let r = Rect::new(bx, ny, bw, 21.0);
        let hov = hovered(app, hit);
        mini(frame, app, r, label, false, true, hov, clip);
        if hov && matches!(hit, PanelHit::AnnHistoryDelete(_)) {
            let lw = frame.measure(FontKind::Ui, 11.5, label);
            txt(
                frame,
                app,
                (FontKind::Ui, 11.5, None),
                (r.x + (r.w - lw) / 2.0).round(),
                r,
                label,
                c.danger,
                clip,
            );
        }
        app.hits.right_panel.push((r, hit));
        bx += bw + 6.0;
    }
    if !global {
        app.hits
            .right_panel
            .push((rect.intersect(clip), PanelHit::AnnHistory(index)));
    }
    rect.bottom()
}

/// 按宽度折行，返回各行在 `text` 里的字节区间（而非拷贝出的文字），供绘制时按原样式分段绘制；
/// 超过 `max` 行时直接截断（标注段上下文本来就短，极少触发，不另外补「…」）。
fn wrap_snippet(frame: &mut Frame<'_>, text: &str, w: f32, max: usize) -> Vec<Range<usize>> {
    let mut lines: Vec<Range<usize>> = Vec::new();
    for para in text.split('\n') {
        let base = para.as_ptr() as usize - text.as_ptr() as usize;
        let parts = crate::layout::wrap_text(para, w, |s| frame.measure(FontKind::Ui, 12.5, s));
        if parts.is_empty() {
            lines.push(base..base);
            continue;
        }
        for part in parts {
            let start = base + (part.as_ptr() as usize - para.as_ptr() as usize);
            lines.push(start..start + part.len());
        }
    }
    if lines.len() > max {
        lines.truncate(max);
    }
    lines
}

/// 按标注段的高亮区间 `mark` 把 `[start, end)` 切成最多三段，各段标出是否落在高亮区间内。
fn split_by_mark(start: usize, end: usize, mark: Option<&Range<usize>>) -> Vec<(usize, usize, bool)> {
    let Some(m) = mark else {
        return vec![(start, end, false)];
    };
    let ms = m.start.clamp(start, end);
    let me = m.end.clamp(start, end);
    let mut out = Vec::new();
    if start < ms {
        out.push((start, ms, false));
    }
    if ms < me {
        out.push((ms, me, true));
    }
    if me < end {
        out.push((me, end, false));
    }
    if out.is_empty() {
        out.push((start, end, false));
    }
    out
}

/// 样式段对应的字体与字形模拟：行内代码走等宽字体，加粗 / 强调用字形模拟（同 Markdown 预览）。
fn run_font(style: momark_markdown::Style) -> (FontKind, Option<Faux>) {
    use momark_markdown::Style as S;
    if style.has(S::CODE) {
        return (FontKind::Mono, None);
    }
    let bold = style.has(S::STRONG);
    let italic = style.has(S::EMPHASIS);
    if bold || italic {
        (
            FontKind::Ui,
            Some(Faux {
                bold,
                italic,
                weight: None,
            }),
        )
    } else {
        (FontKind::Ui, None)
    }
}

/// 画对照片段的一行：按 [`HistorySnippet::inline`] 的样式段分色分字体绘制，落在
/// [`HistorySnippet::mark`]（标注段本身）里的部分整体加一层底色——对应 1.x 用
/// `<mark class="mu-snap-mark">` 包起来的视觉效果。`gone` 为真时（原文已删除那一侧）整行按
/// 次要色显示，不单独高亮。
#[allow(clippy::too_many_arguments)]
fn draw_snippet_row(
    app: &mut App,
    frame: &mut Frame<'_>,
    row: Rect,
    line: Range<usize>,
    snippet: &HistorySnippet,
    gone: bool,
    clip: Rect,
) {
    let c = app.ui_tokens.colors;
    let text = &snippet.inline.text;
    let mark = (!gone).then_some(snippet.mark.as_ref()).flatten();
    let mut cx = row.x;
    let mut prev_end = 0usize;
    for run in &snippet.inline.runs {
        let run_range = prev_end..run.end;
        prev_end = run.end;
        let seg_start = run_range.start.max(line.start);
        let seg_end = run_range.end.min(line.end);
        if seg_start >= seg_end {
            continue;
        }
        for (ps, pe, marked) in split_by_mark(seg_start, seg_end, mark) {
            if ps >= pe {
                continue;
            }
            let piece = &text[ps..pe];
            let (font, faux) = run_font(run.style);
            let color = if gone {
                c.faint
            } else if run.style.link != 0 {
                c.accent
            } else {
                c.ink
            };
            let pw = frame.measure(font, 12.5, piece);
            if marked {
                frame.rect_clipped(
                    Rect::new(cx, row.y + 1.0, pw, row.h - 2.0),
                    mix(c.accent, 0.16),
                    3.0,
                    clip,
                );
            }
            if run.style.has(momark_markdown::Style::CODE) && !gone {
                frame.rect_clipped(
                    Rect::new(cx - 1.0, row.y + 2.0, pw + 2.0, row.h - 4.0),
                    c.surface_1,
                    3.0,
                    clip,
                );
            }
            txt(frame, app, (font, 12.5, faux), cx, row, piece, color, clip);
            if run.style.has(momark_markdown::Style::STRIKE) {
                frame.rect_clipped(
                    Rect::new(cx, row.y + row.h * 0.52, pw, 1.0),
                    color,
                    0.0,
                    clip,
                );
            }
            cx += pw;
        }
    }
}
