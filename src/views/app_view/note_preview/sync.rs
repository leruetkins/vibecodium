//! Lifecycle of the read-only preview cards placed in the left sidebar.
//!
//! The calendar and the file explorer both mirror one note in the same card:
//! a note opened in a tab feeds incremental edits through `AppState`, a note
//! that only exists on disk is reloaded when the file tree version moves.

use super::*;

/// Smallest preview card the drag may leave: the header plus a few rows.
pub(super) const EXPLORER_PREVIEW_MIN_H: f32 = 96.0;
/// Height the card opens with.
pub(crate) const EXPLORER_PREVIEW_DEFAULT_H: f32 = 320.0;
/// Height the card never covers: titlebar, footer and a usable tree above it.
const EXPLORER_PREVIEW_RESERVED_H: f32 = 220.0;

/// Height the explorer card is allowed to take in a window of `viewport_h`.
pub(super) fn explorer_preview_max_h(viewport_h: f32) -> f32 {
    (viewport_h - EXPLORER_PREVIEW_RESERVED_H).max(EXPLORER_PREVIEW_MIN_H)
}

/// Height after dragging the card's top edge from `start_y` to `pointer_y`.
pub(super) fn explorer_preview_height_after_drag(
    start_h: f32,
    start_y: f32,
    pointer_y: f32,
    viewport_h: f32,
) -> f32 {
    (start_h - (pointer_y - start_y))
        .clamp(EXPLORER_PREVIEW_MIN_H, explorer_preview_max_h(viewport_h))
}

impl AppView {
    /// Height to paint the explorer card with, clamped to the current window.
    pub(super) fn explorer_preview_height_in(&self, viewport_h: f32) -> f32 {
        self.explorer_preview_height
            .clamp(EXPLORER_PREVIEW_MIN_H, explorer_preview_max_h(viewport_h))
    }

    /// Arms the top-edge drag of the explorer card.
    pub(crate) fn begin_explorer_preview_resize(
        &mut self,
        pointer_y: f32,
        viewport_h: f32,
        cx: &mut Context<Self>,
    ) {
        self.is_resizing_explorer_preview = true;
        self.explorer_preview_resize_start =
            (pointer_y, self.explorer_preview_height_in(viewport_h));
        cx.notify();
    }

    /// Follows the pointer: dragging the top edge up grows the card.
    pub(crate) fn drag_explorer_preview(
        &mut self,
        pointer_y: f32,
        viewport_h: f32,
        cx: &mut Context<Self>,
    ) {
        let (start_y, start_h) = self.explorer_preview_resize_start;
        let next = explorer_preview_height_after_drag(start_h, start_y, pointer_y, viewport_h);
        if (next - self.explorer_preview_height).abs() > 0.01 {
            self.explorer_preview_height = next;
            cx.notify();
        }
    }

    /// Path currently shown in the explorer preview, when the mode is on.
    pub(crate) fn explorer_preview_path(&self) -> Option<&Path> {
        self.explorer_note_preview
            .as_ref()
            .map(|state| state.path.as_path())
    }

    /// The eye button: turns the preview pane off or on. The feature itself
    /// stays enabled; only the settings flag can remove it.
    pub(crate) fn toggle_explorer_preview(&mut self, cx: &mut Context<Self>) {
        if self.explorer_preview_enabled {
            self.disable_explorer_preview(cx);
        } else {
            self.enable_explorer_preview(cx);
        }
    }

    /// Turns the pane on and shows the active note, so it is not blank until
    /// the first click.
    pub(crate) fn enable_explorer_preview(&mut self, cx: &mut Context<Self>) {
        self.explorer_preview_enabled = true;
        self.state.session.explorer_preview_open = true;
        self.state.queue_session_state_save(false);
        self.explorer_preview_active_path =
            self.state.active_document().map(|doc| doc.path.clone());
        self.show_active_note_in_explorer_preview();
        cx.notify();
    }

