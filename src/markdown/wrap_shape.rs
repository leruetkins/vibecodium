use std::sync::Arc;

use gpui::{px, rgba, SharedString};

use super::*;
use crate::settings::EditorTypography;

/// Font and pixel-width parameters used to wrap editor lines against real
/// shaped glyph widths instead of a fixed `'x'` character-cell approximation.
#[derive(Clone)]
pub struct WrapShaper {
    pub text_system: Arc<gpui::WindowTextSystem>,
    pub editor_font: SharedString,
    pub code_font: SharedString,
    pub max_width_px: f32,
    pub base_cell_w: f32,
    pub scale_factor: f32,
}

impl PartialEq for WrapShaper {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.text_system, &other.text_system)
            && self.editor_font == other.editor_font
            && self.code_font == other.code_font
            && self.max_width_px.to_bits() == other.max_width_px.to_bits()
            && self.base_cell_w.to_bits() == other.base_cell_w.to_bits()
            && self.scale_factor.to_bits() == other.scale_factor.to_bits()
    }
}

impl std::fmt::Debug for WrapShaper {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WrapShaper")
            .field("editor_font", &self.editor_font)
            .field("code_font", &self.code_font)
            .field("max_width_px", &self.max_width_px)
            .field("base_cell_w", &self.base_cell_w)
            .field("scale_factor", &self.scale_factor)
            .finish()
    }
}

