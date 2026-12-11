use super::*;
use crate::icons::{ICON_FILE_TEXT, ICON_FOLDER};
use crate::views::tab_list::{TabEntry, TabListEvent, TabListPopup, ROW_HEIGHT};
use std::ops::Range;

pub(crate) const LINK_PICKER_WIDTH: f32 = 340.0;
pub(crate) const LINK_PICKER_MAX_ROWS: usize = 10;
pub(crate) const LINK_PICKER_MARGIN: f32 = 8.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LinkKind {
    Markdown,
    Wiki,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LinkTargetSpan {
    pub kind: LinkKind,
    pub replace_range: Range<usize>,
    pub needs_closing: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum LinkPickerItem {
    FolderFilter { folder_rel: String },
    File { rel_path: String },
}

pub struct LinkPickerState {
    pub(crate) popup: Entity<TabListPopup>,
    pub(crate) _subscription: Subscription,
    pub(crate) span: LinkTargetSpan,
    pub(crate) anchor_pos: (f32, f32),
    pub(crate) current_folder: String,
    pub(crate) items: Vec<LinkPickerItem>,
}

/// Checks whether a byte offset inside `line` is escaped by an odd run of backslashes.
fn is_escaped(bytes: &[u8], idx: usize) -> bool {
    let mut backslashes = 0usize;
    let mut i = idx;
    while i > 0 && bytes[i - 1] == b'\\' {
        backslashes += 1;
        i -= 1;
    }
    backslashes % 2 == 1
}

/// Checks whether `col_byte` sits inside a link construct on `line` and returns the
/// document byte range representing its editable target path.
pub(crate) fn detect_link_target_at(
    line: &str,
    line_start_byte: usize,
    col_byte: usize,
) -> Option<LinkTargetSpan> {
    let bytes = line.as_bytes();
    let mut col = col_byte.min(bytes.len());
    while col > 0 && !line.is_char_boundary(col) {
        col -= 1;
    }

    // 1. Scan closed wikilinks `[[target]]` or `[[target|alias]]` and markdown links `[label](target)`.
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'[' && !is_escaped(bytes, i) && (i == 0 || bytes[i - 1] != b'!') {
            // Wikilink `[[ ... ]]`
            if i + 1 < bytes.len() && bytes[i + 1] == b'[' {
                if let Some(rel_close) = line[i + 2..].find("]]") {
                    let close = i + 2 + rel_close;
                    let span_end = close + 2;
                    if i <= col && col <= span_end {
                        let inner = &line[i + 2..close];
                        let target_len = inner.find('|').unwrap_or(inner.len());
                        return Some(LinkTargetSpan {
                            kind: LinkKind::Wiki,
                            replace_range: (line_start_byte + i + 2)
                                ..(line_start_byte + i + 2 + target_len),
                            needs_closing: false,
                        });
                    }
                    i = span_end;
                    continue;
                }
            } else {
                // Markdown link `[label](target)`
                let mut j = i + 1;
                while j < bytes.len() {
                    if bytes[j] == b'\\' {
                        j = (j + 2).min(bytes.len());
                        continue;
                    }
                    if bytes[j] == b']' {
                        break;
                    }
                    if bytes[j] == b'[' {
                        j = bytes.len();
                        break;
                    }
                    j += 1;
                }
                if j + 1 < bytes.len() && bytes[j] == b']' && bytes[j + 1] == b'(' {
                    let open_paren = j + 1;
                    let mut depth = 1usize;
                    let mut k = open_paren + 1;
                    while k < bytes.len() {
                        if bytes[k] == b'\\' {
                            k = (k + 2).min(bytes.len());
                            continue;
                        }
                        if bytes[k] == b'(' {
                            depth += 1;
                        } else if bytes[k] == b')' {
                            depth -= 1;
                            if depth == 0 {
                                break;
                            }
                        }
                        k += 1;
                    }
                    if k < bytes.len() && depth == 0 && bytes[k] == b')' {
                        let span_end = k + 1;
                        if i <= col && col <= span_end {
                            return Some(LinkTargetSpan {
                                kind: LinkKind::Markdown,
                                replace_range: (line_start_byte + open_paren + 1)
                                    ..(line_start_byte + k),
                                needs_closing: false,
                            });
                        }
                        i = span_end;
                        continue;
                    }
                }
            }
        }
        i += 1;
    }

    // 2. Fallback: unclosed `[[` or `[label](` ending at `col`.
    let before = &line[..col];
    let unclosed_wiki = before.rfind("[[").and_then(|pos| {
        if is_escaped(bytes, pos) || (pos > 0 && bytes[pos - 1] == b'!') {
            return None;
        }
        let after_open = &before[pos + 2..];
        if after_open.contains("]]") || after_open.contains('|') {
            return None;
        }
        Some((pos, LinkTargetSpan {
            kind: LinkKind::Wiki,
            replace_range: (line_start_byte + pos + 2)..(line_start_byte + col),
            needs_closing: !line[col..].starts_with("]]"),
        }))
    });

    let unclosed_md = before.rfind("](").and_then(|sep| {
        if is_escaped(bytes, sep) {
            return None;
        }
        let after_paren = &before[sep + 2..];
        if after_paren.contains(')') {
            return None;
        }
        // Verify a matching unescaped `[` precedes `](` without `!` prefix.
        let label_region = &before[..sep];
        let open_bracket = label_region.rfind('[')?;
        if is_escaped(bytes, open_bracket)
            || (open_bracket > 0 && bytes[open_bracket - 1] == b'!')
            || label_region[open_bracket + 1..].contains(']')
        {
            return None;
        }
        Some((open_bracket, LinkTargetSpan {
            kind: LinkKind::Markdown,
            replace_range: (line_start_byte + sep + 2)..(line_start_byte + col),
            needs_closing: !line[col..].starts_with(')'),
        }))
    });

    match (unclosed_wiki, unclosed_md) {
        (Some((wp, ws)), Some((mp, ms))) => {
            if wp >= mp {
                Some(ws)
            } else {
                Some(ms)
            }
        }
        (Some((_, ws)), None) => Some(ws),
        (None, Some((_, ms))) => Some(ms),
        (None, None) => None,
    }
}

/// Converts a tree node path into a `/` separated path relative to `workspace_root`.
fn rel_forward_slash(path: &Path, workspace_root: Option<&Path>) -> String {
    let rel = workspace_root
        .and_then(|root| path.strip_prefix(root).ok())
        .unwrap_or(path);
    rel.components()
        .filter_map(|c| match c {
            std::path::Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// Strips the `.md` / `.markdown` suffix for display titles and wikilinks.
fn strip_markdown_ext(path: &str) -> String {
    if let Some(s) = path.strip_suffix(".md") {
        s.to_string()
    } else if let Some(s) = path.strip_suffix(".MD") {
        s.to_string()
    } else if let Some(s) = path.strip_suffix(".markdown") {
        s.to_string()
    } else {
        path.to_string()
    }
}

/// Parent folder relative path (`""` when already at root).
fn parent_folder_rel(folder: &str) -> String {
    match folder.rfind('/') {
        Some(pos) => folder[..pos].to_string(),
        None => String::new(),
    }
}

/// Collects folder filter rows and note file rows for `current_folder`.
pub(crate) fn collect_link_picker_entries(
    file_tree: &[FileNode],
    workspace_root: Option<&Path>,
    current_folder: &str,
    up_label: &str,
    folder_badge: &str,
) -> (Vec<LinkPickerItem>, Vec<TabEntry>) {
    let mut folders: Vec<String> = Vec::new();
    let mut files: Vec<String> = Vec::new();

    fn walk(
        nodes: &[FileNode],
        workspace_root: Option<&Path>,
        folders: &mut Vec<String>,
        files: &mut Vec<String>,
    ) {
        for node in nodes {
            match node {
                FileNode::Folder { path, children, .. } => {
                    let rel = rel_forward_slash(path, workspace_root);
                    if !rel.is_empty() {
                        folders.push(rel);
                    }
                    walk(children, workspace_root, folders, files);
                }
                FileNode::File { path, .. } => {
                    let rel = rel_forward_slash(path, workspace_root);
                    if !rel.is_empty() {
                        files.push(rel);
                    }
                }
            }
        }
    }

    walk(file_tree, workspace_root, &mut folders, &mut files);

    let mut items = Vec::new();
    let mut entries = Vec::new();

    if !current_folder.is_empty() {
        let parent = parent_folder_rel(current_folder);
        let subtitle = if parent.is_empty() {
            Some(SharedString::from(up_label.to_string()))
        } else {
            Some(SharedString::from(parent.clone()))
        };
        let id = items.len();
        items.push(LinkPickerItem::FolderFilter { folder_rel: parent });
        entries.push(TabEntry {
            id,
            title: SharedString::from(".."),
            subtitle,
            icon: ICON_FOLDER,
            font_family: None,
            dot_color: None,
            trailing_icon: None,
        });
    }

    let prefix = if current_folder.is_empty() {
        String::new()
    } else {
        format!("{current_folder}/")
    };

    for folder_rel in folders {
        let display_name = if current_folder.is_empty() {
            folder_rel.as_str()
        } else if let Some(rest) = folder_rel.strip_prefix(&prefix) {
            if rest.is_empty() {
                continue;
            }
            rest
        } else {
            continue;
        };
        let id = items.len();
        items.push(LinkPickerItem::FolderFilter {
            folder_rel: folder_rel.clone(),
        });
        entries.push(TabEntry {
            id,
            title: SharedString::from(display_name.to_string()),
            subtitle: Some(SharedString::from(folder_badge.to_string())),
            icon: ICON_FOLDER,
            font_family: None,
            dot_color: None,
            trailing_icon: None,
        });
    }

    for rel_path in files {
        if !current_folder.is_empty() && !rel_path.starts_with(&prefix) {
            continue;
        }
        let stem_rel = strip_markdown_ext(&rel_path);
        let (folder_part, file_stem) = match stem_rel.rfind('/') {
            Some(pos) => (Some(&stem_rel[..pos]), &stem_rel[pos + 1..]),
            None => (None, stem_rel.as_str()),
        };
        let id = items.len();
        items.push(LinkPickerItem::File {
            rel_path: rel_path.clone(),
        });
        entries.push(TabEntry {
            id,
            title: SharedString::from(file_stem.to_string()),
            subtitle: folder_part.map(|f| SharedString::from(f.to_string())),
            icon: ICON_FILE_TEXT,
            font_family: None,
            dot_color: None,
            trailing_icon: None,
        });
    }

    (items, entries)
}

/// Formats a vault-relative file path for insertion into a link of `kind`.
pub(crate) fn format_link_target(
    kind: LinkKind,
    rel_path: &str,
    needs_closing: bool,
) -> String {
    match kind {
        LinkKind::Markdown => {
            if needs_closing {
                format!("{rel_path})")
            } else {
                rel_path.to_string()
            }
        }
        LinkKind::Wiki => {
            let base = strip_markdown_ext(rel_path);
            if needs_closing {
                format!("{base}]]")
            } else {
                base
            }
        }
    }
}

/// Resolves an initial folder filter when an existing link target ends with `/`,
/// such as `Люди/` or `Люди/Руководство/`.
pub(crate) fn initial_folder_for_target(
    file_tree: &[FileNode],
    workspace_root: Option<&Path>,
    existing_target: &str,
) -> String {
    let trimmed = existing_target.trim().replace('\\', "/");
    if !trimmed.ends_with('/') {
        return String::new();
    }
    let candidate = trimmed.trim_end_matches('/');
    if candidate.is_empty() {
        return String::new();
    }

    fn find_folder(
        nodes: &[FileNode],
        workspace_root: Option<&Path>,
        candidate: &str,
    ) -> Option<String> {
        for node in nodes {
            if let FileNode::Folder { path, children, .. } = node {
                let rel = rel_forward_slash(path, workspace_root);
                if rel.eq_ignore_ascii_case(candidate) {
                    return Some(rel);
                }
                if let Some(found) = find_folder(children, workspace_root, candidate) {
                    return Some(found);
                }
            }
        }
        None
    }

    find_folder(file_tree, workspace_root, candidate).unwrap_or_default()
}

/// Returns true if typing at `col_byte` on `line` just completed a link-picker
/// auto-open trigger: `](`, `[[`, or `/` inside a link target path.
pub(crate) fn should_auto_open_trigger(
    line: &str,
    line_start_byte: usize,
    col_byte: usize,
) -> bool {
    let mut col = col_byte.min(line.len());
    while col > 0 && !line.is_char_boundary(col) {
        col -= 1;
    }
    let before = &line[..col];
    if before.ends_with("](") || before.ends_with("[[") {
        return detect_link_target_at(line, line_start_byte, col).is_some();
    }
    if before.ends_with('/') && !before.contains("://") && !before.ends_with(":/") {
        if let Some(span) = detect_link_target_at(line, line_start_byte, col) {
            let abs_cursor = line_start_byte + col;
            return abs_cursor > span.replace_range.start
                && abs_cursor <= span.replace_range.end;
        }
    }
    false
}

/// Finds the initial highlighted item index matching the existing link target text.
fn find_matching_file_index(
    items: &[LinkPickerItem],
    existing_target: &str,
) -> Option<usize> {
    let clean = existing_target
        .split('#')
        .next()
        .unwrap_or("")
        .trim()
        .replace('\\', "/");
    if clean.is_empty() {
        return None;
    }
    let clean_stem = strip_markdown_ext(&clean);
    items.iter().position(|item| match item {
        LinkPickerItem::File { rel_path } => {
            rel_path.eq_ignore_ascii_case(&clean)
                || strip_markdown_ext(rel_path).eq_ignore_ascii_case(&clean_stem)
        }
        LinkPickerItem::FolderFilter { .. } => false,
    })
}

impl AppView {
    /// Returns the link target span under the active editor cursor, if any.
    pub(crate) fn link_target_at_cursor(&self) -> Option<LinkTargetSpan> {
        let (view, doc) = self.state.active_view_and_doc()?;
        let cursor = view.cursor_offset.min(doc.len());
        let line_idx = doc.line_of_byte(cursor);
        let line_start = doc.line_start_byte(line_idx);
        let line = doc.line_text(line_idx);
        let col_byte = cursor.saturating_sub(line_start).min(line.len());
        detect_link_target_at(&line, line_start, col_byte)
    }

    /// Computes a screen-space `(x, y)` anchor right below the active caret.
    fn link_picker_caret_anchor(&mut self, window: &Window, cx: &Context<Self>) -> (f32, f32) {
        let default_x = self.pane_text_start_x(None, window);
        let default_y = self.editor_rows_top_y() + 24.0;
        let Some((cursor_line, cursor_col)) = self.state.active_cursor_line_col() else {
            return (default_x, default_y);
        };
        let Some((_, row_bottom, _)) = self.visual_row_bounds(cursor_line, cursor_col) else {
            return (default_x, default_y);
        };
        let Some((view, _doc)) = self.state.active_view_and_doc() else {
            return (default_x, default_y);
        };
        let col_in_v = view
            .window
            .visual_rows
            .iter()
            .find(|v| {
                v.line_idx == cursor_line
                    && cursor_col >= v.char_start
                    && cursor_col <= v.char_end
            })
            .map(|v| cursor_col.saturating_sub(v.char_start))
            .unwrap_or(cursor_col);
        let char_w = self.editor_char_width(cx);
        let x = default_x + col_in_v as f32 * char_w - view.scroll_x;
        let y = self.editor_rows_top_y() + (row_bottom - self.current_scroll_top_f64()) as f32 + 4.0;
        (x, y)
    }

    /// Opens (or refreshes) the link target picker popup for the link under the cursor.
    pub(crate) fn open_link_picker(
        &mut self,
        anchor_pos: Option<(f32, f32)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(span) = self.link_target_at_cursor() else {
            return;
        };

        let anchor = anchor_pos.unwrap_or_else(|| self.link_picker_caret_anchor(window, cx));
        let existing_target = self
            .state
            .active_document()
            .map(|doc| doc.slice_to_string(span.replace_range.clone()))
            .unwrap_or_default();

        let workspace_root = self.state.vault.as_ref().map(|v| v.root.as_path());
        let initial_folder =
            initial_folder_for_target(&self.state.file_tree, workspace_root, &existing_target);
        let up_label = self.t("editor.link_picker.all_folders");
        let folder_badge = self.t("editor.link_picker.folder");
        let (items, entries) = collect_link_picker_entries(
            &self.state.file_tree,
            workspace_root,
            &initial_folder,
            &up_label,
            &folder_badge,
        );
        let active_ix = find_matching_file_index(&items, &existing_target);

        let search_placeholder = self.t("editor.link_picker.search");
        let no_matches_label = self.t("editor.link_picker.no_matches");
        let theme = self.theme.clone();
        let popup = cx.new(|cx| {
            TabListPopup::new(
                entries,
                active_ix,
                theme,
                None,
                Some(px(ROW_HEIGHT * LINK_PICKER_MAX_ROWS as f32)),
                Some(50.0),
                cx,
            )
            .with_width(px(LINK_PICKER_WIDTH))
            .with_search(search_placeholder)
            .with_no_matches_label(no_matches_label)
        });

        let focus_handle = popup.read(cx).focus_handle();
        let subscription = cx.subscribe_in(
            &popup,
            window,
            |this, _popup, event: &TabListEvent, window, cx| match event {
                TabListEvent::Activate(id) => {
                    this.apply_link_picker_choice(*id, window, cx);
                }
                TabListEvent::Dismiss => {
                    this.close_link_picker(Some(window), cx);
                }
                TabListEvent::FoldTabs
                | TabListEvent::BookmarkTabs
                | TabListEvent::CloseAllTabs => {}
            },
        );

        self.link_picker = Some(LinkPickerState {
            popup,
            _subscription: subscription,
            span,
            anchor_pos: anchor,
            current_folder: initial_folder,
            items,
        });
        window.focus(&focus_handle);
        cx.notify();
    }

    /// Dismisses the link target picker popup and optionally restores editor focus.
    pub(crate) fn close_link_picker(
        &mut self,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        if self.link_picker.take().is_some() {
            if let Some(w) = window {
                w.focus(&self.focus_handle);
            }
            cx.notify();
        }
    }

    /// Handles a row selection in the link picker: drills into folders or inserts a note path.
    fn apply_link_picker_choice(
        &mut self,
        choice_idx: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(chosen) = self
            .link_picker
            .as_ref()
            .and_then(|p| p.items.get(choice_idx).cloned())
        else {
            return;
        };

        match chosen {
            LinkPickerItem::FolderFilter { folder_rel } => {
                let workspace_root = self.state.vault.as_ref().map(|v| v.root.as_path());
                let up_label = self.t("editor.link_picker.all_folders");
                let folder_badge = self.t("editor.link_picker.folder");
                let (items, entries) = collect_link_picker_entries(
                    &self.state.file_tree,
                    workspace_root,
                    &folder_rel,
                    &up_label,
                    &folder_badge,
                );
                let Some(picker) = self.link_picker.as_mut() else {
                    return;
                };
                picker.current_folder = folder_rel;
                picker.items = items;
                let popup = picker.popup.clone();
                let focus_handle = popup.read(cx).focus_handle();
                popup.update(cx, |p, cx| {
                    p.set_entries(entries, None, true, cx);
                });
                window.focus(&focus_handle);
                cx.notify();
            }
            LinkPickerItem::File { rel_path } => {
                let Some(picker) = self.link_picker.take() else {
                    return;
                };
                let span = picker.span;
                let replacement = format_link_target(span.kind, &rel_path, span.needs_closing);

                let doc_snapshot = self.state.active_document();
                if let Some(doc) = doc_snapshot {
                    if span.replace_range.end <= doc.len() {
                        let tail = doc.slice_to_string(
                            span.replace_range.end..(span.replace_range.end + 2).min(doc.len()),
                        );
                        let after_len = if span.needs_closing {
                            0
                        } else {
                            match span.kind {
                                LinkKind::Markdown if tail.starts_with(')') => 1,
                                LinkKind::Wiki if tail.starts_with("]]") => 2,
                                _ => 0,
                            }
                        };
                        let new_cursor =
                            span.replace_range.start + replacement.len() + after_len;
                        self.state.active_replace_range(
                            span.replace_range,
                            replacement,
                            new_cursor,
                        );
                        self.state.save_active_note();
                        self.state.publish_snapshot();
                        self.refresh_view_after_cursor_move();
                    }
                }
                window.focus(&self.focus_handle);
                cx.notify();
            }
        }
    }

    /// Returns true if the document text immediately before the active cursor ends
    /// with a link-picker trigger (`](`, `[[`, or `/` inside a link target).
    pub(crate) fn should_auto_open_link_picker(&self) -> bool {
        if !self.config.editor.link_suggest || self.source_mode || !self.edit_mode {
            return false;
        }
        let Some((view, doc)) = self.state.active_view_and_doc() else {
            return false;
        };
        let cursor = view.cursor_offset.min(doc.len());
        if cursor < 2 {
            return false;
        }
        let line_idx = doc.line_of_byte(cursor);
        let line_start = doc.line_start_byte(line_idx);
        let line = doc.line_text(line_idx);
        let col = cursor.saturating_sub(line_start).min(line.len());
        should_auto_open_trigger(&line, line_start, col)
    }

    /// Renders the active link target picker overlay anchored inside the window.
    pub(crate) fn render_link_picker(&self, window: &Window) -> Option<gpui::AnyElement> {
        let picker = self.link_picker.as_ref()?;
        let viewport = window.viewport_size();
        let vw: f32 = viewport.width.into();
        let vh: f32 = viewport.height.into();
        let (ax, ay) = picker.anchor_pos;
        let visible_rows = picker.items.len().clamp(1, LINK_PICKER_MAX_ROWS) as f32;
        let est_h = visible_rows * ROW_HEIGHT + 48.0;

        let left = ax.clamp(
            LINK_PICKER_MARGIN,
            (vw - LINK_PICKER_WIDTH - LINK_PICKER_MARGIN).max(LINK_PICKER_MARGIN),
        );
        let top = if ay + est_h + LINK_PICKER_MARGIN > vh && ay > est_h + 32.0 {
            (ay - est_h - 28.0).max(LINK_PICKER_MARGIN)
        } else {
            ay.clamp(
                LINK_PICKER_MARGIN,
                (vh - est_h - LINK_PICKER_MARGIN).max(LINK_PICKER_MARGIN),
            )
        };

        Some(
            gpui::deferred(
                div()
                    .id("link-picker-popup-anchor")
                    .absolute()
                    .top(px(top))
                    .left(px(left))
                    .child(picker.popup.clone()),
            )
            .with_priority(1000)
            .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests;
