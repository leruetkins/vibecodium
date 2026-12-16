//! Settings subtab for the built-in `calendar` Core Plugin.

use gpui::{div, prelude::*, Context, Window};

use crate::icons;
use crate::plugins::calendar::{load_plugin_data, save_plugin_data, FirstDayOfWeek};

use super::tab::SettingsTab;
use super::SettingsView;

impl SettingsView {
    pub(super) fn render_calendar_settings(
        &self,
        _window: &Window,
        cx: &Context<Self>,
    ) -> gpui::Div {
        let theme = &self.theme;
        let vault_root = self
            .weak_app
            .upgrade()
            .and_then(|a| a.read(cx).state.vault.as_ref().map(|v| v.root.clone()));
        let data = load_plugin_data(vault_root.as_deref());
        let first_day = data.settings.first_day_of_week;

        let back_btn = div()
            .id("btn-calendar-back-to-core-plugins")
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
                    .child(self.t("settings.calendar.back")),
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
                    .child(self.t("settings.calendar.title")),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(theme.text_muted)
                    .child(self.t("settings.calendar.desc")),
            );

        let weekday_btn = |id: &'static str, label: String, value: FirstDayOfWeek| {
            let active = first_day == value;
            div()
                .id(id)
                .px_3()
                .py_1()
                .rounded_md()
                .cursor_pointer()
                .when(active, |s| {
                    s.bg(theme.accent)
                        .text_color(theme.text_on_accent)
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                })
                .when(!active, |s| {
                    s.bg(theme.bg_hover)
                        .text_color(theme.text_secondary)
                        .hover(|h| h.bg(theme.border))
                })
                .text_xs()
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    let Some(app) = this.weak_app.upgrade() else { return };
                    app.update(cx, |app, cx| {
                        let Some(root) = app.state.workspace_path.clone() else { return };
                        let mut next = load_plugin_data(Some(&root));
                        next.settings.first_day_of_week = value;
                        let _ = save_plugin_data(&root, &next);
                        app.refresh_calendar_plugin_settings();
                        cx.notify();
                    });
                    cx.notify();
                }))
        };

        let first_day_row = self.render_setting_row_with_id(
            Some("calendar.firstDayOfWeek"),
            &self.t("settings.calendar.first_day"),
            Some(&self.t("settings.calendar.first_day_desc")),
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_1p5()
                .child(weekday_btn(
                    "btn-calendar-first-day-monday",
                    self.t("settings.calendar.monday"),
                    FirstDayOfWeek::Monday,
                ))
                .child(weekday_btn(
                    "btn-calendar-first-day-sunday",
                    self.t("settings.calendar.sunday"),
                    FirstDayOfWeek::Sunday,
                )),
            cx,
        );

        let daily_folder = self.config.daily_notes.folder.trim();
        let folder_label = if daily_folder.is_empty() {
            self.t("settings.calendar.daily_folder_unset")
        } else {
            daily_folder.to_string()
        };

        let daily_folder_row = self.render_setting_row(
            &self.t("settings.calendar.daily_folder"),
            Some(&self.t("settings.calendar.daily_folder_desc")),
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .text_xs()
                        .text_color(if daily_folder.is_empty() {
                            theme.text_muted
                        } else {
                            theme.text_primary
                        })
                        .child(folder_label),
                )
                .child(
                    div()
                        .id("btn-calendar-open-templates")
                        .px_2p5()
                        .py_1()
                        .rounded_md()
                        .bg(theme.bg_hover)
                        .cursor_pointer()
                        .text_xs()
                        .text_color(theme.accent)
                        .hover(|h| h.bg(theme.bg_selected))
                        .child(self.t("settings.calendar.open_templates"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.settings_tab = SettingsTab::Templates;
                            cx.notify();
                        })),
                ),
        );

        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(div().flex().flex_row().child(back_btn))
            .child(header)
            .child(
                self.render_settings_card(
                    &self.t("settings.calendar.card_title"),
                    vec![first_day_row, daily_folder_row],
                ),
            )
    }
}
