use super::*;

#[derive(Clone)]
pub(crate) struct RowShapedLayout {
    pub(super) layout: Arc<gpui::LineLayout>,
    pub(super) text: SharedString,
    pub(super) line_chars: Arc<Vec<usize>>,
    pub(super) code_ranges: Arc<Vec<(usize, usize)>>,
    pub(super) tag_ranges: Arc<Vec<(usize, usize, String)>>,
    pub(super) grammar_ranges: Arc<Vec<(usize, usize, crate::markdown::GrammarSpanStyle)>>,
    pub(super) cell_w: f32,
    pub(super) table_row: Option<Arc<TableRowLayout>>,
    /// Cells a wrapped continuation row spends on its synthetic indent, 0 for
    /// the first row of a line and for everything that never wraps with one.
    pub(super) continuation_cols: usize,
    /// Painted columns in the fixed-width block prefix box (0 when the row has
    /// no separate prefix box, e.g. paragraphs and headings).
    pub(super) prefix_cols: usize,
    /// Byte length of the prefix in `text`, so content lookups slice `text[prefix_bytes..]`.
    pub(super) prefix_bytes: usize,
    /// Snapped logical width of the block prefix box; content glyphs begin here.
    pub(super) prefix_w: f32,
    /// X boundary of each painted column `0..=prefix_cols` inside the prefix box.
    pub(super) prefix_xs: Vec<f32>,
}

impl RowShapedLayout {
    pub fn columns(&self) -> usize {
        if let Some(tr) = &self.table_row {
            tr.columns()
        } else {
            self.line_chars.len().saturating_sub(1)
        }
    }

    pub fn width(&self) -> f32 {
        self.prefix_w + f32::from(self.layout.width)
    }

    fn content_byte_for_column(&self, content_col: usize) -> usize {
        let content = &self.text[self.prefix_bytes..];
        content
            .char_indices()
            .nth(content_col)
            .map(|(byte, _)| byte)
            .unwrap_or(content.len())
    }

    pub fn x_for_column(&self, col: usize) -> f32 {
        if let Some(tr) = &self.table_row {
            return tr.x_for_column(col, self.cell_w);
        }
        let columns = self.columns();
        if col < self.prefix_cols {
            return self.prefix_xs[col];
        }
        if col >= columns {
            return self.width() + (col - columns) as f32 * self.cell_w;
        }
        if col == self.prefix_cols {
            return self.prefix_w;
        }
        let byte = self.content_byte_for_column(col - self.prefix_cols);
        let mut cluster_x = 0.0f32;
        for run in &self.layout.runs {
            for glyph in &run.glyphs {
                if glyph.index == byte {
                    return self.prefix_w + f32::from(glyph.position.x);
                }
                if glyph.index > byte {
                    return self.prefix_w + cluster_x;
                }
                cluster_x = f32::from(glyph.position.x);
            }
        }
        self.prefix_w + cluster_x
    }

    /// Column a click at `(x, y)` resolves to. `y` is relative to the row's
    /// content box and only matters for table rows, where it selects the
    /// wrapped sub-line of a cell.
    pub fn column_for_xy(&self, x: f32, y: f32) -> usize {
        if let Some(tr) = &self.table_row {
            return tr.column_for_xy(x, y);
        }
        let columns = self.columns();
        let end_x = self.width();
        if x >= end_x {
            return columns;
        }
        if self.prefix_cols > 0 && x < self.prefix_w {
            for col in 0..self.prefix_cols {
                let mid = (self.prefix_xs[col] + self.prefix_xs[col + 1]) / 2.0;
                if x < mid {
                    return col;
                }
            }
            return self.prefix_cols.min(columns);
        }
        let content_cols = columns.saturating_sub(self.prefix_cols);
        if content_cols == 0 {
            return columns;
        }
        let content = &self.text[self.prefix_bytes..];
        let local_x = (x - self.prefix_w).max(0.0);
        let byte = self.layout.closest_index_for_x(px(local_x));
        let content_col = content
            .get(..byte)
            .map(|s| s.chars().count())
            .unwrap_or(0)
            .min(content_cols);
        let col = self.prefix_cols + content_col;
        if col == columns && columns > 0 {
            let mid = (self.x_for_column(columns - 1) + end_x) / 2.0;
            if x < mid {
                return columns - 1;
            }
        }
        col
    }

