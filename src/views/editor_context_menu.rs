use serde::{Deserialize, Serialize};
use gpui::{
    div, prelude::*, px, rgba, Context, Div, IntoElement, MouseButton,
    Styled, Window,
};

use crate::icons;
use crate::plugins::api::HostEvent;
use crate::theme::{Theme, MENU_ITEM_FONT_SIZE, MENU_ITEM_HEIGHT};
use crate::views::app_view::AppView;

mod fold;

pub(crate) use fold::CodeFoldTarget;

/// Represents an item or section header inside a context menu.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ContextMenuItem {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub checked: bool,
    #[serde(default)]
    pub disabled: bool,
    #[serde(default)]
    pub is_label: bool,
    #[serde(default)]
    pub is_separator: bool,
    #[serde(default)]
    pub has_callback: bool,
    #[serde(default)]
    pub owner_plugin: Option<String>,
    #[serde(default)]
    pub submenu: Option<Vec<ContextMenuItem>>,
}

/// Which context menu a cascading panel belongs to. The panel renderer is
/// shared, so it needs to know whose hover path to update and whose dispatcher
/// to call for a leaf item.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum MenuOwner {
    Editor,
    Graph,
}

/// State for the native editor context menu with multi-level cascading submenus.
#[derive(Clone, Debug, Default)]
pub struct ContextMenuState {
    pub is_open: bool,
    pub session_id: u64,
    pub position_x: f32,
    pub position_y: f32,
    pub items: Vec<ContextMenuItem>,
    /// Hovered path of item indices indicating active submenus at each depth
    pub active_path: Vec<usize>,
    pub table_target: Option<(crate::table::TableBlock, usize, usize)>,
    /// Line of the image block the menu was opened on, if any.
    pub image_target: Option<usize>,
    /// Block the fold button's own menu was opened on, if any.
    pub code_fold_target: Option<CodeFoldTarget>,
}

pub(crate) fn separator(id: &str) -> ContextMenuItem {
    ContextMenuItem {
        id: id.to_string(),
        title: String::new(),
        icon: String::new(),
        checked: false,
        disabled: false,
        is_label: false,
        is_separator: true,
        has_callback: false,
        owner_plugin: None,
        submenu: None,
    }
}

pub(crate) fn item(id: &str, title: String, icon: &str, disabled: bool) -> ContextMenuItem {
    ContextMenuItem {
        id: id.to_string(),
        title,
        icon: icon.to_string(),
        checked: false,
        disabled,
        is_label: false,
        is_separator: false,
        has_callback: true,
        owner_plugin: None,
        submenu: None,
    }
}

fn check_item(id: &str, title: String, icon: &str, checked: bool, disabled: bool) -> ContextMenuItem {
    ContextMenuItem {
        id: id.to_string(),
        title,
        icon: icon.to_string(),
        checked,
        disabled,
        is_label: false,
        is_separator: false,
        has_callback: true,
        owner_plugin: None,
        submenu: None,
    }
}

pub(crate) fn submenu(id: &str, title: String, icon: &str, sub: Vec<ContextMenuItem>) -> ContextMenuItem {
    ContextMenuItem {
        id: id.to_string(),
        title,
        icon: icon.to_string(),
        checked: false,
        disabled: false,
        is_label: false,
        is_separator: false,
        has_callback: false,
        owner_plugin: None,
        submenu: Some(sub),
    }
}

/// Selects the word under the cursor when there is no active selection,
/// so context actions on a word wrap the whole word instead of splitting it.
fn select_word_at_cursor_if_unselected(
    view: &mut crate::workspace::EditorViewState,
    doc: &crate::document_buffer::DocumentBuffer,
) {
    let has_selection = view
        .selection_range(doc.len())
        .map(|r| r.start < r.end)
        .unwrap_or(false);
    if !has_selection {
        let (start, end) = doc.word_range_at(view.cursor_offset);
        if start < end {
            view.selection_anchor = Some(start);
            view.cursor_offset = end;
        }
    }
}

/// Formats a markdown link insertion string for the editor context menu.
fn format_context_link(action_id: &str, sel: &str) -> String {
    match action_id {
        "editor-insert-link" => {
            if sel.is_empty() {
                "[[]]".to_string()
            } else {
                format!("[[{sel}]]")
            }
        }
        "editor-insert-external-link" => {
            if sel.is_empty() {
                "[](.md)".to_string()
            } else {
                format!("[{sel}]({sel}.md)")
            }
        }
        _ => {
            if sel.is_empty() {
                "[](url)".to_string()
            } else {
                format!("[{sel}](url)")
            }
        }
    }
}

