//! Obsidian-style template picker modal (`Вставить шаблон`).
//!
//! Lists Markdown templates from `config.templates.folder`, filters as the user
//! types, and inserts the chosen template into the active note with date/time
//! and title placeholder expansion.

use std::path::{Path, PathBuf};

use gpui::{
    div, prelude::*, px, rgba, AppContext, Context, Entity, IntoElement, MouseButton,
    SharedString, Styled, Subscription, Window,
};

use crate::markdown::{build_frontmatter_edit, parse_frontmatter, parse_frontmatter_from_doc, PropertyValue};
use crate::settings::{expand_template_content, vault_relative_path, TemplateContext};
use crate::views::app_view::AppView;
use crate::views::tab_list::{TabEntry, TabListEvent, TabListPopup};

const TEMPLATE_PICKER_WIDTH: f32 = 620.0;
const TEMPLATE_PICKER_MAX_ROWS: usize = 10;

pub struct TemplatePickerState {
    pub popup: Entity<TabListPopup>,
    pub _subscription: Subscription,
    pub paths: Vec<PathBuf>,
}

fn is_markdown_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("md") || e.eq_ignore_ascii_case("markdown"))
}

/// Walks `dir` recursively for `.md` / `.markdown` templates, skipping hidden
/// `.obsidian` / `.trash` / `.git` directories, sorted case-insensitively by name.
pub(crate) fn collect_templates_in_dir(dir: &Path) -> Vec<(String, Option<String>, PathBuf)> {
    fn walk(root: &Path, cur: &Path, out: &mut Vec<(String, Option<String>, PathBuf)>) {
        let Ok(entries) = std::fs::read_dir(cur) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            if path.is_dir() {
                walk(root, &path, out);
            } else if path.is_file() && is_markdown_file(&path) {
                let stem = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or(&name)
                    .to_string();
                let rel_parent = path
                    .parent()
                    .and_then(|p| p.strip_prefix(root).ok())
                    .map(|p| p.to_string_lossy().replace('\\', "/"))
                    .filter(|s| !s.is_empty());
                out.push((stem, rel_parent, path));
            }
        }
    }

    let mut out = Vec::new();
    if dir.is_dir() {
        walk(dir, dir, &mut out);
        out.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()).then_with(|| a.2.cmp(&b.2)));
    }
    out
}

impl AppView {
    /// Opens the Obsidian-style template picker modal populated from `config.templates.folder`.
    pub fn open_template_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.template_picker.is_some() {
            self.close_template_picker(Some(window), cx);
            return;
        }

        self.close_tabs_popup(cx);
        self.close_tab_context_menu(cx);
        self.close_link_picker(Some(window), cx);
        self.close_property_menu(cx);
        self.commit_active_property_edit(cx);
        self.more_options_menu.is_open = false;
        self.file_context_menu.is_open = false;
        self.folder_context_menu.is_open = false;
        self.graph_context_menu.is_open = false;
        if self.command_palette.is_open {
            self.close_command_palette(window, cx);
        }
        if self.search_dialog.is_open {
            self.close_search_dialog(window, cx);
        }
        if self.plugin_catalog.is_open {
            self.close_plugin_catalog(window, cx);
        }

        let templates = self
            .state
            .workspace_path
            .as_deref()
            .map(|root| {
                let dir = vault_relative_path(root, &self.config.templates.folder);
                collect_templates_in_dir(&dir)
            })
            .unwrap_or_default();

        let paths: Vec<PathBuf> = templates.iter().map(|(_, _, p)| p.clone()).collect();
        let entries: Vec<TabEntry> = templates
            .into_iter()
            .enumerate()
            .map(|(id, (title, subtitle, _))| TabEntry {
                id,
                title: SharedString::from(title),
                subtitle: subtitle.map(SharedString::from),
                icon: crate::icons::ICON_FILE_TEXT,
                font_family: None,
                dot_color: None,
                trailing_icon: None,
            })
            .collect();

