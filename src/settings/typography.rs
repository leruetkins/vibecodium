use super::{EditorSettings, HeadingStyle, HeadingsSettings};

/// Body font size the row-height and table constants were designed against.
///
/// The editor used to paint 14 px text in 24 px rows; every height in the
/// layout was tuned for that pair. Sizes configured elsewhere (headings, table
/// line height) are expressed in pixels at this reference size, so they are
/// scaled by `base_font_size / REFERENCE_FONT_SIZE`.
pub const REFERENCE_FONT_SIZE: f32 = 14.0;

/// Bounds of the separate code block font size setting, in px.
pub const CODE_FONT_SIZE_MIN: u32 = 10;
pub const CODE_FONT_SIZE_MAX: u32 = 32;

/// Bounds of the separate table font size setting, in px.
pub const TABLE_FONT_SIZE_MIN: u32 = 10;
pub const TABLE_FONT_SIZE_MAX: u32 = 32;

/// Editor metrics derived from [`EditorSettings`].
///
/// Row geometry is built without access to the text system, so every height it
/// needs must come from numbers the settings already carry. `base_font_size` is
/// the size body text is painted and shaped at; `row_height` and
/// `table_line_height` are the heights those sizes imply; `code_font_size` and
/// `code_row_height` are the separate metrics of code block body lines;
/// `table_font_size` and `table_line_height` are the separate metrics of table
/// cell text; `headings` holds the heading sizes already scaled to the same
/// base.
#[derive(Debug, Clone, PartialEq)]
pub struct EditorTypography {
    pub base_font_size: f32,
    pub row_height: f32,
    pub code_font_size: f32,
    pub code_row_height: f32,
    pub table_font_size: f32,
    pub table_line_height: f32,
    pub headings: HeadingsSettings,
}

impl EditorTypography {
    pub fn from_editor(editor: &EditorSettings) -> Self {
        let base_font_size = (editor.font.font_size_base as f32).clamp(12.0, 32.0);
        let line_height = editor.line_height.clamp(1.2, 2.5);
        let code_font_size = editor
            .code_font_size
            .map(|size| size.clamp(CODE_FONT_SIZE_MIN, CODE_FONT_SIZE_MAX) as f32)
            .unwrap_or(base_font_size);
        let table_font_size = editor
            .table_font_size
            .map(|size| size.clamp(TABLE_FONT_SIZE_MIN, TABLE_FONT_SIZE_MAX) as f32)
            .unwrap_or(base_font_size);
        Self {
            base_font_size,
            row_height: device_grid_row(base_font_size * line_height),
            code_font_size,
            code_row_height: device_grid_row(code_font_size * line_height),
            table_font_size,
            table_line_height: device_grid_row(table_font_size * 20.0 / REFERENCE_FONT_SIZE),
            headings: scaled_headings(&editor.headings, base_font_size),
        }
    }

    /// Same metrics with a different table text size; the table row height
    /// follows the size, so the compact preview cards can shrink table text
    /// below the editor's configured minimum.
    pub fn with_table_font_size(mut self, size: f32) -> Self {
        self.table_font_size = size;
        self.table_line_height = device_grid_row(size * 20.0 / REFERENCE_FONT_SIZE);
        self
    }

    /// Metrics every layout constant was tuned for: 14 px text in 24 px rows.
    ///
    /// Used where no configured typography is supplied (window builders without
    /// a view, numeric tests), so those paths keep the reference geometry.
    pub fn reference() -> Self {
        Self {
            base_font_size: REFERENCE_FONT_SIZE,
            row_height: 24.0,
            code_font_size: REFERENCE_FONT_SIZE,
            code_row_height: 24.0,
            table_font_size: REFERENCE_FONT_SIZE,
            table_line_height: 20.0,
            headings: HeadingsSettings::default(),
        }
    }
}

impl Default for EditorTypography {
    fn default() -> Self {
        Self::from_editor(&EditorSettings::default())
    }
}

/// Rows sit on multiples of four logical pixels: at 125/150/175/200/225/250%
/// that is a whole number of device pixels, so row backgrounds, highlights and
/// selection rectangles never seam.
fn device_grid_row(height: f32) -> f32 {
    ((height / 4.0).round() * 4.0).max(4.0)
}

fn scaled_headings(headings: &HeadingsSettings, base_font_size: f32) -> HeadingsSettings {
    let scale = base_font_size / REFERENCE_FONT_SIZE;
    HeadingsSettings {
        h1: scaled_heading(&headings.h1, scale),
        h2: scaled_heading(&headings.h2, scale),
        h3: scaled_heading(&headings.h3, scale),
        h4: scaled_heading(&headings.h4, scale),
        h5: scaled_heading(&headings.h5, scale),
        h6: scaled_heading(&headings.h6, scale),
    }
}

fn scaled_heading(style: &HeadingStyle, scale: f32) -> HeadingStyle {
    let mut scaled = style.clone();
    scaled.font_size = ((style.font_size as f32) * scale).round().max(1.0) as u32;
    scaled
}

#[cfg(test)]
mod tests;