impl AppView {
    /// Opens the editor context menu at `(x, y)` collecting native items and querying plugins.
    pub fn open_editor_context_menu(&mut self, x: f32, y: f32, cx: &mut Context<Self>) {
        // Close other popup overlays
        self.file_context_menu.is_open = false;
        self.folder_context_menu.is_open = false;
        self.tab_context_menu.is_open = false;
        self.ribbon_context_menu.is_open = false;
        self.more_options_menu.is_open = false;
        self.close_tabs_popup(cx);
        self.image_popover = None;

        // Right-click on an image block gets the image menu, not the text one.
        if let Some(line) = self.image_line_at_window_pos(y) {
            self.open_image_context_menu(line, x, y, cx);
            return;
        }

        // If cursor is within a markdown table, open the specialized table context menu
        let cursor_table = self.state.active_view().and_then(|view| {
            self.state.active_document().and_then(|doc| {
                let (line, col) = view.line_col(doc);
                let tables = doc.ensure_table_index_for_window(view.window.start_line, view.window.end_line);
                view.grid_table_at(doc, &tables, line, line, self.ctrl_preview_selection || !self.edit_mode).map(|tbl| {
                    let row = tbl.row_of_line(line).unwrap_or(0);
                    let line_str = doc.line_text(line);
                    let cells = crate::table::split_row(&line_str);
                    let c_idx = crate::table::cell_index_at(&cells, col);
                    (tbl.clone(), row, c_idx)
                })
            })
        });

        if let Some((tbl, row, col)) = cursor_table {
            self.open_table_context_menu(tbl, row, col, x, y, cx);
            return;
        }

        let session_id = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;

        let has_selection = self
            .state
            .active_view()
            .and_then(|v| self.state.active_document().map(|d| {
                v.selection_range(d.len()).map_or(false, |r| r.start < r.end)
                    || v.active_block().is_some_and(|block| !block.col_range().is_empty())
            }))
            .unwrap_or(false);

        let selected_text = self
            .state
            .active_selected_text()
            .unwrap_or_default();

        let mut items = Vec::new();

        // 1. Clipboard Group
        items.push(item(
            "editor-copy",
            self.t("editor.context.copy"),
            "copy",
            !has_selection,
        ));
        items.push(item(
            "editor-cut",
            self.t("editor.context.cut"),
            "scissors",
            !has_selection,
        ));
        items.push(item(
            "editor-paste",
            self.t("editor.context.paste"),
            "clipboard-check",
            false,
        ));
        items.push(item(
            "editor-paste-plain",
            self.t("editor.context.paste_plain"),
            "clipboard-type",
            false,
        ));
        items.push(item(
            "editor-select-all",
            self.t("editor.context.select_all"),
            "box-select",
            false,
        ));

        // Separator
        items.push(separator("sep-clipboard"));

        // 2. Link Group
        items.push(item(
            "editor-insert-link",
            self.t("editor.context.insert_link"),
            "link",
            false,
        ));
        items.push(item(
            "editor-insert-external-link",
            self.t("editor.context.insert_external_link"),
            "external-link",
            false,
        ));
        items.push(item(
            "editor-insert-uri",
            self.t("editor.context.insert_uri"),
            "globe",
            false,
        ));
        items.push(item(
            "editor-choose-link-target",
            self.t("editor.context.choose_link_target"),
            "folder",
            self.link_target_at_cursor().is_none(),
        ));

        // Separator
        items.push(separator("sep-links"));

        // 3. Search & Formatting Group
        let search_title = if has_selection {
            let snippet = if selected_text.chars().count() > 20 {
                format!("{}...", selected_text.chars().take(20).collect::<String>())
            } else {
                selected_text.clone()
            };
            self.t_fmt("editor.context.search_for", &[snippet.as_str()])
        } else {
            self.t("editor.context.search")
        };

        items.push(item(
            "editor-search-vault",
            search_title,
            "search",
            !has_selection,
        ));
        items.push(item(
            "editor-extract-selection",
            self.t("editor.context.extract_selection"),
            "note",
            !has_selection,
        ));
        // Lines marked by the find bar are deleted from here. The item stays in
        // place and is disabled while there is nothing marked, so the menu does
        // not change shape between right-clicks.
        let marks_ready = self
            .state
            .active_document()
            .map(|doc| self.find_bar.marks_valid_for(doc.id, doc.version))
            .unwrap_or(false);
        items.push(item(
            "editor-delete-marked-lines",
            crate::i18n::t("editor.delete_marked_lines", &self.config.ui.language),
            "trash",
            !marks_ready,
        ));

        // Submenu: Formatting
        let formatting_items = vec![
            item("editor-format-bold", self.t("editor.context.bold"), "type", false),
            item("editor-format-italic", self.t("editor.context.italic"), "type", false),
            item("editor-format-strikethrough", self.t("editor.context.strikethrough"), "type", false),
            item("editor-format-highlight", self.t("editor.context.highlight"), "pencil", false),
            item("editor-format-code", self.t("editor.context.inline_code"), "code", false),
        ];
        items.push(submenu(
            "editor-submenu-formatting",
            self.t("editor.context.formatting"),
            "pencil",
            formatting_items,
        ));

        // Submenu: Paragraph
        let paragraph_items = vec![
            item("editor-paragraph-h1", self.t("editor.context.heading_1"), "hash", false),
            item("editor-paragraph-h2", self.t("editor.context.heading_2"), "hash", false),
            item("editor-paragraph-h3", self.t("editor.context.heading_3"), "hash", false),
            item("editor-paragraph-h4", self.t("editor.context.heading_4"), "hash", false),
            item("editor-paragraph-h5", self.t("editor.context.heading_5"), "hash", false),
            item("editor-paragraph-h6", self.t("editor.context.heading_6"), "hash", false),
            separator("sep-para"),
            item("editor-paragraph-bullet", self.t("editor.context.bullet_list"), "list", false),
            item("editor-paragraph-number", self.t("editor.context.numbered_list"), "list", false),
            item("editor-paragraph-task", self.t("editor.context.task_list"), "check", false),
            item("editor-paragraph-quote", self.t("editor.context.quote"), "type", false),
        ];
        items.push(submenu(
            "editor-submenu-paragraph",
            self.t("editor.context.paragraph"),
            "type",
            paragraph_items,
        ));

        // Submenu: School parsing
        let grammar_items = vec![
            item("editor-grammar-subject", self.t("editor.context.grammar_subject"), "grammar-subject", false),
            item("editor-grammar-predicate", self.t("editor.context.grammar_predicate"), "grammar-predicate", false),
            item("editor-grammar-definition", self.t("editor.context.grammar_definition"), "grammar-definition", false),
            item("editor-grammar-object", self.t("editor.context.grammar_object"), "grammar-object", false),
            item("editor-grammar-adverbial", self.t("editor.context.grammar_adverbial"), "grammar-adverbial", false),
            item("editor-grammar-address", self.t("editor.context.grammar_address"), "grammar-address", false),
            item("editor-grammar-introductory", self.t("editor.context.grammar_introductory"), "grammar-introductory", false),
        ];
        items.push(submenu(
            "editor-submenu-grammar",
            self.t("editor.toolbar.grammar"),
            "book-open",
            grammar_items,
        ));

        // Submenu: Insert
        let insert_items = vec![
            item("editor-insert-image", self.t("editor.context.insert_image"), "image", false),
            item("editor-insert-callout", self.t("editor.context.insert_callout"), "type", false),
            item("editor-insert-codeblock", self.t("editor.context.insert_code_block"), "code", false),
            item("editor-insert-table", self.t("editor.context.insert_table"), "type", false),
            item("editor-insert-math", self.t("editor.context.insert_math"), "type", false),
            item("editor-insert-footnote", self.t("editor.context.insert_footnote"), "file-text", false),
        ];
        items.push(submenu(
            "editor-submenu-insert",
            self.t("editor.context.insert"),
            "plus",
            insert_items,
        ));

        // Separator
        items.push(separator("sep-tools"));

        // 4. Tools Group
        let text_tools_items = vec![
            item("editor-text-upper", self.t("editor.context.uppercase"), "type", !has_selection),
            item("editor-text-lower", self.t("editor.context.lowercase"), "type", !has_selection),
            item("editor-text-title", self.t("editor.context.title_case"), "type", !has_selection),
            separator("sep-text-sort"),
            item("editor-text-sort", self.t("editor.context.sort_lines"), "list", !has_selection),
        ];
        items.push(submenu(
            "editor-submenu-text-tools",
            self.t("editor.context.text_tools"),
            "type",
            text_tools_items,
        ));

        let ai_tools_items = vec![
            item("editor-ai-explain", self.t("editor.context.ai_explain"), "bolt", !has_selection),
            item("editor-ai-improve", self.t("editor.context.ai_improve"), "bolt", !has_selection),
            item("editor-ai-grammar", self.t("editor.context.ai_grammar"), "bolt", !has_selection),
            item("editor-ai-summary", self.t("editor.context.ai_summarize"), "bolt", !has_selection),
        ];
        items.push(submenu(
            "editor-submenu-ai-tools",
            self.t("editor.context.ai_tools"),
            "sparkles",
            ai_tools_items,
        ));

        // Separator & View Options
        items.push(separator("sep-invisibles"));
        items.push(check_item(
            "editor-toggle-invisibles",
            self.t("editor.context.show_invisibles"),
            "pilcrow",
            self.show_invisibles,
            false,
        ));

        // 5. Query active plugins for editor-menu items
        let registered_plugins = self.state.plugin_host.registered_plugin_ids();

        for p_id in registered_plugins {
            if let Some(rt) = self.plugin_runtimes.iter().find(|r| r.manifest.id == p_id) {
                let _ = rt.host_events_tx.unbounded_send(HostEvent::EditorMenu {
                    menu_session_id: session_id,
                    selected_text: selected_text.clone(),
                });
            }
        }

        self.editor_context_menu = ContextMenuState {
            is_open: true,
            session_id,
            position_x: x,
            position_y: y,
            items,
            active_path: Vec::new(),
            table_target: None,
            image_target: None,
            code_fold_target: None,
        };

        cx.notify();
    }

