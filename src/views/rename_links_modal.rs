//! Modal shown when renaming a note that other documents link to,
//! offering to update links in selected referencing files.

mod render;

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use gpui::{point, px, Context, Window};

use crate::search::wiki::{
    apply_link_rewrite_edits, collect_multi_link_rewrite_edits, BacklinkRow, VaultTargets,
};
use crate::views::app_view::{lexical_normalize, AppView};
use crate::views::scrollbar::ScrollbarGeometry;
use crate::views::sidebar::{file_actions, folder_actions, tree::sidebar_scrollbar_style};

const MODAL_ROW_H: f32 = 42.0;
const MODAL_ROW_GAP: f32 = 2.0;
const MODAL_ROW_STRIDE: f32 = MODAL_ROW_H + MODAL_ROW_GAP;
const MODAL_LIST_MAX_H: f32 = 260.0;
const MODAL_OVERSCAN_ROWS: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinksModalKind {
    Rename,
    MoveFile,
    MoveFolder,
}

#[derive(Clone, Debug)]
pub struct RenameBacklinkItem {
    pub title: String,
    pub rel_path: String,
    pub path: PathBuf,
    pub count: usize,
    pub checked: bool,
}

#[derive(Clone, Debug)]
pub struct RenameLinksModalState {
    pub kind: LinksModalKind,
    pub old_path: PathBuf,
    pub new_path: PathBuf,
    pub dest_parent: PathBuf,
    pub new_title: String,
    pub from_sidebar: bool,
    pub moved_files: Vec<(PathBuf, PathBuf)>,
    pub items: Vec<RenameBacklinkItem>,
}

impl RenameLinksModalState {
    pub fn checked_count(&self) -> usize {
        self.items.iter().filter(|item| item.checked).count()
    }

    pub fn all_checked(&self) -> bool {
        !self.items.is_empty() && self.items.iter().all(|item| item.checked)
    }

    pub fn toggle_item(&mut self, index: usize) {
        if let Some(item) = self.items.get_mut(index) {
            item.checked = !item.checked;
        }
    }

    pub fn toggle_all(&mut self) {
        let next = !self.all_checked();
        for item in &mut self.items {
            item.checked = next;
        }
    }

    pub fn matches_old_path(&self, path: &Path) -> bool {
        self.kind == LinksModalKind::Rename
            && lexical_normalize(path) == lexical_normalize(&self.old_path)
    }

    pub fn label_stripping(&self, suffixes: &[&str]) -> String {
        let raw = self
            .new_path
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.new_title.clone());
        for suffix in suffixes {
            if let Some(stripped) = raw.strip_suffix(suffix) {
                return stripped.to_string();
            }
        }
        raw
    }
}