        let placeholder = self.t("app.template_picker_placeholder");
        let empty_label = self.t("app.template_picker_empty");
        let is_ru = self.config.ui.language.starts_with("ru");
        let (nav_hint, use_hint, cancel_hint) = if is_ru {
            ("навигация", "использовать", "отмена")
        } else {
            ("navigate", "use", "dismiss")
        };
        let theme = self.theme.clone();
        let row_h = 38.0;
        let popup = cx.new(|cx| {
            TabListPopup::new(
                entries,
                None,
                theme,
                None,
                Some(px(row_h * TEMPLATE_PICKER_MAX_ROWS as f32)),
                Some(50.0),
                cx,
            )
            .with_width(px(TEMPLATE_PICKER_WIDTH))
            .with_search(placeholder)
            .without_icons()
            .with_no_matches_label(empty_label)
            .with_row_height(row_h)
            .as_palette_modal()
            .with_footer_hints(nav_hint, use_hint, cancel_hint)
        });

        let subscription = cx.subscribe_in(
            &popup,
            window,
            |this, _popup, event: &TabListEvent, window, cx| match event {
                TabListEvent::Activate(id) => {
                    let chosen_path = this
                        .template_picker
                        .as_ref()
                        .and_then(|s| s.paths.get(*id).cloned());
                    this.close_template_picker(Some(window), cx);
                    if let Some(path) = chosen_path {
                        this.insert_template_from_path(&path, window, cx);
                    }
                }
                TabListEvent::Dismiss => {
                    this.close_template_picker(Some(window), cx);
                }
                TabListEvent::FoldTabs
                | TabListEvent::BookmarkTabs
                | TabListEvent::CloseAllTabs => {}
            },
        );

