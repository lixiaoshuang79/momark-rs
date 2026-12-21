//! 墨记文件抽屉状态与交互（规范 2.5）：
//!
//! 锚在标签栏 `.tb-folder` 按钮正下方的临时浮层（宽 348px、圆角 13px、抽屉阴影）：
//! - 列出当前工作区目录或当前独立文档所在目录的文件；
//! - 支持关键词过滤、Markdown / 全部类型胶囊筛选、名称/修改时间排序切换、键盘 `↑↓ / ↵ / Esc`；
//! - 底部保留「打开文件夹…」与「完整侧栏」入口，完整保留 Momark 原有工作区文件树、全局搜索与大纲侧栏。

use std::path::PathBuf;

use momark_render::Rect;
use winit::event::MouseButton;
use winit::keyboard::{Key, NamedKey};

use super::*;
use crate::app::input::keyboard::KeyPress;
use crate::app::workspace::files::Pick;

/// 文件抽屉单条文件记录。
#[derive(Debug, Clone)]
pub(crate) struct DrawerEntry {
    pub(crate) name: String,
    pub(crate) path: PathBuf,
    pub(crate) is_markdown: bool,
    pub(crate) modified: Option<momark_backend::fs::Stamp>,
}

/// 文件抽屉内部可点击元素。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DrawerHit {
    FilterClear,
    ChipMarkdown,
    ChipAll,
    SortToggle,
    Row(usize),
    RowReveal(usize),
    OpenFolder,
    OpenSidebar,
}

/// 墨记浮动文件抽屉的状态。
#[derive(Debug, Default)]
pub(crate) struct FolderDrawer {
    pub(crate) open: bool,
    pub(crate) dir: Option<PathBuf>,
    pub(crate) entries: Vec<DrawerEntry>,
    pub(crate) query: String,
    pub(crate) markdown_only: bool,
    pub(crate) sort_by_modified: bool,
    pub(crate) selected: usize,
    pub(crate) scroll: f32,
    pub(crate) card: Rect,
    pub(crate) list_rect: Rect,
    pub(crate) hits: Vec<(Rect, DrawerHit)>,
    pub(crate) hover: Option<DrawerHit>,
    /// 打开（`true`）或收起的过渡（1.x `.fd` 的 Vue Transition）；不在过渡中时为 `None`。
    pub(crate) motion: Option<(bool, crate::app::animation::Clock)>,
}

impl FolderDrawer {
    /// 返回按当前筛选与排序条件排好序的条目下标列表。
    pub(crate) fn visible_indices(&self) -> Vec<usize> {
        let needle = self.query.trim().to_lowercase();
        let mut indices: Vec<usize> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, e)| {
                if self.markdown_only && !e.is_markdown {
                    return false;
                }
                if !needle.is_empty() && !e.name.to_lowercase().contains(&needle) {
                    return false;
                }
                true
            })
            .map(|(i, _)| i)
            .collect();

        if self.sort_by_modified {
            indices.sort_by(|&a, &b| {
                self.entries[b]
                    .modified
                    .cmp(&self.entries[a].modified)
                    .then_with(|| {
                        self.entries[a]
                            .name
                            .to_lowercase()
                            .cmp(&self.entries[b].name.to_lowercase())
                    })
            });
        } else {
            indices.sort_by(|&a, &b| {
                self.entries[a]
                    .name
                    .to_lowercase()
                    .cmp(&self.entries[b].name.to_lowercase())
            });
        }
        indices
    }

    pub(crate) fn markdown_count(&self) -> usize {
        self.entries.iter().filter(|e| e.is_markdown).count()
    }

    pub(crate) fn total_count(&self) -> usize {
        self.entries.len()
    }
}

impl App {
    /// 点击墨记标签栏 `.tb-folder` 按钮：若停靠侧栏当前展开则先收起；否则开关浮动文件抽屉。
    pub(in crate::app) fn press_folder_drawer_button(&mut self) {
        if self.is_start_home() {
            return;
        }
        if self.sidebar_open() {
            self.set_sidebar(false);
            return;
        }
        self.toggle_folder_drawer();
    }

    /// 开关浮动文件抽屉（打开时扫描当前工作区或当前文档所在目录）。
    pub(in crate::app) fn toggle_folder_drawer(&mut self) {
        if self.is_start_home() {
            return;
        }
        if self.panels.folder_drawer.open {
            self.close_folder_drawer();
        } else {
            self.open_folder_drawer();
        }
    }

