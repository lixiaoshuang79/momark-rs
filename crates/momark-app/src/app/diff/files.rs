//! 差异导航：在当前差异标签的各处改动之间跳转。

use super::*;

impl App {
    /// 滚动到下一处（`forward`）或上一处改动。
    pub(in crate::app) fn jump_difference(&mut self, forward: bool) {
        let Some(doc) = self.editor.active_mut() else {
            return;
        };
        let Some(view) = doc.diff.as_deref() else {
            return;
        };
        // 判断当前所在段：刚跳转、尚未滚动时取跳转到的那一段（末尾几段无法滚到视口顶部，
        // 不能按滚动位置判断），否则按视口第四行判断。
        let here = doc.scroll_line.max(0.0).floor() + 3.0;
        let target = match (view.focus, view.current_hunk(doc.scroll_line)) {
            (Some((_, at)), Some(current)) if at == doc.scroll_line => {
                let next = if forward {
                    Some(current + 1)
                } else {
                    current.checked_sub(1)
                };
                next.filter(|&i| i < view.hunks.len())
            }
            _ => {
                let mut hunks = 0..view.hunks.len();
                if forward && view.focus.is_none() {
                    // 尚无当前段时从视口顶部开始查找，不跳过靠近文件开头、已在视口内的改动。
                    let top = doc.scroll_line.max(0.0).floor();
                    hunks.find(|&i| view.hunk_pos(i) >= top)
                } else if forward {
                    hunks.find(|&i| view.hunk_pos(i) > here)
                } else {
                    hunks.rev().find(|&i| view.hunk_pos(i) < here)
                }
            }
        };
        match target {
            // 跳转成功后，上一次「没有更多改动」的提示不再成立。
            Some(hunk) => {
                self.clear_flash();
                self.go_to_hunk(hunk);
            }
            None => {
                let message = if view.is_identical() {
                    t!("editor-diff-identical-sides")
                } else if forward {
                    t!("editor-diff-no-next")
                } else {
                    t!("editor-diff-no-previous")
                };
                self.flash(message);
            }
        }
    }
}
