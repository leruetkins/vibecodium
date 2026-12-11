//! Confirmation modal shown when removing an image from a note, asking
//! whether the backing image file should also be deleted from disk.

use std::path::{Path, PathBuf};

use gpui::{
    div, prelude::*, px, rgb, rgba, Context, IntoElement, MouseButton, MouseDownEvent,
    SharedString, Styled, Window,
};

use crate::document_buffer::DocumentId;
use crate::icons;
use crate::images;
use crate::markdown::percent_decode;
use crate::theme::Theme;
use crate::views::app_view::{lexical_normalize, AppView};
use crate::views::notification::NotificationType;

#[derive(Debug, Clone)]
pub struct DeleteImageModalState {
    pub doc_id: DocumentId,
    pub note_path: PathBuf,
    pub line: usize,
    pub target: String,
    pub image_path: PathBuf,
    pub file_name: String,
    pub display_path: String,
    pub referenced_elsewhere: bool,
}

fn clean_markdown_target(raw: &str) -> String {
    let trimmed = raw.trim();
    let without_angles = if let Some(rest) = trimmed.strip_prefix('<') {
        if let Some(end_angle) = rest.find('>') {
            rest[..end_angle].trim()
        } else {
            rest.trim()
        }
    } else if let Some(quote) = trimmed.chars().last().filter(|&c| c == '"' || c == '\'') {
        let mut stripped = trimmed;
        for (idx, ch) in trimmed.char_indices() {
            if ch == quote
                && idx > 0
                && idx < trimmed.len() - quote.len_utf8()
                && trimmed[..idx].chars().last().is_some_and(char::is_whitespace)
            {
                stripped = trimmed[..idx].trim_end();
                break;
            }
        }
        stripped
    } else {
        trimmed
    };
    let path_part = without_angles
        .trim_matches('"')
        .trim_matches('\'')
        .split('#')
        .next()
        .unwrap_or("")
        .trim();
    percent_decode(path_part)
}

fn resolve_local_image_path(
    vault_root: Option<&Path>,
    note_path: &Path,
    folder: &str,
    reference: &images::ImageReference,
) -> Option<PathBuf> {
    let cleaned = if reference.wiki {
        reference.target.trim().trim_matches('"').to_string()
    } else {
        clean_markdown_target(&reference.target)
    };
    let accept_candidate = |candidate: PathBuf| -> Option<PathBuf> {
        let normalized = lexical_normalize(&candidate);
        if let Some(root) = vault_root {
            if !normalized.starts_with(root) {
                return None;
            }
        }
        normalized.is_file().then_some(normalized)
    };

    if !cleaned.is_empty() {
        if let Some(found) = images::resolve_attachment(vault_root, note_path, folder, &cleaned) {
            if let Some(valid) = accept_candidate(found) {
                return Some(valid);
            }
        }
    }
    if cleaned != reference.target {
        if let Some(found) =
            images::resolve_attachment(vault_root, note_path, folder, &reference.target)
        {
            if let Some(valid) = accept_candidate(found) {
                return Some(valid);
            }
        }
    }
    if reference.wiki || cleaned.is_empty() {
        return None;
    }

    let rel = Path::new(&cleaned);
    if rel.is_absolute() {
        return rel.is_file().then(|| lexical_normalize(rel));
    }

    let bases = [note_path.parent(), vault_root];
    for base in bases.into_iter().flatten() {
        if let Some(valid) = accept_candidate(base.join(rel)) {
            return Some(valid);
        }
    }
    None
}

fn format_display_path(
    image_path: &Path,
    vault_root: Option<&Path>,
    note_path: &Path,
    file_name: &str,
) -> String {
    if let Some(root) = vault_root {
        if let Ok(rel) = image_path.strip_prefix(root) {
            return rel.to_string_lossy().replace('\\', "/");
        }
    }
    if let Some(parent) = note_path.parent() {
        if let Ok(rel) = image_path.strip_prefix(parent) {
            return rel.to_string_lossy().replace('\\', "/");
        }
    }
    if file_name.is_empty() {
        image_path.to_string_lossy().replace('\\', "/")
    } else {
        file_name.to_string()
    }
}

