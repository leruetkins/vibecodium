use super::*;

impl AppView {
    pub(crate) fn open_folder_dialog(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let entity = cx.weak_entity();
        let mut async_cx = cx.to_async();
        let mut dialog = rfd::AsyncFileDialog::new();
        if let Some(ref root) = self.state.workspace_path {
            dialog = dialog.set_directory(root);
        }
        cx.foreground_executor().spawn(async move {
            if let Some(folder_handle) = dialog.pick_folder().await {
                let folder = folder_handle.path().to_path_buf();
                let _ = entity.update(&mut async_cx, |this, cx| {
                    this.unload_all_plugins();
                    this.selected_sidebar_folder = None;
                    this.save_graph_panels();
                    this.state.open_workspace(folder);
                    this.reset_graph_views();
                    this.reset_folder_hierarchy_views(cx);
                    this.load_installed_plugins_for_vault();
                    // Keep a graph/plugin tab as-is; only fill a blank tab.
                    if this.state.active_tab_is_empty() {
                        if let Some(first_file) = AppState::first_file_in_tree(&this.state.file_tree) {
                            this.state.open_note(first_file);
                        }
                    }
                    this.need_scroll_sidebar_to_active.set(true);
                    cx.notify();
                });
            }
        }).detach();
    }

    /// Opens the native folder picker asynchronously without blocking the GPUI update loop.
    pub(crate) fn open_folder_dialog_deferred(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_folder_dialog(window, cx);
    }

