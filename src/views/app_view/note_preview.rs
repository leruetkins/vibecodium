//! Ctrl+Shift link card: the linked note rendered read-only with the same
//! per-row markdown renderer the editor uses, including mouse selection and
//! clipboard copy. The same card is placed in the left sidebar by the calendar
//! and the file explorer preview modes.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use gpui::{div, prelude::*, px, Context, IntoElement, MouseButton, ScrollWheelEvent, Window};

use super::{
    render_live_styled_row, shape_row, shape_table_row, AppView, Theme, EDITOR_OVERSCAN_PX,
};
use crate::document_buffer::{DocumentBuffer, DocumentId};
use crate::markdown::{InlineReveal, VisualRow};
use crate::workspace::{EditorViewState, TabId};

const PREVIEW_PAD: f32 = 18.0;
const CALENDAR_PREVIEW_PAD: f32 = 10.0;
/// Table text in the narrow explorer card: as small as it can stay readable.
const EXPLORER_TABLE_FONT_SIZE: f32 = 8.0;
const PREVIEW_HEADER_H: f32 = 48.0;
const PREVIEW_SCROLLBAR_LANE: f32 = 14.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PreviewTarget {
    Modal,
    Calendar,
    Explorer,
}

impl PreviewTarget {
    /// Cards placed inside the left sidebar share its measured body bounds.
    pub(crate) fn is_sidebar(self) -> bool {
        matches!(self, Self::Calendar | Self::Explorer)
    }

    pub(crate) fn body_id(self) -> &'static str {
        match self {
            Self::Modal => "note-preview-body",
            Self::Calendar => "calendar-note-preview-body",
            Self::Explorer => "explorer-note-preview-body",
        }
    }

    pub(crate) fn scrollbar_track_id(self) -> &'static str {
        match self {
            Self::Modal => "note-preview-scrollbar",
            Self::Calendar => "calendar-note-preview-scrollbar",
            Self::Explorer => "explorer-note-preview-scrollbar",
        }
    }

    pub(crate) fn row_id_prefix(self) -> &'static str {
        match self {
            Self::Modal => "note-preview-row",
            Self::Calendar => "calendar-note-preview-row",
            Self::Explorer => "explorer-note-preview-row",
        }
    }

    pub(crate) fn line_id(self, v_idx: usize) -> gpui::ElementId {
        match self {
            Self::Modal => gpui::ElementId::Name(format!("note-preview-line-{}", v_idx).into()),
            Self::Calendar => {
                gpui::ElementId::Name(format!("calendar-note-preview-line-{}", v_idx).into())
            }
            Self::Explorer => {
                gpui::ElementId::Name(format!("explorer-note-preview-line-{}", v_idx).into())
            }
        }
    }
}

pub struct NotePreviewState {
    pub path: PathBuf,
    pub title: String,
    /// Heading the card was opened at, when the link carried a `#fragment`.
    pub section: Option<String>,
    pub doc: DocumentBuffer,
    pub view: EditorViewState,
    pub scroll_top: f64,
    pub(crate) table_layouts: RefCell<HashMap<usize, (u64, Arc<super::TableLayout>)>>,
    pub is_mouse_selecting: bool,
    pub drag_started: bool,
    pub mouse_down: Option<(f32, f32)>,
    pub(crate) body_bounds: Rc<Cell<(f32, f32, f32, f32)>>,
    pub(crate) source_file_tree_version: u64,
    pub(crate) source_doc_id: Option<DocumentId>,
    pub(crate) source_doc_version: Option<u64>,
}

struct PreviewLayout {
    panel_w: f32,
    panel_h: f32,
    body_top: f32,
    body_h: f32,
    text_left: f32,
    content_w: f32,
    pad: f32,
}

fn preview_layout(window: &Window) -> PreviewLayout {
    let window_w: f32 = window.bounds().size.width.into();
    let window_h: f32 = window.bounds().size.height.into();
    let panel_w = (760.0f32).min(window_w - 64.0).max(320.0);
    let panel_h = (window_h - 96.0).min(680.0).max(240.0);
    let panel_left = (window_w - panel_w) / 2.0;
    let panel_top = (window_h - panel_h) / 2.0;
    let body_h = (panel_h - PREVIEW_HEADER_H).max(1.0);
    PreviewLayout {
        panel_w,
        panel_h,
        body_top: panel_top + PREVIEW_HEADER_H,
        body_h,
        text_left: panel_left + PREVIEW_PAD,
        content_w: (panel_w - 2.0 * PREVIEW_PAD - PREVIEW_SCROLLBAR_LANE).max(1.0),
        pad: PREVIEW_PAD,
    }
}