pub(crate) fn build_delete_image_modal_state(
    doc_id: DocumentId,
    note_path: &Path,
    line: usize,
    line_text: &str,
    vault_root: Option<&Path>,
    folder: &str,
) -> Option<DeleteImageModalState> {
    let reference = images::parse_image_reference(line_text)?;
    let image_path = resolve_local_image_path(vault_root, note_path, folder, &reference)?;
    let file_name = image_path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| reference.target.clone());
    let display_path = format_display_path(&image_path, vault_root, note_path, &file_name);
    let referenced_elsewhere = vault_root.is_some_and(|root| {
        images::referenced_elsewhere(root, &reference.target, &[note_path])
            || (file_name != reference.target
                && images::referenced_elsewhere(root, &file_name, &[note_path]))
    });

    Some(DeleteImageModalState {
        doc_id,
        note_path: note_path.to_path_buf(),
        line,
        target: reference.target,
        image_path,
        file_name,
        display_path,
        referenced_elsewhere,
    })
}

pub(crate) fn delete_image_and_sidecar(image_path: &Path) -> Result<(), String> {
    if image_path.is_file() {
        std::fs::remove_file(image_path).map_err(|err| err.to_string())?;
    }
    let sidecar = images::edit_path(image_path);
    if sidecar.is_file() {
        let _ = std::fs::remove_file(sidecar);
    }
    Ok(())
}

impl AppView {
    /// Entry point for explicit image deletion (Delete/Backspace key, editor
    /// context menu, or image toolbar). Prompts to delete the local backing
    /// file when one exists; removes broken or remote links immediately.
    pub fn request_delete_image_at_line(&mut self, line: usize, cx: &mut Context<Self>) {
        self.editor_context_menu.is_open = false;
        self.editor_context_menu.active_path.clear();
        self.image_popover = None;

        let Some(doc) = self.state.active_document() else {
            return;
        };
        let doc_id = doc.id;
        let note_path = doc.path.clone();
        let line_text = doc.line_text(line);
        let vault_root = self.state.workspace_path.as_deref();
        let folder = self.config.files.folder.as_str();

        if let Some(modal) = build_delete_image_modal_state(
            doc_id,
            &note_path,
            line,
            &line_text,
            vault_root,
            folder,
        ) {
            self.delete_image_modal = Some(modal);
            cx.notify();
            return;
        }

        self.delete_image_at_line(line, cx);
    }