    /// Asynchronously exports the active note (or note at target_path) to PDF using Typst.
    pub(crate) fn export_note_to_pdf(&mut self, target_path: Option<PathBuf>, cx: &mut Context<Self>) {
        let (title, content, initial_dir, note_path) = if let Some(ref path) = target_path {
            let title = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "Note".to_string());
            let content = if let Some(doc) = self.state.active_document().filter(|d| &d.path == path) {
                doc.content().to_string()
            } else if let Some(id) = self.state.find_document_by_path(path) {
                self.state.documents.get(&id).map(|d| d.content().to_string()).unwrap_or_else(|| {
                    std::fs::read_to_string(path).unwrap_or_default()
                })
            } else {
                std::fs::read_to_string(path).unwrap_or_default()
            };
            let dir = path.parent().map(|p| p.to_path_buf());
            (title, content, dir, Some(path.clone()))
        } else if let Some(doc) = self.state.active_document() {
            let title = doc.path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "Note".to_string());
            let content = doc.content().to_string();
            let dir = doc.path.parent().map(|p| p.to_path_buf());
            (title, content, dir, Some(doc.path.clone()))
        } else {
            eprintln!("[PDF Export] ERROR: No active document or target path found to export.");
            return;
        };

        println!("[PDF Export] Starting export for note '{}' (content length: {} bytes)", title, content.len());

        let entity = cx.weak_entity();
        let mut async_cx = cx.to_async();
        let mut dialog = rfd::AsyncFileDialog::new()
            .add_filter("PDF Document (*.pdf)", &["pdf"])
            .set_file_name(&format!("{}.pdf", title));
        if let Some(ref dir) = initial_dir {
            dialog = dialog.set_directory(dir);
        } else if let Some(ref ws) = self.state.workspace_path {
            dialog = dialog.set_directory(ws);
        }

        let headings_config = self.config.editor.headings.clone();
        let vault_root = self.state.workspace_path.clone();
        let folder = self.config.files.folder.clone();
        let caption_template = self.config.images.caption_template.clone();
        let default_radius = self.config.images.corner_radius as f32;
        let bg = cx.background_executor().clone();
        cx.foreground_executor().spawn(async move {
            println!("[PDF Export] Native file save dialog opened...");
            let file_handle_opt = dialog.save_file().await;
            if let Some(file_handle) = file_handle_opt {
                let raw_path = file_handle.path().to_path_buf();
                println!("[PDF Export] Dialog returned selection: {:?}", raw_path);

                let mut out_path = raw_path;
                if out_path.is_dir() {
                    let default_filename = format!("{}.pdf", title);
                    out_path = out_path.join(&default_filename);
                    println!("[PDF Export] Selected path is a directory; appended default filename -> {:?}", out_path);
                }
                if out_path.extension().map(|ext| ext.to_string_lossy().to_lowercase() != "pdf").unwrap_or(true) {
                    out_path.set_extension("pdf");
                    println!("[PDF Export] Appended .pdf extension -> {:?}", out_path);
                }

                let title_clone = title.clone();
                let headings_clone = headings_config.clone();
                let images = note_path
                    .as_deref()
                    .map(|path| {
                        crate::pdf_export::build_pdf_images(
                            path,
                            &content,
                            vault_root.as_deref(),
                            &folder,
                            &caption_template,
                            default_radius,
                        )
                    })
                    .unwrap_or_default();
                let pdf_res = bg.spawn(async move {
                    crate::pdf_export::export_markdown_to_pdf_with_images(
                        &title_clone,
                        &content,
                        Some(&headings_clone),
                        images,
                    )
                }).await;

                let _ = entity.update(&mut async_cx, |this, cx| {
                    match pdf_res {
                        Ok(bytes) => {
                            match std::fs::write(&out_path, &bytes) {
                                Ok(()) => {
                                    println!("[PDF Export] SUCCESS: Wrote {} bytes to {:?}", bytes.len(), out_path);
                                    let is_ru = this.config.ui.language.starts_with("ru");
                                    let fname = out_path.file_name().unwrap_or_default().to_string_lossy();
                                    this.state.status_text = if is_ru {
                                        format!("PDF сохранён: {}", fname)
                                    } else {
                                        format!("PDF saved: {}", fname)
                                    };
                                }
                                Err(err) => {
                                    eprintln!("[PDF Export] ERROR: Failed to write PDF to {:?}: {}", out_path, err);
                                }
                            }
                        }
                        Err(err) => {
                            eprintln!("[PDF Export] ERROR: Typst compilation failed: {}", err);
                        }
                    }
                    cx.notify();
                });
            } else {
                println!("[PDF Export] Save cancelled by user (dialog closed without selection).");
            }
        }).detach();
    }

    pub(crate) fn create_new_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.create_new_note_placed(window, cx, false);
    }

    /// Opens today's note: creates it when missing with a time heading on the
    /// first body line, or opens the existing file and appends a new time
    /// section separated by two blank lines at the bottom.
    pub(crate) fn open_daily_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.config.daily_notes.enabled {
            return;
        }
        let now = time::OffsetDateTime::now_local()
            .unwrap_or_else(|_| time::OffsetDateTime::now_utc());
        self.open_or_create_daily_note_at(now, true, window, cx);
    }

    /// Opens or creates the daily note for a specific calendar `date`.
    /// When `date` is today, behaves like [`open_daily_note`]; other dates
    /// open without appending a timestamp entry.
    pub(crate) fn open_or_create_daily_note_for_date(
        &mut self,
        date: time::Date,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let now = time::OffsetDateTime::now_local()
            .unwrap_or_else(|_| time::OffsetDateTime::now_utc());
        let is_today = date == now.date();
        self.open_or_create_daily_note_at(now.replace_date(date), is_today, window, cx);
    }

    /// Opens an existing daily note for today and appends a new timestamp entry
    /// at the bottom, positioning the caret on the following line.
    pub(crate) fn open_existing_daily_note_with_entry(
        &mut self,
        path: PathBuf,
        now: time::OffsetDateTime,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.select_note(path.clone(), true, window, cx);
        let target_doc_id = self.state.find_document_by_path(&path);
        if target_doc_id.is_some() && self.state.active_doc_id() == target_doc_id {
            self.focus_daily_note_at_bottom(true, now, window, cx);
        }
    }

    fn open_or_create_daily_note_at(
        &mut self,
        target_dt: time::OffsetDateTime,
        is_today: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(root) = self.state.workspace_path.clone() else { return };
        let settings = self.config.daily_notes.clone();
        let stem = crate::settings::daily_note_file_stem(&settings.format, target_dt);

        let dir = crate::settings::vault_relative_path(&root, &settings.folder);
        if let Err(error) = std::fs::create_dir_all(&dir) {
            eprintln!("[daily-note] failed to create folder {}: {error}", dir.display());
            return;
        }

        let path = dir.join(format!("{stem}.md"));
        if !path.exists() {
            let template = settings.template.trim();
            let mut content = if template.is_empty() {
                String::new()
            } else {
                let template_path = crate::settings::vault_relative_path(&root, template);
                match std::fs::read_to_string(&template_path) {
                    Ok(text) => {
                        let note_folder = crate::settings::normalize_vault_relative(&settings.folder);
                        crate::settings::expand_template_content(
                            &text,
                            &crate::settings::TemplateContext {
                                title: &stem,
                                folder: &note_folder,
                                now: target_dt,
                                date_format: &self.config.templates.date_format,
                                time_format: &self.config.templates.time_format,
                            },
                        )
                    }
                    Err(error) => {
                        eprintln!(
                            "[daily-note] failed to read template {}: {error}",
                            template_path.display()
                        );
                        String::new()
                    }
                }
            };
            if is_today {
                if content.trim().is_empty() {
                    let heading = crate::settings::format_daily_time_heading(
                        &self.config.templates.time_format,
                        target_dt,
                    );
                    content = format!("{heading}\n");
                } else if !content.ends_with('\n') {
                    content.push('\n');
                }
            }
            if let Err(error) = std::fs::write(&path, content) {
                eprintln!("[daily-note] failed to create {}: {error}", path.display());
                return;
            }
            self.state.apply_folder_hierarchy_on_note_created(&path);
            self.state.reload_file_tree();
            self.sync_calendar_notes_index();
            self.select_note(path, true, window, cx);
            if is_today {
                self.focus_daily_note_at_bottom(false, target_dt, window, cx);
            } else {
                self.sync_calendar_preview();
            }
        } else if is_today {
            self.open_existing_daily_note_with_entry(path, target_dt, window, cx);
        } else {
            self.select_note(path, true, window, cx);
        }
    }

    fn focus_daily_note_at_bottom(
        &mut self,
        append_entry: bool,
        now: time::OffsetDateTime,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.edit_mode = true;
        if let Some(view) = self.state.active_view_mut() {
            view.source_mode = self.source_mode;
        }
        if append_entry {
            let heading = crate::settings::format_daily_time_heading(
                &self.config.templates.time_format,
                now,
            );
            let did_edit = if let Some((view, doc)) = self.state.active_view_and_doc_mut() {
                let (range, new_text, new_cursor) = compute_daily_entry_edit(doc, &heading);
                if doc.slice_to_string(range.clone()) == new_text {
                    view.cursor_offset = doc.len();
                    view.selection_anchor = None;
                    view.block_selection = None;
                    false
                } else {
                    let (_, note_edit, edit_event) =
                        view.replace_range(doc, range, new_text, new_cursor);
                    view.visual_cache_dirty = true;
                    self.state.dispatch_edit_event(&edit_event, &note_edit);
                    true
                }
            } else {
                false
            };
            if did_edit {
                self.properties_state.doc_cache.borrow_mut().take();
                self.schedule_auto_save(cx);
            }
            self.sync_calendar_preview();
        } else if let Some(doc_len) = self.state.active_document().map(|d| d.len()) {
            self.state.active_set_cursor_offset(doc_len);
            self.sync_calendar_preview();
        }

        self.clamp_cursor_past_hidden_frontmatter();
        self.pending_editor_restore = None;
        self.need_center_cursor = false;
        self.refresh_view_after_cursor_move();

        let total_h = self.state.active_view().map(|v| v.total_height()).unwrap_or(0.0);
        let window_h = f32::from(window.viewport_size().height);
        let (_, _, max_scroll, _) = self.editor_scroll_metrics(total_h, window_h);
        if max_scroll > 0.0 {
            self.set_editor_scroll_top_f64(max_scroll);
            if let Some((view, doc)) = self.state.active_view_and_doc_mut() {
                view.viewport.offset = view.line_at_doc_y(doc.line_index.lines(), max_scroll);
            }
        }

        self.scroll_cursor_horizontally_into_view(window.text_system(), window.scale_factor());
        self.need_reveal_cursor = true;
        self.layout_settle_frames.set(SCROLL_SETTLE_FRAMES);
        window.focus(&self.focus_handle);
        self.reset_editor_cursor_blink(cx);
        cx.notify();
    }

    /// Same as [`create_new_note`], but the new tab opens first in the tab
    /// strip (used by the leading new-note button).
    #[allow(dead_code)]
    pub(crate) fn create_new_note_at_front(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.create_new_note_placed(window, cx, true);
    }

    pub(super) fn create_new_note_placed(&mut self, window: &mut Window, cx: &mut Context<Self>, at_front: bool) {
        self.commit_title_rename_internal();
        self.flush_active_note_now(cx);
        let current_scroll = self.current_scroll_top_f64();
        self.state.snapshot_active_note_settings(current_scroll, self.edit_mode, self.word_wrap, self.source_mode);
        let created = if at_front {
            self.state.create_new_note_at_front()
        } else {
            self.state.create_new_note()
        };
        if let Some(_) = created {
            self.state.active_empty_tab = None;
            self.edit_mode = true;
            self.word_wrap = true;
            self.set_editor_scroll_top(0.0);
            self.need_scroll_sidebar_to_active.set(true);
            window.focus(&self.focus_handle);
            self.reset_editor_cursor_blink(cx);
            cx.notify();
        }
    }

    /// Activates the tab strip tab for `path` (shared by the tab body and the
    /// invisible gap extenders around it, so every pixel opens a tab).
    #[allow(dead_code)]
    pub(crate) fn select_tab_path(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if self.state.active_document().map(|d| &d.path != &path).unwrap_or(true) {
            self.select_note(path, true, window, cx);
        } else {
            self.need_scroll_sidebar_to_active.set(true);
            self.state.reveal_path_in_tree(&path);
            cx.notify();
        }
    }

    pub(crate) fn select_note(&mut self, path: PathBuf, center_in_sidebar: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.select_note_in(path, center_in_sidebar, false, window, cx);
    }

    /// Same as [`select_note`], but the note is duplicated into a fresh tab even
    /// when it is already shown in the active leaf ("Open in new tab").
    pub(crate) fn select_note_in_new_tab(&mut self, path: PathBuf, center_in_sidebar: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.select_note_in(path, center_in_sidebar, true, window, cx);
    }

    fn select_note_in(&mut self, path: PathBuf, center_in_sidebar: bool, new_tab: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.selected_sidebar_folder = None;
        self.selected_bookmark_item = None;
        // A match list belongs to the note it was scanned from.
        if self.find_bar.is_open {
            self.close_find_bar(window, cx);
        }
        // Empty-tab sentinels carry no file: activate the New Tab page instead.
        if crate::state::is_empty_tab_path(&path) {
            self.select_empty_tab(path, center_in_sidebar, window, cx);
            return;
        }
        // Re-selecting the already-active note from Explorer or Recent Files
        // must not reset scroll, drop its measured properties height, or jump.
        if !new_tab
            && self
                .state
                .active_document()
                .is_some_and(|d| d.path == path)
        {
            self.active_center_leaf = None;
            self.state.reveal_path_in_tree(&path);
            if center_in_sidebar {
                self.need_scroll_sidebar_to_active.set(true);
            }
            window.focus(&self.focus_handle);
            self.reset_editor_cursor_blink(cx);
            cx.notify();
            return;
        }
        self.commit_title_rename_internal();
        self.flush_active_note_now(cx);
        let current_scroll = self.current_scroll_top_f64();
        self.state.snapshot_active_note_settings(current_scroll, self.edit_mode, self.word_wrap, self.source_mode);
        let sidebar_offset_y: f32 = self.sidebar_scroll_handle.offset().y.into();
        self.state.session.sidebar_scroll_top = sidebar_offset_y;
        if new_tab {
            self.state.open_note_in_new_tab(path.clone());
        } else {
            self.state.open_note(path.clone());
        }
        self.save_recent_files();
        self.active_center_leaf = None;
        let rel_str = if let Some(ref vault) = self.state.vault {
            path.strip_prefix(&vault.root)
                .ok()
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .unwrap_or_else(|| path.to_string_lossy().replace('\\', "/"))
        } else {
            path.to_string_lossy().replace('\\', "/")
        };
        self.state.plugin_host.broadcast_event(&crate::plugins::api::HostEvent::FileOpen {
            path: Some(rel_str),
        });
        self.apply_note_settings_for_path(&path);
        if center_in_sidebar {
            self.need_scroll_sidebar_to_active.set(true);
        }
        window.focus(&self.focus_handle);
        self.reset_editor_cursor_blink(cx);
        cx.notify();
    }

    /// Selects a folder in the sidebar file tree, expanding its parent folders and,
    /// when `center_in_sidebar` is set, scrolling the list to it.
    pub(crate) fn select_sidebar_folder(
        &mut self,
        path: PathBuf,
        center_in_sidebar: bool,
        cx: &mut Context<Self>,
    ) {
        self.sidebar_mode = crate::views::sidebar::SidebarMode::Files;
        self.sidebar_collapsed = false;
        self.selected_sidebar_folder = Some(path.clone());
        if let Some(ref ws) = self.state.workspace_path {
            if &path == ws {
                self.sidebar_scroll_handle.set_offset(gpui::Point::default());
                self.state.session.sidebar_scroll_top = 0.0;
            } else {
                self.state.reveal_path_in_tree(&path);
                self.state.expanded_folders.insert(path);
                self.state.save_session_state();
                if center_in_sidebar {
                    self.need_scroll_sidebar_to_active.set(true);
                }
            }
        }
        cx.notify();
    }

    /// Recursively collects all folder paths from a slice of FileNodes.
    pub(crate) fn collect_all_folder_paths(nodes: &[crate::state::FileNode], out: &mut Vec<PathBuf>) {
        for node in nodes {
            if let crate::state::FileNode::Folder { path, children, .. } = node {
                out.push(path.clone());
                Self::collect_all_folder_paths(children, out);
            }
        }
    }

    /// Creates a new folder in the currently selected directory (or active document parent / workspace root).
    pub(crate) fn create_new_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ws) = self.state.workspace_path.clone() else { return; };
        let target_dir = if let Some(ref sel) = self.selected_sidebar_folder {
            if sel.is_dir() {
                sel.clone()
            } else {
                sel.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| ws.clone())
            }
        } else if let Some(doc) = self.state.active_document() {
            doc.path.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| ws.clone())
        } else {
            ws.clone()
        };

        let target_dir = if target_dir.starts_with(&ws) && target_dir.is_dir() {
            target_dir
        } else {
            ws.clone()
        };

        if let Ok(new_folder) = crate::views::sidebar::folder_actions::create_folder_in_folder(&target_dir) {
            self.state.reveal_path_in_tree(&new_folder);
            self.state.expanded_folders.insert(target_dir);
            self.state.expanded_folders.insert(new_folder.clone());
            self.state.reload_file_tree();
            // Creating a folder starts an inline rename; keep the explorer at its
            // current scroll position instead of centering the new row.
            self.select_sidebar_folder(new_folder.clone(), false, cx);
            self.start_sidebar_tree_rename(new_folder, true, window, cx);
        }
    }

    /// Toggles expanding all folders vs collapsing all folders in the sidebar file tree.
    pub(crate) fn toggle_expand_all_folders(&mut self, cx: &mut Context<Self>) {
        if self.state.expanded_folders.is_empty() {
            let mut all = Vec::new();
            Self::collect_all_folder_paths(&self.state.file_tree, &mut all);
            for p in all {
                self.state.expanded_folders.insert(p);
            }
        } else {
            self.state.expanded_folders.clear();
        }
        self.state.save_session_state();
        cx.notify();
    }
}