    /// Turns the pane off and drops its state.
    pub(crate) fn disable_explorer_preview(&mut self, cx: &mut Context<Self>) {
        self.explorer_preview_enabled = false;
        self.state.session.explorer_preview_open = false;
        self.state.queue_session_state_save(false);
        self.explorer_preview_header_menu.is_open = false;
        self.explorer_preview_header_menu.hovered_item = None;
        self.clear_explorer_preview(cx);
    }

    /// Shows the active note in the explorer card.
    pub(crate) fn show_active_note_in_explorer_preview(&mut self) {
        if self.explorer_note_preview.is_some() {
            return;
        }
        if let Some(path) = self.state.active_document().map(|doc| doc.path.clone()) {
            if !crate::state::is_empty_tab_path(&path) {
                self.explorer_note_preview =
                    self.build_note_preview_state(&path, None, self.state.file_tree_version);
            }
        }
    }

    /// Whatever changes the editor's active note (tab switch, history, search)
    /// also selects it in the tree and shows it in the card. A single click in
    /// the tree only moves the card, which is why the followed path is tracked
    /// separately from the previewed one.
    pub(crate) fn follow_active_note_in_explorer_preview(&mut self, cx: &mut Context<Self>) {
        let active = self.state.active_document().map(|doc| doc.path.clone());
        if self.explorer_preview_active_path == active {
            return;
        }
        self.explorer_preview_active_path = active.clone();
        if let Some(path) = active {
            if !crate::state::is_empty_tab_path(&path) {
                self.show_explorer_preview(path, cx);
            }
        }
    }

    /// Drops the explorer card without touching the mode flag.
    pub(crate) fn clear_explorer_preview(&mut self, cx: &mut Context<Self>) {
        self.explorer_note_preview = None;
        self.explorer_preview_scrollbar_drag.end();
        self.state.sidebar_preview_doc_id = None;
        self.state.sidebar_preview_edits.clear();
        cx.notify();
    }

    /// Shows `path` in the explorer preview pane (a single click in the tree).
    pub(crate) fn show_explorer_preview(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if !self.explorer_preview_enabled {
            return;
        }
        if self
            .explorer_note_preview
            .as_ref()
            .is_some_and(|state| state.path == path)
        {
            // The card already shows this note; only the row selection moves.
            if self.selected_sidebar_folder.take().is_some() {
                cx.notify();
            }
            return;
        }
        let Some(state) = self.build_note_preview_state(&path, None, self.state.file_tree_version)
        else {
            return;
        };
        self.state.sidebar_preview_doc_id = state.source_doc_id;
        self.explorer_note_preview = Some(state);
        self.explorer_preview_scrollbar_drag.end();
        // A single click replaces the folder selection, exactly like opening
        // a note does; otherwise the tree would keep the folder highlighted.
        self.selected_sidebar_folder = None;
        cx.notify();
    }

    /// Re-syncs the explorer card with the note it shows.
    pub(crate) fn sync_explorer_preview(&mut self) {
        let Some(path) = self.explorer_preview_path().map(Path::to_path_buf) else {
            return;
        };
        self.sync_note_preview_for(PreviewTarget::Explorer, &path, self.state.file_tree_version);
    }