fn is_external(url: &str) -> bool {
    url.starts_with("http://") || url.starts_with("https://") || url.starts_with("mailto:")
}

struct PreviewSection {
    start_line: usize,
    /// Exclusive.
    end_line: usize,
    heading: String,
}

/// Splits a cleaned link target into its path and an optional decoded heading
/// fragment. `Note.md#Раздел` and `#Раздел` both keep their fragment.
pub(super) fn split_link_target(target: &str) -> (String, Option<String>) {
    match target.split_once('#') {
        Some((path, fragment)) => {
            let fragment = fragment.trim();
            let fragment = if fragment.is_empty() {
                None
            } else {
                Some(crate::markdown::percent_decode(fragment).trim().to_string())
            };
            (path.trim().to_string(), fragment)
        }
        None => (target.trim().to_string(), None),
    }
}

fn heading_level(kind: &crate::markdown::LineKind<'_>) -> Option<u8> {
    match kind {
        crate::markdown::LineKind::Heading1(_) => Some(1),
        crate::markdown::LineKind::Heading2(_) => Some(2),
        crate::markdown::LineKind::Heading3(_) => Some(3),
        crate::markdown::LineKind::Heading4(_) => Some(4),
        crate::markdown::LineKind::Heading5(_) => Some(5),
        crate::markdown::LineKind::Heading6(_) => Some(6),
        _ => None,
    }
}

fn heading_text<'a>(kind: &crate::markdown::LineKind<'a>) -> Option<&'a str> {
    match kind {
        crate::markdown::LineKind::Heading1(text)
        | crate::markdown::LineKind::Heading2(text)
        | crate::markdown::LineKind::Heading3(text)
        | crate::markdown::LineKind::Heading4(text)
        | crate::markdown::LineKind::Heading5(text)
        | crate::markdown::LineKind::Heading6(text) => Some(text),
        _ => None,
    }
}

fn normalize_heading(text: &str) -> String {
    crate::markdown::strip_inline_markdown(text)
        .trim()
        .trim_start_matches('#')
        .trim()
        .trim_end_matches('#')
        .trim()
        .to_lowercase()
}

fn heading_matches(text: &str, fragment: &str) -> bool {
    let heading = normalize_heading(text);
    let fragment = normalize_heading(fragment);
    if heading == fragment {
        return true;
    }
    // GitHub-style anchor: spaces become hyphens.
    let slug: String = heading
        .chars()
        .map(|ch| if ch.is_whitespace() { '-' } else { ch })
        .collect();
    slug == fragment
}

/// Finds the heading named by `fragment` and returns its section: the heading
/// line up to (but excluding) the next heading of the same or higher level.
/// Headings inside fenced code blocks do not count.
fn find_heading_section(doc: &DocumentBuffer, fragment: &str) -> Option<PreviewSection> {
    let mut scanner = crate::markdown::CodeScanner::new();
    let lines = doc.line_index.lines();
    let mut found: Option<(usize, u8, String)> = None;

    for line_idx in 0..lines {
        let line = doc.line_text(line_idx);
        if scanner.step(&line).is_some() {
            continue;
        }
        let kind = crate::markdown::classify_line(&line, None);
        let Some(level) = heading_level(&kind) else {
            continue;
        };
        let text = heading_text(&kind).unwrap_or("");

        if let Some((start_line, start_level, heading)) = found.as_ref() {
            if level <= *start_level {
                return Some(PreviewSection {
                    start_line: *start_line,
                    end_line: line_idx,
                    heading: heading.clone(),
                });
            }
        } else if heading_matches(text, fragment) {
            found = Some((
                line_idx,
                level,
                crate::markdown::strip_inline_markdown(text).trim().to_string(),
            ));
        }
    }

    found.map(|(start_line, _level, heading)| PreviewSection {
        start_line,
        end_line: lines,
        heading,
    })
}