/// Computes `(byte_range, replacement, new_cursor)` to append a new time
/// heading at the bottom of an existing daily note.
///
/// When the last `## ` heading in the body already matches `heading`, no
/// duplicate heading is inserted — a single trailing newline is ensured so
/// the caret moves onto a fresh line below the existing text. Otherwise,
/// trailing empty lines are normalized to two blank lines before `heading`,
/// with a trailing newline so the caret lands right below `heading`. When the
/// body (after optional frontmatter) is empty, `heading` is placed on its
/// first line without extra leading blank lines.
pub(crate) fn compute_daily_entry_edit(
    doc: &crate::document_buffer::DocumentBuffer,
    heading: &str,
) -> (std::ops::Range<usize>, String, usize) {
    let doc_len = doc.len();
    let total_lines = doc.line_index.lines();
    let fm_end = crate::markdown::frontmatter_end_line_from_doc(doc);
    let body_start_line = fm_end.map(|end| end + 1).unwrap_or(0);

    let last_non_empty_line = (body_start_line..total_lines)
        .rev()
        .find(|&line| !doc.line_text(line).trim().is_empty());

    let last_h2_matches = (body_start_line..total_lines)
        .rev()
        .find_map(|line| {
            let text = doc.line_text(line);
            let trimmed = text.trim();
            trimmed.starts_with("## ").then(|| trimmed == heading)
        })
        .unwrap_or(false);

    let (replace_start, new_text) = match last_non_empty_line {
        Some(last_line) => {
            let line_start = doc.line_start_byte(last_line);
            let line_str = doc.line_text(last_line);
            let replace_start = line_start + line_str.trim_end_matches('\r').len();
            if last_h2_matches {
                (replace_start, "\n".to_string())
            } else {
                (replace_start, format!("\n\n\n{heading}\n"))
            }
        }
        None => match fm_end {
            Some(end_line) if end_line + 1 < total_lines => {
                (doc.line_start_byte(end_line + 1), format!("{heading}\n"))
            }
            Some(_) => (doc_len, format!("\n{heading}\n")),
            None => (0, format!("{heading}\n")),
        },
    };
    let new_cursor = replace_start + new_text.len();
    (replace_start..doc_len, new_text, new_cursor)
}

