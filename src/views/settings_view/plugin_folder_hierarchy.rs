//! Settings subtab for the built-in `folder-hierarchy` Core Plugin.

use gpui::{div, prelude::*, Context, Window};

use crate::icons;
use crate::plugins::folder_hierarchy::{
    load_plugin_data, save_plugin_data, BuilderMode, LinkFormat,
};

use super::tab::SettingsTab;
use super::SettingsView;

impl SettingsView {
    pub(super) fn render_folder_hierarchy_settings(
        &self,
        window: &Window,
        cx: &Context<Self>,
    ) -> gpui::Div {
        let theme = &self.theme;
        let vault_root = self
            .weak_app
            .upgrade()
            .and_then(|a| a.read(cx).state.vault.as_ref().map(|v| v.root.clone()));
        let data = load_plugin_data(vault_root.as_deref());
        let current_format = data.settings.link_format;

        let back_btn = div()
            .id("btn-fh-back-to-core-plugins")
            .flex()
            .flex_row()
            .items_center()
            .gap_1p5()
            .px_3()
            .py_1p5()
            .rounded_md()
            .bg(theme.bg_hover)
            .cursor_pointer()
            .hover(|h| h.bg(theme.border))
            .child(icons::icon(icons::ICON_ARROW_LEFT, 14.0, theme.text_secondary))
            .child(
                div()
                    .text_xs()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(theme.text_primary)
                    .child(self.t("settings.folder_hierarchy.back")),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.commit_text_fields_if_editing(cx);
                this.settings_tab = SettingsTab::CorePlugins;
                cx.notify();
            }));

        let header = div()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .text_lg()
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(theme.text_primary)
                    .child(self.t("settings.folder_hierarchy.title")),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(theme.text_muted)
                    .child(self.t("settings.folder_hierarchy.desc")),
            );

        let status_banner = self.folder_hierarchy_status_msg.as_ref().map(|msg| {
            div()
                .px_3()
                .py_2()
                .rounded_md()
                .bg(theme.bg_hover)
                .border_1()
                .border_color(theme.accent)
                .text_xs()
                .text_color(theme.accent)
                .child(msg.clone())
        });

        let format_btn = |id: &'static str, fmt: LinkFormat, label: String| {
            let active = current_format == fmt;
            div()
                .id(id)
                .px_2p5()
                .py_1()
                .rounded_sm()
                .cursor_pointer()
                .when(active, |s| s.bg(theme.accent).text_color(theme.text_on_accent))
                .when(!active, |s| {
                    s.text_color(theme.text_muted)
                        .hover(|h| h.bg(theme.bg_hover))
                })
                .text_xs()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.folder_hierarchy_set_format(fmt, cx);
                }))
        };

        let format_control = div()
            .flex()
            .flex_row()
            .gap_1()
            .bg(theme.bg_sidebar)
            .p_0p5()
            .rounded_md()
            .border_1()
            .border_color(theme.border)
            .child(format_btn(
                "fh-cfg-fmt-md-enc",
                LinkFormat::MarkdownEncoded,
                self.t("settings.folder_hierarchy.format_markdown_encoded"),
            ))
            .child(format_btn(
                "fh-cfg-fmt-md-plain",
                LinkFormat::MarkdownPlain,
                self.t("settings.folder_hierarchy.format_markdown_plain"),
            ))
            .child(format_btn(
                "fh-cfg-fmt-wiki",
                LinkFormat::Wikilink,
                self.t("settings.folder_hierarchy.format_wikilink"),
            ));

        let exclude_control = self.render_inline_text_input(
            "fh-cfg-exclude-input",
            &self.folder_hierarchy_exclude_input.input,
            &self.folder_hierarchy_exclude_input.focus_handle,
            280.0,
            window,
            cx,
            |s| &mut s.folder_hierarchy_exclude_input.input,
            |s| &mut s.folder_hierarchy_exclude_input.input.blink,
            |s: &mut SettingsView, cx: &mut Context<SettingsView>| {
                s.folder_hierarchy_exclude_input.editing = true;
                s.folder_hierarchy_exclude_input.edit_origin =
                    s.folder_hierarchy_exclude_input.input.text().to_string();
                let _ = cx;
            },
            |s: &mut SettingsView, cx: &mut Context<SettingsView>| {
                s.commit_folder_hierarchy_exclusions(cx);
            },
            |s: &mut SettingsView, cx: &mut Context<SettingsView>| {
                s.cancel_folder_hierarchy_exclusions(cx);
            },
        );

        let auto_link_control = div()
            .id("fh-cfg-auto-link-toggle")
            .cursor_pointer()
            .child(self.render_toggle_switch(data.settings.auto_link_new_files))
            .on_click(cx.listener(|this, _, _, cx| {
                this.folder_hierarchy_toggle_auto_link(cx);
            }));

        let behavior_card = self.render_settings_card(
            &self.t("settings.folder_hierarchy.section_behavior"),
            vec![
                self.render_setting_row_with_id(
                    Some("folderHierarchy.autoLinkNewFiles"),
                    &self.t("settings.folder_hierarchy.auto_link_new_files"),
                    Some(&self.t("settings.folder_hierarchy.auto_link_new_files_desc")),
                    auto_link_control,
                    cx,
                ),
                self.render_setting_row_with_id(
                    Some("folderHierarchy.linkFormat"),
                    &self.t("settings.folder_hierarchy.link_format"),
                    Some(&self.t("settings.folder_hierarchy.link_format_desc")),
                    format_control,
                    cx,
                ),
                self.render_setting_row_with_id(
                    Some("folderHierarchy.excludeFolders"),
                    &self.t("settings.folder_hierarchy.exclude_folders"),
                    Some(&self.t("settings.folder_hierarchy.exclude_folders_desc")),
                    exclude_control,
                    cx,
                ),
            ],
        );

        let actions_bar = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .child(
                div()
                    .id("fh-cfg-open-build")
                    .px_3()
                    .py_1p5()
                    .rounded_md()
                    .bg(theme.accent)
                    .cursor_pointer()
                    .hover(|h| h.bg(theme.accent_hover))
                    .text_xs()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(theme.text_on_accent)
                    .child(self.t("settings.folder_hierarchy.open_build"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.folder_hierarchy_launch_modal(BuilderMode::Build, cx);
                    })),
            )
            .child(
                div()
                    .id("fh-cfg-open-remove")
                    .px_3()
                    .py_1p5()
                    .rounded_md()
                    .bg(theme.bg_hover)
                    .border_1()
                    .border_color(theme.border)
                    .cursor_pointer()
                    .hover(|h| h.bg(theme.border))
                    .text_xs()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(theme.text_primary)
                    .child(self.t("settings.folder_hierarchy.open_remove"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.folder_hierarchy_launch_modal(BuilderMode::Remove, cx);
                    })),
            );

        let actions_card = self.render_settings_card(
            &self.t("settings.folder_hierarchy.actions"),
            vec![self.render_setting_row_with_id(
                None,
                &self.t("settings.folder_hierarchy.title"),
                None,
                actions_bar,
                cx,
            )],
        );

        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(div().flex().child(back_btn))
            .child(header)
            .children(status_banner)
            .child(behavior_card)
            .child(actions_card)
    }

    fn folder_hierarchy_set_format(&mut self, fmt: LinkFormat, cx: &mut Context<Self>) {
        let Some(root) = self
            .weak_app
            .upgrade()
            .and_then(|a| a.read(cx).state.vault.as_ref().map(|v| v.root.clone()))
        else {
            return;
        };
        let mut data = load_plugin_data(Some(&root));
        data.settings.link_format = fmt;
        data.has_saved_settings = true;
        if let Err(err) = save_plugin_data(&root, &data) {
            self.folder_hierarchy_status_msg = Some(err);
        } else {
            self.folder_hierarchy_status_msg = Some(self.t("settings.folder_hierarchy.saved"));
        }
        cx.notify();
    }

    fn folder_hierarchy_toggle_auto_link(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self
            .weak_app
            .upgrade()
            .and_then(|a| a.read(cx).state.vault.as_ref().map(|v| v.root.clone()))
        else {
            return;
        };
        let mut data = load_plugin_data(Some(&root));
        data.settings.auto_link_new_files = !data.settings.auto_link_new_files;
        data.has_saved_settings = true;
        if let Err(err) = save_plugin_data(&root, &data) {
            self.folder_hierarchy_status_msg = Some(err);
        } else {
            self.folder_hierarchy_status_msg = Some(self.t("settings.folder_hierarchy.saved"));
        }
        cx.notify();
    }

    pub(super) fn commit_folder_hierarchy_exclusions(&mut self, cx: &mut Context<Self>) {
        self.folder_hierarchy_exclude_input.editing = false;
        self.folder_hierarchy_exclude_input.input.selection_anchor = None;
        self.folder_hierarchy_exclude_input.input.is_mouse_selecting = false;
        self.folder_hierarchy_exclude_input.input.disable_blink(cx);

        let raw = self
            .folder_hierarchy_exclude_input
            .input
            .text()
            .to_string();
        let parsed: Vec<String> = raw
            .split([',', '\n', '\r'])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .collect();
        let normalized = parsed.join(", ");
        self.folder_hierarchy_exclude_input
            .input
            .set_text(normalized);

        if let Some(root) = self
            .weak_app
            .upgrade()
            .and_then(|a| a.read(cx).state.vault.as_ref().map(|v| v.root.clone()))
        {
            let mut data = load_plugin_data(Some(&root));
            data.settings.exclude_folders = parsed;
            data.has_saved_settings = true;
            if let Err(err) = save_plugin_data(&root, &data) {
                self.folder_hierarchy_status_msg = Some(err);
            } else {
                self.folder_hierarchy_status_msg = Some(self.t("settings.folder_hierarchy.saved"));
            }
        }
        cx.notify();
    }

    fn cancel_folder_hierarchy_exclusions(&mut self, cx: &mut Context<Self>) {
        let origin = self.folder_hierarchy_exclude_input.edit_origin.clone();
        self.folder_hierarchy_exclude_input.input.set_text(origin);
        self.folder_hierarchy_exclude_input.input.selection_anchor = None;
        self.folder_hierarchy_exclude_input.input.is_mouse_selecting = false;
        self.folder_hierarchy_exclude_input.input.disable_blink(cx);
        self.folder_hierarchy_exclude_input.editing = false;
        cx.notify();
    }

    fn folder_hierarchy_launch_modal(&mut self, mode: BuilderMode, cx: &mut Context<Self>) {
        self.commit_text_fields_if_editing(cx);
        if let Some(app) = self.weak_app.upgrade() {
            app.update(cx, |app, cx| {
                app.open_folder_hierarchy_modal(None, mode, cx);
                cx.notify();
            });
        }
    }
}