/// The card's buffer for one section. The section text is the only copy; the
/// full note snapshot is dropped right after this.
fn section_document(doc: &DocumentBuffer, section: &PreviewSection) -> DocumentBuffer {
    let lines = doc.line_index.lines();
    let start_byte = doc.line_start_byte(section.start_line);
    let end_byte = if section.end_line < lines {
        doc.line_start_byte(section.end_line)
    } else {
        doc.len()
    };
    DocumentBuffer::new(
        DocumentId::new(),
        doc.path.clone(),
        doc.title.clone(),
        doc.slice_to_string(start_byte..end_byte),
        doc.version,
    )
}

impl AppView {
    /// Opens the note behind `raw_url` in the preview dialog. Returns `false`
    /// for web links and unreadable targets, so the caller keeps its normal
    /// click behavior.
    pub(crate) fn open_note_preview(
        &mut self,
        raw_url: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let clean = crate::markdown::clean_link_url(raw_url);
        if clean.is_empty() || is_external(&clean) || crate::ipc::is_vibecodium_url(&clean) {
            return false;
        }
        let (path_part, fragment) = split_link_target(&clean);
        let path = if path_part.is_empty() {
            // `#Heading` points into the note the link lives in.
            if fragment.is_none() {
                return false;
            }
            self.state
                .active_document()
                .map(|doc| doc.path.clone())
        } else {
            self.resolve_document_link_from(
                &path_part,
                self.state
                    .active_document()
                    .and_then(|doc| doc.path.parent())
                    .map(Path::to_path_buf)
                    .as_deref(),
            )
        };
        let Some(path) = path else {
            return false;
        };
        self.commit_title_rename(window, cx);
        self.close_editor_context_menu(cx);
        if !self.show_note_preview(&path, fragment.as_deref(), cx) {
            return false;
        }
        window.focus(&self.focus_handle);
        true
    }

    fn preview_state(&self, target: PreviewTarget) -> Option<&NotePreviewState> {
        match target {
            PreviewTarget::Modal => self.note_preview.as_ref(),
            PreviewTarget::Calendar => self.calendar_note_preview.as_ref(),
            PreviewTarget::Explorer => self.explorer_note_preview.as_ref(),
        }
    }

    fn preview_state_mut(&mut self, target: PreviewTarget) -> Option<&mut NotePreviewState> {
        match target {
            PreviewTarget::Modal => self.note_preview.as_mut(),
            PreviewTarget::Calendar => self.calendar_note_preview.as_mut(),
            PreviewTarget::Explorer => self.explorer_note_preview.as_mut(),
        }
    }

    pub(crate) fn preview_doc(&self, target: PreviewTarget) -> Option<&DocumentBuffer> {
        let state = self.preview_state(target)?;
        if let Some(doc_id) = state.source_doc_id {
            if self.state.is_document_loaded(doc_id) {
                if let Some(doc) = self.state.documents.get(&doc_id) {
                    return Some(doc);
                }
            }
        }
        Some(&state.doc)
    }

    fn preview_drag(&self, target: PreviewTarget) -> crate::views::scrollbar::ScrollbarDrag {
        match target {
            PreviewTarget::Modal => self.note_preview_scrollbar_drag,
            PreviewTarget::Calendar => self.calendar_preview_scrollbar_drag,
            PreviewTarget::Explorer => self.explorer_preview_scrollbar_drag,
        }
    }

    pub(super) fn preview_typography(
        &self,
        target: PreviewTarget,
    ) -> crate::settings::EditorTypography {
        match target {
            PreviewTarget::Modal => self.editor_typography(),
            PreviewTarget::Calendar | PreviewTarget::Explorer => {
                let mut compact = self.config.editor.clone();
                compact.font.font_size_base = 12;
                compact.line_height = compact.line_height.min(1.35);
                compact.code_font_size = Some(11);
                compact.table_font_size = Some(11);
                compact.headings.h1.font_size = compact.headings.h1.font_size.min(18);
                compact.headings.h2.font_size = compact.headings.h2.font_size.min(16);
                compact.headings.h3.font_size = compact.headings.h3.font_size.min(15);
                compact.headings.h4.font_size = compact.headings.h4.font_size.min(14);
                compact.headings.h5.font_size = compact.headings.h5.font_size.min(13);
                compact.headings.h6.font_size = compact.headings.h6.font_size.min(12);
                let typography = crate::settings::EditorTypography::from_editor(&compact);
                if target == PreviewTarget::Explorer {
                    // The narrow explorer card gives tables the smallest text
                    // that still reads; their rows shrink with it.
                    typography.with_table_font_size(EXPLORER_TABLE_FONT_SIZE)
                } else {
                    typography
                }
            }
        }
    }