#[cfg(test)]
mod tests {
    use super::compute_daily_entry_edit;
    use crate::document_buffer::DocumentBuffer;
    use crate::workspace::session_core::DocumentId;
    use std::path::PathBuf;

    fn apply_entry(initial: &str, heading: &str) -> (String, usize, bool) {
        let mut doc = DocumentBuffer::new(
            DocumentId(uuid::Uuid::nil()),
            PathBuf::from("today.md"),
            "today".to_string(),
            initial.to_string(),
            1,
        );
        let (range, repl, cursor) = compute_daily_entry_edit(&doc, heading);
        let changed = doc.slice_to_string(range.clone()) != repl;
        if changed {
            let removed = doc.slice_to_string(range.clone());
            doc.record_change(range.start, removed, repl, 0, cursor, None);
        }
        assert_eq!(cursor, doc.len());
        (doc.content(), cursor, changed)
    }

    #[test]
    fn appends_two_blank_lines_after_non_empty_body() {
        let (out, cursor, changed) = apply_entry("## 09:00\nПервая запись", "## 14:30");
        assert!(changed);
        assert_eq!(out, "## 09:00\nПервая запись\n\n\n## 14:30\n");
        assert_eq!(cursor, out.len());
    }

    #[test]
    fn normalizes_existing_trailing_newlines_and_crlf() {
        let (out_one_nl, _, _) = apply_entry("## 09:00\nЗаметка\n", "## 14:30");
        assert_eq!(out_one_nl, "## 09:00\nЗаметка\n\n\n## 14:30\n");

        let (out_many_nl, _, _) = apply_entry("## 09:00\nЗаметка\n\n\n\n", "## 14:30");
        assert_eq!(out_many_nl, "## 09:00\nЗаметка\n\n\n## 14:30\n");

        let (out_crlf, _, _) = apply_entry("## 09:00\r\nЗаметка\r\n", "## 14:30");
        assert_eq!(out_crlf, "## 09:00\r\nЗаметка\n\n\n## 14:30\n");
    }

