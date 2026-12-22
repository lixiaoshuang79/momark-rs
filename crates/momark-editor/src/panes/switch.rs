//! 拆分、切换和合并窗格：标签换成另一个窗格的，各文档换上它在那个窗格里的视图状态。

use super::*;
use crate::{Document, DocumentId, Editor};

impl Editor {
    /// 前台窗格的标签，按标签栏中的顺序。
    pub fn tabs(&self) -> &[Document] {
        &self.documents[..self.panes.shown]
    }

    /// 前台窗格的标签个数。
    pub fn tab_count(&self) -> usize {
        self.panes.shown
    }

    /// 返回窗格 `pane` 的标签（文档编号，按标签栏中的顺序）和当前标签。
    pub fn pane_tabs(&self, pane: PaneId) -> (Vec<DocumentId>, Option<DocumentId>) {
        if pane == self.panes.focused {
            let tabs = self.tabs().iter().map(|d| d.id).collect();
            return (tabs, self.active().map(|d| d.id));
        }
        self.panes
            .other(pane)
            .map_or((Vec::new(), None), |p| (p.tabs.clone(), p.active))
    }

    /// 把右栏文档分屏的停靠窗格换到前台以外（调用方保证当前在前台时先换出去）。
    pub fn docked_doc(&self) -> Option<DocumentId> {
        let pane = self.panes.docked?;
        if self.panes.focused == pane {
            return self.active().map(|d| d.id);
        }
        self.panes
            .other(pane)
            .and_then(|p| p.active.or_else(|| p.tabs.first().copied()))
    }

    /// 回到右栏文档分屏之前的编辑窗格；不存在时退回窗格树的第一个窗格。
    pub fn return_pane(&self) -> Option<PaneId> {
        let tree = self.panes.tree.panes();
        self.panes
            .return_to
            .filter(|pane| tree.contains(pane))
            .or_else(|| tree.first().copied())
    }

    /// 把前台换回编辑窗格（右栏停靠窗格不能接收新标签）：前台不是停靠窗格时什么也不做。
    pub(crate) fn leave_docked_front(&mut self) {
        if self.panes.docked.is_some() && self.panes.docked == Some(self.panes.focused)
            && let Some(back) = self.return_pane()
        {
            self.focus_pane(back);
        }
    }

    /// 把文档 `doc` 停靠到右栏文档分屏：新分一个只放 `doc` 的停靠窗格，视图从 `from` 复制。
    /// 已有停靠窗格或文档不存在时返回 `None`。
    pub fn dock(&mut self, doc: DocumentId, from: PaneId) -> Option<PaneId> {
        let index = self.index_of(doc)?;
        if self.panes.docked.is_some() {
            return None;
        }
        let pane = self.panes.allocate();
        self.documents[index].copy_view(from, pane);
        self.panes.others.push(PaneTabs {
            id: pane,
            tabs: vec![doc],
            active: Some(doc),
        });
        self.panes.docked = Some(pane);
        Some(pane)
    }

    /// 取消右栏文档分屏：去掉停靠窗格和它收着的视图，文档仍留在它原来的编辑窗格；返回停靠的文档。
    pub fn undock(&mut self) -> Option<DocumentId> {
        let pane = self.panes.docked?;
        if self.panes.focused == pane {
            let back = self.return_pane();
            self.panes.return_to = None;
            if let Some(back) = back {
                self.focus_pane(back);
            }
        }
        let pane = self.panes.docked.take()?;
        self.panes.return_to = None;
        let at = self.panes.others.iter().position(|p| p.id == pane)?;
        let tabs = self.panes.others.remove(at);
        let doc = tabs.active.or_else(|| tabs.tabs.first().copied());
        for id in tabs.tabs {
            if let Some(index) = self.index_of(id) {
                self.documents[index].forget_view(pane);
            }
        }
        doc
    }

    /// 交换右栏停靠文档与编辑窗格 `main` 的当前文档：左侧换成停靠文档，停靠窗格换成左侧文档。
    /// 两者相同或缺少任一文档时返回 `false`。
    pub fn swap_docked(&mut self, main: PaneId) -> bool {
        let Some(docked) = self.panes.docked else {
            return false;
        };
        let Some(right_doc) = self.docked_doc() else {
            return false;
        };
        let was_docked = self.panes.focused == docked;
        if was_docked && !self.focus_pane(main) {
            return false;
        }
        let Some(left_doc) = self.active().map(|d| d.id).filter(|_| self.panes.focused == main)
        else {
            if was_docked {
                self.focus_pane(docked);
            }
            return false;
        };
        if left_doc == right_doc {
            if was_docked {
                self.focus_pane(docked);
            }
            return false;
        }
        let Some(right_index) = self.index_of(right_doc).filter(|&i| i < self.panes.shown)
        else {
            if was_docked {
                self.focus_pane(docked);
            }
            return false;
        };
        // 停靠文档此前已在编辑窗格的标签里：左侧切到它；左侧文档的视图复制给停靠窗格。
        let left_index = self.index_of(left_doc).unwrap_or(0);
        self.documents[left_index].copy_view(main, docked);
        self.documents[right_index].forget_view(docked);
        self.active = Some(right_index);
        if let Some(pane) = self.panes.others.iter_mut().find(|p| p.id == docked) {
            pane.tabs = vec![left_doc];
            pane.active = Some(left_doc);
        }
        if was_docked {
            self.focus_pane(docked);
        }
        true
    }