    pub(super) fn preview_char_width(&self, target: PreviewTarget, cx: &gpui::App) -> f32 {
        self.editor_char_width_for_size(self.preview_typography(target).base_font_size, cx)
    }

    fn preview_drag_mut(
        &mut self,
        target: PreviewTarget,
    ) -> &mut crate::views::scrollbar::ScrollbarDrag {
        match target {
            PreviewTarget::Modal => &mut self.note_preview_scrollbar_drag,
            PreviewTarget::Calendar => &mut self.calendar_preview_scrollbar_drag,
            PreviewTarget::Explorer => &mut self.explorer_preview_scrollbar_drag,
        }
    }

    fn preview_layout_for(&self, target: PreviewTarget, window: &Window) -> PreviewLayout {
        match target {
            PreviewTarget::Modal => preview_layout(window),
            PreviewTarget::Calendar | PreviewTarget::Explorer => {
                let (bx, by, bw, bh) = self
                    .preview_state(target)
                    .map(|s| s.body_bounds.get())
                    .unwrap_or((0.0, 0.0, 0.0, 0.0));
                let fallback_w = (self.sidebar_width - 36.0).max(120.0);
                let panel_w = if bw > 1.0 { bw } else { fallback_w };
                let panel_h = if bh > 1.0 { bh } else { 220.0 };
                PreviewLayout {
                    panel_w,
                    panel_h,
                    body_top: by,
                    body_h: panel_h.max(1.0),
                    text_left: bx + CALENDAR_PREVIEW_PAD,
                    content_w: (panel_w - 2.0 * CALENDAR_PREVIEW_PAD - PREVIEW_SCROLLBAR_LANE)
                        .max(1.0),
                    pad: CALENDAR_PREVIEW_PAD,
                }
            }
        }
    }

    pub(crate) fn preview_document_version(&self, path: &Path) -> Option<u64> {
        let doc_id = self.state.find_document_by_path(path)?;
        if !self.state.is_document_loaded(doc_id) {
            return None;
        }
        self.state.documents.get(&doc_id).map(|doc| doc.version)
    }

    pub(crate) fn build_note_preview_state(
        &self,
        path: &Path,
        fragment: Option<&str>,
        source_file_tree_version: u64,
    ) -> Option<NotePreviewState> {
        let title = path
            .file_stem()
            .and_then(|name| name.to_str())
            .unwrap_or("")
            .to_string();
        let live_doc_id = self
            .state
            .find_document_by_path(path)
            .filter(|&id| self.state.is_document_loaded(id));

        if fragment.is_none() {
            if let Some(doc_id) = live_doc_id {
                let source = self.state.documents.get(&doc_id)?;
                let doc = DocumentBuffer::new(
                    doc_id,
                    path.to_path_buf(),
                    title.clone(),
                    String::new(),
                    source.version,
                );
                let view = EditorViewState::new(TabId::new(), doc_id);
                return Some(NotePreviewState {
                    path: path.to_path_buf(),
                    title,
                    section: None,
                    doc,
                    view,
                    scroll_top: 0.0,
                    table_layouts: RefCell::new(HashMap::new()),
                    is_mouse_selecting: false,
                    drag_started: false,
                    mouse_down: None,
                    body_bounds: Rc::new(Cell::new((0.0, 0.0, 0.0, 0.0))),
                    source_file_tree_version,
                    source_doc_id: Some(doc_id),
                    source_doc_version: Some(source.version),
                });
            }
        }

        let full = self.preview_document(path)?;
        let source_doc_version = self.preview_document_version(path);
        let (doc, section) = match fragment.and_then(|fragment| find_heading_section(&full, fragment))
        {
            Some(section) => {
                let doc = section_document(&full, &section);
                (doc, Some(section.heading))
            }
            None => (full, None),
        };
        let view = EditorViewState::new(TabId::new(), doc.id);
        Some(NotePreviewState {
            path: path.to_path_buf(),
            title,
            section,
            doc,
            view,
            scroll_top: 0.0,
            table_layouts: RefCell::new(HashMap::new()),
            is_mouse_selecting: false,
            drag_started: false,
            mouse_down: None,
            body_bounds: Rc::new(Cell::new((0.0, 0.0, 0.0, 0.0))),
            source_file_tree_version,
            source_doc_id: None,
            source_doc_version,
        })
    }