    #[test]
    fn skips_duplicate_heading_when_last_time_matches() {
        let (out_no_nl, cursor, changed) = apply_entry("## 09:00\nПервая запись", "## 09:00");
        assert!(changed);
        assert_eq!(out_no_nl, "## 09:00\nПервая запись\n");
        assert_eq!(cursor, out_no_nl.len());

        let (out_with_nl, _, changed_nl) = apply_entry("## 09:00\n", "## 09:00");
        assert!(!changed_nl);
        assert_eq!(out_with_nl, "## 09:00\n");

        let (out_subh, _, changed_subh) =
            apply_entry("## 09:00\n### Детали\nТекст", "## 09:00");
        assert!(changed_subh);
        assert_eq!(out_subh, "## 09:00\n### Детали\nТекст\n");

        let (out_other_h2, _, _) = apply_entry("## 09:00\n## Итоги\nТекст", "## 09:00");
        assert_eq!(out_other_h2, "## 09:00\n## Итоги\nТекст\n\n\n## 09:00\n");
    }

    #[test]
    fn inserts_on_first_body_line_when_body_is_empty() {
        let (out_empty, _, _) = apply_entry("", "## 09:00");
        assert_eq!(out_empty, "## 09:00\n");

        let (out_fm_nl, _, _) = apply_entry("---\ntags: [a]\n---\n\n", "## 09:00");
        assert_eq!(out_fm_nl, "---\ntags: [a]\n---\n## 09:00\n");

        let (out_fm_no_nl, _, _) = apply_entry("---\ntags: [a]\n---", "## 09:00");
        assert_eq!(out_fm_no_nl, "---\ntags: [a]\n---\n## 09:00\n");
    }
}
