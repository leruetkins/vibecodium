use std::cell::Cell;
use std::time::Instant;

use crate::document_buffer::{
    transform_offset, transform_selection_range, Bias, BufferEvent, DocumentBuffer, DocumentId,
    Edit, ViewportAnchor,
};
use crate::editor_window::EditorWindow;
use crate::state::NoteEditEvent;
use crate::workspace::session_core::ops::{EditEvent, TextOp};
use crate::workspace::session_core::undo::Selection;
use crate::workspace::TabId;

mod block;
mod cache;
mod title;
mod edit;
mod visual;

pub use block::{BlockPoint, BlockSelection};

#[derive(Clone, Copy, Debug)]
pub struct WheelEaseState {
    pub start: f64,
    pub target: f64,
    pub t0: Instant,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TitleInput {
    pub text: String,
    pub cursor_pos: usize,
    pub selection_anchor: Option<usize>,
    pub is_focused: bool,
    pub is_mouse_selecting: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CloseEffect {
    CommitTitle {
        tab_id: TabId,
        doc_id: DocumentId,
        new_title: String,
    },
    FlushDoc(DocumentId),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CloseRequest {
    Ready,
    NeedsEffects(Vec<CloseEffect>),
}


#[derive(Clone, Debug)]
pub struct ViewCache {
    pub window: EditorWindow,
    pub above_lines: usize,
    pub below_lines: usize,
    pub above_h: f64,
    pub below_h: f64,
    pub est_rows_per_line: f64,
    pub est_row_h: f64,
    pub visual_cache_dirty: bool,
    /// The current window was built before the background fence scan reached
    /// its first line; it is rebuilt once the checkpoint becomes available.
    pub checkpoint_pending: bool,
    /// Editor metrics the current window heights were built with. Same-line
    /// edits recompute row heights against this snapshot instead of a rebuild;
    /// kept in sync by every full rebuild.
    pub typography_cache: crate::settings::EditorTypography,
    pub raw_table: bool,
    pub raw_tables: std::collections::HashSet<usize>,
    /// Tables (first lines) a mouse selection has already revealed as source
    /// during the ongoing drag. Revealing a table changes its row heights, so
    /// the line under a fixed pointer can then fall outside the table and the
    /// reveal decision would flip back and forth. Held until the drag ends.
    pub drag_revealed_tables: std::collections::HashSet<usize>,
    /// Image lines already reached by the current drag. Their block height is
    /// reserved either way; the hold keeps the link painted instead of
    /// flashing the picture back while the pointer moves.
    pub drag_revealed_images: std::collections::HashSet<usize>,
    pub revealed_selection: Option<(usize, usize, usize)>,
    pub cursor_line: usize,
    /// Painted state each line's rows were wrapped for. Absent means the line
    /// is in the canonical layout (markup hidden), which is what a window
    /// build produces. Only the caret line and the lines the selection touches
    /// ever enter this map, so preview and Ctrl-selection never reflow.
    pub line_paints: std::collections::HashMap<usize, crate::markdown::PaintedLineSpec>,
    /// Painted column budget of every column of each table in the window,
    /// keyed by the table's first line. The renderer owns the table layout
    /// (only it can measure text), so it publishes these budgets here and the
    /// row geometry wraps cells with exactly the same widths that are painted.
    pub table_cell_cols: std::collections::HashMap<usize, Vec<usize>>,
    /// Tables (first lines) wider than the available text area, which paint a
    /// horizontal scrollbar beneath their `+` strip and reserve extra height.
    pub table_h_overflow: std::collections::HashSet<usize>,
    /// Font and pixel-width metrics the editor wraps its lines against.
    ///
    /// Published by the render side (the only place a `WindowTextSystem` is
    /// reachable) from `avail_table_w_for_leaf`. `None` keeps the legacy
    /// `advance('x')` cell approximation.
    pub wrap_shaper: Option<crate::markdown::WrapShaper>,
    /// Height of the inline properties block drawn at the top of the editor's
    /// scroll content. It is not part of the document, but document-Y helpers
    /// and scroll offsets include it so clicks, scrollbar and caret reveal all
    /// share one content coordinate space.
    pub properties_scroll_prefix_h: Cell<f64>,
}


#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TableCellSelection {
    pub table_first_line: usize,
    pub anchor_row: usize,
    pub anchor_col: usize,
    pub head_row: usize,
    pub head_col: usize,
}


#[derive(Clone, Debug)]
pub struct TabSession {
    pub tab_id: TabId,
    pub doc_id: DocumentId,
    pub cursor_offset: usize,
    pub selection_anchor: Option<usize>,
    /// Alt+Shift column selection. Independent of the linear anchor: while it
    /// is live, `selection_range` reports nothing and the block owns the
    /// selection paint, copy and edit paths.
    pub block_selection: Option<BlockSelection>,
    pub table_cell_selection: Option<TableCellSelection>,
    pub viewport: ViewportAnchor,
    pub scroll_top: f64,
    pub scroll_x: f32,
    pub table_scroll_x: std::collections::HashMap<usize, f32>,
    pub wheel_ease: Option<WheelEaseState>,
    pub is_mouse_selecting: bool,
    pub word_wrap: bool,
    pub edit_mode: bool,
    pub source_mode: bool,
    pub title_input: Option<TitleInput>,
    pub measured_viewport_h: Option<f32>,
    /// Line whose markdown is fully revealed by Alt+click. Only honoured while the caret
    /// stays on that line; clicking another line or Escape clears it.
    pub reveal_all_line: Option<usize>,
    /// Image block temporarily expanded to the whole original (crop editing or
    /// "Show original"). Stored with the target name so a line move does not
    /// apply it to another picture.
    pub image_show_original: Option<(usize, String)>,
    /// Code blocks whose body is folded away, by the scanner's block id. The
    /// fold is a view property: the document text is untouched and the body is
    /// still copied, searched and saved.
    pub collapsed_code_blocks: std::collections::HashSet<usize>,
    /// Ephemeral dictation draft spliced into the visual window only:
    /// `(line, char column, text)`. It is never part of the document, undo
    /// history or autosave.
    pub dictation_preview: Option<(usize, usize, String)>,
    pub cache: ViewCache,
}

pub type EditorViewState = TabSession;

impl std::ops::Deref for TabSession {
    type Target = ViewCache;
    #[inline]
    fn deref(&self) -> &Self::Target {
        &self.cache
    }
}

impl std::ops::DerefMut for TabSession {
    #[inline]
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.cache
    }
}

impl TabSession {
    pub fn new(tab_id: TabId, doc_id: DocumentId) -> Self {
        Self {
            tab_id,
            doc_id,
            cursor_offset: 0,
            selection_anchor: None,
            block_selection: None,
            table_cell_selection: None,
            viewport: ViewportAnchor::default(),
            scroll_top: 0.0,
            scroll_x: 0.0,
            table_scroll_x: std::collections::HashMap::new(),
            wheel_ease: None,
            is_mouse_selecting: false,
            word_wrap: true,
            edit_mode: false,
            source_mode: false,
            title_input: None,
            measured_viewport_h: None,
            reveal_all_line: None,
            image_show_original: None,
            collapsed_code_blocks: std::collections::HashSet::new(),
            dictation_preview: None,
            cache: ViewCache::default(),
        }
    }