    /// Opens the specialized context menu for Markdown tables at `(x, y)`.
    pub fn open_table_context_menu(
        &mut self,
        tbl: crate::table::TableBlock,
        row: usize,
        col: usize,
        x: f32,
        y: f32,
        cx: &mut Context<Self>,
    ) {
        self.file_context_menu.is_open = false;
        self.folder_context_menu.is_open = false;
        self.tab_context_menu.is_open = false;
        self.ribbon_context_menu.is_open = false;
        self.more_options_menu.is_open = false;
        self.close_tabs_popup(cx);

        let session_id = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;

        let mut items = Vec::new();

        // 1. Copy table
        items.push(item(
            "table-copy",
            self.t("editor.context.table_copy"),
            "copy",
            false,
        ));

        // 2. Merge cells (disabled in GFM)
        items.push(item(
            "table-merge-cells",
            self.t("editor.context.table_merge_cells"),
            "table-merge-cells",
            true,
        ));

        // 3. Split cells (disabled in GFM)
        items.push(item(
            "table-split-cells",
            self.t("editor.context.table_split_cells"),
            "table-split-cells",
            true,
        ));

        // 4. Align left
        items.push(item(
            "table-align-left",
            self.t("editor.context.table_align_left"),
            "align-left",
            false,
        ));

        // 5. Align center
        items.push(item(
            "table-align-center",
            self.t("editor.context.table_align_center"),
            "align-center",
            false,
        ));

        // 6. Align right
        items.push(item(
            "table-align-right",
            self.t("editor.context.table_align_right"),
            "align-right",
            false,
        ));

        // 7. Delete row (disabled for header row 0)
        items.push(item(
            "table-delete-row",
            self.t("editor.context.table_delete_row"),
            "table-delete-row",
            row == 0,
        ));

        // 8. Delete column (disabled if only 1 column remains)
        items.push(item(
            "table-delete-col",
            self.t("editor.context.table_delete_column"),
            "table-delete-col",
            tbl.col_count() <= 1,
        ));

        // 9. Delete table
        items.push(item(
            "table-delete-table",
            self.t("editor.context.table_delete_table"),
            "trash",
            false,
        ));

        self.editor_context_menu = ContextMenuState {
            is_open: true,
            session_id,
            position_x: x,
            position_y: y,
            items,
            active_path: Vec::new(),
            table_target: Some((tbl, row, col)),
            image_target: None,
            code_fold_target: None,
        };

        cx.notify();
    }

    /// Appends items received from a plugin to the active context menu.
    pub fn append_plugin_context_menu_items(&mut self, plugin_id: &str, mut plugin_items: Vec<ContextMenuItem>, cx: &mut Context<Self>) {
        if !self.editor_context_menu.is_open || plugin_items.is_empty() {
            return;
        }

        // Add a separator before the first plugin section if not already present
        if !self.editor_context_menu.items.iter().any(|i| i.id.starts_with("plugin-sep-")) {
            self.editor_context_menu.items.push(ContextMenuItem {
                id: format!("plugin-sep-{}", plugin_id),
                title: String::new(),
                icon: String::new(),
                checked: false,
                disabled: false,
                is_label: false,
                is_separator: true,
                has_callback: false,
                owner_plugin: None,
                submenu: None,
            });
        }

        // Tag owner plugin on items and recursive submenus
        fn tag_owner(items: &mut [ContextMenuItem], pid: &str) {
            for it in items {
                it.owner_plugin = Some(pid.to_string());
                if let Some(ref mut sub) = it.submenu {
                    tag_owner(sub, pid);
                }
            }
        }
        tag_owner(&mut plugin_items, plugin_id);

        self.editor_context_menu.items.extend(plugin_items);
        cx.notify();
    }

    /// Closes the editor context menu.
    pub fn close_editor_context_menu(&mut self, cx: &mut Context<Self>) {
        if self.editor_context_menu.is_open {
            self.editor_context_menu.is_open = false;
            self.editor_context_menu.items.clear();
            self.editor_context_menu.active_path.clear();
            self.editor_context_menu.table_target = None;
            self.editor_context_menu.code_fold_target = None;
            cx.notify();
        }
    }

    /// Wraps the current editor selection with prefix and suffix.
    fn wrap_editor_selection(&mut self, prefix: &str, suffix: &str, cx: &mut Context<Self>) {
        let sel = self.state.active_selected_text().unwrap_or_default();
        let repl = format!("{prefix}{sel}{suffix}");
        self.state.active_replace_selection(&repl);
        self.state.save_active_note();
        cx.notify();
    }

    fn select_active_word_if_unselected(&mut self) {
        if let Some((view, doc)) = self.state.active_view_and_doc_mut() {
            select_word_at_cursor_if_unselected(view, doc);
        }
    }

