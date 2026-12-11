//! The fold chevron's own context menu.
//!
//! The menu renderer and its item helpers are shared with the editor menu;
//! only the target and the two collapse actions live here.

use gpui::Context;

use crate::code_scan::SCAN_SLICE_LINES;
use crate::document_buffer::DocumentBuffer;
use crate::views::app_view::AppView;
use crate::views::editor_context_menu::{item, ContextMenuState};

/// The pane and block whose chevron opened the menu. The pane matters: a
/// background pane can draw a chevron while another pane holds focus.
#[derive(Clone, Copy, Debug)]
pub struct CodeFoldTarget {
    pub leaf_id: Option<crate::workspace::LeafId>,
    pub block_id: usize,
    pub fence_line: usize,
    pub already_collapsed: bool,
}

impl AppView {
    /// Opens a small menu with the two collapse scopes. Left-click on the
    /// chevron remains the toggle; this menu never expands anything.
    pub(crate) fn open_code_fold_context_menu(
        &mut self,
        target: CodeFoldTarget,
        x: f32,
        y: f32,
        cx: &mut Context<Self>,
    ) {
        self.file_context_menu.is_open = false;
        self.folder_context_menu.is_open = false;
        self.tab_context_menu.is_open = false;
        self.ribbon_context_menu.is_open = false;
        self.more_options_menu.is_open = false;
        self.close_tabs_popup(cx);
        self.image_popover = None;

        let lang = self.config.ui.language.as_str();
        let items = vec![
            item(
                "code-fold-this",
                crate::i18n::t("editor.context.fold_this_block", lang),
                "code",
                target.already_collapsed,
            ),
            item(
                "code-fold-all",
                crate::i18n::t("editor.context.fold_all_blocks", lang),
                "fold",
                false,
            ),
            item(
                "code-unfold-all",
                crate::i18n::t("editor.context.unfold_all_blocks", lang),
                "unfold",
                false,
            ),
        ];

        let session_id = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;

        self.editor_context_menu = ContextMenuState {
            is_open: true,
            session_id,
            position_x: x,
            position_y: y,
            items,
            active_path: Vec::new(),
            table_target: None,
            image_target: None,
            code_fold_target: Some(target),
        };
        cx.notify();
    }

    /// Applies one of the two collapse scopes to the pane that drew the menu.
    pub(crate) fn apply_code_fold_action(
        &mut self,
        action_id: &str,
        target: CodeFoldTarget,
        cx: &mut Context<Self>,
    ) {
        let doc_id = match target.leaf_id {
            Some(lid) => self.state.view_for_leaf(lid).map(|v| v.doc_id),
            None => self.state.active_view().map(|v| v.doc_id),
        };
        let Some(doc_id) = doc_id else { return; };

        if action_id == "code-unfold-all" {
            let view = match target.leaf_id {
                Some(lid) => self.state.view_for_leaf_mut(lid),
                None => self.state.active_view_mut(),
            };
            if let Some(view) = view {
                view.expand_all_code_blocks();
                cx.notify();
            }
            return;
        }

        // Complete the fence scan in bounded slices. Ids are handed out in
        // fence order, so the last state names every block in the note.
        let count = {
            let Some(doc) = self.state.documents.get_mut(&doc_id) else {
                return;
            };
            code_block_count(doc)
        };

        // Park the caret before touching the folds: a caret left in a hidden
        // body would unfold the block again on the next cache rebuild.
        let park_offset = {
            let view = match target.leaf_id {
                Some(lid) => self.state.view_for_leaf(lid),
                None => self.state.active_view(),
            };
            let doc = self.state.documents.get(&doc_id);
            match (view, doc) {
                (Some(view), Some(doc)) => view.caret_park_offset_for_fold(doc, target.fence_line),
                _ => None,
            }
        };

        let view = match target.leaf_id {
            Some(lid) => self.state.view_for_leaf_mut(lid),
            None => self.state.active_view_mut(),
        };
        let Some(view) = view else { return; };
        if let Some(offset) = park_offset {
            view.cursor_offset = offset;
            view.selection_anchor = None;
        }
        if action_id == "code-fold-all" {
            view.collapse_code_blocks(0..count);
        } else if !view.is_code_block_collapsed(target.block_id) {
            view.collapse_code_blocks([target.block_id]);
        }
        cx.notify();
    }
}

/// Number of code blocks in a note, counting an unterminated last block.
///
/// The scan is done in slices so a very large note is never copied into a
/// single string; the checkpoints already hold the resume state.
fn code_block_count(doc: &mut DocumentBuffer) -> usize {
    while doc.scan_code_ahead(SCAN_SLICE_LINES) > 0 {}
    let state = doc.code_checkpoints.cursor_state();
    state.block_id + usize::from(state.in_code_block)
}

#[cfg(test)]
mod tests;