fn display_title_from_rel(rel: &str) -> String {
    let p = Path::new(rel);
    p.file_stem()
        .or_else(|| p.file_name())
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

pub(crate) fn build_rename_backlink_items(
    rows: Vec<BacklinkRow>,
    root: &Path,
) -> Vec<RenameBacklinkItem> {
    let mut items: Vec<RenameBacklinkItem> = rows
        .into_iter()
        .map(|row| RenameBacklinkItem {
            title: display_title_from_rel(&row.source_path),
            path: root.join(&row.source_path),
            rel_path: row.source_path,
            count: row.count,
            checked: true,
        })
        .collect();
    items.sort_by(|a, b| a.rel_path.to_lowercase().cmp(&b.rel_path.to_lowercase()));
    items
}

impl AppView {
    /// Pending note title shown while backlink-rename confirmation is open so the UI
    /// keeps displaying the new name until the user confirms or cancels.
    pub(crate) fn pending_rename_display_title(&self, path: &Path) -> Option<String> {
        let modal = self.rename_links_modal.as_ref()?;
        modal
            .matches_old_path(path)
            .then(|| modal.new_title.clone())
    }

    /// Pending filename label (stripping listed suffixes such as `.md`) shown while
    /// backlink-rename confirmation is open.
    pub(crate) fn pending_rename_label_stripping(
        &self,
        path: &Path,
        suffixes: &[&str],
    ) -> Option<String> {
        let modal = self.rename_links_modal.as_ref()?;
        modal
            .matches_old_path(path)
            .then(|| modal.label_stripping(suffixes))
    }

    pub(crate) fn open_rename_links_modal(
        &mut self,
        old_path: PathBuf,
        new_path: PathBuf,
        new_title: String,
        from_sidebar: bool,
        backlinks: Vec<BacklinkRow>,
    ) {
        let moved_files = vec![(old_path.clone(), new_path.clone())];
        self.open_links_modal_with_kind(
            LinksModalKind::Rename,
            old_path,
            new_path,
            PathBuf::new(),
            new_title,
            from_sidebar,
            moved_files,
            backlinks,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn open_links_modal_with_kind(
        &mut self,
        kind: LinksModalKind,
        old_path: PathBuf,
        new_path: PathBuf,
        dest_parent: PathBuf,
        new_title: String,
        from_sidebar: bool,
        moved_files: Vec<(PathBuf, PathBuf)>,
        backlinks: Vec<BacklinkRow>,
    ) {
        let root = self.state.workspace_path.clone().unwrap_or_default();
        let items = build_rename_backlink_items(backlinks, &root);
        self.rename_links_scroll_handle
            .set_offset(point(px(0.0), px(0.0)));
        self.rename_links_scrollbar_drag.end();
        self.rename_links_modal = Some(RenameLinksModalState {
            kind,
            old_path,
            new_path,
            dest_parent,
            new_title,
            from_sidebar,
            moved_files,
            items,
        });
    }

    fn collect_moved_note_pairs(&self, source: &Path, target: &Path, is_folder: bool) -> Vec<(PathBuf, PathBuf)> {
        if !is_folder {
            return vec![(source.to_path_buf(), target.to_path_buf())];
        }
        let mut pairs = Vec::new();
        let mut seen = std::collections::HashSet::new();
        let mut candidates = crate::views::goto_search::collect_goto_files(&self.state.file_tree, usize::MAX);
        for doc in self.state.documents.values() {
            candidates.push(doc.path.clone());
        }
        for path in candidates {
            if path.starts_with(source) {
                if let Ok(suffix) = path.strip_prefix(source) {
                    let norm = lexical_normalize(&path);
                    if seen.insert(norm) {
                        let dest = target.join(suffix);
                        pairs.push((path, dest));
                    }
                }
            }
        }
        pairs
    }

    fn collect_move_affected_backlinks(
        &self,
        moved_files: &[(PathBuf, PathBuf)],
    ) -> Vec<BacklinkRow> {
        let Some(root) = self.state.workspace_path.as_deref() else {
            return Vec::new();
        };
        let mut moved_rel_pairs = Vec::with_capacity(moved_files.len());
        let mut moved_rel_map = HashMap::with_capacity(moved_files.len());
        let mut candidates = BTreeMap::<String, ()>::new();

        for (old_abs, new_abs) in moved_files {
            if let (Ok(old_r), Ok(new_r)) = (old_abs.strip_prefix(root), new_abs.strip_prefix(root)) {
                let old_rel = old_r.to_string_lossy().replace('\\', "/");
                let new_rel = new_r.to_string_lossy().replace('\\', "/");
                moved_rel_map.insert(old_rel.clone(), new_rel.clone());
                moved_rel_pairs.push((old_rel, new_rel));
            }
            for row in self.state.wiki_index.all_backlinks(old_abs) {
                candidates.entry(row.source_path).or_insert(());
            }
        }
        if candidates.is_empty() || moved_rel_pairs.is_empty() {
            return Vec::new();
        }

        let pre_targets = self.state.wiki_index.vault_targets();
        let post_targets = pre_targets.with_moved(&moved_rel_pairs);
        let mut rows = Vec::new();
        for pre_source_rel in candidates.into_keys() {
            let source_abs = root.join(&pre_source_rel);
            let post_source_rel = moved_rel_map
                .get(&pre_source_rel)
                .map(|s| s.as_str())
                .unwrap_or(pre_source_rel.as_str());
            let text_opt = self
                .state
                .find_document_by_path(&source_abs)
                .and_then(|id| self.state.documents.get(&id))
                .map(|doc| doc.content())
                .or_else(|| std::fs::read_to_string(&source_abs).ok());
            let Some(text) = text_opt else {
                continue;
            };
            let edits = collect_multi_link_rewrite_edits(
                &text,
                &pre_source_rel,
                post_source_rel,
                &moved_rel_pairs,
                &pre_targets,
                &post_targets,
            );
            if !edits.is_empty() {
                rows.push(BacklinkRow {
                    source_path: pre_source_rel,
                    count: edits.len(),
                });
            }
        }
        rows
    }

    fn finalize_move(
        &mut self,
        source: &Path,
        dest_folder: &Path,
        new_path: &Path,
        is_folder: bool,
        cx: &mut Context<Self>,
    ) {
        let is_open = self.state.find_document_by_path(source).is_some()
            || self.state.open_tabs.contains(&source.to_path_buf());
        self.state.handle_file_renamed(source, new_path);
        self.state.expanded_folders.remove(source);
        self.state.expanded_folders.insert(dest_folder.to_path_buf());
        self.state.expanded_folders.insert(new_path.to_path_buf());
        self.state.reload_file_tree();
        self.state.publish_snapshot();
        self.state.status_text = if is_folder {
            self.t("sidebar.folder_moved")
        } else {
            self.t("sidebar.file_moved")
        };
        if is_folder || !is_open {
            let flash_target = new_path.to_path_buf();
            self.sidebar_move_flash = Some(flash_target.clone());
            self.sidebar_move_flash_fading = false;
            self.sidebar_move_flash_seq = self.sidebar_move_flash_seq.wrapping_add(1);
            self.schedule_sidebar_move_flash_clear(flash_target, cx);
        }
    }

    /// Validates a file/folder move, opens the backlinks confirmation modal if any
    /// referencing file needs link updates, or executes the move immediately otherwise.
    pub(crate) fn perform_or_confirm_move(
        &mut self,
        source: PathBuf,
        dest_folder: PathBuf,
        is_folder: bool,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let target = if is_folder {
            folder_actions::validate_move_folder(&source, &dest_folder)?
        } else {
            file_actions::validate_move_file(&source, &dest_folder)?
        };
        if target == source {
            return Ok(());
        }

        let moved_files = self.collect_moved_note_pairs(&source, &target, is_folder);
        let backlinks = self.collect_move_affected_backlinks(&moved_files);
        if !backlinks.is_empty() {
            let title = target
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            let kind = if is_folder {
                LinksModalKind::MoveFolder
            } else {
                LinksModalKind::MoveFile
            };
            self.open_links_modal_with_kind(
                kind,
                source,
                target,
                dest_folder,
                title,
                true,
                moved_files,
                backlinks,
            );
            return Ok(());
        }

        let new_path = if is_folder {
            folder_actions::move_folder(&source, &dest_folder)?
        } else {
            file_actions::move_file(&source, &dest_folder)?
        };
        self.finalize_move(&source, &dest_folder, &new_path, is_folder, cx);
        Ok(())
    }

    pub fn close_rename_links_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.rename_links_modal.take().is_some() {
            self.rename_links_scrollbar_drag.end();
            window.focus(&self.focus_handle);
            cx.notify();
        }
    }

    pub fn toggle_rename_link_item(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(modal) = self.rename_links_modal.as_mut() {
            modal.toggle_item(index);
            cx.notify();
        }
    }

    pub fn toggle_all_rename_link_items(&mut self, cx: &mut Context<Self>) {
        if let Some(modal) = self.rename_links_modal.as_mut() {
            modal.toggle_all();
            cx.notify();
        }
    }

    pub(crate) fn handle_rename_links_scrollbar_drag(
        &mut self,
        pointer_y: f32,
        cx: &mut Context<Self>,
    ) {
        if !self.rename_links_scrollbar_drag.active {
            return;
        }
        let style = sidebar_scrollbar_style();
        let Some(geometry) =
            ScrollbarGeometry::from_handle(&self.rename_links_scroll_handle, &style)
        else {
            return;
        };
        if geometry.apply_drag(
            &self.rename_links_scroll_handle,
            &self.rename_links_scrollbar_drag,
            pointer_y,
        ) {
            cx.notify();
        }
    }

    pub fn confirm_rename_links_modal(
        &mut self,
        update_links: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(modal) = self.rename_links_modal.take() else {
            return;
        };
        self.rename_links_scrollbar_drag.end();

        let pre_targets = if update_links {
            Some(self.state.wiki_index.vault_targets())
        } else {
            None
        };

        let action_res: Result<(PathBuf, Vec<(PathBuf, PathBuf)>), String> = match modal.kind {
            LinksModalKind::MoveFile => {
                file_actions::move_file(&modal.old_path, &modal.dest_parent).map(|new_p| {
                    let is_folder = false;
                    self.finalize_move(&modal.old_path, &modal.dest_parent, &new_p, is_folder, cx);
                    (new_p, modal.moved_files.clone())
                })
            }
            LinksModalKind::MoveFolder => {
                folder_actions::move_folder(&modal.old_path, &modal.dest_parent).map(|new_p| {
                    let is_folder = true;
                    self.finalize_move(&modal.old_path, &modal.dest_parent, &new_p, is_folder, cx);
                    (new_p, modal.moved_files.clone())
                })
            }
            LinksModalKind::Rename if modal.from_sidebar => {
                let new_name = modal
                    .new_path
                    .file_name()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| modal.new_title.clone());
                file_actions::rename_file(&modal.old_path, &new_name).map(|new_p| {
                    self.state.handle_file_renamed(&modal.old_path, &new_p);
                    if self.selected_sidebar_folder.as_deref() == Some(modal.old_path.as_path()) {
                        self.selected_sidebar_folder = None;
                    }
                    self.state.reload_file_tree();
                    self.state.publish_snapshot();
                    let moved = vec![(modal.old_path.clone(), new_p.clone())];
                    (new_p, moved)
                })
            }
            LinksModalKind::Rename => self
                .state
                .rename_note(&modal.old_path, &modal.new_title)
                .map(|new_p| {
                    let moved = vec![(modal.old_path.clone(), new_p.clone())];
                    (new_p, moved)
                }),
        };

        match action_res {
            Ok((_actual_new_path, moved_pairs)) => {
                if let Some(root) = self.state.vault.as_ref().map(|v| v.root.clone()) {
                    let mut fh_data =
                        crate::plugins::folder_hierarchy::load_plugin_data(Some(&root));
                    let mut changed = false;
                    for (old_p, new_p) in &moved_pairs {
                        if let (Ok(old_r), Ok(new_r)) =
                            (old_p.strip_prefix(&root), new_p.strip_prefix(&root))
                        {
                            crate::plugins::folder_hierarchy::remap_journal_path(
                                &mut fh_data.journal,
                                &old_r.to_string_lossy(),
                                &new_r.to_string_lossy(),
                            );
                            changed = true;
                        }
                    }
                    if changed {
                        let _ = crate::plugins::folder_hierarchy::save_plugin_data(&root, &fh_data);
                    }
                }
                if let Some(pre_targets) = pre_targets {
                    self.rewrite_selected_backlinks(&moved_pairs, &modal.items, &pre_targets);
                }
                *self.outline.links.borrow_mut() = None;
                self.row_shape_cache.borrow_mut().clear();
            }
            Err(err) => {
                self.push_notification(
                    crate::views::notification::NotificationType::Error,
                    None,
                    err,
                    Some(6000),
                    cx,
                );
            }
        }

        window.focus(&self.focus_handle);
        cx.notify();
    }

    fn rewrite_selected_backlinks(
        &mut self,
        moved_pairs: &[(PathBuf, PathBuf)],
        items: &[RenameBacklinkItem],
        pre_targets: &VaultTargets,
    ) {
        let Some(root) = self.state.workspace_path.clone() else {
            return;
        };
        let mut moved_rel_pairs = Vec::with_capacity(moved_pairs.len());
        let mut moved_abs_map = HashMap::with_capacity(moved_pairs.len());
        let mut moved_rel_map = HashMap::with_capacity(moved_pairs.len());
        let mut index_refresh_paths = Vec::with_capacity(moved_pairs.len());

        for (old_abs, new_abs) in moved_pairs {
            moved_abs_map.insert(lexical_normalize(old_abs), new_abs.clone());
            index_refresh_paths.push(new_abs.clone());
            if let (Ok(old_r), Ok(new_r)) = (old_abs.strip_prefix(&root), new_abs.strip_prefix(&root)) {
                let old_rel = old_r.to_string_lossy().replace('\\', "/");
                let new_rel = new_r.to_string_lossy().replace('\\', "/");
                moved_rel_map.insert(old_rel.clone(), new_rel.clone());
                moved_rel_pairs.push((old_rel, new_rel));
            }
        }
        if moved_rel_pairs.is_empty() {
            return;
        }
        let post_targets = pre_targets.with_moved(&moved_rel_pairs);

        for item in items.iter().filter(|i| i.checked) {
            let actual_source_abs = moved_abs_map
                .get(&lexical_normalize(&item.path))
                .unwrap_or(&item.path);
            let pre_source_rel = item.rel_path.as_str();
            let post_source_rel = moved_rel_map
                .get(pre_source_rel)
                .map(|s| s.as_str())
                .unwrap_or(pre_source_rel);

            if let Some(doc_id) = self
                .state
                .find_document_by_path(actual_source_abs)
                .filter(|id| self.state.documents.contains_key(id))
            {
                let (text, was_dirty) = {
                    let doc = &self.state.documents[&doc_id];
                    (doc.content(), doc.is_dirty)
                };
                let edits = collect_multi_link_rewrite_edits(
                    &text,
                    pre_source_rel,
                    post_source_rel,
                    &moved_rel_pairs,
                    pre_targets,
                    &post_targets,
                );
                if edits.is_empty() {
                    continue;
                }

                let mut events = Vec::with_capacity(edits.len());
                if let Some(doc) = self.state.documents.get_mut(&doc_id) {
                    for (start, end, replacement) in edits.into_iter().rev() {
                        let removed = doc.slice_to_string(start..end);
                        let (_, note_edit, edit_event) =
                            doc.record_change(start, removed, replacement, start, start, None);
                        events.push((edit_event, note_edit));
                    }
                }
                for (edit_event, note_edit) in events {
                    self.state.dispatch_edit_event(&edit_event, &note_edit);
                }
                for view in self.state.views.values_mut() {
                    if view.doc_id == doc_id {
                        view.visual_cache_dirty = true;
                    }
                }
                if !was_dirty {
                    self.state.save_document(doc_id);
                } else {
                    index_refresh_paths.push(actual_source_abs.clone());
                }
            } else if let Ok(text) = std::fs::read_to_string(actual_source_abs) {
                let edits = collect_multi_link_rewrite_edits(
                    &text,
                    pre_source_rel,
                    post_source_rel,
                    &moved_rel_pairs,
                    pre_targets,
                    &post_targets,
                );
                if edits.is_empty() {
                    continue;
                }
                let updated = apply_link_rewrite_edits(&text, &edits);
                if crate::save_manager::safe_write(actual_source_abs, &updated).is_ok() {
                    index_refresh_paths.push(actual_source_abs.clone());
                }
            }
        }

        self.state.wiki_index.update_paths(index_refresh_paths);
    }

    pub(crate) fn handle_rename_links_modal_key(
        &mut self,
        event: &gpui::KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.keystroke.key == "escape" {
            self.close_rename_links_modal(window, cx);
        }
    }

}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_state() -> RenameLinksModalState {
        let root = Path::new("vault");
        let items = build_rename_backlink_items(
            vec![
                BacklinkRow {
                    source_path: "sub/Zebra.md".to_string(),
                    count: 2,
                },
                BacklinkRow {
                    source_path: "alpha.md".to_string(),
                    count: 1,
                },
            ],
            root,
        );
        RenameLinksModalState {
            kind: LinksModalKind::Rename,
            old_path: root.join("Target.md"),
            new_path: root.join("Renamed.md"),
            dest_parent: PathBuf::new(),
            new_title: "Renamed".to_string(),
            from_sidebar: false,
            moved_files: vec![(root.join("Target.md"), root.join("Renamed.md"))],
            items,
        }
    }

    #[test]
    fn build_items_sorts_case_insensitively_and_defaults_checked() {
        let state = sample_state();
        assert_eq!(state.items.len(), 2);
        assert_eq!(state.items[0].rel_path, "alpha.md");
        assert_eq!(state.items[0].title, "alpha");
        assert_eq!(state.items[1].rel_path, "sub/Zebra.md");
        assert_eq!(state.items[1].title, "Zebra");
        assert_eq!(state.items[1].count, 2);
        assert!(state.all_checked());
        assert_eq!(state.checked_count(), 2);
    }

    #[test]
    fn toggle_item_and_toggle_all_update_selection_state() {
        let mut state = sample_state();
        state.toggle_item(0);
        assert!(!state.all_checked());
        assert_eq!(state.checked_count(), 1);
        assert!(!state.items[0].checked);
        assert!(state.items[1].checked);

        // When only a subset is checked, toggle_all selects all.
        state.toggle_all();
        assert!(state.all_checked());
        assert_eq!(state.checked_count(), 2);

        // When all are checked, toggle_all unchecks all.
        state.toggle_all();
        assert!(!state.all_checked());
        assert_eq!(state.checked_count(), 0);
    }

    #[test]
    fn pending_rename_matches_normalized_path_and_strips_suffixes() {
        let state = sample_state();
        assert!(state.matches_old_path(Path::new("vault/./Target.md")));
        assert!(!state.matches_old_path(Path::new("vault/Other.md")));
        assert_eq!(state.label_stripping(&[".md"]), "Renamed");

        let mut txt_state = state.clone();
        txt_state.new_path = PathBuf::from("vault/Renamed.txt");
        assert_eq!(txt_state.label_stripping(&[".md"]), "Renamed.txt");
    }
}