    #[inline]
    pub fn title_text<'a>(&'a self, doc: &'a DocumentBuffer) -> &'a str {
        if let Some(ref ti) = self.title_input {
            &ti.text
        } else {
            &doc.title
        }
    }

    pub fn start_title_edit(&mut self, initial_text: String) {
        self.title_input = Some(TitleInput::new(initial_text));
    }

    pub fn cancel_title_edit(&mut self) {
        self.title_input = None;
    }

    pub fn shows_original_image(&self, line: usize, target: &str) -> bool {
        self.image_show_original
            .as_ref()
            .is_some_and(|(shown_line, shown_target)| *shown_line == line && shown_target == target)
    }

    pub fn set_image_show_original(&mut self, value: Option<(usize, String)>) {
        if self.image_show_original != value {
            self.image_show_original = value;
            self.cache.visual_cache_dirty = true;
        }
    }

    #[inline]
    pub fn is_table_raw(&self, first_line: usize) -> bool {
        self.raw_tables.contains(&first_line)
    }

    #[inline]
    pub fn is_code_block_collapsed(&self, block_id: usize) -> bool {
        self.collapsed_code_blocks.contains(&block_id)
    }

    /// Folds or unfolds a code block. The fold changes row heights, so the
    /// window has to be measured again before the next frame.
    pub fn toggle_code_block_collapsed(&mut self, block_id: usize) {
        if !self.collapsed_code_blocks.remove(&block_id) {
            self.collapsed_code_blocks.insert(block_id);
        }
        self.cache.visual_cache_dirty = true;
    }

    /// Collapses blocks without toggling them: used by the fold button's menu.
    /// One implementation serves both "this block" and "all blocks".
    pub fn collapse_code_blocks(&mut self, ids: impl IntoIterator<Item = usize>) {
        self.collapsed_code_blocks.extend(ids);
        self.cache.visual_cache_dirty = true;
    }

    /// Opens every folded block again. Row heights change, so the window is
    /// measured anew before the next frame.
    pub fn expand_all_code_blocks(&mut self) {
        if !self.collapsed_code_blocks.is_empty() {
            self.collapsed_code_blocks.clear();
            self.cache.visual_cache_dirty = true;
        }
    }

    /// Offset of a header row to park the caret on when it sits in a folded
    /// body. A caret left in an invisible row would unfold the block again on
    /// the next cache rebuild. `None` when the caret is outside any body.
    pub fn caret_park_offset_for_fold(
        &self,
        doc: &DocumentBuffer,
        header_line: usize,
    ) -> Option<usize> {
        let caret_line = self.line_col(doc).0;
        let in_body = self
            .window
            .code_state(caret_line)
            .is_some_and(|st| st.kind == crate::markdown::CodeBlockKind::InsideCode);
        in_body.then(|| self.offset_for_line_col(doc, header_line, usize::MAX))
    }

}

#[cfg(test)]
mod test_support;

#[cfg(test)]
mod tests;