    pub fn column_for_x(&self, x: f32) -> usize {
        self.column_for_xy(x, 0.0)
    }

    /// Columns the pointer has travelled past the last glyph of the row.
    ///
    /// `column_for_xy` clamps at the row end; a column selection needs VS Code's
    /// `mouseColumn` instead, so that dragging past a short row keeps extending
    /// the block rather than collapsing it to that row's length. Table rows are
    /// excluded: their columns are cells, not a text run.
    pub fn pointer_overshoot(&self, x: f32) -> usize {
        if self.table_row.is_some() || x <= self.width() {
            return 0;
        }
        ((x - self.width()) / self.cell_w.max(1.0)).floor() as usize
    }

    pub fn line_char_for_column(&self, col: usize) -> usize {
        if let Some(tr) = &self.table_row {
            return tr.line_char_for_column(col);
        }
        crate::markdown::line_char_for_painted_boundary(&self.line_chars, col)
    }

    pub fn column_for_line_char(&self, lc: usize) -> usize {
        if let Some(tr) = &self.table_row {
            return tr.column_for_line_char(lc);
        }
        // A wrapped continuation row opens with synthetic padding that repeats
        // the row's first char, so a lower bound on that char would land on
        // column 0 — the far left of the row, next to the gutter — instead of
        // the start of the wrapped text. The cursor and the selection edge for
        // that char belong after the indent.
        if self.continuation_cols > 0
            && self.line_chars.first().copied().is_some_and(|first| lc <= first)
        {
            return self.continuation_cols.min(self.columns());
        }
        self.line_chars
            .partition_point(|&line_char| line_char < lc)
            .min(self.columns())
    }

    pub fn code_ranges(&self) -> &[(usize, usize)] {
        if let Some(tr) = &self.table_row {
            &tr.code_ranges
        } else {
            &self.code_ranges
        }
    }

    pub fn tag_ranges(&self) -> &[(usize, usize, String)] {
        if let Some(tr) = &self.table_row {
            &tr.tag_ranges
        } else {
            &self.tag_ranges
        }
    }

    /// Grammar members of this row. Table rows are shaped cell by cell, so their
    /// members only get text colour there and no line.
    pub fn grammar_ranges(&self) -> &[(usize, usize, crate::markdown::GrammarSpanStyle)] {
        if self.table_row.is_some() {
            &[]
        } else {
            &self.grammar_ranges
        }
    }

    pub fn selection_rect(&self, sel_s: usize, sel_e: usize, scale_factor: f32) -> (f32, f32) {
        crate::snap::snapped_span(
            self.x_for_column(sel_s),
            self.x_for_column(sel_e),
            scale_factor,
        )
    }

    /// Rectangles a painted column range covers, as `(x, width, top)`.
    ///
    /// A table row with wrapped cells yields one rectangle per painted
    /// sub-line; every other row yields exactly one, at the top of the row.
    pub fn span_rects(&self, start_col: usize, end_col: usize, scale_factor: f32) -> Vec<(f32, f32, f32)> {
        if let Some(tr) = &self.table_row {
            return tr
                .span_rects(start_col, end_col)
                .into_iter()
                .map(|(x, w, top)| {
                    let (sx, sw) = crate::snap::snapped_span(x, x + w, scale_factor);
                    (sx, sw, top)
                })
                .collect();
        }
        if start_col >= end_col {
            return Vec::new();
        }
        let (x, w) = self.selection_rect(start_col, end_col, scale_factor);
        vec![(x, w, 0.0)]
    }

    /// Vertical position of the painted line a column belongs to, relative to
    /// the row content box. Zero for every row that is not a table row.
    pub fn top_for_column(&self, col: usize) -> f32 {
        match &self.table_row {
            Some(tr) => tr.top_for_column(col),
            None => 0.0,
        }
    }
}

