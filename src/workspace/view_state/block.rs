use super::*;

/// One end of a column ("block") selection, in visual-row coordinates.
///
/// A wrapped line is several rows, so a block over it repeats on every row the
/// way VS Code's column mode does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockPoint {
    /// Logical line index.
    pub line: usize,
    /// Visual (wrapped) row inside that line.
    pub sub: usize,
    /// Painted column inside that row, continuation indent included — the
    /// coordinate `span_rects` paints in and VS Code calls `viewVisualColumn`.
    /// It may run past the row's end while the pointer is outside the text.
    pub col: usize,
}

impl BlockPoint {
    fn key(&self) -> (usize, usize) {
        (self.line, self.sub)
    }
}

/// Column selection drawn with Alt+Shift and the mouse.
///
/// Mirrors VS Code's column mode: the block is a remembered anchor rectangle
/// over visual rows, and paint, copy and edit recompute the per-row slices from
/// `anchor` and `head` instead of storing a range list. `caret` pins the block
/// to the caret position it started from, so a caret move drops it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockSelection {
    pub anchor: BlockPoint,
    pub head: BlockPoint,
    pub caret: usize,
}

impl BlockSelection {
    /// Painted columns every covered row contributes.
    pub fn col_range(&self) -> std::ops::Range<usize> {
        let start = self.anchor.col.min(self.head.col);
        let end = self.anchor.col.max(self.head.col);
        start..end
    }

    /// Top and bottom row of the block, inclusive, in document order.
    pub fn row_bounds(&self) -> ((usize, usize), (usize, usize)) {
        let anchor = self.anchor.key();
        let head = self.head.key();
        if anchor <= head {
            (anchor, head)
        } else {
            (head, anchor)
        }
    }
}

impl TabSession {
    /// The block while it is still valid. Any caret move invalidates it, which
    /// is how a plain click or arrow key leaves column mode.
    pub fn active_block(&self) -> Option<BlockSelection> {
        let block = self.block_selection?;
        (block.caret == self.cursor_offset).then_some(block)
    }

    /// Rows of one logical line as `(sub, char_start, char_end, is_last_sub)`.
    ///
    /// Rows come from the laid-out window when it covers the line, so they are
    /// exactly the rows on screen. A line outside the window is re-wrapped with
    /// the window's own column budget: exact for plain lines, single-row for
    /// grid-table rows, whose wrapping needs measured cell widths.
    fn rows_of_line(&self, doc: &DocumentBuffer, line: usize) -> Vec<(usize, usize, usize, bool)> {
        if self.window.covers_line(line) {
            let Some(first) = self.window.first_row_of_line(line) else {
                // The line has no row of its own: a collapsed code fence body.
                return Vec::new();
            };
            return self.window.visual_rows[first..]
                .iter()
                .take_while(|row| row.line_idx == line)
                .map(|row| (row.sub_idx, row.char_start, row.char_end, row.is_last_sub))
                .collect();
        }

        let text = doc.line_text(line);
        let char_count = text.chars().count();
        if !self.window.word_wrap
            || (self.window.wrap_cols == 0 && self.window.wrap_shaper.is_none())
        {
            return vec![(0, 0, char_count, true)];
        }
        let in_code_block = doc
            .checkpoint_state_at(line)
            .is_some_and(|state| state.in_code_block);
        let code_state = in_code_block.then_some((crate::markdown::CodeBlockKind::InsideCode, None));
        let classified = crate::markdown::classify_line(&text, code_state);
        if crate::markdown::line_never_wraps(&classified) {
            return vec![(0, 0, char_count, true)];
        }
        let typography = &self.typography_cache;
        let ranges = if let Some(shaper) = self.window.wrap_shaper.as_ref() {
            crate::markdown::wrap_line_ranges_shaped(
                &text,
                &classified,
                false,
                &crate::markdown::InlineReveal::None,
                typography,
                shaper,
            )
        } else {
            let metrics = crate::markdown::painted_line_metrics(
                &text,
                &classified,
                false,
                &crate::markdown::InlineReveal::None,
                &typography.headings,
            );
            crate::markdown::wrap_line_ranges_painted(
                &text,
                &metrics,
                crate::markdown::wrap_cols_for_line(&classified, typography, self.window.wrap_cols),
            )
        };
        let count = ranges.len();
        ranges
            .into_iter()
            .enumerate()
            .map(|(sub, (start, end))| (sub, start, end, sub + 1 == count))
            .collect()
    }

    /// Column map of one grid-table row, rebuilt from the published cell column
    /// budgets. `None` when the line is not painted as a grid (raw table, source
    /// mode) or the renderer has not measured the table yet.
    fn table_row_columns(
        &self,
        doc: &DocumentBuffer,
        tables: &crate::table::TableIndex,
        line: usize,
    ) -> Option<crate::table::TableRowColumns> {
        let tbl = tables.at(line)?;
        let (cursor_line, cursor_col) = self.line_col(doc);
        if self.table_raw_now(doc, tbl, cursor_line, !self.edit_mode) {
            return None;
        }
        let col_chars = self.table_cell_cols.get(&tbl.first_line)?;
        // The renderer reveals the caret's cell and runs its content up to the
        // caret, so the map must see the same cell geometry.
        let caret_col = (self.edit_mode && line == cursor_line).then_some(cursor_col);
        Some(crate::table::TableRowColumns::build(
            &doc.line_text(line),
            line == tbl.sep_line(),
            col_chars,
            &self.typography_cache.headings,
            caret_col,
        ))
    }

