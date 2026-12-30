use super::*;

impl AppView {
    pub(crate) fn table_lines_slice(doc: &crate::document_buffer::DocumentBuffer, block: &crate::table::TableBlock) -> Vec<String> {
        (block.first_line..=block.last_line)
            .map(|i| doc.line_text(i))
            .collect()
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn get_or_compute_table_layout<'a>(
        table_layouts: &std::cell::RefCell<std::collections::HashMap<usize, (u64, Arc<TableLayout>)>>,
        text_system: &gpui::WindowTextSystem,
        get_line: &dyn Fn(usize) -> Option<&'a str>,
        block: &crate::table::TableBlock,
        font_family: &SharedString,
        manual_widths: Option<&[f32]>,
        char_width: f32,
        room_px: f32,
        typography: &crate::settings::EditorTypography,
    ) -> Arc<TableLayout> {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        for l_idx in block.first_line..=block.last_line {
            if let Some(l) = get_line(l_idx) {
                l.hash(&mut hasher);
            }
        }
        if let Some(mw) = manual_widths {
            for &w in mw {
                w.to_bits().hash(&mut hasher);
            }
        }
        // The wrap width and the cell width decide how the cells wrap, so a
        // resize of the pane or a font change must not reuse an old layout.
        font_family.hash(&mut hasher);
        char_width.to_bits().hash(&mut hasher);
        room_px.to_bits().hash(&mut hasher);
        typography.table_font_size.to_bits().hash(&mut hasher);
        typography.table_line_height.to_bits().hash(&mut hasher);
        let content_hash = hasher.finish();

        if let Ok(layouts) = table_layouts.try_borrow() {
            if let Some((h, layout)) = layouts.get(&block.first_line) {
                if *h == content_hash {
                    return layout.clone();
                }
            }
        }

        let layout = Arc::new(compute_table_layout(
            text_system,
            get_line,
            block,
            font_family,
            manual_widths,
            char_width,
            room_px,
            typography.table_font_size,
            typography.table_line_height,
        ));
        if let Ok(mut layouts) = table_layouts.try_borrow_mut() {
            layouts.insert(block.first_line, (content_hash, layout.clone()));
        }
        layout
    }