    /// 打开浮动文件抽屉并扫描目标目录。
    pub(in crate::app) fn open_folder_drawer(&mut self) {
        let dir = self.library_root().map(PathBuf::from).or_else(|| {
            self.editor
                .active()
                .and_then(|d| d.path.as_deref())
                .and_then(|p| p.parent())
                .map(PathBuf::from)
        });
        let entries = dir.as_deref().map(scan_drawer_dir).unwrap_or_default();
        let has_md = entries.iter().any(|e| e.is_markdown);
        let fd = &mut self.panels.folder_drawer;
        fd.open = true;
        fd.dir = dir;
        fd.entries = entries;
        fd.query.clear();
        fd.markdown_only = has_md;
        fd.selected = 0;
        fd.scroll = 0.0;
        fd.hover = None;
        self.panels.folder_drawer.motion = if self.ui_tokens.is_momark {
            self.clock(self.ui_tokens.motion.drawer_in)
                .map(|c| (true, c))
        } else {
            None
        };
        self.request_redraw();
    }

    /// 关闭浮动文件抽屉。
    pub(in crate::app) fn close_folder_drawer(&mut self) {
        let fd = &mut self.panels.folder_drawer;
        if !fd.open {
            return;
        }
        fd.open = false;
        fd.hover = None;
        fd.hits.clear();
        fd.card = Rect::default();
        self.panels.folder_drawer.motion = if self.ui_tokens.is_momark {
            self.clock(std::time::Duration::from_millis(160))
                .map(|c| (false, c))
        } else {
            None
        };
        self.request_redraw();
    }

    /// 文件抽屉最大纵向滚动距离（逻辑像素）。
    pub(crate) fn folder_drawer_max_scroll(&self) -> f32 {
        let fd = &self.panels.folder_drawer;
        if !fd.open || fd.list_rect.h <= 0.0 {
            return 0.0;
        }
        let rows = fd.visible_indices().len();
        let content = rows as f32 * 32.0 + 10.0;
        (content - fd.list_rect.h).max(0.0)
    }

    /// 处理文件抽屉打开时的鼠标移动；抽屉打开时截获卡片内的悬停与指针样式。
    pub(in crate::app) fn folder_drawer_mouse_move(&mut self, x: f32, y: f32) -> bool {
        if !self.panels.folder_drawer.open {
            return false;
        }
        let inside = self.panels.folder_drawer.card.contains(x, y);
        let hit = if inside {
            self.panels
                .folder_drawer
                .hits
                .iter()
                .rev()
                .find(|(r, _)| r.contains(x, y))
                .map(|(_, h)| *h)
        } else {
            None
        };
        if hit != self.panels.folder_drawer.hover {
            self.panels.folder_drawer.hover = hit;
            if let Some(DrawerHit::Row(idx) | DrawerHit::RowReveal(idx)) = hit {
                self.panels.folder_drawer.selected = idx;
            }
            self.request_redraw();
        }
        if inside {
            self.set_hover(Hover::None);
            let icon = if hit.is_some() {
                winit::window::CursorIcon::Pointer
            } else {
                winit::window::CursorIcon::Default
            };
            if icon != self.pointer.cursor_icon {
                self.pointer.cursor_icon = icon;
                if let Some(window) = &self.window.handle {
                    window.set_cursor(icon);
                }
            }
            return true;
        }
        false
    }

    /// 处理文件抽屉打开时的鼠标点击；点在抽屉外（且非触发按钮）则关闭抽屉。
    pub(in crate::app) fn folder_drawer_mouse_down(
        &mut self,
        button: MouseButton,
        x: f32,
        y: f32,
    ) -> bool {
        if !self.panels.folder_drawer.open {
            return false;
        }
        if self.layout.sidebar_button.contains(x, y) && button == MouseButton::Left {
            self.close_folder_drawer();
            return true;
        }
        if !self.panels.folder_drawer.card.contains(x, y) {
            self.close_folder_drawer();
            return true;
        }
        if button != MouseButton::Left {
            return true;
        }
        let hit = self
            .panels
            .folder_drawer
            .hits
            .iter()
            .rev()
            .find(|(r, _)| r.contains(x, y))
            .map(|(_, h)| *h);
        if let Some(hit) = hit {
            self.run_drawer_hit(hit);
        }
        true
    }