    pub fn close_delete_image_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.delete_image_modal.take().is_some() {
            window.focus(&self.focus_handle);
            cx.notify();
        }
    }

    pub fn confirm_delete_image_modal(
        &mut self,
        delete_file: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(state) = self.delete_image_modal.take() else {
            return;
        };

        if self.state.active_doc_id() == Some(state.doc_id) {
            self.delete_image_at_line(state.line, cx);
        }

        if delete_file {
            if let Err(err) = delete_image_and_sidecar(&state.image_path) {
                self.push_notification(
                    NotificationType::Error,
                    None,
                    crate::i18n::t_args(
                        "app.delete_image_modal.delete_error",
                        &self.config.ui.language,
                        &[("error", &err)],
                    ),
                    Some(6000),
                    cx,
                );
            } else {
                images::release_cut(&state.note_path, &state.target);
                images::invalidate_resolution();
                images::invalidate_index();
                images::invalidate_ref_index();
                self.reload_file_tree_async(cx);
            }
        } else {
            // Protect the removed reference so auto-trash on save does not
            // silently move the file to `.trash` after the user chose to keep it.
            images::protect_cut(&state.note_path, &state.target);
        }

        window.focus(&self.focus_handle);
        cx.notify();
    }

    pub(crate) fn handle_delete_image_modal_key(
        &mut self,
        event: &gpui::KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.keystroke.key == "escape" {
            self.close_delete_image_modal(window, cx);
        }
    }

    pub fn render_delete_image_modal(&self, theme: &Theme, cx: &Context<Self>) -> gpui::AnyElement {
        let Some(state) = self.delete_image_modal.as_ref() else {
            return div().into_any_element();
        };

        let lang = self.config.ui.language.as_str();
        let danger_bg = if theme.is_dark {
            rgb(0xe05252)
        } else {
            rgb(0xc93b3b)
        };
        let danger_hover_bg = if theme.is_dark {
            rgb(0xe86868)
        } else {
            rgb(0xd94848)
        };

        let mut panel = div()
            .id("delete-image-modal-panel")
            .w(px(460.0))
            .flex()
            .flex_col()
            .gap(px(10.0))
            .p(px(16.0))
            .rounded_lg()
            .bg(theme.bg_card)
            .border_1()
            .border_color(theme.border)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _, _, cx| {
                    cx.stop_propagation();
                }),
            )
            // Header
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.0))
                            .child(icons::icon(icons::ICON_IMAGE, 16.0, theme.accent))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme.text_primary)
                                    .child(crate::i18n::t("app.delete_image_modal.title", lang)),
                            ),
                    )
                    .child(self.image_close_button(
                        "delete-image-close-x",
                        theme,
                        cx.listener(|this, _, window, cx| {
                            this.close_delete_image_modal(window, cx);
                        }),
                    )),
            )
            // Question body
            .child(
                div()
                    .text_xs()
                    .text_color(theme.text_muted)
                    .child(crate::i18n::t_args(
                        "app.delete_image_modal.subtitle",
                        lang,
                        &[("name", &state.file_name)],
                    )),
            )
            // Target path badge
            .child(
                div()
                    .min_h(px(26.0))
                    .px(px(8.0))
                    .py(px(4.0))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .rounded_sm()
                    .bg(theme.bg_sidebar)
                    .border_1()
                    .border_color(theme.border_subtle)
                    .child(icons::icon(icons::ICON_IMAGE, 13.0, theme.text_muted))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_xs()
                            .text_color(theme.text_secondary)
                            .truncate()
                            .child(state.display_path.clone()),
                    ),
            );

        if state.referenced_elsewhere {
            panel = panel.child(
                div()
                    .px(px(8.0))
                    .py(px(6.0))
                    .rounded_sm()
                    .bg(rgba(0xe5a50a22))
                    .border_1()
                    .border_color(rgba(0xe5a50a66))
                    .text_xs()
                    .text_color(theme.text_primary)
                    .child(crate::i18n::t(
                        "app.delete_image_modal.referenced_warning",
                        lang,
                    )),
            );
        }

        // Footer: Cancel, Keep file (remove link only), Delete file
        panel = panel.child(
            div()
                .flex()
                .flex_row()
                .justify_end()
                .gap(px(8.0))
                .pt(px(2.0))
                .child(self.delete_image_modal_button(
                    "delete-image-cancel",
                    crate::i18n::t("common.cancel", lang),
                    theme.bg_sidebar,
                    theme.bg_hover,
                    theme.border,
                    theme.text_secondary,
                    cx.listener(|this, _, window, cx| {
                        cx.stop_propagation();
                        this.close_delete_image_modal(window, cx);
                    }),
                ))
                .child(self.delete_image_modal_button(
                    "delete-image-keep-file",
                    crate::i18n::t("app.delete_image_modal.keep_file", lang),
                    theme.bg_sidebar,
                    theme.bg_hover,
                    theme.border,
                    theme.text_secondary,
                    cx.listener(|this, _, window, cx| {
                        cx.stop_propagation();
                        this.confirm_delete_image_modal(false, window, cx);
                    }),
                ))
                .child(self.delete_image_modal_button(
                    "delete-image-confirm-delete",
                    crate::i18n::t("app.delete_image_modal.delete_file", lang),
                    danger_bg,
                    danger_hover_bg,
                    danger_bg,
                    theme.text_on_accent,
                    cx.listener(|this, _, window, cx| {
                        cx.stop_propagation();
                        this.confirm_delete_image_modal(true, window, cx);
                    }),
                )),
        );

        div()
            .id("delete-image-backdrop")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x00000059))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.close_delete_image_modal(window, cx);
                }),
            )
            .child(panel)
            .into_any_element()
    }

    fn delete_image_modal_button(
        &self,
        id: &'static str,
        label: String,
        bg: gpui::Rgba,
        hover_bg: gpui::Rgba,
        border: gpui::Rgba,
        text_color: gpui::Rgba,
        listener: impl Fn(&MouseDownEvent, &mut Window, &mut gpui::App) + 'static,
    ) -> gpui::Stateful<gpui::Div> {
        div()
            .id(gpui::ElementId::Name(SharedString::from(id)))
            .h(px(28.0))
            .px(px(12.0))
            .flex()
            .items_center()
            .rounded_md()
            .bg(bg)
            .border_1()
            .border_color(border)
            .text_xs()
            .font_weight(gpui::FontWeight::MEDIUM)
            .text_color(text_color)
            .cursor_pointer()
            .hover(move |h| h.bg(hover_bg))
            .on_mouse_down(MouseButton::Left, listener)
            .child(label)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_vault(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "aquilum-delete-img-modal-{name}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn resolves_wiki_and_relative_markdown_images_for_modal() {
        let root = temp_vault("resolve");
        let note_path = root.join("notes").join("alpha.md");
        fs::create_dir_all(note_path.parent().unwrap()).unwrap();
        fs::write(&note_path, "![[shot.png|200]]\n").unwrap();

        let att_dir = note_path.parent().unwrap().join("attachments");
        fs::create_dir_all(&att_dir).unwrap();
        let wiki_img = att_dir.join("shot.png");
        fs::write(&wiki_img, b"png").unwrap();

        let sub_dir = root.join("assets");
        fs::create_dir_all(&sub_dir).unwrap();
        let md_img = sub_dir.join("my pic.jpg");
        fs::write(&md_img, b"jpg").unwrap();

        let wiki_state = build_delete_image_modal_state(
            DocumentId::from_u64(1),
            &note_path,
            0,
            "![[shot.png|200]]",
            Some(&root),
            "attachments",
        )
        .expect("wiki image should build modal state");
        assert_eq!(wiki_state.file_name, "shot.png");
        assert_eq!(wiki_state.display_path, "notes/attachments/shot.png");
        assert!(!wiki_state.referenced_elsewhere);

        let md_state = build_delete_image_modal_state(
            DocumentId::from_u64(1),
            &note_path,
            1,
            "![alt](../assets/my%20pic.jpg \"caption\")",
            Some(&root),
            "attachments",
        )
        .expect("markdown image should build modal state");
        assert_eq!(md_state.file_name, "my pic.jpg");
        assert_eq!(md_state.display_path, "assets/my pic.jpg");

        // Remote or missing image returns None so link-only cleanup happens immediately.
        assert!(build_delete_image_modal_state(
            DocumentId::from_u64(1),
            &note_path,
            2,
            "![remote](https://example.com/a.png)",
            Some(&root),
            "attachments",
        )
        .is_none());
        assert!(build_delete_image_modal_state(
            DocumentId::from_u64(1),
            &note_path,
            3,
            "![[missing.png]]",
            Some(&root),
            "attachments",
        )
        .is_none());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn detects_other_note_references_and_deletes_sidecar() {
        let root = temp_vault("refs-and-delete");
        let note_a = root.join("a.md");
        let note_b = root.join("b.md");
        let att_dir = root.join("attachments");
        fs::create_dir_all(&att_dir).unwrap();
        let img = att_dir.join("shared.png");
        fs::write(&img, b"img").unwrap();
        let sidecar = images::edit_path(&img);
        fs::write(&sidecar, b"{}").unwrap();
        fs::write(&note_a, "![[shared.png]]\n").unwrap();
        fs::write(&note_b, "See also ![[shared.png]]\n").unwrap();

        let state = build_delete_image_modal_state(
            DocumentId::from_u64(7),
            &note_a,
            0,
            "![[shared.png]]",
            Some(&root),
            "attachments",
        )
        .expect("shared image state should exist");
        assert!(state.referenced_elsewhere);

        delete_image_and_sidecar(&state.image_path).unwrap();
        assert!(!img.exists());
        assert!(!sidecar.exists());

        let _ = fs::remove_dir_all(&root);
    }
}
