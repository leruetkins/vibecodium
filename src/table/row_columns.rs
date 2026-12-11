//! Painted column <-> raw character mapping of one painted table row.
//!
//! The renderer builds this map from the glyph geometry it just shaped, while
//! the column selection rebuilds it from the published cell column budgets
//! (`ViewCache::table_cell_cols`) — a state-layer copy/delete has no text
//! system. Both go through this one implementation, so a grid table maps its
//! cell columns to characters the same way whichever side asks.

use super::split_row;
use std::ops::Range;

/// Content range of a table cell while the caret is inside it.
///
/// `split_row` trims whitespace around a cell, which is right for parsing but
/// wrong while editing: spaces typed after the last character are treated as
/// padding, so they stay invisible and the caret refuses to move until a
/// non-space character makes them interior. The caret's cell keeps everything up
/// to the caret, so the spaces are painted and the caret steps through them.
pub fn cell_content_range_with_caret(
    content: Range<usize>,
    outer: Range<usize>,
    cursor_col: Option<usize>,
) -> Range<usize> {
    match cursor_col {
        Some(col) if col > content.end => content.start..col.min(outer.end),
        _ => content,
    }
}

/// Painted columns of one wrapped sub-line of a cell.
#[derive(Clone, Debug)]
pub struct TableLineColumns {
    pub columns: usize,
    pub raw_end: usize,
    /// Raw document char painted at each column, plus one trailing entry.
    pub line_chars: Vec<usize>,
}

/// Painted columns of one cell, flattened over its wrapped sub-lines.
#[derive(Clone, Debug)]
pub struct TableCellColumns {
    /// Flat column where the cell starts.
    pub start_col: usize,
    /// Painted columns of the cell across all its sub-lines.
    pub columns: usize,
    pub content_start: usize,
    pub content_end: usize,
    pub outer_end: usize,
    pub lines: Vec<TableLineColumns>,
}

/// Painted column <-> raw character mapping of a whole table row.
///
/// Mirrors `TableRowLayout`'s columns: cells are separated by one painted
/// column, so a flat column may sit on a separator or in cell padding and map
/// to the nearest character boundary.
#[derive(Clone, Debug, Default)]
pub struct TableRowColumns {
    pub is_delimiter: bool,
    pub cells: Vec<TableCellColumns>,
    pub total_columns: usize,
}

impl TableRowColumns {
    /// The `|---|` separator paints no cells.
    pub fn delimiter() -> Self {
        Self {
            is_delimiter: true,
            cells: Vec::new(),
            total_columns: 0,
        }
    }

    /// Builds a row map from the line text and the painted column budget of
    /// every table column (`TableLayout::col_chars`).
    ///
    /// The budgets come from the renderer, which is the only side that can
    /// measure text; they are the same values the visible row is wrapped with,
    /// so this reproduces the painted geometry without shaping anything.
    /// `cursor_col` mirrors the renderer's active cell: its markup is revealed
    /// and its content runs up to the caret.
    pub fn build(
        line: &str,
        is_separator: bool,
        col_chars: &[usize],
        headings: &crate::settings::HeadingsSettings,
        cursor_col: Option<usize>,
    ) -> Self {
        if is_separator {
            return Self::delimiter();
        }
        let raw_cells = split_row(line);
        let active_cell_idx = cursor_col.map(|col| crate::table::cell_index_at(&raw_cells, col));
        let line_len = line.chars().count();
        let mut map = Self::default();
        let mut start_col = 0usize;
        for (idx, &max_cols) in col_chars.iter().enumerate() {
            let (content, outer) = raw_cells
                .get(idx)
                .map(|cell| (cell.content.clone(), cell.outer.clone()))
                .unwrap_or((line_len..line_len, line_len..line_len));
            let is_active = active_cell_idx == Some(idx);
            let content = if is_active {
                crate::table::cell_content_range_with_caret(content, outer.clone(), cursor_col)
            } else {
                content
            };
            let reveal = if is_active {
                crate::markdown::InlineReveal::All
            } else {
                crate::markdown::InlineReveal::None
            };
            let row = crate::markdown::VisualRow {
                line_idx: 0,
                sub_idx: 0,
                is_last_sub: true,
                char_start: content.start,
                char_end: content.end,
            };
            let painted = crate::markdown::row_painted_text(
                line,
                &crate::markdown::LineKind::Paragraph(Default::default()),
                &row,
                is_active,
                &reveal,
                headings,
            );
            let wrap = crate::markdown::wrap_painted_cell(&painted, content.end, max_cols);
            start_col = map.push_cell(&painted, &wrap, content, outer, start_col);
        }
        map
    }