    /// 处理文件抽屉打开时的键盘按键（过滤输入、上下选择、回车打开、Esc 关闭）。
    pub(in crate::app) fn folder_drawer_key(
        &mut self,
        event: &KeyPress,
        base: &str,
        cmd: bool,
    ) -> bool {
        if !self.panels.folder_drawer.open {
            return false;
        }
        if cmd && base.eq_ignore_ascii_case("e") && self.pointer.modifiers.shift_key() {
            self.close_folder_drawer();
            return true;
        }
        match &event.logical_key {
            Key::Named(NamedKey::Escape) => {
                self.close_folder_drawer();
                return true;
            }
            Key::Named(NamedKey::ArrowDown) => {
                let count = self.panels.folder_drawer.visible_indices().len();
                if count > 0 {
                    let next = (self.panels.folder_drawer.selected + 1).min(count - 1);
                    self.panels.folder_drawer.selected = next;
                    self.scroll_drawer_row_into_view(next);
                    self.request_redraw();
                }
                return true;
            }
            Key::Named(NamedKey::ArrowUp) => {
                if self.panels.folder_drawer.selected > 0 {
                    let prev = self.panels.folder_drawer.selected - 1;
                    self.panels.folder_drawer.selected = prev;
                    self.scroll_drawer_row_into_view(prev);
                    self.request_redraw();
                }
                return true;
            }
            Key::Named(NamedKey::Enter) => {
                let idx = self.panels.folder_drawer.selected;
                self.run_drawer_hit(DrawerHit::Row(idx));
                return true;
            }
            Key::Named(NamedKey::Backspace) => {
                self.panels.folder_drawer.query.pop();
                self.panels.folder_drawer.selected = 0;
                self.panels.folder_drawer.scroll = 0.0;
                self.request_redraw();
                return true;
            }
            _ => {}
        }
        if !cmd
            && !self.pointer.modifiers.control_key()
            && !self.pointer.modifiers.alt_key()
            && let Some(text) = &event.text
        {
            let clean: String = text.chars().filter(|c| !c.is_control()).collect();
            if !clean.is_empty() {
                self.panels.folder_drawer.query.push_str(&clean);
                self.panels.folder_drawer.selected = 0;
                self.panels.folder_drawer.scroll = 0.0;
                self.request_redraw();
                return true;
            }
        }
        true
    }

    fn scroll_drawer_row_into_view(&mut self, row: usize) {
        let list_h = self.panels.folder_drawer.list_rect.h;
        if list_h <= 0.0 {
            return;
        }
        let top = row as f32 * 32.0;
        let bottom = top + 32.0;
        let fd = &mut self.panels.folder_drawer;
        if top < fd.scroll {
            fd.scroll = top;
        } else if bottom > fd.scroll + list_h - 8.0 {
            fd.scroll = (bottom - list_h + 8.0).max(0.0);
        }
    }

    fn run_drawer_hit(&mut self, hit: DrawerHit) {
        match hit {
            DrawerHit::FilterClear => {
                self.panels.folder_drawer.query.clear();
                self.panels.folder_drawer.selected = 0;
                self.panels.folder_drawer.scroll = 0.0;
                self.request_redraw();
            }
            DrawerHit::ChipMarkdown => {
                self.panels.folder_drawer.markdown_only = true;
                self.panels.folder_drawer.selected = 0;
                self.panels.folder_drawer.scroll = 0.0;
                self.request_redraw();
            }
            DrawerHit::ChipAll => {
                self.panels.folder_drawer.markdown_only = false;
                self.panels.folder_drawer.selected = 0;
                self.panels.folder_drawer.scroll = 0.0;
                self.request_redraw();
            }
            DrawerHit::SortToggle => {
                self.panels.folder_drawer.sort_by_modified =
                    !self.panels.folder_drawer.sort_by_modified;
                self.panels.folder_drawer.selected = 0;
                self.panels.folder_drawer.scroll = 0.0;
                self.request_redraw();
            }
            DrawerHit::Row(vis_idx) => {
                let visible = self.panels.folder_drawer.visible_indices();
                if let Some(&entry_idx) = visible.get(vis_idx) {
                    let path = self.panels.folder_drawer.entries[entry_idx].path.clone();
                    self.close_folder_drawer();
                    self.open_file_with(&path, false, true);
                }
            }
            DrawerHit::RowReveal(vis_idx) => {
                let visible = self.panels.folder_drawer.visible_indices();
                if let Some(&entry_idx) = visible.get(vis_idx) {
                    let path = self.panels.folder_drawer.entries[entry_idx].path.clone();
                    self.reveal_in_file_manager(&path);
                }
            }
            DrawerHit::OpenFolder => {
                self.close_folder_drawer();
                self.pick(Pick::OpenFolder);
            }
            DrawerHit::OpenSidebar => {
                self.close_folder_drawer();
                self.set_sidebar(true);
            }
        }
    }
}

/// 扫描目标目录中的可见文件（忽略隐藏文件与子目录，最多取 400 条避免巨型目录卡顿）。
fn scan_drawer_dir(dir: &std::path::Path) -> Vec<DrawerEntry> {
    let Ok(read) = momark_backend::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in read.flatten() {
        if out.len() >= 400 {
            break;
        }
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        let Ok(meta) = momark_backend::fs::symlink_metadata(&path) else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let is_markdown = momark_preview::markdown::is_markdown(&path);
        let modified = meta.modified;
        out.push(DrawerEntry {
            name: name.to_owned(),
            path,
            is_markdown,
            modified,
        });
    }
    out
}