    /// Ensures the read-only preview `target` mirrors `path`: incremental
    /// edits while the note is open in a tab, a disk reload when it is not.
    pub(crate) fn sync_note_preview_for(
        &mut self,
        target: PreviewTarget,
        path: &Path,
        file_tree_version: u64,
    ) {
        let live_doc_id = self
            .state
            .find_document_by_path(path)
            .filter(|&id| self.state.is_document_loaded(id));
        self.state.sidebar_preview_doc_id = live_doc_id;
        let pending_edits = std::mem::take(&mut self.state.sidebar_preview_edits);

        let same_note = match target {
            PreviewTarget::Modal => self.note_preview.as_ref(),
            PreviewTarget::Calendar => self.calendar_note_preview.as_ref(),
            PreviewTarget::Explorer => self.explorer_note_preview.as_ref(),
        }
        .is_some_and(|existing| existing.path == path);

        if same_note {
            if let Some(doc_id) = live_doc_id {
                let Some(live_version) = self.state.documents.get(&doc_id).map(|d| d.version)
                else {
                    return;
                };
                let existing = match target {
                    PreviewTarget::Modal => self.note_preview.as_mut(),
                    PreviewTarget::Calendar => self.calendar_note_preview.as_mut(),
                    PreviewTarget::Explorer => self.explorer_note_preview.as_mut(),
                };
                let Some(existing) = existing else {
                    return;
                };
                if existing.source_doc_id == Some(doc_id)
                    && existing.source_doc_version == Some(live_version)
                    && pending_edits.is_empty()
                {
                    return;
                }
                let can_apply_incrementally = existing.source_doc_id == Some(doc_id)
                    && !pending_edits.is_empty()
                    && pending_edits
                        .iter()
                        .all(|(ev_doc, _, _)| *ev_doc == doc_id)
                    && pending_edits
                        .last()
                        .is_some_and(|(_, ver, _)| *ver == live_version);
                if can_apply_incrementally {
                    // Reuse the split-pane incremental update path so edits
                    // outside the preview viewport do not rebuild or flicker
                    // the preview card.
                    let Some(live_doc) = self.state.documents.get(&doc_id) else {
                        return;
                    };
                    existing.view.scroll_top = existing.scroll_top;
                    let mut clear_tables = false;
                    for (_, _, note_edit) in &pending_edits {
                        if note_edit.line_diff != 0 {
                            clear_tables = true;
                        }
                        existing.view.apply_external_edit_detailed(live_doc, note_edit);
                    }
                    if clear_tables {
                        existing.table_layouts.borrow_mut().clear();
                    }
                    existing.scroll_top = existing.view.scroll_top;
                    existing.source_doc_version = Some(live_version);
                    return;
                }
                // Fallback when a tab just opened or the file reloaded from
                // disk: keep scroll_top and body_bounds intact and mark the
                // window dirty.
                existing.source_doc_id = Some(doc_id);
                existing.source_doc_version = Some(live_version);
                existing.view.doc_id = doc_id;
                existing.view.window = crate::editor_window::EditorWindow::default();
                existing.view.visual_cache_dirty = true;
                existing.table_layouts.borrow_mut().clear();
                return;
            }

            let existing = match target {
                PreviewTarget::Modal => self.note_preview.as_mut(),
                PreviewTarget::Calendar => self.calendar_note_preview.as_mut(),
                PreviewTarget::Explorer => self.explorer_note_preview.as_mut(),
            };
            if let Some(existing) = existing {
                // The card already holds a disk snapshot of this file: reload
                // it only when the tree saw a change, not on every frame.
                if existing.source_doc_id.is_none()
                    && existing.source_file_tree_version == file_tree_version
                {
                    return;
                }
                let title = existing.title.clone();
                if let Ok(disk_doc) = crate::document_buffer::DocumentBuffer::from_file(
                    crate::document_buffer::DocumentId::new(),
                    path.to_path_buf(),
                    title,
                    1,
                ) {
                    existing.view.doc_id = disk_doc.id;
                    existing.doc = disk_doc;
                    existing.source_doc_id = None;
                    existing.source_doc_version = None;
                    existing.source_file_tree_version = file_tree_version;
                    existing.view.window = crate::editor_window::EditorWindow::default();
                    existing.view.visual_cache_dirty = true;
                    existing.table_layouts.borrow_mut().clear();
                    return;
                }
            }
        }

        let next = self.build_note_preview_state(path, None, file_tree_version);
        let existing = match target {
            PreviewTarget::Modal => &mut self.note_preview,
            PreviewTarget::Calendar => &mut self.calendar_note_preview,
            PreviewTarget::Explorer => &mut self.explorer_note_preview,
        };
        *existing = next;
        self.preview_drag_mut(target).end();
    }
}