/// Discriminant-only tag of a `LineKind` for cache keys. The payloads
/// (checked/indent/is_opening/lang) are functions of the line text and its
/// position, which the key hashes separately — the variant identity alone
/// is enough to separate the shapes.
pub(super) enum LineKindTag {
    Heading1,
    Heading2,
    Heading3,
    Heading4,
    Heading5,
    Heading6,
    Quote,
    Task,
    BulletList,
    NumberedList,
    HorizontalRule,
    CodeFence,
    CodeLine,
    Paragraph,
}

impl LineKindTag {
    pub(super) fn of(kind: &crate::markdown::LineKind<'_>) -> Self {
        use crate::markdown::LineKind::*;
        match kind {
            Heading1(_) => Self::Heading1,
            Heading2(_) => Self::Heading2,
            Heading3(_) => Self::Heading3,
            Heading4(_) => Self::Heading4,
            Heading5(_) => Self::Heading5,
            Heading6(_) => Self::Heading6,
            Quote(_) => Self::Quote,
            Task { .. } => Self::Task,
            BulletList { .. } => Self::BulletList,
            NumberedList { .. } => Self::NumberedList,
            HorizontalRule => Self::HorizontalRule,
            CodeFence { .. } => Self::CodeFence,
            CodeLine(_) => Self::CodeLine,
            Paragraph(_) => Self::Paragraph,
        }
    }
}

/// Hash of the heading settings a row's font metrics depend on; a settings
/// change produces a different cache key, so cached layouts stop hitting.
pub(super) fn headings_cache_key(headings: &crate::settings::HeadingsSettings) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    for style in [
        &headings.h1, &headings.h2, &headings.h3, &headings.h4, &headings.h5, &headings.h6,
    ] {
        style.font_size.hash(&mut hasher);
        style.bold.hash(&mut hasher);
        style.italic.hash(&mut hasher);
    }
    hasher.finish()
}

/// The part of a byte-range selection that falls inside one line, in line-char offsets.
/// The implementation lives in `markdown` because the wrap geometry needs the same
/// answer as the renderer.
pub(super) fn selection_chars_in_line(
    line: &str,
    line_start: usize,
    selection: Option<&std::ops::Range<usize>>,
) -> Option<(usize, usize)> {
    crate::markdown::selection_chars_in_line(line, line_start, selection)
}

/// Geometry a block anchor resolves against.
///
/// The caret parks in the anchor, so the anchor line is painted with its markup
/// revealed. The anchor column must be measured in that layout, not in the one
/// on screen before the click, or the block would start a few marker cells away
/// from the clicked character.
#[derive(Clone, Copy)]
pub(crate) struct BlockAnchorLayout<'a> {
    pub typography: &'a crate::settings::EditorTypography,
    pub word_wrap: bool,
    pub wrap_cols: usize,
    /// The line will be painted revealed (editing, no preview selection).
    pub reveal_markup: bool,
    pub reveal_all: bool,
}

