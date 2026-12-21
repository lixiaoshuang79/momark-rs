//! 墨记 1.x 的表格棋盘（`muya/src/ui/tableChessboard`）：`/表格` 后在光标下方弹出 6 行 × 8 列的
//! 格子，悬停选定行列数，点击或回车插入；底部是「行 × 列」与「OK」。

use winit::keyboard::{Key, NamedKey};

use super::*;

/// 棋盘的行数与列数（1.x `_checkerCount`）。
pub(crate) const ROWS: usize = 6;
pub(crate) const COLUMNS: usize = 8;

/// 正在选表格大小的棋盘。
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct TablePicker {
    /// 文档与插入表格的行（`/表格` 所在的空行）。
    pub(crate) doc: DocumentId,
    pub(crate) line: usize,
    /// 光标位置（窗口坐标），棋盘放在它下方。
    pub(crate) anchor: momark_render::Rect,
    /// 选中的行、列（从 0 起；行 0 是表头）。
    pub(crate) select: (usize, usize),
}

/// 棋盘上能点的部分。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PickerPart {
    Cell(usize, usize),
    Ok,
}

/// `rows` 行（含表头）× `columns` 列的空表格，光标落在第一个单元格。
pub(crate) fn table_markdown(rows: usize, columns: usize) -> (String, usize) {
    let (rows, columns) = (rows.max(1), columns.max(1));
    let row = format!("|{}", "  |".repeat(columns));
    let rule = format!("|{}", " --- |".repeat(columns));
    let mut lines = vec![row.clone(), rule];
    for _ in 1..rows {
        lines.push(row.clone());
    }
    (lines.join("\n"), 2)
}

impl App {
    /// `/表格`：在第 `line` 行打开棋盘。
    pub(in crate::app) fn open_table_picker(&mut self, line: usize) {
        let Some(doc) = self.editor.active().map(|d| d.id) else {
            return;
        };
        let anchor = self.ime.cursor.unwrap_or_else(|| {
            momark_render::Rect::new(
                self.layout.editor.x + 40.0,
                self.layout.editor.y + 40.0,
                1.0,
                18.0,
            )
        });
        self.preview.markdown.table_picker = Some(TablePicker {
            doc,
            line,
            anchor,
            select: (0, 0),
        });
        self.request_redraw();
    }

    pub(in crate::app) fn close_table_picker(&mut self) {
        if self.preview.markdown.table_picker.take().is_some() {
            self.hits.table_picker = None;
            self.request_redraw();
        }
    }

    /// 插入选定大小的表格（1.x：`row + 1` 行 × `column + 1` 列，替换触发的空行）。
    pub(in crate::app) fn accept_table_picker(&mut self) {
        let Some(picker) = self.preview.markdown.table_picker.take() else {
            return;
        };
        self.hits.table_picker = None;
        if self.editor.active().map(|d| d.id) != Some(picker.doc) {
            return;
        }
        let (text, at) = table_markdown(picker.select.0 + 1, picker.select.1 + 1);
        let Some(rope) = self.editor.active().and_then(|d| d.text().rope()) else {
            return;
        };
        let line = picker.line.min(rope.len_lines().saturating_sub(1));
        let content = super::writing::line_text(rope, line);
        if content.trim().is_empty() {
            self.replace_lines(line, line, &text, at..at);
        } else {
            self.insert_below(line, &text, at);
        }
        if self.markdown_live() {
            self.finish_live_edit();
        }
        self.request_redraw();
    }

    /// 棋盘开着时的按键：方向键改行列数，回车插入，Esc 关掉。返回是否处理了。
    pub(in crate::app) fn table_picker_key(&mut self, key: &Key) -> bool {
        let Some(picker) = self.preview.markdown.table_picker.as_mut() else {
            return false;
        };
        let (r, c) = picker.select;
        match key {
            Key::Named(NamedKey::ArrowDown) => picker.select.0 = (r + 1).min(ROWS * 4),
            Key::Named(NamedKey::ArrowUp) => picker.select.0 = r.saturating_sub(1),
            Key::Named(NamedKey::ArrowRight) => picker.select.1 = (c + 1).min(COLUMNS * 4),
            Key::Named(NamedKey::ArrowLeft) => picker.select.1 = c.saturating_sub(1),
            Key::Named(NamedKey::Enter) => {
                self.accept_table_picker();
                return true;
            }
            Key::Named(NamedKey::Escape) => {
                self.close_table_picker();
                return true;
            }
            _ => {
                self.close_table_picker();
                return false;
            }
        }
        self.request_redraw();
        true
    }

    /// 鼠标移到格子上：选中到这一格。
    pub(in crate::app) fn hover_table_picker(&mut self, part: PickerPart) {
        if let (Some(picker), PickerPart::Cell(r, c)) =
            (self.preview.markdown.table_picker.as_mut(), part)
            && picker.select != (r, c)
        {
            picker.select = (r, c);
            self.request_redraw();
        }
    }

    pub(in crate::app) fn click_table_picker(&mut self, part: PickerPart) {
        self.hover_table_picker(part);
        self.accept_table_picker();
    }

    /// `/顶部信息块`：在文档开头插入 `---` 包着的空块（已有时只把光标移进去）。
    pub(in crate::app) fn insert_front_matter(&mut self, line: usize) {
        let Some(rope) = self.editor.active().and_then(|d| d.text().rope()) else {
            return;
        };
        let has = rope.len_lines() > 0 && super::writing::line_text(rope, 0).trim_end() == "---";
        let empty = super::writing::line_text(rope, line).trim().is_empty();
        if empty && line > 0 {
            // 先删掉触发的空行。
            self.replace_lines(line, line, "", 0..0);
        }
        if has {
            self.jump_to(1, 0, 0);
            return;
        }
        if line == 0 && empty {
            self.replace_lines(0, 0, "---\n\n---", 4..4);
        } else {
            self.jump_to(0, 0, 0);
            if let Some(doc) = self.editor.active_mut() {
                doc.selection = momark_core::Selection::point(0);
            }
            self.run_source_edit(momark_editor::Command::Insert("---\n\n---\n".to_owned()));
            if let Some(doc) = self.editor.active_mut() {
                doc.selection = momark_core::Selection::point(4);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::table_markdown;

    #[test]
    fn tables_have_a_header_rule_and_body_rows() {
        let (text, at) = table_markdown(3, 2);
        assert_eq!(text, "|  |  |\n| --- | --- |\n|  |  |\n|  |  |");
        assert_eq!(at, 2);
        assert_eq!(table_markdown(1, 1).0, "|  |\n| --- |");
    }
}