    fn show_note_preview(
        &mut self,
        path: &Path,
        fragment: Option<&str>,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(state) =
            self.build_note_preview_state(path, fragment, self.state.file_tree_version)
        else {
            return false;
        };
        self.note_preview = Some(state);
        self.note_preview_scrollbar_drag.end();
        cx.notify();
        true
    }

    /// A snapshot buffer for the card. An already loaded note contributes its
    /// rope, which clones structurally, so its text is not copied again.
    fn preview_document(&self, path: &Path) -> Option<DocumentBuffer> {
        let id = DocumentId::new();
        let title = path
            .file_stem()
            .and_then(|name| name.to_str())
            .unwrap_or("")
            .to_string();
        if let Some(doc_id) = self.state.find_document_by_path(path) {
            if self.state.is_document_loaded(doc_id) {
                if let Some(source) = self.state.documents.get(&doc_id) {
                    return Some(DocumentBuffer::from_rope(
                        id,
                        path.to_path_buf(),
                        title,
                        source.rope().clone(),
                        source.version,
                    ));
                }
            }
        }
        DocumentBuffer::from_file(id, path.to_path_buf(), title, 1).ok()
    }

    /// Whether the internal note behind `raw_url` exists on disk. External
    /// links and same-note anchors count as existing. The card resolves
    /// relative to its own note; the editor resolves relative to the active
    /// note.
    pub(crate) fn link_target_exists(&self, raw_url: &str) -> bool {
        let clean = crate::markdown::clean_link_url(raw_url);
        if clean.is_empty() || is_external(&clean) || crate::ipc::is_vibecodium_url(&clean) {
            return true;
        }
        let (path_part, _fragment) = split_link_target(&clean);
        if path_part.is_empty() {
            return true;
        }
        let base_dir = match self.note_preview.as_ref() {
            Some(state) => state.path.parent().map(Path::to_path_buf),
            None => self
                .state
                .active_document()
                .and_then(|doc| doc.path.parent())
                .map(Path::to_path_buf),
        };
        self.resolve_document_link_from(&path_part, base_dir.as_deref())
            .map_or(false, |path| path.is_file())
    }

    /// Line of the heading named by a link fragment, for cursor placement in
    /// the editor.
    pub(crate) fn heading_line_for_fragment(
        doc: &DocumentBuffer,
        fragment: &str,
    ) -> Option<usize> {
        find_heading_section(doc, fragment).map(|section| section.start_line)
    }

    /// Follows a markdown link inside the card: another note replaces the
    /// card, a web link opens externally.
    pub(crate) fn handle_note_preview_link(&mut self, raw_url: &str, cx: &mut Context<Self>) {
        let clean = crate::markdown::clean_link_url(raw_url);
        if clean.is_empty() {
            return;
        }
        if self.handle_vibecodium_url(&clean, cx) {
            return;
        }
        if is_external(&clean) {
            cx.open_url(&clean);
            return;
        }
        let (path_part, fragment) = split_link_target(&clean);
        let (base_dir, current_path) = match self.note_preview.as_ref() {
            Some(state) => (
                state.path.parent().map(Path::to_path_buf),
                Some(state.path.clone()),
            ),
            None => (None, None),
        };
        let path = if path_part.is_empty() {
            // `#Heading` points into the card's own note.
            if fragment.is_none() {
                return;
            }
            current_path
        } else {
            self.resolve_document_link_from(&path_part, base_dir.as_deref())
        };
        let Some(path) = path else {
            return;
        };
        self.show_note_preview(&path, fragment.as_deref(), cx);
    }

    pub fn close_note_preview(&mut self, cx: &mut Context<Self>) {
        if self.note_preview.take().is_some() {
            self.note_preview_scrollbar_drag.end();
            cx.notify();
        }
    }

