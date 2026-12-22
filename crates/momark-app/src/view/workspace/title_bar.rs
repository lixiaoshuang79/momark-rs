//! 墨记顶部标题栏（规范 2.2）：40px 高，与画布同底无缝衔接。
//!
//! 左侧保留 macOS 原生红绿灯；中间对称避让 210px 显示缩略路径（家目录写 `~`，最多保留 3 级目录，
//! 超出前缀 `…/`，四档自适应字号 14/13/12/11px）与未保存圆点，单击在「缩略路径 ⇄ 纯文件名」间切换，
//! 无文件时显示「墨记」；右侧显示「已保存 / 字数」统计区，点击字数在词数、段落数、字符数间循环。

use std::path::Path;

use momark_render::{Faux, FontKind, Frame, Rect};

use super::*;
use crate::app::WordCountMode;

/// 标题栏缩略路径最多保留的目录层级数。
const MAX_DIR_LEVELS: usize = 3;

/// 标题区左右各对称预留的宽度（逻辑像素）：避开左侧红绿灯与右侧统计区。
const TITLE_SIDE_RESERVE: f32 = 210.0;

/// 未保存强调圆点的直径（逻辑像素）。
const DIRTY_DOT_SIZE: f32 = 7.0;

/// 按墨记 1.x 规则缩略路径：家目录写 `~`，目录最多保留最后 3 级，超出前缀 `…/`。
pub(crate) fn compact_path_label(path: &Path, home: Option<&Path>) -> String {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .map(str::to_owned)
        .unwrap_or_else(|| path.display().to_string());
    let Some(dir) = path.parent() else {
        return name;
    };
    let rel = if let Some(home) = home
        && let Ok(stripped) = dir.strip_prefix(home)
    {
        if stripped.as_os_str().is_empty() {
            "~".to_owned()
        } else {
            format!("~/{}", stripped.to_string_lossy().replace('\\', "/"))
        }
    } else {
        dir.to_string_lossy().replace('\\', "/")
    };
    if rel.is_empty() || rel == "." || rel == "/" {
        return name;
    }
    let segs: Vec<&str> = rel.split('/').filter(|s| !s.is_empty()).collect();
    if segs.is_empty() {
        return name;
    }
    let truncated = segs.len() > MAX_DIR_LEVELS;
    let kept = if truncated {
        &segs[segs.len() - MAX_DIR_LEVELS..]
    } else {
        &segs[..]
    };
    let prefix = if truncated { "…/" } else { "" };
    format!("{prefix}{}/{name}", kept.join("/"))
}

/// 按显示字符数返回四档自适应字号（规范 2.2：`≤40` 14px、`41–56` 13px、`57–76` 12px、`>76` 11px）。
pub(crate) const fn title_font_size(char_len: usize) -> f32 {
    if char_len > 76 {
        11.0
    } else if char_len > 56 {
        12.0
    } else if char_len > 40 {
        13.0
    } else {
        14.0
    }
}