    /// 把前台窗格按 `axis` 拆开，新窗格在后（右边或下边），打开当前标签，光标和滚动位置相同，
    /// 并成为前台。没有当前标签时不拆，返回 `None`。
    pub fn split(&mut self, axis: Axis) -> Option<PaneId> {
        let doc = self.active()?.id;
        self.split_with(axis, false, doc, self.panes.focused)
    }

    /// 把前台窗格按 `axis` 拆开，新窗格在后（`before` 为真时在前），只打开文档 `doc`，光标和
    /// 滚动位置取它在窗格 `from` 里的，并成为前台。`doc` 不存在时不拆，返回 `None`。
    pub fn split_with(
        &mut self,
        axis: Axis,
        before: bool,
        doc: DocumentId,
        from: PaneId,
    ) -> Option<PaneId> {
        let index = self.index_of(doc)?;
        let new = self.panes.allocate();
        let focused = self.panes.focused;
        self.panes.tree.split(focused, axis, new, before);
        self.documents[index].copy_view(from, new);
        self.panes.others.push(PaneTabs {
            id: new,
            tabs: vec![doc],
            active: Some(doc),
        });
        self.focus_pane(new);
        Some(new)
    }

    /// 把前台窗格换成 `pane`；`pane` 已在前台或不存在时返回 `false`。
    pub fn focus_pane(&mut self, pane: PaneId) -> bool {
        let Some(at) = self.panes.others.iter().position(|p| p.id == pane) else {
            return false;
        };
        let old = self.panes.focused;
        if old == pane {
            return false;
        }
        if self.panes.docked == Some(pane) {
            self.panes.return_to = Some(old);
        } else if self.panes.docked == Some(old) {
            self.panes.return_to = None;
        }
        let leaving = PaneTabs {
            id: old,
            tabs: self.tabs().iter().map(|d| d.id).collect(),
            active: self.active().map(|d| d.id),
        };
        let entering = std::mem::replace(&mut self.panes.others[at], leaving);
        self.enter(entering);
        true
    }

    /// 让窗格 `entering` 到前台：它的标签排到 `documents` 的最前面，换上它的视图状态。
    fn enter(&mut self, entering: PaneTabs) {
        let mut rest = std::mem::take(&mut self.documents);
        let mut front = Vec::with_capacity(rest.len());
        for id in &entering.tabs {
            if let Some(at) = rest.iter().position(|d| d.id == *id) {
                front.push(rest.remove(at));
            }
        }
        self.panes.shown = front.len();
        self.panes.focused = entering.id;
        front.extend(rest);
        self.documents = front;
        // 只有也开在别的窗格里的文档需要换视图状态。
        for doc in &mut self.documents[..self.panes.shown] {
            doc.show_in(entering.id, None);
        }
        let active = entering.active.and_then(|id| self.index_of(id));
        self.active = active
            .filter(|&at| at < self.panes.shown)
            .or((self.panes.shown > 0).then_some(0));
    }

    /// 让只在其他窗格里打开的第 `index` 个文档也成为前台窗格的标签（排在最后），返回它的标签
    /// 序号；已是前台窗格的标签时直接返回 `index`。
    pub fn bring(&mut self, index: usize) -> usize {
        let from = (self.documents.get(index)).and_then(|doc| {
            (self.panes.others.iter())
                .find(|p| p.tabs.contains(&doc.id))
                .map(|p| p.id)
        });
        self.bring_from(index, from)
    }

    /// 让文档 `doc` 成为前台窗格的标签，光标和滚动位置取它在窗格 `from` 里的；返回它的标签
    /// 序号，`doc` 不存在时返回 `None`。
    pub fn adopt_tab(&mut self, doc: DocumentId, from: PaneId) -> Option<usize> {
        let index = self.index_of(doc)?;
        Some(self.bring_from(index, Some(from)))
    }

    fn bring_from(&mut self, index: usize, from: Option<PaneId>) -> usize {
        let shown = self.panes.shown;
        if index < shown {
            return index;
        }
        let mut doc = self.documents.remove(index);
        doc.show_in(self.panes.focused, from);
        self.documents.insert(shown, doc);
        self.panes.shown += 1;
        shown
    }