        let focus_handle = popup.read(cx).focus_handle();
        self.template_picker = Some(TemplatePickerState {
            popup,
            _subscription: subscription,
            paths,
        });
        window.focus(&focus_handle);
        cx.notify();
    }

    pub fn close_template_picker(
        &mut self,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        if self.template_picker.take().is_some() {
            if let Some(w) = window {
                w.focus(&self.focus_handle);
            }
            cx.notify();
        }
    }

    /// Reads, expands, and inserts the chosen template into the active document,
    /// merging frontmatter properties cleanly if present.
    pub(crate) fn insert_template_from_path(
        &mut self,
        template_path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Ok(raw) = std::fs::read_to_string(template_path) else {
            return;
        };
        if self.state.active_document().is_none() {
            self.create_new_note(window, cx);
        }
        let Some((note_title, note_path)) = self
            .state
            .active_document()
            .map(|d| (d.title.clone(), d.path.clone()))
        else {
            return;
        };
        let note_folder = self
            .state
            .workspace_path
            .as_deref()
            .and_then(|root| note_path.parent()?.strip_prefix(root).ok())
            .map(|rel| rel.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default();
        let now = time::OffsetDateTime::now_local()
            .unwrap_or_else(|_| time::OffsetDateTime::now_utc());
        let expanded = expand_template_content(
            &raw,
            &TemplateContext {
                title: &note_title,
                folder: &note_folder,
                now,
                date_format: &self.config.templates.date_format,
                time_format: &self.config.templates.time_format,
            },
        );
        if expanded.is_empty() {
            return;
        }

        let tpl_fm = parse_frontmatter(&expanded);
        let has_doc_fm = self
            .state
            .active_document()
            .and_then(parse_frontmatter_from_doc)
            .is_some();

        let body_to_insert = if let Some(tpl_block) = tpl_fm {
            let needs_merge = has_doc_fm
                || self
                    .state
                    .active_view()
                    .is_some_and(|v| v.cursor_offset > 0);
            if needs_merge {
                let mut merged = self
                    .state
                    .active_document()
                    .and_then(parse_frontmatter_from_doc)
                    .map(|b| b.properties)
                    .unwrap_or_default();
                for prop in tpl_block.properties {
                    if let Some(existing) = merged
                        .iter_mut()
                        .find(|p| p.key.eq_ignore_ascii_case(&prop.key))
                    {
                        let empty_existing = matches!(existing.value, PropertyValue::Empty)
                            || matches!(&existing.value, PropertyValue::List(v) if v.is_empty());
                        if empty_existing {
                            existing.prop_type = prop.prop_type;
                            existing.value = prop.value;
                        }
                    } else {
                        merged.push(prop);
                    }
                }
                if let Some((view, doc)) = self.state.active_view_and_doc_mut() {
                    let (fm_range, fm_repl) = build_frontmatter_edit(doc, &merged);
                    if !fm_range.is_empty() || !fm_repl.is_empty() {
                        let fm_len_old = fm_range.len();
                        let fm_len_new = fm_repl.len();
                        let old_cursor = view.cursor_offset;
                        let adj_cursor = if old_cursor >= fm_range.end {
                            old_cursor - fm_len_old + fm_len_new
                        } else {
                            fm_range.start + fm_len_new
                        };
                        let (_, note_edit, edit_event) =
                            view.replace_range(doc, fm_range, fm_repl, adj_cursor);
                        view.visual_cache_dirty = true;
                        self.state.dispatch_edit_event(&edit_event, &note_edit);
                    }
                }
                expanded
                    .get(tpl_block.clear_end_byte..)
                    .unwrap_or("")
                    .to_string()
            } else {
                expanded
            }
        } else {
            expanded
        };

        if !body_to_insert.is_empty() {
            if let Some((view, doc)) = self.state.active_view_and_doc_mut() {
                let doc_len = doc.len();
                let range = view.selection_range(doc_len).unwrap_or_else(|| {
                    let c = view.cursor_offset.min(doc_len);
                    c..c
                });
                let new_cursor = range.start + body_to_insert.len();
                let (_, note_edit, edit_event) =
                    view.replace_range(doc, range, body_to_insert, new_cursor);
                view.visual_cache_dirty = true;
                self.state.dispatch_edit_event(&edit_event, &note_edit);
            }
        }

        self.properties_state.doc_cache.borrow_mut().take();
        self.clamp_cursor_past_hidden_frontmatter();
        self.schedule_auto_save(cx);
        window.focus(&self.focus_handle);
        cx.notify();
    }

    /// Renders the centered Obsidian-style template picker modal overlay.
    pub(crate) fn render_template_picker(&self, cx: &Context<Self>) -> Option<gpui::AnyElement> {
        let state = self.template_picker.as_ref()?;
        let popup = state.popup.clone();

        Some(
            gpui::deferred(
                div()
                    .id("template-picker-backdrop")
                    .absolute()
                    .inset_0()
                    .bg(rgba(0x00000066))
                    .flex()
                    .items_center()
                    .justify_center()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, window, cx| {
                            this.close_template_picker(Some(window), cx);
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(|this, _, window, cx| {
                            this.close_template_picker(Some(window), cx);
                        }),
                    )
                    .on_scroll_wheel(|_, _, cx| {
                        cx.stop_propagation();
                    })
                    .child(
                        div()
                            .id("template-picker-frame")
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                            .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
                            .child(popup),
                    ),
            )
            .with_priority(1002)
            .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collects_templates_recursively_skipping_hidden_dirs() {
        let dir = std::env::temp_dir().join(format!("aquilum_tpl_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(".obsidian")).unwrap();
        std::fs::create_dir_all(dir.join("Работа")).unwrap();
        std::fs::write(dir.join("Сегодня.md"), "Today").unwrap();
        std::fs::write(dir.join("Анализ.md"), "Analysis").unwrap();
        std::fs::write(dir.join("Работа").join("Фирма.md"), "Company").unwrap();
        std::fs::write(dir.join(".obsidian").join("ignore.md"), "Ignore").unwrap();

        let items = collect_templates_in_dir(&dir);
        let _ = std::fs::remove_dir_all(&dir);

        let names: Vec<(&str, Option<&str>)> = items
            .iter()
            .map(|(n, sub, _)| (n.as_str(), sub.as_deref()))
            .collect();
        assert_eq!(
            names,
            vec![
                ("Анализ", None),
                ("Сегодня", None),
                ("Фирма", Some("Работа")),
            ]
        );
    }

    #[test]
    fn expands_title_date_time_and_custom_date_tokens() {
        let now = time::PrimitiveDateTime::new(
            time::Date::from_calendar_date(2026, time::Month::November, 27).unwrap(),
            time::Time::from_hms(16, 5, 0).unwrap(),
        )
        .assume_utc();

        let expanded = expand_template_content(
            "# {{title}}\nДата: {{date}} {{time}} ({{DD}}.{{MM}}.{{YYYY}}) | {{date:DD.MM.YYYY}} | {{yesterday}}",
            &TemplateContext {
                title: "Человек",
                folder: "Люди",
                now,
                date_format: "YYYY-MM-DD",
                time_format: "HH:mm",
            },
        );
        assert_eq!(
            expanded,
            "# Человек\nДата: 2026-11-27 16:05 (27.11.2026) | 27.11.2026 | 2026-11-26"
        );
    }
}
