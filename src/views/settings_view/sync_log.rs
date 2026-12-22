use super::*;
use crate::sync::SyncFailure;
use std::path::Path;

impl SettingsView {
    pub(super) fn render_sync_verbose_row(
        &self,
        root: &Path,
        verbose_log: bool,
        cx: &Context<Self>,
    ) -> gpui::Div {
        let root = root.to_path_buf();
        self.sync_row(
            &self.t("settings.sync.verbose_log"),
            Some(&self.t("settings.sync.verbose_log_desc")),
            div()
                .id("sync-verbose-log")
                .child(self.render_toggle_switch(verbose_log))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(app) = this.weak_app.upgrade() {
                        let root = root.clone();
                        app.update(cx, |app, _| {
                            let mut next = app.state.sync_settings_for(&root);
                            next.verbose_log = !next.verbose_log;
                            app.state.set_sync_settings(&root, next);
                        });
                    }
                    this.refresh_sync_config(cx);
                    cx.notify();
                })),
        )
    }

    pub(super) fn render_sync_errors_card(&self, errors: &[SyncFailure]) -> gpui::Div {
        let mut rows = Vec::new();
        for failure in errors {
            let label = if failure.path.is_empty() {
                "Dropbox".to_owned()
            } else {
                failure.path.clone()
            };
            let detail = failure.detail.replace('\n', " ");
            let detail = detail.trim();
            rows.push(self.sync_row(&label, (!detail.is_empty()).then_some(detail), div()));
        }
        self.sync_card(&self.t("settings.sync.errors_title"), rows)
    }

    pub(super) fn render_sync_log_card(&self, root: &Path, verbose_log: bool, cx: &Context<Self>) -> gpui::Div {
        let log_path = self
            .weak_app
            .upgrade()
            .map(|app| app.read(cx).state.sync.log_path(root))
            .unwrap_or_else(|| {
                crate::state::app_data_dir()
                    .join("sync")
                    .join(format!("{}.log", crate::sync::shared::cache_key(root)))
            });
        let open_target = log_path.clone();
        let reveal_target = log_path.parent().map(Path::to_path_buf);
        let open = self
            .sync_button("sync-log-open", self.t("settings.sync.open_log"), false)
            .on_click(cx.listener(move |_this, _, _, cx| {
                if !open_target.exists() {
                    if let Some(parent) = open_target.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    let _ = std::fs::File::create(&open_target);
                }
                crate::views::sidebar::file_actions::open_in_default_app(&open_target);
                cx.notify();
            }));
        let reveal = self
            .sync_button("sync-log-reveal", self.t("settings.sync.reveal"), false)
            .on_click(cx.listener(move |_this, _, _, cx| {
                if let Some(target) = &reveal_target {
                    crate::views::sidebar::folder_actions::show_in_explorer(target);
                }
                cx.notify();
            }));
        let actions = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .child(open)
            .child(reveal);
        let path_text = log_path.display().to_string();
        self.sync_card(
            &self.t("settings.sync.log_title"),
            vec![
                self.render_sync_verbose_row(root, verbose_log, cx),
                self.sync_row(&self.t("settings.sync.log_file"), Some(&path_text), actions),
            ],
        )
    }
}