    /// 前台窗格没有标签、又不是唯一的窗格时去掉它，前台换成它后面的窗格（没有时换成前面的）；
    /// 返回是否去掉了。前台是右栏停靠窗格时只收起停靠并回到原来的编辑窗格。
    pub fn drop_empty_pane(&mut self) -> bool {
        if self.panes.shown != 0 {
            return false;
        }
        let gone = self.panes.focused;
        if self.panes.docked == Some(gone) {
            self.panes.docked = None;
            self.panes.return_to = None;
            if let Some(at) = self.panes.others.iter().position(|p| p.id == gone) {
                let tabs = self.panes.others.remove(at);
                for id in tabs.tabs {
                    if let Some(index) = self.index_of(id) {
                        self.documents[index].forget_view(gone);
                    }
                }
            }
            let back = self.return_pane();
            if let Some(back) = back {
                self.focus_pane(back);
            }
            return true;
        }
        if !self.panes.is_tree_split() {
            return false;
        }
        let order = self.panes.tree.panes();
        let at = order.iter().position(|p| *p == gone).unwrap_or(0);
        let next = order.get(at + 1).or(order.get(at.wrapping_sub(1))).copied();
        let Some(next) = next.and_then(|n| self.panes.others.iter().position(|p| p.id == n)) else {
            return false;
        };
        self.panes.tree.remove(gone);
        let entering = self.panes.others.remove(next);
        for doc in &mut self.documents {
            doc.forget_view(gone);
        }
        self.enter(entering);
        true
    }

    /// 把前台以外的窗格 `pane` 中的文档 `doc` 去掉；窗格因此没有标签时连窗格一起去掉。
    ///
    /// 只调整窗格，不关闭文档：调用方确认文档仍是某个窗格的标签。
    pub fn remove_from_pane(&mut self, pane: PaneId, doc: DocumentId) {
        let Some(at) = self.panes.others.iter().position(|p| p.id == pane) else {
            return;
        };
        let other = &mut self.panes.others[at];
        let Some(slot) = other.tabs.iter().position(|id| *id == doc) else {
            return;
        };
        other.tabs.remove(slot);
        if other.active == Some(doc) {
            other.active = other.tabs.get(slot).or(other.tabs.last()).copied();
        }
        if other.tabs.is_empty() {
            self.panes.others.remove(at);
            self.panes.tree.remove(pane);
            if self.panes.docked == Some(pane) {
                self.panes.docked = None;
                self.panes.return_to = None;
            }
        }
        if let Some(document) = self.documents.iter_mut().find(|d| d.id == doc) {
            document.forget_view(pane);
        }
    }

    /// 合并全部窗格：其他窗格的标签依次加到前台窗格的后面（已有的不重复）。右栏停靠窗格不参与。
    pub fn unsplit(&mut self) {
        let docked = self.panes.docked;
        let others = std::mem::take(&mut self.panes.others);
        let mut kept = Vec::new();
        for pane in &others {
            if Some(pane.id) == docked {
                kept.push(pane.clone());
                continue;
            }
            for id in &pane.tabs {
                if let Some(index) = self.index_of(*id).filter(|&i| i >= self.panes.shown) {
                    let mut doc = self.documents.remove(index);
                    doc.show_in(self.panes.focused, Some(pane.id));
                    self.documents.insert(self.panes.shown, doc);
                    self.panes.shown += 1;
                }
            }
        }
        for doc in &mut self.documents {
            for pane in &others {
                if Some(pane.id) != docked {
                    doc.forget_view(pane.id);
                }
            }
        }
        self.panes.others = kept;
        self.panes.tree = Node::Pane(self.panes.focused);
    }

    /// 按窗格树和各窗格的标签恢复拆分：`panes` 中每一项是（窗格编号，标签，当前标签）。
    ///
    /// 第一个窗格成为前台；标签中已关闭的文档略去，没有任何标签的窗格不恢复。
    pub fn restore_panes(&mut self, tree: Node, panes: Vec<PaneTabs>) {
        self.panes.docked = None;
        self.panes.return_to = None;
        let ids = tree.panes();
        let mut panes: Vec<PaneTabs> = (panes.into_iter())
            .filter(|p| ids.contains(&p.id))
            .map(|mut p| {
                p.tabs.retain(|id| self.index_of(*id).is_some());
                p
            })
            .filter(|p| !p.tabs.is_empty())
            .collect();
        let mut tree = tree;
        for id in &ids {
            if !panes.iter().any(|p| p.id == *id) {
                tree.remove(*id);
            }
        }
        let Some(first) = tree.panes().first().copied() else {
            return;
        };
        let Some(at) = panes.iter().position(|p| p.id == first) else {
            return;
        };
        let entering = panes.remove(at);
        self.panes.next = ids.iter().map(|p| p.0 + 1).max().unwrap_or(1);
        self.panes.tree = tree;
        self.panes.others = panes;
        // 恢复时各窗格的视图状态都从开头开始。
        self.enter(entering);
        // 不属于任何窗格的文档（现场之外恢复的备份）放进前台窗格。
        let orphans: Vec<DocumentId> = (self.documents[self.panes.shown..].iter())
            .map(|d| d.id)
            .filter(|id| !self.panes.elsewhere(*id))
            .collect();
        for id in orphans {
            if let Some(index) = self.index_of(id) {
                self.bring(index);
            }
        }
    }
}