    /// Applies a school-parsing member to the context-menu target. A right-click
    /// on a word leaves no selection, so the word under the cursor is marked as
    /// a whole instead of inserting an empty member.
    fn apply_grammar_context_item(&mut self, tag: &'static str, cx: &mut Context<Self>) {
        self.select_active_word_if_unselected();
        self.apply_grammar_member(tag, cx);
    }

    /// Prefixes each selected line (or cursor position) with given prefix.
    fn prefix_editor_selection(&mut self, prefix: &str, cx: &mut Context<Self>) {
        let sel = self.state.active_selected_text().unwrap_or_default();
        let repl = if sel.is_empty() {
            prefix.to_string()
        } else {
            sel.lines()
                .map(|l| format!("{prefix}{l}"))
                .collect::<Vec<_>>()
                .join("\n")
        };
        self.state.active_replace_selection(&repl);
        self.state.save_active_note();
        cx.notify();
    }

    /// Handles a clicked item in the context menu.
    pub fn handle_context_menu_action(&mut self, item: &ContextMenuItem, _window: &mut Window, cx: &mut Context<Self>) {
        let action_id = item.id.clone();
        let owner = item.owner_plugin.clone();
        let table_target = self.editor_context_menu.table_target.clone();
        let image_target = self.editor_context_menu.image_target;
        let code_fold_target = self.editor_context_menu.code_fold_target;
        let menu_x = self.editor_context_menu.position_x;
        let menu_y = self.editor_context_menu.position_y;

        self.close_editor_context_menu(cx);

        match action_id.as_str() {
            "code-fold-this" | "code-fold-all" | "code-unfold-all" => {
                if let Some(target) = code_fold_target {
                    self.apply_code_fold_action(&action_id, target, cx);
                }
            }
            "image-copy-reference" => {
                if let Some(line) = image_target {
                    self.copy_image_reference(line, false, cx);
                }
            }
            "image-cut" => {
                if let Some(line) = image_target {
                    self.copy_image_reference(line, true, cx);
                }
            }
            "image-paste" => {
                if let Some(line) = image_target {
                    self.paste_after_image(line, cx);
                }
            }
            "image-copy" => {
                if let Some(line) = image_target {
                    self.copy_image_to_clipboard(line, cx);
                }
            }
            "image-copy-link" => {
                if let Some(line) = image_target {
                    self.copy_image_link(line, cx);
                }
            }
            "image-save-as" => {
                if let Some(line) = image_target {
                    self.save_image_as(line, cx);
                }
            }
            "image-size" => {
                if let Some(line) = image_target {
                    self.open_image_popover_at_line(
                        crate::views::image_ui::ImagePopoverKind::Size,
                        line,
                        menu_x,
                        menu_y,
                        _window,
                        cx,
                    );
                }
            }
            "image-radius" => {
                if let Some(line) = image_target {
                    self.open_image_popover_at_line(
                        crate::views::image_ui::ImagePopoverKind::Radius,
                        line,
                        menu_x,
                        menu_y,
                        _window,
                        cx,
                    );
                }
            }
            "image-crop" | "image-open-original" => {
                if let Some(line) = image_target {
                    self.open_image_editor_at_line(
                        crate::views::image_editor::ImageEditorMode::Crop,
                        line,
                        cx,
                    );
                }
            }
            "image-annotate" => {
                if let Some(line) = image_target {
                    self.open_image_editor_at_line(
                        crate::views::image_editor::ImageEditorMode::Annotate,
                        line,
                        cx,
                    );
                }
            }
            "image-caption" => {
                if let Some(line) = image_target {
                    self.open_caption_editor_at_line(line, _window, cx);
                }
            }
            "image-compress" => {
                if let Some(line) = image_target {
                    self.open_compress_dialog_at_line(line, _window, cx);
                }
            }
            "image-delete" => {
                if let Some(line) = image_target {
                    self.request_delete_image_at_line(line, cx);
                }
            }
            "editor-cut" => {
                if let Some(text) = self.state.active_selected_text() {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
                    self.state.active_delete_selection();
                    self.state.save_active_note();
                    cx.notify();
                }
            }
            "editor-copy" => {
                if let Some(text) = self.state.active_selected_text() {
                    let to_copy = if self.ctrl_preview_selection || !self.edit_mode {
                        crate::markdown::strip_markdown_tags(&text)
                    } else {
                        text
                    };
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(to_copy));
                }
            }
            "editor-paste" | "editor-paste-plain" => {
                if self.paste_clipboard_image_aware(cx) {
                    return;
                }
                if let Some(clipboard) = cx.read_from_clipboard() {
                    if let Some(text) = clipboard.text() {
                        let text = crate::document_buffer::normalize_unicode_spaces(&text);
                        self.state.active_replace_selection(&text);
                        self.state.save_active_note();
                        cx.notify();
                    }
                }
            }
            "editor-select-all" => {
                self.state.active_select_all();
                cx.notify();
            }
            "editor-insert-link" | "editor-insert-external-link" | "editor-insert-uri" => {
                self.select_active_word_if_unselected();
                let sel = self.state.active_selected_text().unwrap_or_default();
                let repl = format_context_link(&action_id, &sel);
                self.state.active_replace_selection(&repl);
                self.state.save_active_note();
                cx.notify();
            }
            "editor-choose-link-target" => {
                self.open_link_picker(Some((menu_x, menu_y)), _window, cx);
            }
            "editor-search-vault" => {
                if let Some(sel) = self.state.active_selected_text() {
                    if !sel.trim().is_empty() {
                        self.search_dialog.is_open = true;
                        self.search_dialog.query = sel.clone();
                        self.search_dialog.cursor_pos = sel.len();
                        self.run_goto_search();
                        cx.notify();
                    }
                }
            }
            "editor-extract-selection" => {
                if let Some(sel) = self.state.active_selected_text() {
                    if !sel.trim().is_empty() {
                        self.state.active_delete_selection();
                        self.state.save_active_note();
                        if let Some(_path) = self.state.create_new_note() {
                            self.state.active_replace_selection(&sel);
                            self.state.save_active_note();
                        }
                        cx.notify();
                    }
                }
            }
            "editor-delete-marked-lines" => {
                self.delete_marked_lines(cx);
            }
            "editor-format-bold" => {
                self.wrap_editor_selection("**", "**", cx);
            }
            "editor-format-italic" => {
                self.wrap_editor_selection("*", "*", cx);
            }
            "editor-format-strikethrough" => {
                self.wrap_editor_selection("~~", "~~", cx);
            }
            "editor-format-highlight" => {
                self.wrap_editor_selection("==", "==", cx);
            }
            "editor-format-code" => {
                self.wrap_editor_selection("`", "`", cx);
            }
            "editor-grammar-subject" => self.apply_grammar_context_item("s", cx),
            "editor-grammar-predicate" => self.apply_grammar_context_item("p", cx),
            "editor-grammar-definition" => self.apply_grammar_context_item("d", cx),
            "editor-grammar-object" => self.apply_grammar_context_item("o", cx),
            "editor-grammar-adverbial" => self.apply_grammar_context_item("a", cx),
            "editor-grammar-address" => self.apply_grammar_context_item("v", cx),
            "editor-grammar-introductory" => self.apply_grammar_context_item("i", cx),
            "editor-paragraph-h1" => self.prefix_editor_selection("# ", cx),
            "editor-paragraph-h2" => self.prefix_editor_selection("## ", cx),
            "editor-paragraph-h3" => self.prefix_editor_selection("### ", cx),
            "editor-paragraph-h4" => self.prefix_editor_selection("#### ", cx),
            "editor-paragraph-h5" => self.prefix_editor_selection("##### ", cx),
            "editor-paragraph-h6" => self.prefix_editor_selection("###### ", cx),
            "editor-paragraph-bullet" => self.prefix_editor_selection("- ", cx),
            "editor-paragraph-number" => self.prefix_editor_selection("1. ", cx),
            "editor-paragraph-task" => self.prefix_editor_selection("- [ ] ", cx),
            "editor-paragraph-quote" => self.prefix_editor_selection("> ", cx),
            "editor-insert-image" => {
                self.open_image_file_dialog(cx);
            }
            "editor-insert-callout" => {
                self.state.active_replace_selection("\n> [!NOTE]\n> \n");
                self.state.save_active_note();
                cx.notify();
            }
            "editor-insert-codeblock" => {
                self.state.active_replace_selection("\n```\n\n```\n");
                self.state.save_active_note();
                cx.notify();
            }
            "editor-insert-table" => {
                let table = self.t("editor.context.table_template");
                self.state.active_replace_selection(&table);
                self.state.save_active_note();
                cx.notify();
            }
            "editor-insert-math" => {
                self.wrap_editor_selection("$$", "$$", cx);
            }
            "editor-insert-footnote" => {
                self.state.active_replace_selection("[^1]");
                self.state.save_active_note();
                cx.notify();
            }
            "editor-text-upper" => {
                if let Some(sel) = self.state.active_selected_text() {
                    let upper = sel.to_uppercase();
                    self.state.active_replace_selection(&upper);
                    self.state.save_active_note();
                    cx.notify();
                }
            }
            "editor-text-lower" => {
                if let Some(sel) = self.state.active_selected_text() {
                    let lower = sel.to_lowercase();
                    self.state.active_replace_selection(&lower);
                    self.state.save_active_note();
                    cx.notify();
                }
            }
            "editor-text-title" => {
                if let Some(sel) = self.state.active_selected_text() {
                    let title = sel
                        .split_whitespace()
                        .map(|word| {
                            let mut chars = word.chars();
                            match chars.next() {
                                None => String::new(),
                                Some(f) => f.to_uppercase().collect::<String>() + chars.as_str(),
                            }
                        })
                        .collect::<Vec<_>>()
                        .join(" ");
                    self.state.active_replace_selection(&title);
                    self.state.save_active_note();
                    cx.notify();
                }
            }
            "editor-text-sort" => {
                if let Some(sel) = self.state.active_selected_text() {
                    let mut lines: Vec<&str> = sel.lines().collect();
                    lines.sort();
                    let sorted = lines.join("\n");
                    self.state.active_replace_selection(&sorted);
                    self.state.save_active_note();
                    cx.notify();
                }
            }
            "editor-toggle-invisibles" => {
                self.toggle_show_invisibles(cx);
            }
            "table-copy" => {
                if let Some((tbl, _, _)) = table_target {
                    let lines: Vec<String> = self.state.active_document().map(|d| Self::table_lines_slice(d, &tbl)).unwrap_or_default();
                    let table_markdown = lines.join("\n");
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(table_markdown));
                }
            }
            "table-merge-cells" | "table-split-cells" => {}
            "table-align-left" | "table-align-center" | "table-align-right" => {
                if let Some((tbl, _, col)) = table_target {
                    let target_align = match action_id.as_str() {
                        "table-align-left" => crate::table::Align::Left,
                        "table-align-center" => crate::table::Align::Center,
                        "table-align-right" => crate::table::Align::Right,
                        _ => unreachable!(),
                    };
                    let lines: Vec<String> = self.state.active_document().map(|d| Self::table_lines_slice(d, &tbl)).unwrap_or_default();
                    let lines_refs: Vec<&str> = lines.iter().map(|s| s.as_str()).collect();
                    let mut model = crate::table::TableModel::parse(&tbl, &lines_refs);
                    if model.set_align(col, target_align) {
                        let edit = crate::table::rewrite(&tbl, &model, false, &crate::table::char_width);
                        self.table_layouts.borrow_mut().remove(&tbl.first_line);
                        self.state.active_apply_table_line_edit(&edit, None);
                        self.schedule_auto_save(cx);
                        cx.notify();
                    }
                }
            }
            "table-delete-row" => {
                if let Some((tbl, row, _col)) = table_target {
                    if row == 0 {
                        return;
                    }
                    let lines: Vec<String> = self.state.active_document().map(|d| Self::table_lines_slice(d, &tbl)).unwrap_or_default();
                    let lines_refs: Vec<&str> = lines.iter().map(|s| s.as_str()).collect();
                    let mut model = crate::table::TableModel::parse(&tbl, &lines_refs);
                    if model.delete_row(row) {
                        let edit = crate::table::rewrite(&tbl, &model, false, &crate::table::char_width);
                        self.table_layouts.borrow_mut().remove(&tbl.first_line);
                        let target_line = if row > 1 {
                            tbl.line_of_row(row - 1)
                        } else {
                            tbl.first_line
                        };
                        self.state.active_apply_table_line_edit(&edit, Some((target_line, 2)));
                        self.schedule_auto_save(cx);
                        cx.notify();
                    }
                }
            }
            "table-delete-col" => {
                if let Some((tbl, row, col)) = table_target {
                    if tbl.col_count() <= 1 {
                        return;
                    }
                    let lines: Vec<String> = self.state.active_document().map(|d| Self::table_lines_slice(d, &tbl)).unwrap_or_default();
                    let lines_refs: Vec<&str> = lines.iter().map(|s| s.as_str()).collect();
                    let mut model = crate::table::TableModel::parse(&tbl, &lines_refs);
                    if model.delete_col(col) {
                        let edit = crate::table::rewrite(&tbl, &model, false, &crate::table::char_width);
                        if let Some(widths) = self.manual_table_col_widths.get_mut(&tbl.first_line) {
                            if col < widths.len() {
                                widths.remove(col);
                            }
                        }
                        self.table_layouts.borrow_mut().remove(&tbl.first_line);
                        let cur_line = tbl.line_of_row(row);
                        self.state.active_apply_table_line_edit(&edit, Some((cur_line, 2)));
                        self.schedule_auto_save(cx);
                        cx.notify();
                    }
                }
            }
            "table-delete-table" => {
                if let Some((tbl, _, _)) = table_target {
                    self.manual_table_col_widths.remove(&tbl.first_line);
                    self.table_layouts.borrow_mut().remove(&tbl.first_line);
                    let edit = crate::table::LineEdit {
                        first_line: tbl.first_line,
                        old_line_count: tbl.last_line - tbl.first_line + 1,
                        new_lines: Vec::new(),
                    };
                    self.state.active_apply_table_line_edit(&edit, Some((tbl.first_line, 0)));
                    self.schedule_auto_save(cx);
                    cx.notify();
                }
            }
            _ => {
                // If it belongs to a plugin, dispatch action callback
                if let Some(pid) = owner {
                    if let Some(rt) = self.plugin_runtimes.iter().find(|r| r.manifest.id == pid) {
                        let _ = rt.host_events_tx.unbounded_send(HostEvent::ExecuteMenuAction {
                            action_id,
                        });
                    }
                }
            }
        }
    }

    /// Renders the editor context menu overlay with cascading submenus.
    pub fn render_editor_context_menu(&self, theme: &Theme, window: &Window, cx: &Context<Self>) -> impl IntoElement {
        if !self.editor_context_menu.is_open {
            return div().into_any_element();
        }

        let menu_x = self.editor_context_menu.position_x;
        let menu_y = self.editor_context_menu.position_y;
        let active_path = self.editor_context_menu.active_path.clone();

        div()
            .id("editor-context-menu-backdrop")
            .absolute()
            .inset_0()
            // Backdrop dismissal
            .child(
                div()
                    .id("editor-context-backdrop-area")
                    .absolute()
                    .inset_0()
                    .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                        this.close_editor_context_menu(cx);
                    }))
                    .on_mouse_down(MouseButton::Right, cx.listener(|this, _, _, cx| {
                        this.close_editor_context_menu(cx);
                    }))
                    .on_scroll_wheel(|_, _, cx| {
                        cx.stop_propagation();
                    }),
            )
            // Primary root menu popup
            .child(self.render_menu_panel(
                &self.editor_context_menu.items,
                menu_x,
                menu_y,
                Vec::new(),
                &active_path,
                MenuOwner::Editor,
                false,
                theme,
                window,
                cx,
            ))
            .into_any_element()
    }

    /// Helper to compute exact total height of a slice of context menu items.
    fn calculate_menu_items_height(items: &[ContextMenuItem]) -> f32 {
        let content_h: f32 = items.iter().map(|it| {
            if it.is_separator {
                9.0
            } else if it.is_label {
                22.0
            } else {
                28.0
            }
        }).sum();
        content_h + 8.0 // 4px top + 4px bottom padding (.p_1())
    }

    /// Panel width for a slice of menu items. Rendering and left-side submenu
    /// placement must share it: a wider estimate would leave a gap between the
    /// parent panel and a submenu opened to the left.
    fn calculate_menu_width(items: &[ContextMenuItem]) -> f32 {
        let max_chars = items.iter().map(|it| it.title.chars().count()).max().unwrap_or(20);
        let has_sub = items.iter().any(|it| it.submenu.as_ref().map(|s| !s.is_empty()).unwrap_or(false));
        let min_w = if has_sub { 280.0 } else { 190.0 };
        (max_chars as f32 * 8.2 + 54.0).max(min_w).min(420.0)
    }

    /// Recursively renders a menu panel and its open submenu child panel (if any).
    pub(crate) fn render_menu_panel(
        &self,
        items: &[ContextMenuItem],
        panel_x: f32,
        panel_y: f32,
        current_path: Vec<usize>,
        active_path: &[usize],
        owner: MenuOwner,
        // Open this panel's submenus to the left, because an ancestor already
        // cascaded left. Keeps a deep menu on one side of the anchor instead
        // of flipping back and covering its own grandparent.
        cascade_left: bool,
        theme: &Theme,
        window: &Window,
        cx: &Context<Self>,
    ) -> Div {
        let vp_size = window.viewport_size();
        let vp_w: f32 = vp_size.width.into();
        let vp_h: f32 = vp_size.height.into();

        // Calculate dynamic width based on the longest item title
        let menu_w = Self::calculate_menu_width(items);
        let panel_h = Self::calculate_menu_items_height(items);

        let clamped_x = panel_x.min(vp_w - menu_w - 12.0).max(8.0);
        let clamped_y = if panel_y + panel_h > vp_h - 12.0 {
            (vp_h - panel_h - 12.0).max(8.0)
        } else {
            panel_y.max(8.0)
        };

        let current_depth = current_path.len();
        let active_child_index = if active_path.len() > current_depth
            && active_path[..current_depth] == current_path[..]
        {
            Some(active_path[current_depth])
        } else {
            None
        };

        // The submenu overlaps the parent panel's padding, so its edge sits
        // flush against the hovered row instead of leaving a gap.
        const SUBMENU_OVERLAP: f32 = 4.0;

        // Which side the open submenu takes, decided before the rows are built
        // so its chevron can point the same way the panel opens.
        let active_sub_left = active_child_index.and_then(|idx| {
            let sub = items.get(idx)?.submenu.as_ref()?;
            if sub.is_empty() {
                return None;
            }
            let child_w = Self::calculate_menu_width(sub);
            let fits_right = clamped_x + menu_w + child_w - SUBMENU_OVERLAP + 12.0 <= vp_w;
            let fits_left = clamped_x - child_w + SUBMENU_OVERLAP >= 8.0;
            Some(if cascade_left {
                fits_left || !fits_right
            } else {
                !fits_right
            })
        });

        let mut panel = div()
            .id(gpui::ElementId::from(gpui::SharedString::from(format!("ctx-menu-panel-{:?}", current_path))))
            .absolute()
            .left(px(clamped_x))
            .top(px(clamped_y))
            .w(px(menu_w))
            .max_h(px((vp_h - clamped_y - 12.0).max(120.0)))
            .overflow_y_scroll()
            .bg(theme.bg_sidebar)
            .border_1()
            .border_color(theme.border)
            .rounded_lg()
            .shadow_xl()
            .p_1()
            .flex()
            .flex_col()
            .cursor(gpui::CursorStyle::Arrow)
            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                cx.stop_propagation();
            })
            .on_mouse_down(MouseButton::Right, |_, _, cx| {
                cx.stop_propagation();
            })
            .on_scroll_wheel(|_, _, cx| {
                cx.stop_propagation();
            });

        for (idx, item) in items.iter().enumerate() {
            if item.is_separator {
                panel = panel.child(
                    div()
                        .my_1()
                        .mx_1()
                        .h(px(1.0))
                        .bg(theme.border_subtle),
                );
                continue;
            }

            if item.is_label {
                panel = panel.child(
                    div()
                        .h(px(22.0))
                        .flex()
                        .items_center()
                        .px_2p5()
                        .text_xs()
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(theme.text_muted)
                        .child(item.title.clone()),
                );
                continue;
            }

            let mut item_path = current_path.clone();
            item_path.push(idx);

            let is_hovered = active_child_index == Some(idx);
            let has_sub = item.submenu.as_ref().map(|s| !s.is_empty()).unwrap_or(false);
            let is_disabled = item.disabled;
            let is_plugin_item = current_depth == 0
                && item
                    .owner_plugin
                    .as_deref()
                    .is_some_and(|owner| !owner.is_empty());

            let row_item = item.clone();
            let hover_path = item_path.clone();

            let row = div()
                .id(gpui::ElementId::from(gpui::SharedString::from(format!("ctx-item-{:?}", item_path))))
                .h(px(MENU_ITEM_HEIGHT))
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .px_2p5()
                .rounded_md()
                .bg(if is_hovered { theme.bg_hover } else { rgba(0x00000000) })
                .when(!is_disabled, |d| {
                    d.cursor_pointer()
                        .hover(|h| h.bg(theme.bg_hover))
                        .on_hover(cx.listener({
                            let p = hover_path.clone();
                            move |this, hovered: &bool, _, cx| {
                                if *hovered {
                                    match owner {
                                        MenuOwner::Editor => {
                                            this.editor_context_menu.active_path = p.clone();
                                        }
                                        MenuOwner::Graph => {
                                            this.graph_context_menu.active_path = p.clone();
                                        }
                                    }
                                    cx.notify();
                                }
                            }
                        }))
                        .on_click(cx.listener({
                            let it = row_item.clone();
                            move |this, _, window, cx| {
                                if !it.submenu.as_ref().map(|s| !s.is_empty()).unwrap_or(false) {
                                    match owner {
                                        MenuOwner::Editor => {
                                            this.handle_context_menu_action(&it, window, cx)
                                        }
                                        MenuOwner::Graph => {
                                            this.handle_graph_menu_action(&it, window, cx)
                                        }
                                    }
                                }
                            }
                        }))
                })
                .when(is_disabled, |d| d.opacity(0.45).cursor_not_allowed())
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .flex_1()
                        .min_w_0()
                        .child({
                            let icon_char = if !item.icon.is_empty() {
                                crate::icons::map_obsidian_icon(&item.icon)
                            } else {
                                icons::ICON_FILE_TEXT
                            };
                            icons::icon(icon_char, 13.0, if is_disabled { theme.text_muted } else { theme.text_secondary })
                        })
                        .child(
                            div()
                                .text_size(px(MENU_ITEM_FONT_SIZE))
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .text_ellipsis()
                                .text_color(if is_disabled { theme.text_muted } else { theme.text_primary })
                                .child(item.title.clone()),
                        ),
                )
                .when(is_plugin_item, |d| {
                    d.child(
                        div()
                            .ml_2()
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .child(icons::icon(
                                icons::ICON_PLUG,
                                12.0,
                                if is_disabled { theme.text_muted } else { theme.text_secondary },
                            )),
                    )
                })
                .when(item.checked, |d| {
                    d.child(
                        div()
                            .ml_2()
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .child(icons::icon(
                                icons::ICON_CHECK,
                                12.0,
                                theme.accent,
                            )),
                    )
                })
                .when(has_sub, |d| {
                    let opens_left =
                        active_sub_left == Some(true) && Some(idx) == active_child_index;
                    d.child(
                        div()
                            .ml_2()
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .child(icons::icon(
                                if opens_left {
                                    icons::ICON_CHEVRON_LEFT
                                } else {
                                    icons::ICON_CHEVRON_RIGHT
                                },
                                11.0,
                                if is_disabled { theme.text_muted } else { theme.text_secondary },
                            )),
                    )
                });

            panel = panel.child(row);
        }

        let mut root_container = div().child(panel);

        // If an active item has a submenu, render the child panel cascading to the right (or left if near screen edge)
        if let Some(child_idx) = active_child_index {
            if let Some(child_item) = items.get(child_idx) {
                if let Some(ref sub_items) = child_item.submenu {
                    if !sub_items.is_empty() {
                        let child_w = Self::calculate_menu_width(sub_items);
                        let child_h = Self::calculate_menu_items_height(sub_items);

                        // Vertical position of hovered parent item inside panel
                        let item_offset_y: f32 = 4.0 + items[..child_idx].iter().map(|it| {
                            if it.is_separator {
                                9.0
                            } else if it.is_label {
                                22.0
                            } else {
                                28.0
                            }
                        }).sum::<f32>();

                        // Align first item of submenu directly with hovered parent item row
                        let ideal_sub_y = clamped_y + item_offset_y - 4.0;
                        let sub_y = if ideal_sub_y + child_h > vp_h - 12.0 {
                            (vp_h - child_h - 12.0).max(8.0)
                        } else {
                            ideal_sub_y.max(8.0)
                        };

                        // The submenu overlaps the parent panel's 4px padding, so its
                        // edge sits flush against the hovered row instead of a gap.
                        let submenu_on_left = active_sub_left.unwrap_or(false);
                        let sub_x = if submenu_on_left {
                            (clamped_x - child_w + SUBMENU_OVERLAP).max(8.0)
                        } else {
                            clamped_x + menu_w - SUBMENU_OVERLAP
                        };

                        let mut next_path = current_path.clone();
                        next_path.push(child_idx);

                        let sub_panel = self.render_menu_panel(
                            sub_items,
                            sub_x,
                            sub_y,
                            next_path,
                            active_path,
                            owner,
                            submenu_on_left,
                            theme,
                            window,
                            cx,
                        );

                        root_container = root_container.child(sub_panel);
                    }
                }
            }
        }

        root_container
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::table::{Align, TableBlock};

    #[test]
    fn test_table_context_menu_items_and_states() {
        let block_multi_col = TableBlock {
            first_line: 0,
            last_line: 2,
            aligns: vec![Align::Left, Align::Center, Align::Right],
        };

        let block_single_col = TableBlock {
            first_line: 0,
            last_line: 2,
            aligns: vec![Align::None],
        };

        // Header row (row = 0) with multiple columns
        let mut app_state = ContextMenuState::default();
        let is_ru = true;
        let mut items = Vec::new();
        let row = 0;
        let _col = 1;
        let tbl = block_multi_col.clone();

        items.push(item("table-copy", if is_ru { "Копировать таблицу".to_string() } else { "Copy table".to_string() }, "copy", false));
        items.push(item("table-merge-cells", if is_ru { "Объединить ячейки".to_string() } else { "Merge cells".to_string() }, "table-merge-cells", true));
        items.push(item("table-split-cells", if is_ru { "Разъединить ячейки".to_string() } else { "Split cells".to_string() }, "table-split-cells", true));
        items.push(item("table-align-left", if is_ru { "Выровнять влево".to_string() } else { "Align left".to_string() }, "align-left", false));
        items.push(item("table-align-center", if is_ru { "По центру".to_string() } else { "Center".to_string() }, "align-center", false));
        items.push(item("table-align-right", if is_ru { "Выровнять вправо".to_string() } else { "Align right".to_string() }, "align-right", false));
        items.push(item("table-delete-row", if is_ru { "Удалить строку".to_string() } else { "Delete row".to_string() }, "table-delete-row", row == 0));
        items.push(item("table-delete-col", if is_ru { "Удалить столбец".to_string() } else { "Delete column".to_string() }, "table-delete-col", tbl.col_count() <= 1));
        items.push(item("table-delete-table", if is_ru { "Удалить таблицу".to_string() } else { "Delete table".to_string() }, "trash", false));

        app_state.items = items;
        assert_eq!(app_state.items.len(), 9);

        // Copy is enabled
        assert!(!app_state.items[0].disabled);
        assert_eq!(app_state.items[0].id, "table-copy");

        // Merge & Split are disabled
        assert!(app_state.items[1].disabled);
        assert_eq!(app_state.items[1].id, "table-merge-cells");
        assert!(app_state.items[2].disabled);
        assert_eq!(app_state.items[2].id, "table-split-cells");

        // Alignments are enabled
        assert!(!app_state.items[3].disabled);
        assert!(!app_state.items[4].disabled);
        assert!(!app_state.items[5].disabled);

        // Row 0 delete is disabled for header
        assert!(app_state.items[6].disabled);
        assert_eq!(app_state.items[6].id, "table-delete-row");

        // Column delete is enabled since 3 columns exist
        assert!(!app_state.items[7].disabled);
        assert_eq!(app_state.items[7].id, "table-delete-col");

        // Delete table is enabled
        assert!(!app_state.items[8].disabled);
        assert_eq!(app_state.items[8].id, "table-delete-table");

        // Test body row (row = 1) and single column table
        let body_row = 1;
        let delete_row_body = item("table-delete-row", "Удалить строку".to_string(), "table-delete-row", body_row == 0);
        assert!(!delete_row_body.disabled);

        let delete_col_single = item("table-delete-col", "Удалить столбец".to_string(), "table-delete-col", block_single_col.col_count() <= 1);
        assert!(delete_col_single.disabled);

        // Verify icon resolution
        assert_eq!(crate::icons::map_obsidian_icon("copy"), crate::icons::ICON_COPY);
        assert_eq!(crate::icons::map_obsidian_icon("table-merge-cells"), crate::icons::ICON_TABLE_MERGE_CELLS);
        assert_eq!(crate::icons::map_obsidian_icon("table-split-cells"), crate::icons::ICON_TABLE_SPLIT_CELLS);
        assert_eq!(crate::icons::map_obsidian_icon("align-left"), crate::icons::ICON_ALIGN_LEFT);
        assert_eq!(crate::icons::map_obsidian_icon("align-center"), crate::icons::ICON_ALIGN_CENTER);
        assert_eq!(crate::icons::map_obsidian_icon("align-right"), crate::icons::ICON_ALIGN_RIGHT);
        assert_eq!(crate::icons::map_obsidian_icon("table-delete-row"), crate::icons::ICON_TABLE_DELETE_ROW);
        assert_eq!(crate::icons::map_obsidian_icon("table-delete-col"), crate::icons::ICON_TABLE_DELETE_COL);
        assert_eq!(crate::icons::map_obsidian_icon("trash"), crate::icons::ICON_TRASH_2);
    }

    #[test]
    fn test_format_context_link_items() {
        assert_eq!(format_context_link("editor-insert-link", "Директор"), "[[Директор]]");
        assert_eq!(format_context_link("editor-insert-link", ""), "[[]]");
        assert_eq!(
            format_context_link("editor-insert-external-link", "Директор"),
            "[Директор](Директор.md)"
        );
        assert_eq!(format_context_link("editor-insert-external-link", ""), "[](.md)");
        assert_eq!(format_context_link("editor-insert-uri", "Привет"), "[Привет](url)");
        assert_eq!(format_context_link("editor-insert-uri", ""), "[](url)");
        assert_eq!(crate::icons::map_obsidian_icon("globe"), crate::icons::ICON_GLOBE);
    }

    #[test]
    fn test_unselected_word_link_wraps_whole_word_without_splitting() {
        let doc_id = crate::workspace::session_core::DocumentId::new();
        let mut doc = crate::document_buffer::DocumentBuffer::new(
            doc_id,
            std::path::PathBuf::from("test.md"),
            "test".to_string(),
            "Привет Директору от Сяоми".to_string(),
            0,
        );
        let mut view = crate::workspace::EditorViewState::new(
            crate::workspace::TabId::new(),
            doc_id,
        );
        // Place caret in the middle of "Директору" ("Привет Дире|ктору от Сяоми").
        view.cursor_offset = "Привет Дире".len();
        view.selection_anchor = None;

        select_word_at_cursor_if_unselected(&mut view, &doc);
        let sel = view.selected_text(&doc).unwrap_or_default();
        assert_eq!(sel, "Директору");

        let repl = format_context_link("editor-insert-external-link", &sel);
        view.replace_selection(&mut doc, &repl);
        assert_eq!(doc.content(), "Привет [Директору](Директору.md) от Сяоми");
    }
}

