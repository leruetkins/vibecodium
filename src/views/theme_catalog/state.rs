use crate::theme::Theme;
use crate::themes::{InstalledTheme, ThemeEntry};
use crate::views::app_view::AppView;
use crate::views::settings_view::ThemeSlot;
use gpui::{px, App, AppContext, WeakEntity, WindowDecorations, WindowHandle, WindowOptions};
use std::collections::HashMap;
use std::path::Path;

use super::view::ThemeCatalogView;

/// Shared state for the Community Themes catalog window.
#[derive(Clone, Debug, Default)]
pub struct ThemeCatalogState {
    pub catalog: Vec<ThemeEntry>,
    pub installed: Vec<InstalledTheme>,
    pub updates: HashMap<String, String>,
    pub loading: bool,
    pub checking_updates: bool,
    pub busy_theme: Option<String>,
    pub error: Option<String>,
}

/// Manages the single-instance OS window for the Community Themes catalog.
#[derive(Default)]
pub struct ThemeCatalogWindowManager {
    pub window: Option<WindowHandle<ThemeCatalogView>>,
}

impl ThemeCatalogWindowManager {
    pub fn open_or_focus(
        &mut self,
        app_view: WeakEntity<AppView>,
        settings_model: gpui::Entity<crate::settings::SettingsModel>,
        slot: ThemeSlot,
        theme: Theme,
        language: String,
        light_theme: String,
        dark_theme: String,
        app_data_dir: &Path,
        cx: &mut App,
    ) {
        if let Some(existing) = &self.window {
            if existing
                .update(cx, |view, window, cx| {
                    view.set_slot(slot, cx);
                    window.activate_window();
                })
                .is_ok()
            {
                return;
            }
        }

        let state_path = app_data_dir.join("theme-catalog-window.json");
        let saved_state = crate::state::WindowState::load_file(&state_path);
        let bounds = saved_state.to_validated_bounds(cx, 860.0, 680.0);

        let is_ru = language.starts_with("ru");
        let window_title = if is_ru {
            "Темы оформления — Vibecodium"
        } else {
            "Community Themes — Vibecodium"
        };

        let options = WindowOptions {
            window_bounds: Some(bounds),
            titlebar: Some(gpui::TitlebarOptions {
                title: Some(window_title.into()),
                appears_transparent: true,
                traffic_light_position: if cfg!(target_os = "macos") {
                    Some(gpui::point(px(12.0), px(10.0)))
                } else {
                    None
                },
            }),
            window_min_size: Some(gpui::size(px(560.0), px(420.0))),
            window_decorations: Some(WindowDecorations::Client),
            app_id: Some("vibecodium".to_string()),
            ..Default::default()
        };

        let save_path = state_path.clone();
        let handle_res = cx.open_window(options, |window, cx| {
            let view = cx.new(|cx| {
                let v = ThemeCatalogView::new(
                    app_view,
                    settings_model,
                    slot,
                    theme,
                    language,
                    light_theme,
                    dark_theme,
                    cx,
                );
                window.focus(&v.search_focus_handle);
                v
            });

            window.on_window_should_close(cx, move |window, _cx| {
                let is_maximized = window.is_maximized();
                let bounds = window.bounds();
                let mut state = crate::state::WindowState::load_file(&save_path);
                state.maximized = is_maximized;
                if !is_maximized {
                    state.width = f32::from(bounds.size.width);
                    state.height = f32::from(bounds.size.height);
                    state.x = Some(f32::from(bounds.origin.x));
                    state.y = Some(f32::from(bounds.origin.y));
                }
                state.save_file(&save_path);
                true
            });

            view
        });

        match handle_res {
            Ok(handle) => {
                self.window = Some(handle);
            }
            Err(e) => {
                eprintln!("[ThemeCatalogWindowManager] Failed to open window: {:?}", e);
            }
        }
    }
}

impl AppView {
    /// Opens the Community Themes catalog in a separate OS window.
    pub fn open_theme_catalog(
        &mut self,
        slot: ThemeSlot,
        _window: &mut gpui::Window,
        cx: &mut gpui::Context<Self>,
    ) {
        let theme = self.theme.clone();
        let language = self.config.ui.language.clone();
        let light_theme = self.config.ui.light_theme.clone();
        let dark_theme = self.config.ui.dark_theme.clone();
        let settings_model = self.settings_model.clone();
        let app_data_dir = crate::state::app_data_dir();
        let weak_self = cx.weak_entity();
        cx.defer(move |cx| {
            let handle = weak_self.clone();
            let _ = weak_self.update(cx, |this, cx| {
                this.theme_catalog_window_manager.open_or_focus(
                    handle,
                    settings_model,
                    slot,
                    theme,
                    language,
                    light_theme,
                    dark_theme,
                    &app_data_dir,
                    cx,
                );
            });
        });
    }
}