    pub(crate) fn handle_note_preview_key(
        &mut self,
        event: &gpui::KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ctrl = event.keystroke.modifiers.control || event.keystroke.modifiers.platform;
        let key = event.keystroke.key.to_lowercase();
        if key == "escape" {
            self.close_note_preview(cx);
            window.focus(&self.focus_handle);
            return;
        }
        if ctrl && (key == "c" || key == "с") {
            if let (Some(state), Some(doc)) = (
                self.note_preview.as_ref(),
                self.preview_doc(PreviewTarget::Modal),
            ) {
                if let Some(text) = state.view.selected_text(doc) {
                    if !text.is_empty() {
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
                    }
                }
            }
            return;
        }
        if ctrl && (key == "a" || key == "ф") {
            let live_doc_id = self
                .note_preview
                .as_ref()
                .and_then(|s| s.source_doc_id)
                .filter(|&id| self.state.is_document_loaded(id));
            if let Some(state) = self.note_preview.as_mut() {
                let doc = live_doc_id
                    .and_then(|id| self.state.documents.get(&id))
                    .unwrap_or(&state.doc);
                state.view.select_all(doc);
                cx.notify();
            }
        }
    }

    fn note_preview_max_scroll_for(&self, target: PreviewTarget, body_h: f32) -> f64 {
        let Some(state) = self.preview_state(target) else {
            return 0.0;
        };
        Self::editor_max_scroll(state.view.total_height(), f64::from(body_h))
    }

    /// Rebuilds the visual cache for the preview panel width and clamps scroll
    /// to the freshly measured content.
    pub(super) fn prepare_note_preview(&mut self, window: &Window, cx: &gpui::App) {
        self.prepare_note_preview_for(PreviewTarget::Modal, window, cx);
    }

    pub(crate) fn prepare_note_preview_for(
        &mut self,
        target: PreviewTarget,
        window: &Window,
        cx: &gpui::App,
    ) {
        let layout = self.preview_layout_for(target, window);
        let typography = self.preview_typography(target);
        let preview_cell_w = self.preview_char_width(target, cx).max(1.0);
        let wrap_cols = ((layout.content_w / preview_cell_w).floor() as usize).max(8);
        // The preview paints through the same row renderer as the editor, so
        // its rows must be wrapped by the same glyph widths and font families.
        let wrap_shaper = crate::markdown::WrapShaper {
            text_system: window.text_system().clone(),
            editor_font: self.editor_font_family(),
            code_font: self.code_font_family(),
            max_width_px: layout.content_w,
            base_cell_w: preview_cell_w,
            scale_factor: window.scale_factor(),
        };
        let live_doc_id = self
            .preview_state(target)
            .and_then(|s| s.source_doc_id)
            .filter(|&id| self.state.is_document_loaded(id));
        let table_font = self.table_font_family();
        let table_char_w = Self::resolve_table_char_width(
            window.text_system(),
            &table_font,
            &typography,
            preview_cell_w,
        );
        if let Some(doc_id) = live_doc_id {
            let state = match target {
                PreviewTarget::Modal => self.note_preview.as_mut(),
                PreviewTarget::Calendar => self.calendar_note_preview.as_mut(),
                PreviewTarget::Explorer => self.explorer_note_preview.as_mut(),
            };
            let Some(state) = state else {
                return;
            };
            let Some(doc) = self.state.documents.get_mut(&doc_id) else {
                return;
            };
            let anchor_line = state
                .view
                .line_at_doc_y(doc.line_index.lines(), state.scroll_top);
            ensure_preview_window(
                &mut state.view,
                &state.table_layouts,
                doc,
                wrap_cols,
                &typography,
                anchor_line,
                wrap_shaper.clone(),
                window.text_system(),
                &table_font,
                table_char_w,
                preview_cell_w,
                layout.content_w,
            );
            let max = Self::editor_max_scroll(state.view.total_height(), f64::from(layout.body_h));
            state.scroll_top = state.scroll_top.clamp(0.0, max);
            return;
        }
        let Some(state) = self.preview_state_mut(target) else {
            return;
        };
        let anchor_line = state
            .view
            .line_at_doc_y(state.doc.line_index.lines(), state.scroll_top);
        ensure_preview_window(
            &mut state.view,
            &state.table_layouts,
            &mut state.doc,
            wrap_cols,
            &typography,
            anchor_line,
            wrap_shaper,
            window.text_system(),
            &table_font,
            table_char_w,
            preview_cell_w,
            layout.content_w,
        );
        let max = Self::editor_max_scroll(state.view.total_height(), f64::from(layout.body_h));
        state.scroll_top = state.scroll_top.clamp(0.0, max);
    }

    pub(super) fn handle_note_preview_scrollbar_drag(
        &mut self,
        pointer_y: f32,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        self.handle_note_preview_scrollbar_drag_in(PreviewTarget::Modal, pointer_y, window, cx);
    }