    /// Cached `shape_row` for ordinary (non-table) editor rows.
    ///
    /// The hash covers every input that changes the shaped result: the line
    /// text, its classification (drives the painted text and the font size),
    /// the row's char range, the active-line flag (block prefixes are painted
    /// only on the active line), the inline reveal (per-element markup), the
    /// font family and the cell width. A change to heading sizes invalidates
    /// via `clear_row_shape_cache`, called from the settings subscription.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn get_or_shape_row(
        row_cache: &std::cell::RefCell<HashMap<u64, Arc<RowShapedLayout>>>,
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
    ) -> Arc<RowShapedLayout> {
        Self::get_or_shape_row_with_spans(
            row_cache,
            text_system,
            line,
            classified,
            v,
            is_active_line,
            reveal,
            typography,
            font_family,
            cell_w,
            scale_factor,
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn get_or_shape_row_with_spans(
        row_cache: &std::cell::RefCell<HashMap<u64, Arc<RowShapedLayout>>>,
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
        preparsed_spans: Option<(&[crate::markdown::SyntaxSpan], usize)>,
    ) -> Arc<RowShapedLayout> {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        line.hash(&mut hasher);
        std::mem::discriminant(&LineKindTag::of(classified)).hash(&mut hasher);
        v.line_idx.hash(&mut hasher);
        v.sub_idx.hash(&mut hasher);
        v.char_start.hash(&mut hasher);
        v.char_end.hash(&mut hasher);
        is_active_line.hash(&mut hasher);
        reveal.hash(&mut hasher);
        font_family.hash(&mut hasher);
        cell_w.to_bits().hash(&mut hasher);
        scale_factor.to_bits().hash(&mut hasher);
        typography.base_font_size.to_bits().hash(&mut hasher);
        typography.code_font_size.to_bits().hash(&mut hasher);
        typography.code_row_height.to_bits().hash(&mut hasher);
        headings_cache_key(&typography.headings).hash(&mut hasher);
        let key = hasher.finish();

        if let Ok(cache) = row_cache.try_borrow() {
            if let Some(layout) = cache.get(&key) {
                crate::perf::PERF
                    .shape_cache_hits
                    .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                return layout.clone();
            }
        }

        let layout = Arc::new(super::row_shape::shape_row_with_spans(text_system, line, classified, v, is_active_line, reveal, typography, font_family, cell_w, scale_factor, preparsed_spans));
        if let Ok(mut cache) = row_cache.try_borrow_mut() {
            // Bounded the same way a frame is: the visible row set. A large
            // vault scroll leaves stale entries behind; drop the whole cache
            // when it grows past a few frames' worth of rows.
            if cache.len() >= 4096 {
                cache.clear();
            }
            cache.insert(key, layout.clone());
        }
        layout
    }

    /// Cached counterpart of [`shape_table_row`]: table rows used to be
    /// re-shaped on every frame even while scrolling through an unchanged
    /// grid. The key covers every input `shape_table_row` reads, including
    /// column geometry and budgets from the table layout.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn get_or_shape_table_row(
        row_cache: &std::cell::RefCell<HashMap<u64, Arc<RowShapedLayout>>>,
        text_system: &gpui::WindowTextSystem,
        line: &str,
        block: &crate::table::TableBlock,
        line_idx: usize,
        cursor_col: Option<usize>,
        table_layout: &super::table_layout::TableLayout,
        headings: &crate::settings::HeadingsSettings,
        font_family: &SharedString,
        cell_w: f32,
    ) -> Arc<RowShapedLayout> {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        line.hash(&mut hasher);
        block.first_line.hash(&mut hasher);
        block.last_line.hash(&mut hasher);
        line_idx.hash(&mut hasher);
        cursor_col.hash(&mut hasher);
        font_family.hash(&mut hasher);
        cell_w.to_bits().hash(&mut hasher);
        headings_cache_key(headings).hash(&mut hasher);
        table_layout.total_width.to_bits().hash(&mut hasher);
        table_layout.font_size.to_bits().hash(&mut hasher);
        table_layout.line_h.to_bits().hash(&mut hasher);
        for w in &table_layout.col_widths {
            w.to_bits().hash(&mut hasher);
        }
        for &c in &table_layout.col_chars {
            c.hash(&mut hasher);
        }
        for &a in &table_layout.aligns {
            std::mem::discriminant(&a).hash(&mut hasher);
        }
        let key = hasher.finish();

        if let Ok(cache) = row_cache.try_borrow() {
            if let Some(layout) = cache.get(&key) {
                crate::perf::PERF
                    .shape_cache_hits
                    .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                return layout.clone();
            }
        }

        let layout = Arc::new(shape_table_row(
            text_system,
            line,
            block,
            line_idx,
            cursor_col,
            table_layout,
            headings,
            font_family,
            cell_w,
        ));
        if let Ok(mut cache) = row_cache.try_borrow_mut() {
            if cache.len() >= 4096 {
                cache.clear();
            }
            cache.insert(key, layout.clone());
        }
        layout
    }

    /// Figure numbers for every captioned image in the document. Rebuilt only
    /// when the text or an `.edit.json` changes; only called when a captioned
    /// image is actually on screen.
    ///
    /// Small notes scan synchronously. A huge note walks its lines on a
    /// background thread: scanning a 1 GB file on the render thread froze the
    /// UI for seconds the first time a numbered caption scrolled into view.
    pub(super) fn caption_numbers_for(
        &self,
        doc: &crate::document_buffer::DocumentBuffer,
    ) -> std::sync::Arc<std::collections::HashMap<usize, u32>> {
        const ASYNC_LINES: usize = 20_000;

        let generation = crate::images::edit_generation();
        let stale = {
            let cache = self.caption_numbers_cache.borrow();
            if let Some((doc_id, version, cached_generation, numbers)) = cache.as_ref() {
                if *doc_id == doc.id && *version == doc.version && *cached_generation == generation {
                    return std::sync::Arc::clone(numbers);
                }
                if *doc_id == doc.id {
                    Some(std::sync::Arc::clone(numbers))
                } else {
                    None
                }
            } else {
                None
            }
        };

        let mut finished = None;
        let mut scan_running = false;
        {
            let pending = self.caption_numbers_pending.borrow();
            if let Some((doc_id, version, pending_generation, rx)) = pending.as_ref() {
                if *doc_id == doc.id && *version == doc.version && *pending_generation == generation {
                    match rx.try_recv() {
                        Ok(numbers) => finished = Some(numbers),
                        Err(std::sync::mpsc::TryRecvError::Empty) => scan_running = true,
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => {}
                    }
                } else if *doc_id == doc.id {
                    // A scan for an older revision/version is still useful as a
                    // guard against spawning a new thread on every keystroke;
                    // let it finish and install before rescanning.
                    scan_running = true;
                }
            }
        }
        if let Some(numbers) = finished {
            *self.caption_numbers_cache.borrow_mut() = Some((
                doc.id,
                doc.version,
                generation,
                std::sync::Arc::clone(&numbers),
            ));
            *self.caption_numbers_pending.borrow_mut() = None;
            return numbers;
        }
        if scan_running {
            return stale.unwrap_or_else(|| std::sync::Arc::new(std::collections::HashMap::new()));
        }

        let root = crate::images::vault_root();
        let folder = crate::images::folder();
        if doc.line_index.lines() > ASYNC_LINES {
            let (tx, rx) = std::sync::mpsc::channel();
            let rope = doc.rope.clone();
            let note_path = doc.path.clone();
            let job_root = root.clone();
            let job_folder = folder.clone();
            let _ = crate::dictation::threads::background("caption-numbers", move || {
                let numbers = scan_caption_numbers(
                    &rope,
                    &note_path,
                    job_root.as_deref(),
                    &job_folder,
                );
                let _ = tx.send(std::sync::Arc::new(numbers));
            });
            *self.caption_numbers_pending.borrow_mut() =
                Some((doc.id, doc.version, generation, rx));
            return stale.unwrap_or_else(|| std::sync::Arc::new(std::collections::HashMap::new()));
        }

        let numbers = std::sync::Arc::new(scan_caption_numbers(
            &doc.rope,
            &doc.path,
            root.as_deref(),
            &folder,
        ));
        *self.caption_numbers_pending.borrow_mut() = None;
        *self.caption_numbers_cache.borrow_mut() = Some((
            doc.id,
            doc.version,
            generation,
            std::sync::Arc::clone(&numbers),
        ));
        numbers
    }

    pub(crate) fn select_image_line(&mut self, line: usize) {
        // Selecting a picture is an object selection: a leftover text
        // selection or anchor would keep a highlight and a caret around while
        // the picture owns the focus of attention.
        if let Some(view) = self.state.active_view_mut() {
            view.selection_anchor = None;
        }
        self.is_mouse_selecting = false;
        self.mouse_down_pos = None;
        self.selected_image_line = Some(line);
        self.selected_image_doc = self.state.active_doc_id();
    }

    pub(crate) fn clear_image_selection(&mut self) {
        self.selected_image_line = None;
        self.selected_image_doc = None;
    }

    pub(crate) fn attachment_clipboard_metadata(
        &self,
        text: &str,
        cut: bool,
    ) -> Option<serde_json::Value> {
        let trimmed = text.trim();
        if trimmed.lines().count() != 1 {
            return None;
        }
        let reference = crate::images::parse_image_reference(trimmed)?;
        if !reference.wiki {
            return None;
        }
        let doc = self.state.active_document()?;
        let root = crate::images::vault_root();
        crate::images::resolve_attachment(
            root.as_deref(),
            &doc.path,
            &self.config.files.folder,
            &reference.target,
        )?;
        Some(serde_json::json!({
            "vibecodiumAttachment": {
                "name": reference.target,
                "note": doc.path.to_string_lossy(),
                "cut": cut
            }
        }))
    }

    /// Line of the image block under a window-space Y, if any. Used by the
    /// context menu, which must not move the caret just to find its target.
    pub(crate) fn image_line_at_window_pos(&self, y: f32) -> Option<usize> {
        let view = self.state.active_view()?;
        if view.window.is_empty() {
            return None;
        }
        let rel_y = f64::from(y) - f64::from(self.editor_rows_top_y())
            + self.current_scroll_top_f64();
        if rel_y < 0.0 {
            return None;
        }
        let v_idx = view.local_v_idx_at_doc_y(rel_y);
        let v = view.window.visual_rows.get(v_idx)?;
        let text = view.window.lines.get(v.line_idx)?;
        crate::images::parse_image_reference(text)?;
        Some(v.line_idx)
    }

    /// Horizontal scrollbar painted directly under the `+` add-row strip of a
    /// wide table (`total_width > track_w`). Reuses the editor's horizontal
    /// thumb sizing and visual style so table and editor scrollbars match.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn render_table_h_scrollbar(
        &self,
        lid_tag: u64,
        tbl_first_line: usize,
        track_top: f32,
        track_left_x: f32,
        track_w: f32,
        scroll_x: f32,
        max_scroll_x: f32,
        wide_scrollbar: bool,
        is_leaf_active: bool,
        theme: &Theme,
        cx: &Context<Self>,
    ) -> gpui::AnyElement {
        let track_h = if wide_scrollbar { 14.0 } else { 12.0 };
        let thumb_w = Self::editor_h_thumb_w(track_w, max_scroll_x);
        let thumb_left = (scroll_x / max_scroll_x).clamp(0.0, 1.0) * (track_w - thumb_w);
        let is_dragging = is_leaf_active
            && self
                .table_h_scrollbar_drag
                .as_ref()
                .is_some_and(|d| d.table_first_line == tbl_first_line);
        let thumb_h = if wide_scrollbar {
            track_h
        } else if is_dragging {
            8.0
        } else {
            6.0
        };
        let thumb_top = (track_h - thumb_h) / 2.0;
        let thumb_bg = if wide_scrollbar {
            theme.border
        } else if is_dragging {
            theme.accent
        } else {
            theme.border
        };
        let is_resizing_other = self.is_resizing_sidebar
            || self.is_resizing_right_sidebar
            || self.split_drag_state.is_some()
            || self.table_col_resize_drag.is_some();

        let mut track = div()
            .id(gpui::ElementId::Name(
                format!("table-h-scroll-track-{}-{}", lid_tag, tbl_first_line).into(),
            ))
            .absolute()
            .left_0()
            .top(px(track_top))
            .w(px(track_w))
            .h(px(track_h))
            .overflow_hidden()
            .cursor_pointer()
            .when(!wide_scrollbar && !is_resizing_other, |d| {
                d.hover(|h| h.bg(rgba(0x00000015)))
            })
            .when(wide_scrollbar, |d| d.bg(theme.bg_sidebar));

        if is_leaf_active {
            track = track.on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    if this.is_resizing_any() {
                        return;
                    }
                    cx.stop_propagation();
                    let click_x: f32 = event.position.x.into();
                    let rel_x = click_x - track_left_x;
                    let scrollable = (track_w - thumb_w).max(1.0);
                    let target = (rel_x - thumb_w / 2.0).clamp(0.0, scrollable);
                    let next_x = ((target / scrollable) * max_scroll_x).clamp(0.0, max_scroll_x);
                    if let Some(view) = this.state.active_view_mut() {
                        view.set_table_scroll_x(tbl_first_line, next_x);
                    }
                    this.table_h_scrollbar_drag = Some(TableHScrollbarDrag {
                        table_first_line: tbl_first_line,
                        start_x: click_x,
                        start_scroll_x: next_x,
                        track_w,
                        max_scroll_x,
                    });
                    cx.notify();
                }),
            );
        }

        let hover_bg = theme.text_secondary;
        let mut thumb = div()
            .id(gpui::ElementId::Name(
                format!("table-h-scroll-thumb-{}-{}", lid_tag, tbl_first_line).into(),
            ))
            .absolute()
            .top(px(thumb_top))
            .left(px(thumb_left))
            .w(px(thumb_w))
            .h(px(thumb_h))
            .when(wide_scrollbar, |d| d.rounded_none())
            .when(!wide_scrollbar, |d| d.rounded_full())
            .bg(thumb_bg)
            .when(!wide_scrollbar && !is_resizing_other, |d| {
                d.hover(move |h| h.bg(hover_bg).h(px(8.0)).top(px((track_h - 8.0) / 2.0)))
            })
            .cursor_pointer();

        if is_leaf_active {
            thumb = thumb.on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    if this.is_resizing_any() {
                        return;
                    }
                    cx.stop_propagation();
                    this.table_h_scrollbar_drag = Some(TableHScrollbarDrag {
                        table_first_line: tbl_first_line,
                        start_x: event.position.x.into(),
                        start_scroll_x: scroll_x,
                        track_w,
                        max_scroll_x,
                    });
                    cx.notify();
                }),
            );
        }

        track.child(thumb).into_any_element()
    }
}


