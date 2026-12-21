//! 自动保存：生效的自动保存方式、计时与保存。

use super::*;

impl App {
    /// 返回当前生效的自动保存模式：未显式配置时默认在停止输入后自动保存。
    pub(crate) fn effective_auto_save(&self) -> AutoSave {
        self.config.auto_save.unwrap_or(AutoSave::AfterDelay)
    }

    /// 事件循环空闲时调用：焦点离开编辑区（例如切到终端）时保存当前文档；「停止输入后」时，有
    /// 修改的文档在最后一次修改 [`AUTO_SAVE_DELAY`] 之后保存。返回下一次需要调用的时刻。
    pub(in crate::app) fn auto_save_tick(&mut self, now: Instant) -> Option<Instant> {
        if self.frame.bench.silent() {
            return None;
        }
        // 查找条和跳转条在编辑区之内，不算离开。
        let left = self.auto_save_watch.focus == Some(Focus::Editor)
            && !matches!(
                self.focus,
                Focus::Editor | Focus::Search | Focus::Replace | Focus::Prompt
            );
        self.auto_save_watch.focus = Some(self.focus);
        if left {
            self.auto_save_active();
        }

        let writing = self.writing_workspace();
        let auto_save = self.effective_auto_save();
        let watch = &mut self.auto_save_watch;
        if auto_save != AutoSave::AfterDelay {
            watch.due = None;
            return None;
        }
        let dirty: Vec<(DocumentId, u64)> = (self.editor.documents.iter())
            .filter(|doc| doc.is_dirty() && !doc.in_conflict())
            .filter(|doc| !writing || doc.path.is_some())
            .map(|doc| (doc.id, doc.revision))
            .collect();
        // 保存过而没有保存成功的（只读、已删除、没有路径）不每隔一段时间重试，再修改后再保存。
        if dirty.is_empty() || dirty == watch.tried {
            watch.due = None;
            return None;
        }
        let due = watch.due.as_ref().and_then(|(seen, at)| {
            let same = *seen == dirty
                || (writing && seen.iter().map(|d| d.0).eq(dirty.iter().map(|d| d.0)));
            same.then_some(*at)
        });
        match due {
            Some(at) if now < at => Some(at),
            Some(_) => {
                let ids: Vec<DocumentId> = dirty.iter().map(|&(id, _)| id).collect();
                watch.due = None;
                watch.tried = dirty;
                self.auto_save(&ids);
                None
            }
            _ => {
                let at = now + AUTO_SAVE_DELAY;
                watch.due = Some((dirty, at));
                Some(at)
            }
        }
    }

    /// 开启「自动保存」时，在切换离开之前保存当前文档。
    pub(in crate::app::workspace) fn auto_save_active(&mut self) {
        if let Some(id) = self.editor.active().map(|d| d.id) {
            self.auto_save(&[id]);
        }
    }

    /// 开启「自动保存」时，保存 `ids` 中有修改的文档。
    ///
    /// 只保存有路径且可写的文档，跳过几种情况：不格式化，因为用户不在操作，不应产生额外改动；正在
    /// 格式化的文档，格式化结果返回时会修改内容；磁盘上已被其他程序修改的文档，避免未经提示覆盖；
    /// 窗口上有提示框时也不保存，提示框会使窗口失去焦点，用户随后点「不保存」就不再有效。保存成功
    /// 时不提示，失败时仍然提示。
    pub(in crate::app) fn auto_save(&mut self, ids: &[DocumentId]) {
        if self.effective_auto_save() == AutoSave::Off {
            return;
        }
        #[cfg(target_os = "macos")]
        if self
            .window
            .handle
            .as_deref()
            .is_some_and(crate::macos::has_sheet)
        {
            return;
        }
        for &id in ids {
            let Some(doc) = self.editor.document(id) else {
                continue;
            };
            let candidate =
                doc.is_dirty() && doc.title.is_none() && doc.unwritable_reason().is_none();
            // 文件已从磁盘上删除：不自动写回，改为提示一次重新创建的方法；文件恢复后被再次删除时
            // 重新提示。
            if candidate && doc.deleted_on_disk() {
                if self.deleted_told.insert(id) {
                    let name = doc.name().into_owned();
                    let message = match crate::keymap::shortcut(crate::keymap::Action::Save) {
                        Some(key) => t!("workspace-deleted-on-disk-key", name = name, key = key),
                        None => t!("workspace-deleted-on-disk", name = name),
                    };
                    self.notify(NoticeKind::Warning, message);
                }
                continue;
            }
            self.deleted_told.remove(&id);
            if candidate && doc.can_save_quietly() {
                self.write_document_with(id, None, true, true);
            }
        }
    }
}