    /// Appends one painted cell; returns the start column of the next cell.
    ///
    /// Shared by the shaped row (which has the cell's glyph lines) and [`build`]
    /// (which only has the painted text), so the column bookkeeping exists once.
    pub fn push_cell(
        &mut self,
        painted: &crate::markdown::PaintedRow,
        wrap: &[crate::markdown::CellWrapLine],
        content: Range<usize>,
        outer: Range<usize>,
        start_col: usize,
    ) -> usize {
        let mut lines = Vec::with_capacity(wrap.len());
        let mut columns = 0usize;
        for line in wrap {
            let line_columns = line.painted_end.saturating_sub(line.painted_start);
            let line_chars = painted
                .line_chars
                .iter()
                .skip(line.painted_start)
                .take(line_columns + 1)
                .copied()
                .collect();
            columns += line_columns;
            lines.push(TableLineColumns {
                columns: line_columns,
                raw_end: line.raw_end,
                line_chars,
            });
        }
        self.cells.push(TableCellColumns {
            start_col,
            columns,
            content_start: content.start,
            content_end: content.end,
            outer_end: outer.end,
            lines,
        });
        self.total_columns = start_col + columns + 1;
        self.total_columns
    }

    pub fn columns(&self) -> usize {
        self.total_columns
    }

    fn cell_for_col(&self, col: usize) -> Option<&TableCellColumns> {
        self.cells.iter().find(|cell| col <= cell.start_col + cell.columns)
    }

    pub fn line_char_for_column(&self, col: usize) -> usize {
        if self.is_delimiter || self.cells.is_empty() {
            return 0;
        }
        if let Some(cell) = self.cell_for_col(col) {
            return cell.line_char_for_flat(col - cell.start_col);
        }
        self.cells.last().map_or(0, |cell| cell.content_end)
    }

    pub fn column_for_line_char(&self, lc: usize) -> usize {
        if self.is_delimiter || self.cells.is_empty() {
            return 0;
        }
        for cell in &self.cells {
            if lc <= cell.outer_end {
                return cell.start_col + cell.flat_for_line_char(lc);
            }
        }
        self.cells.last().map_or(self.total_columns, |cell| cell.start_col + cell.columns)
    }
}

impl TableCellColumns {
    /// Sub-line and column-in-line a flat column of this cell resolves to.
    fn line_col(&self, flat: usize) -> (usize, usize) {
        let mut acc = 0usize;
        for (i, line) in self.lines.iter().enumerate() {
            if flat < acc + line.columns {
                return (i, flat - acc);
            }
            acc += line.columns;
        }
        let last = self.lines.len().saturating_sub(1);
        (last, self.lines.get(last).map_or(0, |line| line.columns))
    }

    fn line_char_for_flat(&self, flat: usize) -> usize {
        if flat >= self.columns {
            return self.content_end;
        }
        let (line_idx, col) = self.line_col(flat);
        self.lines
            .get(line_idx)
            .and_then(|line| line.line_chars.get(col))
            .copied()
            .unwrap_or(self.content_end)
    }

    fn flat_for_line_char(&self, lc: usize) -> usize {
        if lc <= self.content_start {
            return 0;
        }
        if lc >= self.content_end {
            return self.columns;
        }
        let mut offset = 0usize;
        for (i, line) in self.lines.iter().enumerate() {
            let is_last = i + 1 == self.lines.len();
            if line.raw_end >= lc || is_last {
                let col = line
                    .line_chars
                    .partition_point(|&ch| ch < lc)
                    .min(line.columns);
                return offset + col;
            }
            offset += line.columns;
        }
        self.columns
    }
}