/// Measured geometry of a row's fixed-width block prefix (`BulletList`,
/// `NumberedList`, `Task`, `Quote`/callout). Both `shape_row`,
/// `render_live_styled_row`, and shaped wrapping read this so proportional fonts
/// (`Inter`, `Segoe UI`) align the content start, prefix columns, and quote bars
/// identically.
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
    classified: &LineKind<'_>,
    sub_idx: usize,
    is_active_line: bool,
    reveal: &InlineReveal,
    font_family: &SharedString,
    font_size: f32,
    cell_w: f32,
    scale_factor: f32,
) -> Option<RowPrefixLayout> {
    if line.is_empty() {
        return None;
    }
    match classified {
        LineKind::BulletList { .. } => {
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
            let show_raw = bullet_marker_range(line).is_some_and(|(a, b)| reveal.shows(a, b));
            let bullet_text = bullet_paint_text(bullet, show_raw);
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
        LineKind::NumberedList { num, .. } => {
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
        LineKind::Task { .. } => {
            let task = task_prefix(line)?;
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
        LineKind::Quote(_) => {
            let quote = quote_prefix(line);
            let callout = callout_prefix(line);
            let prefix_chars = quote.map_or(0, |q| q.chars);
            if sub_idx > 0 {
                let icon_cells = if callout.is_some() { CALLOUT_ICON_CELLS } else { 0 };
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
                let cols = prefix_chars + CALLOUT_ICON_CELLS;
                let total_w = crate::snap::snap_x(cols as f32 * cell_w, scale_factor);
                let indent_w = crate::snap::snap_x(prefix_chars as f32 * cell_w, scale_factor).min(total_w);
                let mut xs = Vec::with_capacity(cols + 1);
                push_cell_xs(&mut xs, 0.0, prefix_chars, cell_w, indent_w);
                push_cell_xs(&mut xs, indent_w, CALLOUT_ICON_CELLS, cell_w, total_w);
                xs.push(total_w);
                Some(RowPrefixLayout { cols, indent_w, list_w: 0.0, total_w, xs })
            } else {
                continuation_prefix_layout(prefix_chars, cell_w, scale_factor)
            }
        }
        _ => None,
    }
}

/// Flatten `segments` into `text` (full row text) and `runs` (for the content
/// slice starting after `prefix_cols` painted chars), returning
/// `(text, prefix_bytes, runs)`.
pub(crate) fn build_painted_runs(
    segments: &[PaintedSegment],
    prefix_cols: usize,
    font_family: &SharedString,
) -> (String, usize, Vec<gpui::TextRun>) {
    let mut text = String::new();
    let mut runs = Vec::new();
    let color = rgba(0x000000ff).into();
    let mut prefix_bytes = 0usize;
    let mut chars_seen = 0usize;
    for segment in segments {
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
    (text, prefix_bytes, runs)
}

fn line_font_spec<'a>(
    classified: &LineKind<'_>,
    typography: &EditorTypography,
    shaper: &'a WrapShaper,
) -> (&'a SharedString, f32) {
    let headings = &typography.headings;
    match classified {
        LineKind::Heading1(_) => (&shaper.editor_font, headings.h1.font_size as f32),
        LineKind::Heading2(_) => (&shaper.editor_font, headings.h2.font_size as f32),
        LineKind::Heading3(_) => (&shaper.editor_font, headings.h3.font_size as f32),
        LineKind::Heading4(_) => (&shaper.editor_font, headings.h4.font_size as f32),
        LineKind::Heading5(_) => (&shaper.editor_font, headings.h5.font_size as f32),
        LineKind::Heading6(_) => (&shaper.editor_font, headings.h6.font_size as f32),
        LineKind::CodeLine(_) => (&shaper.code_font, typography.code_font_size),
        _ => (&shaper.editor_font, typography.base_font_size),
    }
}

fn clusters_from_layout(content_text: &str, layout: &gpui::LineLayout) -> Vec<(usize, f32)> {
    let byte_of_col: Vec<usize> = content_text
        .char_indices()
        .map(|(b, _)| b)
        .chain(std::iter::once(content_text.len()))
        .collect();
    let content_cols = byte_of_col.len() - 1;
    let mut clusters: Vec<(usize, f32)> = Vec::with_capacity(content_cols + 1);
    let mut cur_col = 0usize;
    let mut prev_byte = 0usize;
    for run in &layout.runs {
        for glyph in &run.glyphs {
            let byte = glyph.index.min(content_text.len());
            if byte < prev_byte {
                cur_col = byte_of_col.partition_point(|&b| b < byte).min(content_cols);
            } else {
                while cur_col < content_cols && byte_of_col[cur_col] < byte {
                    cur_col += 1;
                }
            }
            prev_byte = byte;
            let x = f32::from(glyph.position.x);
            match clusters.last_mut() {
                Some((last_col, last_x)) if *last_col == cur_col => {
                    *last_x = (*last_x).min(x);
                }
                Some((last_col, _)) if cur_col < *last_col => {
                    if let Some(existing) = clusters.iter_mut().find(|(c, _)| *c == cur_col) {
                        existing.1 = existing.1.min(x);
                    } else {
                        clusters.push((cur_col, x));
                    }
                }
                _ => clusters.push((cur_col, x)),
            }
        }
    }
    if clusters.is_empty() || clusters[0].0 != 0 {
        clusters.sort_by_key(|(c, _)| *c);
        clusters.dedup_by_key(|(c, _)| *c);
        if clusters.first().is_none_or(|(c, _)| *c != 0) {
            clusters.insert(0, (0, 0.0));
        }
    }
    let total_w = f32::from(layout.width);
    if clusters.last().is_none_or(|(c, _)| *c != content_cols) {
        clusters.push((content_cols, total_w));
    }
    clusters
}

/// Wrap `line` by real shaped pixel widths against `shaper.max_width_px`.
///
/// Uses the exact painted segments (`row_painted_text`), block prefix geometry
/// (`row_prefix_geometry`), and font family/size (`code_font` for `CodeLine`,
/// `editor_font` and heading sizes otherwise), so proportional fonts (`Inter`,
/// `Segoe UI`) and independent code fonts wrap where glyphs reach the edge.
pub fn wrap_line_ranges_shaped(
    line: &str,
    classified: &LineKind<'_>,
    is_active_line: bool,
    reveal: &InlineReveal,
    typography: &EditorTypography,
    shaper: &WrapShaper,
) -> Vec<(usize, usize)> {
    let char_count = line.chars().count();
    if char_count == 0 || shaper.max_width_px <= 0.0 || line_never_wraps(classified) {
        return vec![(0, char_count)];
    }

    let (font_family, font_size) = line_font_spec(classified, typography, shaper);
    let prefix_0 = row_prefix_geometry(
        &shaper.text_system,
        line,
        classified,
        0,
        is_active_line,
        reveal,
        font_family,
        font_size,
        shaper.base_cell_w,
        shaper.scale_factor,
    );
    let prefix_cont = row_prefix_geometry(
        &shaper.text_system,
        line,
        classified,
        1,
        is_active_line,
        reveal,
        font_family,
        font_size,
        shaper.base_cell_w,
        shaper.scale_factor,
    );
    let prefix_cols = prefix_0.as_ref().map_or(0, |p| p.cols);
    let prefix_w_0 = prefix_0.as_ref().map_or(0.0, |p| p.total_w);
    let prefix_w_cont = prefix_cont.as_ref().map_or(0.0, |p| p.total_w);

    let full_row = VisualRow {
        line_idx: 0,
        sub_idx: 0,
        is_last_sub: true,
        char_start: 0,
        char_end: char_count,
    };
    let painted = row_painted_text(
        line,
        classified,
        &full_row,
        is_active_line,
        reveal,
        &typography.headings,
    );
    let columns = painted.columns();
    if prefix_cols >= columns {
        return vec![(0, char_count)];
    }

    let (full_text, prefix_bytes, runs) =
        build_painted_runs(&painted.segments, prefix_cols, font_family);
    let content_text = &full_text[prefix_bytes..];
    if content_text.is_empty() {
        return vec![(0, char_count)];
    }

    let content_cols = columns - prefix_cols;
    // Fast skip for lines short enough that even wide Latin/Cyrillic glyphs
    // cannot reach `max_width_px`, avoiding DirectWrite calls across thousands
    // of short lines when building a 6000-line editor window.
    let safe_max_glyph_w = font_size * 1.35;
    if !content_text.chars().any(|c| c > '\u{04FF}')
        && prefix_w_0.max(prefix_w_cont) + (content_cols as f32) * safe_max_glyph_w
            <= shaper.max_width_px
    {
        return vec![(0, char_count)];
    }

    let layout = shaper
        .text_system
        .layout_line(content_text, px(font_size), &runs, None);
    let total_w = f32::from(layout.width);
    if prefix_w_0 + total_w <= shaper.max_width_px {
        return vec![(0, char_count)];
    }

    let clusters = clusters_from_layout(content_text, &layout);
    let n_clusters = clusters.len().saturating_sub(1);
    if n_clusters == 0 {
        return vec![(0, char_count)];
    }

    let painted_chars: Vec<char> = content_text.chars().collect();
    let content_line_chars = &painted.line_chars[prefix_cols..];
    let content_guard = head_char_count(line, row_prefix_offset(line, classified)).min(char_count);

    let mut ranges = Vec::new();
    let mut cl_start = 0usize;
    let mut raw_start = 0usize;
    let mut first = true;

    while cl_start < n_clusters {
        let prefix_w = if first { prefix_w_0 } else { prefix_w_cont };
        let budget = (shaper.max_width_px - prefix_w).max(1.0);
        let base_x = clusters[cl_start].1;

        if total_w - base_x <= budget {
            ranges.push((raw_start, char_count));
            break;
        }

        let mut cl_end = cl_start + 1;
        while cl_end < n_clusters && clusters[cl_end + 1].1 - base_x <= budget {
            cl_end += 1;
        }

        if cl_end >= n_clusters {
            ranges.push((raw_start, char_count));
            break;
        }

        let mut cut = None;
        for cl in (cl_start + 1..=cl_end).rev() {
            let b = clusters[cl].0;
            let raw_b = content_line_chars[b];
            if raw_b <= raw_start || raw_b <= content_guard {
                continue;
            }
            if painted_chars[b - 1].is_whitespace() {
                cut = Some((cl, b));
                break;
            }
            if b < content_cols
                && painted_chars[b - 1] == ']'
                && (painted_chars[b] == '(' || painted_chars[b] == '[')
            {
                cut = Some((cl, b));
                break;
            }
        }

        let (next_cl, cut_b) = cut.unwrap_or((cl_end, clusters[cl_end].0));
        let raw_end = content_line_chars[cut_b].max(raw_start + 1).min(char_count);
        ranges.push((raw_start, raw_end));
        if raw_end >= char_count {
            break;
        }
        cl_start = next_cl.max(cl_start + 1);
        raw_start = raw_end;
        first = false;
    }

    if ranges.is_empty() {
        ranges.push((0, char_count));
    }
    ranges
}