    pub(crate) fn handle_note_preview_scrollbar_drag_in(
        &mut self,
        target: PreviewTarget,
        pointer_y: f32,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let drag = self.preview_drag(target);
        if !drag.active {
            return;
        }
        let layout = self.preview_layout_for(target, window);
        let max = self.note_preview_max_scroll_for(target, layout.body_h) as f32;
        let Some(state) = self.preview_state_mut(target) else {
            return;
        };
        let style = crate::views::scrollbar::ScrollbarStyle::default();
        let Some(geometry) = crate::views::scrollbar::ScrollbarGeometry::new(
            layout.body_top,
            layout.body_h,
            max,
            state.scroll_top as f32,
            &style,
        ) else {
            return;
        };
        let next_scroll = geometry
            .offset_after_drag(&drag, pointer_y)
            .clamp(0.0, max);
        state.scroll_top = f64::from(next_scroll);
        cx.notify();
    }

    fn set_note_preview_scroll_in(
        &mut self,
        target: PreviewTarget,
        scroll: f64,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let layout = self.preview_layout_for(target, window);
        let max = self.note_preview_max_scroll_for(target, layout.body_h);
        if let Some(state) = self.preview_state_mut(target) {
            state.scroll_top = scroll.clamp(0.0, max);
            cx.notify();
        }
    }

    fn handle_note_preview_wheel_in(
        &mut self,
        target: PreviewTarget,
        event: &ScrollWheelEvent,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let layout = self.preview_layout_for(target, window);
        let row_h = f64::from(self.preview_typography(target).row_height);
        let Some(state) = self.preview_state_mut(target) else {
            return;
        };
        let delta = match event.delta {
            gpui::ScrollDelta::Pixels(p) => f64::from(f32::from(p.y)),
            gpui::ScrollDelta::Lines(l) => f64::from(l.y) * row_h,
        };
        if delta == 0.0 {
            return;
        }
        let max = Self::editor_max_scroll(state.view.total_height(), f64::from(layout.body_h));
        let next = (state.scroll_top - delta).clamp(0.0, max);
        if next != state.scroll_top {
            state.scroll_top = next;
            cx.notify();
        }
    }

}

/// Builds the preview card's row window and hands the row geometry the same
/// per-column table budgets the card paints with. The budgets need the window
/// range, which only exists after the first build, so a changed budget
/// rebuilds the heights once in the same frame — otherwise a wrapped cell
/// claims a one-line row and the text spills out of it.
#[allow(clippy::too_many_arguments)]
fn ensure_preview_window(
    view: &mut EditorViewState,
    table_layouts: &RefCell<HashMap<usize, (u64, Arc<super::TableLayout>)>>,
    doc: &mut DocumentBuffer,
    wrap_cols: usize,
    typography: &crate::settings::EditorTypography,
    anchor_line: usize,
    wrap_shaper: crate::markdown::WrapShaper,
    text_system: &gpui::WindowTextSystem,
    table_font: &gpui::SharedString,
    table_char_w: f32,
    base_cell_w: f32,
    content_w: f32,
) {
    view.viewport.offset = anchor_line;
    view.wrap_shaper = Some(wrap_shaper);
    view.ensure_visual_cache_with_headings(
        doc,
        true,
        wrap_cols,
        Some(typography),
        anchor_line,
        true,
    );
    // `table_room_px` is the room the window will paint with after this build.
    let room = (wrap_cols as f32 * base_cell_w).max(160.0);
    let (cols, overflow) = AppView::collect_table_cell_cols_for_range(
        table_layouts,
        text_system,
        doc,
        view.window.start_line,
        view.window.end_line,
        table_font,
        &HashMap::new(),
        table_char_w,
        room,
        content_w,
        typography,
    );
    let cols_changed = view.set_table_cell_cols(cols);
    let overflow_changed = view.set_table_h_overflow(overflow);
    if cols_changed || overflow_changed {
        view.ensure_visual_cache_with_headings(
            doc,
            true,
            wrap_cols,
            Some(typography),
            anchor_line,
            true,
        );
    }
}

mod interact;
mod menu;
mod render;
pub(super) mod sync;

pub(crate) use menu::{HeaderActions, HeaderMenuState};

#[cfg(test)]
mod tests;