/// 用英文千位分隔符格式化整数（如 `3982` → `"3,982"`）。
pub(crate) fn format_with_commas(n: usize) -> String {
    let digits = n.to_string();
    let len = digits.len();
    let mut out = String::with_capacity(len + len / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (len - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// 返回标题栏字数统计按钮的悬停提示（同时列出词数、段落数、字符数三项全量）。
pub(in crate::view) fn title_word_count_tooltip(app: &App) -> Option<String> {
    let stats = app.doc_stats()?;
    Some(format!(
        "字数 {} · 段落 {} · 字符 {}",
        format_with_commas(stats.words),
        format_with_commas(stats.paragraphs),
        format_with_commas(stats.chars),
    ))
}

/// 读取当前用户家目录（用于缩略路径中的 `~` 替换）。
fn home_dir() -> Option<std::path::PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(std::path::PathBuf::from)
}

/// 顶栏分屏标题的两侧文档：左侧是编辑窗格当前文档，右侧是右栏停靠文档（同 1.x「文件A | 文件B」）。
struct SplitTitle {
    left_id: momark_editor::DocumentId,
    left_name: String,
    right_id: momark_editor::DocumentId,
    right_name: String,
}

/// 需要显示分屏标题时返回两侧文档；未停靠、标注档或缺少文档时为 `None`。
fn split_title(app: &App) -> Option<SplitTitle> {
    if app.library_shown() || app.right_panel.tab == crate::app::right_panel::PanelTab::Annotations {
        return None;
    }
    let right_id = app.docked_doc_id()?;
    let panes = &app.editor.panes;
    let left_id = if panes.docked() == Some(panes.focused) {
        app.editor.return_pane().and_then(|pane| {
            let (tabs, active) = app.editor.pane_tabs(pane);
            active.or_else(|| tabs.first().copied())
        })
    } else {
        app.editor.active().map(|d| d.id)
    }?;
    let left = app.editor.document(left_id)?;
    let right = app.editor.document(right_id)?;
    Some(SplitTitle {
        left_id,
        left_name: left.name().into_owned(),
        right_id,
        right_name: right.name().into_owned(),
    })
}

/// 绘制顶栏分屏标题：`文件A | 文件B ×`。竖线平时是一条淡线，悬停变 ⇄ 可点交换；右侧文档名后
/// 的 × 关闭右栏分屏（同 1.x `titleBar/index.vue`）。
fn draw_split_title(app: &mut App, frame: &mut Frame<'_>, bar: Rect, title: &SplitTitle) {
    let tokens = app.ui_tokens;
    let c = &tokens.colors;
    let bold = Faux {
        bold: true,
        ..Faux::default()
    };
    let size = 14.0;
    let can_swap = title.left_id != title.right_id;
    let max_w = (bar.w - 2.0 * TITLE_SIDE_RESERVE).max(80.0);
    let sep_w = 24.0;
    let close_w = 22.0;
    let each = ((max_w - sep_w - close_w - 16.0) * 0.5).max(40.0);
    let left = crate::layout::fit_text(&title.left_name, each, true, |s| {
        frame.measure_faux(FontKind::Ui, bold, size, s)
    });
    let right = crate::layout::fit_text(&title.right_name, each, true, |s| {
        frame.measure_faux(FontKind::Ui, bold, size, s)
    });
    let lw = frame.measure_faux(FontKind::Ui, bold, size, &left);
    let rw = frame.measure_faux(FontKind::Ui, bold, size, &right);
    let total = lw + sep_w + rw + close_w;
    let start_x = (bar.x + (bar.w - total) / 2.0).round();
    let baseline = ui_baseline(app, bar, size);

    // 左侧文件名。
    frame.text_faux(FontKind::Ui, bold, size, start_x, baseline, &left, c.muted, bar);
    // 中间竖线：悬停（可交换时）变 ⇄。
    let sep = Rect::new(start_x + lw + 2.0, bar.y + 6.0, sep_w - 4.0, bar.h - 12.0);
    let swap_hover = can_swap && app.pointer.hover == Hover::TitleSwap;
    if swap_hover {
        frame.rect_clipped(sep, c.hover, 5.0, bar);
        icons::swap(
            frame,
            (sep.x + sep.w / 2.0, sep.y + sep.h / 2.0),
            c.accent,
            bar,
        );
    } else {
        let line = Rect::new(
            (sep.x + sep.w * 0.5 - 0.5).round(),
            sep.y + 6.0,
            1.0,
            (sep.h - 12.0).max(0.0),
        );
        frame.rect_clipped(line, c.line_strong, 0.0, bar);
    }
    // 右侧文件名与关闭 ×。
    let rx = start_x + lw + sep_w;
    frame.text_faux(FontKind::Ui, bold, size, rx, baseline, &right, c.muted, bar);
    app.hits.title_right_doc = Rect::new(rx - 2.0, bar.y + 6.0, rw + 4.0, bar.h - 12.0);
    let close = Rect::new(rx + rw + 4.0, bar.y + (bar.h - 18.0) / 2.0, 18.0, 18.0);
    let close_hover = app.pointer.hover == Hover::TitleClose;
    if close_hover {
        frame.rect_clipped(close, c.hover, 5.0, bar);
    }
    icons::close(
        frame,
        (close.x + close.w / 2.0, close.y + close.h / 2.0),
        5.5,
        if close_hover { c.ink } else { c.muted },
        bar,
    );
    app.hits.split_swap = if can_swap { sep } else { Rect::default() };
    app.hits.split_close = close;
}

/// 绘制 40px 顶部标题栏，并记录中间标题路径和右侧字数按钮的命中区域。
pub(in crate::view) fn draw_title_bar(app: &mut App, frame: &mut Frame<'_>) {
    let bar = app.layout.title_bar;
    if bar.h <= 0.0 || bar.w <= 0.0 {
        return;
    }
    let tokens = app.ui_tokens;
    let c = &tokens.colors;
    frame.rect(bar, c.bg);

    let split_title = split_title(app);
    // 切换文档时自动恢复为缩略路径展开态。
    let active_id = app.editor.active().map(|d| d.id);
    if app.status.title_path_doc != active_id {
        app.status.title_path_doc = active_id;
        app.status.title_path_collapsed = false;
    }

    let bold = Faux {
        bold: true,
        ..Faux::default()
    };

    // 1. 中间居中标题 / 缩略路径（无文件时显示品牌字样「墨记」）。
    // 同 1.x `.title-path`：「未保存圆点（7）· 8 · 文件名 · 8+6 · 在访达中显示（18）」，圆点和
    // 箭头平时透明但占位，整组居中；文字恒为 `muted`，文件名悬停变 `accent`。
    if let Some(title) = &split_title {
        draw_split_title(app, frame, bar, title);
    } else if let Some(doc) = (!app.library_shown())
        .then(|| app.editor.active())
        .flatten()
    {
        let home = home_dir();
        let raw_title = match (&doc.path, app.status.title_path_collapsed) {
            (Some(path), false) => compact_path_label(path, home.as_deref()),
            _ => doc.name().into_owned(),
        };
        let size = title_font_size(raw_title.chars().count());
        let max_w = (bar.w - 2.0 * TITLE_SIDE_RESERVE).max(80.0);
        let dirty = doc.is_dirty();
        let has_path = doc.path.is_some();
        let dot_reserve = DIRTY_DOT_SIZE + 8.0;
        let reveal_reserve = if has_path { 8.0 + 6.0 + 18.0 } else { 0.0 };
        let text_max = (max_w - dot_reserve - reveal_reserve).max(24.0);
        let title = crate::layout::fit_text(&raw_title, text_max, true, |s| {
            frame.measure_faux(FontKind::Ui, bold, size, s)
        });
        let text_w = frame.measure_faux(FontKind::Ui, bold, size, &title);
        let total_w = dot_reserve + text_w + reveal_reserve;
        let start_x = (bar.x + (bar.w - total_w) / 2.0).round();

        let group = Rect::new(
            (start_x - 6.0).max(bar.x),
            bar.y + 6.0,
            (total_w + 12.0).min(bar.w),
            bar.h - 12.0,
        );
        let text_x = start_x + dot_reserve;
        app.hits.document_title = Rect::new(text_x - 2.0, group.y, text_w + 4.0, group.h);
        let reveal = if has_path {
            Rect::new(
                (text_x + text_w + 14.0).round(),
                (bar.y + (bar.h - 18.0) / 2.0).round(),
                18.0,
                18.0,
            )
        } else {
            Rect::default()
        };
        app.hits.title_reveal = reveal;

        let tweens = &app.motion.tweens;
        let (mx, my) = app.mouse();
        let over_group = group.contains(mx, my)
            && matches!(
                app.pointer.hover,
                Hover::TitlePath | Hover::TitleReveal | Hover::None
            );
        let dot = tweens.value(
            crate::app::animation::tween::key("title-dot", 0),
            if dirty { 1.0 } else { 0.0 },
            std::time::Duration::from_millis(160),
            crate::theme::CubicBezier::EASE,
        );
        if dot > 0.0 {
            let dot_y = (bar.y + (bar.h - DIRTY_DOT_SIZE) / 2.0).round();
            frame.rect_clipped(
                Rect::new(start_x, dot_y, DIRTY_DOT_SIZE, DIRTY_DOT_SIZE),
                c.accent.alpha(c.accent.a * dot),
                DIRTY_DOT_SIZE / 2.0,
                bar,
            );
        }
        let hovered = app.pointer.hover == Hover::TitlePath;
        let text_color = if hovered { c.accent } else { c.muted };
        let baseline = ui_baseline(app, bar, size);
        frame.text_faux(
            FontKind::Ui,
            bold,
            size,
            text_x,
            baseline,
            &title,
            text_color,
            bar,
        );
        if has_path {
            // 1.x `.reveal-title-btn`：悬停标题时显现（`opacity/background/color 0.15s ease`）。
            let d = std::time::Duration::from_millis(150);
            let ease = crate::theme::CubicBezier::EASE;
            let on = app.pointer.hover == Hover::TitleReveal;
            let shown = tweens.value(
                crate::app::animation::tween::key("title-reveal", 0),
                if over_group || on { 1.0 } else { 0.0 },
                d,
                ease,
            );
            if shown > 0.0 {
                let fill = tweens.color(
                    crate::app::animation::tween::key("title-reveal", 1),
                    if on { c.hover } else { c.hover.alpha(0.0) },
                    d,
                    ease,
                );
                let ink = tweens.color(
                    crate::app::animation::tween::key("title-reveal", 2),
                    if on { c.accent } else { c.muted },
                    d,
                    ease,
                );
                frame.with_opacity(shown, |frame| {
                    if fill.a > 0.0 {
                        frame.rect_clipped(reveal, fill, 5.0, bar);
                    }
                    icons::external(frame, center(reveal), ink, bar);
                });
            }
        }
    } else {
        let brand = "墨记";
        let size = 14.0;
        let w = frame.measure_faux(FontKind::Ui, bold, size, brand);
        let x = (bar.x + (bar.w - w) / 2.0).round();
        let baseline = ui_baseline(app, bar, size);
        frame.text_faux(FontKind::Ui, bold, size, x, baseline, brand, c.faint, bar);
    }

    // 2. 右侧「已保存 / 字数」统计区（规范 2.2：`right: 12px`, `gap: 12px`, `--f11` 14.67px）。
    let active_doc = (!app.library_shown())
        .then(|| app.editor.active())
        .flatten();
    let Some(doc) = active_doc.filter(|d| d.edits_text() && !d.is_pending()) else {
        return;
    };
    let stats = app.doc_stats();
    let stats_size = UI_FONT_F11;
    let baseline = ui_baseline(app, bar, stats_size);
    let mut right = bar.right() - 12.0;

    if let Some(stats) = stats {
        let (mode_label, value) = match app.status.word_count_mode {
            WordCountMode::Words => ("字数", stats.words),
            WordCountMode::Paragraphs => ("段落", stats.paragraphs),
            WordCountMode::Characters => ("字符", stats.chars),
        };
        let wc_text = format!("{mode_label} {}", format_with_commas(value));
        let wc_text_w = frame.measure(FontKind::Ui, stats_size, &wc_text);
        let btn_w = (wc_text_w + 14.0).round();
        let btn_h = 24.0;
        let btn_x = (right - btn_w).round();
        let btn_y = (bar.y + (bar.h - btn_h) / 2.0).round();
        let btn_rect = Rect::new(btn_x, btn_y, btn_w, btn_h);
        let hovered = app.pointer.hover == Hover::TitleWordCount;
        if hovered {
            frame.rect_clipped(btn_rect, c.hover, 6.0, bar);
        }
        let wc_color = if hovered { c.ink } else { c.muted };
        frame.text(
            FontKind::Ui,
            stats_size,
            btn_x + 7.0,
            baseline,
            &wc_text,
            wc_color,
            bar,
        );
        app.hits.title_word_count = btn_rect;
        right = btn_x - 12.0;
    }

    let (save_label, show_dot) = if app.saving(doc.id) {
        ("保存中…", true)
    } else if doc.is_dirty() {
        ("未保存", true)
    } else {
        ("已保存", false)
    };
    let save_w = frame.measure(FontKind::Ui, stats_size, save_label);
    let save_x = (right - save_w).round();
    let save_color = c.muted;
    frame.text(
        FontKind::Ui,
        stats_size,
        save_x,
        baseline,
        save_label,
        save_color,
        bar,
    );
    // 1.x `.save-state .dot`：`opacity 0.2s ease`。
    let dot = app.motion.tweens.value(
        crate::app::animation::tween::key("save-dot", 0),
        if show_dot { 1.0 } else { 0.0 },
        std::time::Duration::from_millis(200),
        crate::theme::CubicBezier::EASE,
    );
    if dot > 0.0 {
        let dot_x = (save_x - 6.0 - DIRTY_DOT_SIZE).round();
        let dot_y = (bar.y + (bar.h - DIRTY_DOT_SIZE) / 2.0).round();
        frame.rect_clipped(
            Rect::new(dot_x, dot_y, DIRTY_DOT_SIZE, DIRTY_DOT_SIZE),
            c.accent.alpha(c.accent.a * dot),
            DIRTY_DOT_SIZE / 2.0,
            bar,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn compact_path_label_handles_home_and_depth_limit() {
        let home = PathBuf::from("/Users/ashuang");
        assert_eq!(
            compact_path_label(&PathBuf::from("/Users/ashuang/note.md"), Some(&home)),
            "~/note.md"
        );
        assert_eq!(
            compact_path_label(&PathBuf::from("/Users/ashuang/a/b/note.md"), Some(&home)),
            "~/a/b/note.md"
        );
        assert_eq!(
            compact_path_label(&PathBuf::from("/Users/ashuang/a/b/c/note.md"), Some(&home)),
            "…/a/b/c/note.md"
        );
        assert_eq!(
            compact_path_label(
                &PathBuf::from("/private/tmp/538156756437/scratchpad/docs/prd.md"),
                Some(&home)
            ),
            "…/538156756437/scratchpad/docs/prd.md"
        );
        assert_eq!(
            compact_path_label(&PathBuf::from("/tmp/PRD-MoMark.md"), Some(&home)),
            "tmp/PRD-MoMark.md"
        );
    }

    #[test]
    fn title_font_size_uses_four_tiers() {
        assert_eq!(title_font_size(10), 14.0);
        assert_eq!(title_font_size(40), 14.0);
        assert_eq!(title_font_size(41), 13.0);
        assert_eq!(title_font_size(56), 13.0);
        assert_eq!(title_font_size(57), 12.0);
        assert_eq!(title_font_size(76), 12.0);
        assert_eq!(title_font_size(77), 11.0);
    }

    #[test]
    fn format_with_commas_formats_thousands() {
        assert_eq!(format_with_commas(0), "0");
        assert_eq!(format_with_commas(36), "36");
        assert_eq!(format_with_commas(999), "999");
        assert_eq!(format_with_commas(1000), "1,000");
        assert_eq!(format_with_commas(3982), "3,982");
        assert_eq!(format_with_commas(1234567), "1,234,567");
    }
}
