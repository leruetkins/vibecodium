//! Folded code blocks: which lines a fold hides and how the caret steps over it.
//!
//! A fold is a view property of the window, not of the text: the document keeps
//! every line, and the hidden rows keep their place in the row list so line
//! numbers, hit-testing and the height index stay aligned. Only their height
//! becomes zero, which is what `VisualRowHeightIndex` is told at build time.

use super::*;

impl EditorWindow {
    /// Whether `line` is inside the folded body of a code block.
    ///
    /// The opening fence row is the fold's header and stays visible; every line
    /// after it, closing fence included, is hidden.
    pub fn line_hidden(&self, line: usize) -> bool {
        self.code_state(line).is_some_and(|state| {
            state.kind != CodeBlockKind::OpeningFence
                && self.collapsed_blocks.contains(&state.block_id)
        })
    }

    /// Nearest row from `from` in direction `dir` (`1` down, `-1` up) that is
    /// not hidden, or `None` at the window's edge.
    ///
    /// A folded body has rows but no height, so vertical motion cannot rely on
    /// the y grid to step over it: it has to skip the rows explicitly.
    pub fn next_visible_row(&self, from: usize, dir: isize) -> Option<usize> {
        let mut idx = from as isize + dir;
        while idx >= 0 && (idx as usize) < self.visual_rows.len() {
            if !self.line_hidden(self.visual_rows[idx as usize].line_idx) {
                return Some(idx as usize);
            }
            idx += dir;
        }
        None
    }
}

/// Whether the window-local line `local` belongs to a folded body.
///
/// Read from the same code states the rows are built from, so a fold needs no
/// second scan of the slice.
pub(super) fn folded(
    code_states: &[Option<CodeBlockState>],
    collapsed: &std::collections::HashSet<usize>,
    local: usize,
) -> bool {
    code_states
        .get(local)
        .and_then(|state| state.as_ref())
        .is_some_and(|state| {
            state.kind != CodeBlockKind::OpeningFence && collapsed.contains(&state.block_id)
        })
}