/// Walks the rope once for numbered captions.
///
/// Byte-level chunk streaming: a `chars()`/`lines()` walk over 34M lines is
/// several seconds in a debug build; scanning raw bytes and only materialising
/// lines whose first non-space characters are `![[` is an order of magnitude
/// cheaper and runs off the UI thread for huge notes.
fn scan_caption_numbers(
    rope: &crop::Rope,
    note_path: &std::path::Path,
    root: Option<&std::path::Path>,
    folder: &str,
) -> std::collections::HashMap<usize, u32> {
    let mut numbers = std::collections::HashMap::new();
    let mut current = 0u32;
    let mut line_idx = 0usize;
    let mut leading = true;
    let mut matched = 0u8;
    let mut rejected = false;
    let mut candidate = false;
    let mut line_bytes: Vec<u8> = Vec::new();

    let finish_line = |line_idx: usize, text: &str, current: &mut u32,
                           numbers: &mut std::collections::HashMap<usize, u32>| {
        let Some(reference) = crate::images::parse_image_reference(text) else {
            return;
        };
        let Some(path) = crate::images::resolve_attachment(
            root,
            note_path,
            folder,
            &reference.target,
        ) else {
            return;
        };
        let edit = crate::images::load_edit(&path);
        let Some(caption) = edit.caption else {
            return;
        };
        if caption.text.trim().is_empty() || !caption.numbered {
            return;
        }
        *current += 1;
        numbers.insert(line_idx, *current);
    };

    for chunk in rope.chunks() {
        for &b in chunk.as_bytes() {
            if b == b'\n' {
                if candidate {
                    let text = std::str::from_utf8(&line_bytes).unwrap_or("");
                    finish_line(line_idx, text, &mut current, &mut numbers);
                }
                line_idx += 1;
                leading = true;
                matched = 0;
                rejected = false;
                candidate = false;
                line_bytes.clear();
                continue;
            }
            if rejected {
                continue;
            }
            if candidate {
                line_bytes.push(b);
                continue;
            }
            if leading {
                if matches!(b, b' ' | b'\t' | b'\r' | 0x0b | 0x0c) {
                    continue;
                }
                leading = false;
            }
            match (matched, b) {
                (0, b'!') => matched = 1,
                (0, _) => rejected = true,
                (1, b'[') => matched = 2,
                (1, _) => rejected = true,
                (2, b'[') => {
                    candidate = true;
                    line_bytes.clear();
                    line_bytes.extend_from_slice(b"![[");
                }
                _ => rejected = true,
            }
        }
    }
    if candidate {
        let text = std::str::from_utf8(&line_bytes).unwrap_or("");
        finish_line(line_idx, text, &mut current, &mut numbers);
    }
    numbers
}


#[cfg(test)]
mod caption_scan_tests {
    use super::scan_caption_numbers;

    #[test]
    fn caption_scan_finds_only_numbered_wiki_images_with_streaming_lines() {
        let dir = std::env::temp_dir().join(format!("aquilum_caption_scan_{}", uuid::Uuid::new_v4()));
        let attachments = dir.join("attachments");
        std::fs::create_dir_all(&attachments).unwrap();
        std::fs::write(attachments.join("pic.png"), b"").unwrap();
        std::fs::write(
            attachments.join("pic.png.edit.json"),
            r#"{"version":1,"caption":{"text":"Fig","numbered":true}}"#,
        )
        .unwrap();
        let note = dir.join("note.md");
        let text = "intro\n  ![[pic.png|300]]\n![[missing.png]]\nplain ![[pic.png]]\n![[pic.png|300x200]]\n";
        let rope = crop::Rope::from(text);
        let numbers = scan_caption_numbers(&rope, &note, None, "attachments");
        assert_eq!(numbers.get(&1), Some(&1));
        assert_eq!(numbers.get(&4), Some(&2));
        assert_eq!(numbers.len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
