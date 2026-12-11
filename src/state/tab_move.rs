use super::*;

impl AppState {
    /// Reorders a tab within `leaf_id` from `from_idx` to insertion boundary `insert_idx`.
    /// Returns the new index of the moved tab, or `None` if no reorder occurred.
    pub fn move_tab_in_leaf(
        &mut self,
        leaf_id: LeafId,
        from_idx: usize,
        insert_idx: usize,
    ) -> Option<usize> {
        let leaf = self.leaves.get_mut(&leaf_id)?;
        if from_idx >= leaf.tabs.len() {
            return None;
        }
        let clamped_insert = insert_idx.min(leaf.tabs.len());
        let final_idx = if clamped_insert > from_idx {
            clamped_insert - 1
        } else {
            clamped_insert
        };
        if final_idx == from_idx {
            return None;
        }

        let active_id = leaf.tabs.get(leaf.active_tab_index).map(|t| t.id);
        let tab = leaf.tabs.remove(from_idx);
        leaf.tabs.insert(final_idx, tab);
        if let Some(aid) = active_id {
            leaf.active_tab_index = leaf
                .tabs
                .iter()
                .position(|t| t.id == aid)
                .unwrap_or(final_idx);
        }

        if self.workspace.active_leaf == leaf_id {
            self.sync_active_leaf_open_tabs();
        }
        Some(final_idx)
    }

    /// Moves a tab from `source_leaf[source_idx]` into `target_leaf` at `insert_idx`.
    /// Collapses `source_leaf` if it becomes empty.
    pub fn move_tab_between_leaves(
        &mut self,
        source_leaf: LeafId,
        source_idx: usize,
        target_leaf: LeafId,
        insert_idx: usize,
    ) -> Option<(LeafId, usize)> {
        if source_leaf == target_leaf {
            let final_idx = self.move_tab_in_leaf(source_leaf, source_idx, insert_idx)?;
            return Some((target_leaf, final_idx));
        }

        let valid_source = self
            .leaves
            .get(&source_leaf)
            .is_some_and(|l| source_idx < l.tabs.len());
        if !valid_source || !self.leaves.contains_key(&target_leaf) {
            return None;
        }

        let tab = self.take_tab_from_leaf(source_leaf, source_idx)?;
        let tab_id = tab.id;
        let final_idx = {
            let target = self.leaves.get_mut(&target_leaf)?;
            let idx = insert_idx.min(target.tabs.len());
            target.tabs.insert(idx, tab);
            target.active_tab_index = idx;
            idx
        };

        self.workspace.active_leaf = target_leaf;
        self.mark_tab_view_needs_relayout(tab_id);
        self.invalidate_layout_caches();
        Some((target_leaf, final_idx))
    }

    /// Splits `target_leaf` along `direction` (`insert_before` = left/top) and moves
    /// `source_leaf[source_idx]` into the newly created leaf.
    pub fn split_and_move_tab(
        &mut self,
        source_leaf: LeafId,
        source_idx: usize,
        target_leaf: LeafId,
        direction: crate::workspace::SplitDirection,
        insert_before: bool,
    ) -> Option<(LeafId, usize)> {
        let source_len = self.leaves.get(&source_leaf)?.tabs.len();
        if source_idx >= source_len || !self.leaves.contains_key(&target_leaf) {
            return None;
        }
        if source_leaf == target_leaf && source_len <= 1 {
            return None;
        }

        let new_leaf_id = LeafId::new();
        if !self
            .workspace
            .split_leaf_side(target_leaf, direction, insert_before, new_leaf_id)
        {
            return None;
        }

        let Some(tab) = self.take_tab_from_leaf(source_leaf, source_idx) else {
            self.workspace.close_leaf(new_leaf_id);
            return None;
        };
        let tab_id = tab.id;
        self.leaves.insert(
            new_leaf_id,
            crate::workspace::LeafState::with_initial_tab(new_leaf_id, tab),
        );
        self.workspace.active_leaf = new_leaf_id;
        self.mark_tab_view_needs_relayout(tab_id);
        self.invalidate_layout_caches();
        Some((new_leaf_id, 0))
    }

    fn take_tab_from_leaf(
        &mut self,
        source_leaf: LeafId,
        source_idx: usize,
    ) -> Option<crate::workspace::Tab> {
        let (tab, became_empty, new_active_doc) = {
            let leaf = self.leaves.get_mut(&source_leaf)?;
            if source_idx >= leaf.tabs.len() {
                return None;
            }
            let tab = leaf.tabs.remove(source_idx);
            let empty = leaf.tabs.is_empty();
            if !empty {
                if source_idx < leaf.active_tab_index {
                    leaf.active_tab_index -= 1;
                } else if leaf.active_tab_index >= leaf.tabs.len() {
                    leaf.active_tab_index = leaf.tabs.len() - 1;
                }
            }
            let doc_id = leaf.active_tab().and_then(|t| match t.content {
                crate::workspace::TabContent::Document { id } => Some(id),
                _ => None,
            });
            (tab, empty, doc_id)
        };

        if became_empty {
            if self.workspace.leaves().len() > 1 {
                self.workspace.close_leaf(source_leaf);
                self.leaves.remove(&source_leaf);
            } else if let Some(leaf) = self.leaves.get_mut(&source_leaf) {
                leaf.tabs.push(crate::workspace::Tab::new_empty());
                leaf.active_tab_index = 0;
            }
        } else if let Some(doc_id) = new_active_doc {
            self.ensure_document_loaded(doc_id);
        }

        Some(tab)
    }

    fn mark_tab_view_needs_relayout(&mut self, tab_id: TabId) {
        if let Some(view) = self.views.get_mut(&tab_id) {
            view.visual_cache_dirty = true;
            view.measured_viewport_h = None;
        }
    }

    fn sync_active_leaf_open_tabs(&mut self) {
        if let Some(leaf) = self.leaves.get(&self.workspace.active_leaf) {
            self.open_tabs = leaf
                .tabs
                .iter()
                .filter_map(|t| match &t.content {
                    crate::workspace::TabContent::Document { id } => {
                        self.document_path(*id).map(|p| p.to_path_buf())
                    }
                    crate::workspace::TabContent::Empty => Some(PathBuf::from("newtab")),
                    _ => None,
                })
                .collect();
            self.session.open_tabs = self.open_tabs.clone();
        }
    }
}

#[cfg(test)]
mod tests;