    /// Per-row character slices of the block, top to bottom.
    ///
    /// The painted column window is translated through each row's own painted
    /// text, so continuation rows (which open with a synthetic indent) and rows
    /// with hidden markup give the characters that are actually under the
    /// rectangle. A grid-table row translates through its cell geometry instead,
    /// which is the same map the renderer paints the cells with. Rows whose text
    /// ends before the block starts contribute nothing, as in VS Code.
    pub(crate) fn block_slices(&self, doc: &DocumentBuffer) -> Vec<(usize, std::ops::Range<usize>)> {
        let Some(block) = self.active_block() else {
            return Vec::new();
        };
        let cols = block.col_range();
        if cols.is_empty() {
            return Vec::new();
        }
        let (top, bottom) = block.row_bounds();
        let last_line = doc.line_index.lines().saturating_sub(1);
        if top.0 > last_line {
            return Vec::new();
        }
        let tables = doc.ensure_table_index_for_window(top.0, bottom.0.min(last_line) + 1);
        let headings = &self.typography_cache.headings;
        let (cursor_line, cursor_col) = self.line_col(doc);
        let mut slices = Vec::new();
        for line in top.0..=bottom.0.min(last_line) {
            let table_map = self.table_row_columns(doc, &tables, line);
            let mut table_done = false;
            let text = doc.line_text(line);
            let in_code_block = doc
                .checkpoint_state_at(line)
                .is_some_and(|state| state.in_code_block);
            let code_state = in_code_block.then_some((crate::markdown::CodeBlockKind::InsideCode, None));
            let classified = crate::markdown::classify_line(&text, code_state);
            for (sub, char_start, char_end, is_last_sub) in self.rows_of_line(doc, line) {
                let key = (line, sub);
                if key < top || key > bottom {
                    continue;
                }
                if let Some(map) = table_map.as_ref() {
                    // A grid row is one visual row: its cell columns already
                    // cover all wrapped cell sub-lines.
                    if table_done {
                        continue;
                    }
                    table_done = true;
                    let width = map.columns();
                    let start = cols.start.min(width);
                    let end = cols.end.min(width);
                    if start >= end {
                        continue;
                    }
                    let raw_start = map.line_char_for_column(start);
                    let raw_end = map.line_char_for_column(end);
                    if raw_start < raw_end {
                        slices.push((line, raw_start..raw_end));
                    }
                    continue;
                }
                let row = crate::markdown::VisualRow {
                    line_idx: line,
                    sub_idx: sub,
                    is_last_sub,
                    char_start,
                    char_end,
                };
                // The caret line is painted with its markup revealed, and the
                // caret now sits in the anchor, so the map has to see the same
                // layout the block is painted with.
                let is_caret = self.edit_mode && !self.source_mode && line == cursor_line;
                let reveal = if is_caret {
                    crate::markdown::inline_reveal(
                        &text,
                        &classified,
                        Some(cursor_col),
                        None,
                        self.reveal_all_line == Some(line),
                    )
                } else {
                    crate::markdown::InlineReveal::None
                };
                let painted = crate::markdown::row_painted_text(
                    &text,
                    &classified,
                    &row,
                    is_caret,
                    &reveal,
                    headings,
                );
                let width = painted.columns();
                let start = cols.start.min(width);
                let end = cols.end.min(width);
                if start >= end {
                    continue;
                }
                let raw_start = crate::markdown::line_char_for_painted_boundary(&painted.line_chars, start);
                let raw_end = crate::markdown::line_char_for_painted_boundary(&painted.line_chars, end);
                if raw_start < raw_end {
                    slices.push((line, raw_start..raw_end));
                }
            }
        }
        slices
    }

    fn block_slice_text(doc: &DocumentBuffer, line: usize, chars: &std::ops::Range<usize>) -> String {
        doc.line_text(line)
            .chars()
            .skip(chars.start)
            .take(chars.end - chars.start)
            .collect()
    }

    /// Block text: one slice per row joined with `\n` and no padding.
    pub fn block_text(&self, doc: &DocumentBuffer) -> Option<String> {
        let slices = self.block_slices(doc);
        if slices.is_empty() {
            return None;
        }
        let mut text = String::new();
        for (idx, (line, chars)) in slices.iter().enumerate() {
            if idx > 0 {
                text.push('\n');
            }
            text.push_str(&Self::block_slice_text(doc, *line, chars));
        }
        Some(text)
    }

    /// Replaces every row slice of the block with `text` as a single undo step.
    /// Returns `None` when no block is active or nothing is selected.
    pub fn block_replace(
        &mut self,
        doc: &mut DocumentBuffer,
        text: &str,
    ) -> Option<(BufferEvent, Vec<NoteEditEvent>, EditEvent)> {
        let slices = self.block_slices(doc);
        if slices.is_empty() {
            return None;
        }
        let mut changes = Vec::with_capacity(slices.len());
        for (line, chars) in slices {
            let start = self.offset_for_line_col(doc, line, chars.start);
            let end = self.offset_for_line_col(doc, line, chars.end);
            if start >= end {
                continue;
            }
            let removed = doc.slice_to_string(start..end);
            changes.push((start, removed, text.to_string()));
        }
        if changes.is_empty() {
            return None;
        }

        let caret = changes.first().map(|(at, _, _)| *at).unwrap_or(0);
        let sel_before = self.selection();
        self.cursor_offset = caret;
        self.selection_anchor = None;
        self.block_selection = None;
        self.visual_cache_dirty = true;
        Some(doc.record_changes_with_selection(
            changes,
            sel_before,
            Selection::cursor_only(caret),
            Some(self.tab_id),
        ))
    }
}