/// Visual row and painted column of `target_char` in the layout the anchor line
/// will be painted with once the caret has moved onto it.
pub(crate) fn block_anchor_point(
    layout: BlockAnchorLayout<'_>,
    line_idx: usize,
    line: &str,
    classified: &crate::markdown::LineKind<'_>,
    target_char: usize,
) -> crate::workspace::BlockPoint {
    let reveal = if layout.reveal_all {
        crate::markdown::InlineReveal::All
    } else if layout.reveal_markup {
        crate::markdown::inline_reveal(line, classified, Some(target_char), None, false)
    } else {
        crate::markdown::InlineReveal::None
    };
    let headings = &layout.typography.headings;
    let metrics = crate::markdown::painted_line_metrics(
        line,
        classified,
        layout.reveal_markup,
        &reveal,
        headings,
    );
    let char_count = line.chars().count();
    let ranges = if layout.word_wrap
        && layout.wrap_cols > 0
        && !crate::markdown::line_never_wraps(classified)
    {
        crate::markdown::wrap_line_ranges_painted(
            line,
            &metrics,
            crate::markdown::wrap_cols_for_line(classified, layout.typography, layout.wrap_cols),
        )
    } else {
        vec![(0, char_count)]
    };
    let count = ranges.len();
    let rows: Vec<crate::markdown::VisualRow> = ranges
        .into_iter()
        .enumerate()
        .map(|(sub, (char_start, char_end))| crate::markdown::VisualRow {
            line_idx,
            sub_idx: sub,
            is_last_sub: sub + 1 == count,
            char_start,
            char_end,
        })
        .collect();
    let sub = crate::markdown::find_visual_row_for_cursor(&rows, line_idx, target_char)
        .map_or(0, |(idx, _)| idx);
    let row = &rows[sub];
    let painted = crate::markdown::row_painted_text(
        line,
        classified,
        row,
        layout.reveal_markup,
        &reveal,
        headings,
    );
    let col = crate::markdown::painted_column_of_line_char(&painted, target_char);
    crate::workspace::BlockPoint {
        line: line_idx,
        sub: row.sub_idx,
        col,
    }
}

/// Measured geometry of a row's fixed-width block prefix (`BulletList`,
/// `NumberedList`, `Task`, `Quote`/callout). Both `shape_row` and
/// `render_live_styled_row` read this so proportional fonts (`Inter`, `Segoe UI`)
/// align the content start, prefix columns, and quote bars identically.
pub(crate) struct RowPrefixLayout {
    pub cols: usize,
    pub indent_w: f32,
    pub list_w: f32,
    pub total_w: f32,
    pub xs: Vec<f32>,
}

fn shape_prefix_text(
    text_system: &gpui::WindowTextSystem,
    text: &str,
    font_family: &SharedString,
    font_size: f32,
    bold: bool,
) -> (f32, Vec<f32>) {
    if text.is_empty() {
        return (0.0, Vec::new());
    }
    let run = gpui::TextRun {
        len: text.len(),
        font: gpui::Font {
            family: font_family.clone(),
            weight: if bold { gpui::FontWeight::BOLD } else { gpui::FontWeight::NORMAL },
            style: gpui::FontStyle::Normal,
            features: Default::default(),
            fallbacks: None,
        },
        color: rgba(0x000000ff).into(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let shaped = text_system.layout_line(text, px(font_size), &[run], None);
    let xs = text
        .char_indices()
        .map(|(byte, _)| f32::from(shaped.x_for_index(byte)))
        .collect();
    (f32::from(shaped.width), xs)
}

fn push_cell_xs(xs: &mut Vec<f32>, start_x: f32, count: usize, cell_w: f32, max_x: f32) {
    for k in 0..count {
        xs.push((start_x + k as f32 * cell_w).min(max_x));
    }
}

fn continuation_prefix_layout(cols: usize, cell_w: f32, scale_factor: f32) -> Option<RowPrefixLayout> {
    if cols == 0 {
        return None;
    }
    let total_w = crate::snap::snap_x(cols as f32 * cell_w, scale_factor);
    let mut xs = Vec::with_capacity(cols + 1);
    push_cell_xs(&mut xs, 0.0, cols, cell_w, total_w);
    xs.push(total_w);
    Some(RowPrefixLayout {
        cols,
        indent_w: total_w,
        list_w: 0.0,
        total_w,
        xs,
    })
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn row_prefix_geometry(
    text_system: &gpui::WindowTextSystem,
    line: &str,
    classified: &crate::markdown::LineKind<'_>,
    sub_idx: usize,
    is_active_line: bool,
    reveal: &crate::markdown::InlineReveal,
    font_family: &SharedString,
    font_size: f32,
    cell_w: f32,
    scale_factor: f32,
) -> Option<RowPrefixLayout> {
    if line.is_empty() {
        return None;
    }
    match classified {
        crate::markdown::LineKind::BulletList { .. } => {
            let trimmed = line.trim_start();
            let indent = &line[..line.len() - trimmed.len()];
            let indent_chars = indent.chars().count();
            let bullet = if trimmed.starts_with("- ") || trimmed.starts_with("* ") || trimmed.starts_with("+ ") {
                &trimmed[..2]
            } else {
                ""
            };
            let bullet_chars = bullet.chars().count();
            if sub_idx > 0 {
                return continuation_prefix_layout(indent_chars + 2, cell_w, scale_factor);
            }
            let cols = indent_chars + bullet_chars;
            if cols == 0 {
                return None;
            }
            let show_raw = crate::markdown::bullet_marker_range(line)
                .map_or(false, |(a, b)| reveal.shows(a, b));
            let bullet_text = crate::markdown::bullet_paint_text(bullet, show_raw);
            let shows_dot = bullet_text != bullet;
            let raw_indent_w = indent_chars as f32 * cell_w;
            let indent_w = crate::snap::snap_x(raw_indent_w, scale_factor);
            let mut xs = Vec::with_capacity(cols + 1);
            push_cell_xs(&mut xs, 0.0, indent_chars, cell_w, indent_w);
            let total_w = if shows_dot || bullet_text.is_empty() {
                let total_w = crate::snap::snap_x(raw_indent_w + bullet_chars as f32 * cell_w, scale_factor);
                push_cell_xs(&mut xs, indent_w, bullet_chars, cell_w, total_w);
                total_w
            } else {
                let (shaped_w, rel_xs) = shape_prefix_text(text_system, bullet_text, font_family, font_size, true);
                let total_w = crate::snap::snap_x(
                    raw_indent_w + (bullet_chars as f32 * cell_w).max(shaped_w),
                    scale_factor,
                );
                for rel_x in rel_xs {
                    xs.push((indent_w + rel_x).min(total_w));
                }
                total_w
            };
            let indent_w = indent_w.min(total_w);
            xs.push(total_w);
            Some(RowPrefixLayout { cols, indent_w, list_w: 0.0, total_w, xs })
        }
        crate::markdown::LineKind::NumberedList { num, .. } => {
            let trimmed = line.trim_start();
            let indent_chars = line[..line.len() - trimmed.len()].chars().count();
            let num_prefix_len = num.len() + 2;
            let num_part = if trimmed.len() >= num_prefix_len { &trimmed[..num_prefix_len] } else { "" };
            let num_chars = num_part.chars().count();
            let cols = indent_chars + num_chars;
            if cols == 0 {
                return None;
            }
            if sub_idx > 0 {
                return continuation_prefix_layout(cols, cell_w, scale_factor);
            }
            let raw_indent_w = indent_chars as f32 * cell_w;
            let (shaped_w, rel_xs) = shape_prefix_text(text_system, num_part, font_family, font_size, true);
            let total_w = crate::snap::snap_x(
                raw_indent_w + (num_chars as f32 * cell_w).max(shaped_w),
                scale_factor,
            );
            let indent_w = crate::snap::snap_x(raw_indent_w, scale_factor).min(total_w);
            let mut xs = Vec::with_capacity(cols + 1);
            push_cell_xs(&mut xs, 0.0, indent_chars, cell_w, indent_w);
            for rel_x in rel_xs {
                xs.push((indent_w + rel_x).min(total_w));
            }
            xs.push(total_w);
            Some(RowPrefixLayout { cols, indent_w, list_w: 0.0, total_w, xs })
        }
        crate::markdown::LineKind::Task { .. } => {
            let task = crate::markdown::task_prefix(line)?;
            let cols = task.chars;
            if cols == 0 {
                return None;
            }
            if sub_idx > 0 {
                return continuation_prefix_layout(cols, cell_w, scale_factor);
            }
            let indent_chars = task.indent_chars;
            let raw_indent_w = indent_chars as f32 * cell_w;
            let indent_w = crate::snap::snap_x(raw_indent_w, scale_factor);
            let mut xs = Vec::with_capacity(cols + 1);
            push_cell_xs(&mut xs, 0.0, indent_chars, cell_w, indent_w);
            let show_raw = reveal.shows(0, task.chars);
            let (list_w, total_w) = if show_raw {
                let raw_marker = &line[task.indent_bytes..task.bytes];
                let marker_cols = cols.saturating_sub(indent_chars);
                let (shaped_w, rel_xs) = shape_prefix_text(text_system, raw_marker, font_family, font_size, true);
                let total_w = crate::snap::snap_x(
                    raw_indent_w + (marker_cols as f32 * cell_w).max(shaped_w),
                    scale_factor,
                );
                for rel_x in rel_xs {
                    xs.push((indent_w + rel_x).min(total_w));
                }
                (0.0, total_w)
            } else {
                let list_chars = task.list_chars();
                let box_chars = task.checkbox.chars().count();
                let space_after = usize::from(task.space_after);
                let (raw_list_w, list_w, list_rel_xs) = if task.ordered {
                    let (shaped_w, rel_xs) = shape_prefix_text(text_system, task.list_marker, font_family, font_size, true);
                    let rw = (list_chars as f32 * cell_w).max(shaped_w);
                    let w = crate::snap::snap_x(rw, scale_factor);
                    (rw, w, Some(rel_xs))
                } else {
                    let rw = list_chars as f32 * cell_w;
                    (rw, crate::snap::snap_x(rw, scale_factor), None)
                };
                let after_list_x = indent_w + list_w;
                if let Some(rel_xs) = list_rel_xs {
                    for rel_x in rel_xs {
                        xs.push((indent_w + rel_x).min(after_list_x));
                    }
                } else {
                    push_cell_xs(&mut xs, indent_w, list_chars, cell_w, after_list_x);
                }
                let total_w = crate::snap::snap_x(
                    raw_indent_w + raw_list_w + (box_chars + space_after) as f32 * cell_w,
                    scale_factor,
                );
                push_cell_xs(&mut xs, after_list_x, box_chars + space_after, cell_w, total_w);
                (list_w, total_w)
            };
            let indent_w = indent_w.min(total_w);
            let list_w = list_w.min((total_w - indent_w).max(0.0));
            xs.push(total_w);
            Some(RowPrefixLayout { cols, indent_w, list_w, total_w, xs })
        }
        crate::markdown::LineKind::Quote(_) => {
            let quote = crate::markdown::quote_prefix(line);
            let callout = crate::markdown::callout_prefix(line);
            let prefix_chars = quote.map_or(0, |q| q.chars);
            if sub_idx > 0 {
                let icon_cells = if callout.is_some() { crate::markdown::CALLOUT_ICON_CELLS } else { 0 };
                return continuation_prefix_layout(prefix_chars + icon_cells, cell_w, scale_factor);
            }
            if is_active_line {
                let marker = callout.map_or_else(
                    || quote.map_or("", |q| &line[..q.bytes]),
                    |c| &line[..c.bytes],
                );
                let cols = marker.chars().count();
                if cols == 0 {
                    return None;
                }
                let (shaped_w, rel_xs) = shape_prefix_text(text_system, marker, font_family, font_size, false);
                let total_w = crate::snap::snap_x((cols as f32 * cell_w).max(shaped_w), scale_factor);
                let mut xs = Vec::with_capacity(cols + 1);
                for rel_x in rel_xs {
                    xs.push(rel_x.min(total_w));
                }
                xs.push(total_w);
                Some(RowPrefixLayout { cols, indent_w: total_w, list_w: 0.0, total_w, xs })
            } else if callout.is_some() {
                let cols = prefix_chars + crate::markdown::CALLOUT_ICON_CELLS;
                let total_w = crate::snap::snap_x(cols as f32 * cell_w, scale_factor);
                let indent_w = crate::snap::snap_x(prefix_chars as f32 * cell_w, scale_factor).min(total_w);
                let mut xs = Vec::with_capacity(cols + 1);
                push_cell_xs(&mut xs, 0.0, prefix_chars, cell_w, indent_w);
                push_cell_xs(&mut xs, indent_w, crate::markdown::CALLOUT_ICON_CELLS, cell_w, total_w);
                xs.push(total_w);
                Some(RowPrefixLayout { cols, indent_w, list_w: 0.0, total_w, xs })
            } else {
                continuation_prefix_layout(prefix_chars, cell_w, scale_factor)
            }
        }
        _ => None,
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn shape_row(
    text_system: &gpui::WindowTextSystem,
    line: &str,
    classified: &crate::markdown::LineKind<'_>,
    v: &crate::markdown::VisualRow,
    is_active_line: bool,
    reveal: &crate::markdown::InlineReveal,
    typography: &crate::settings::EditorTypography,
    font_family: &SharedString,
    cell_w: f32,
    scale_factor: f32,
) -> RowShapedLayout {
    // Counts every real shaping (cache miss or direct call) — not rows per
    // frame, which used to be counted in the render loop and masked whether
    // the row cache worked at all.
    crate::perf::PERF
        .shape_calls
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let painted =
        crate::markdown::row_painted_text(line, classified, v, is_active_line, reveal, &typography.headings);
    let code_ranges = painted.code_ranges();
    let tag_ranges = painted.tag_ranges();
    let grammar_ranges = painted.grammar_ranges();
    let (_, _, font_size, _, _) = AppView::heading_typography_metrics_with_widths(classified, typography, cell_w, None, None);

    let columns = painted.columns();
    let prefix = if line.is_empty() || v.char_start >= v.char_end {
        None
    } else {
        row_prefix_geometry(
            text_system,
            line,
            classified,
            v.sub_idx,
            is_active_line,
            reveal,
            font_family,
            font_size,
            cell_w,
            scale_factor,
        )
    };
    let (prefix_cols, prefix_w, prefix_xs) = match prefix {
        Some(p) if p.cols > 0 && p.cols <= columns => (p.cols, p.total_w, p.xs),
        _ => (0, 0.0, Vec::new()),
    };

    let mut text = String::new();
    let mut runs = Vec::new();
    let color = rgba(0x000000ff).into();
    let mut prefix_bytes = 0usize;
    let mut chars_seen = 0usize;
    for segment in &painted.segments {
        let weight = if segment.bold {
            gpui::FontWeight::BOLD
        } else {
            gpui::FontWeight::NORMAL
        };
        let style = if segment.italic {
            gpui::FontStyle::Italic
        } else {
            gpui::FontStyle::Normal
        };
        let seg_chars = segment.text.chars().count();
        text.push_str(&segment.text);
        if chars_seen + seg_chars <= prefix_cols {
            prefix_bytes += segment.text.len();
        } else {
            let content_byte_start = if chars_seen < prefix_cols {
                let skip = prefix_cols - chars_seen;
                let off = segment
                    .text
                    .char_indices()
                    .nth(skip)
                    .map(|(b, _)| b)
                    .unwrap_or(segment.text.len());
                prefix_bytes += off;
                off
            } else {
                0
            };
            let content_len = segment.text.len() - content_byte_start;
            if content_len > 0 {
                runs.push(gpui::TextRun {
                    len: content_len,
                    font: gpui::Font {
                        family: font_family.clone(),
                        weight,
                        style,
                        features: Default::default(),
                        fallbacks: None,
                    },
                    color,
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                });
            }
        }
        chars_seen += seg_chars;
    }

    let text: SharedString = text.into();
    let layout = text_system.layout_line(&text[prefix_bytes..], px(font_size), &runs, None);
    let continuation_cols = if v.sub_idx == 0 {
        0
    } else {
        crate::markdown::continuation_prefix_cols(line, classified)
    };
    RowShapedLayout {
        layout,
        text,
        line_chars: Arc::new(painted.line_chars),
        code_ranges: Arc::new(code_ranges),
        tag_ranges: Arc::new(tag_ranges),
        grammar_ranges: Arc::new(grammar_ranges),
        cell_w,
        table_row: None,
        continuation_cols,
        prefix_cols,
        prefix_bytes,
        prefix_w,
        prefix_xs,
    }
}
