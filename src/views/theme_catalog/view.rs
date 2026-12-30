use crate::icons;
use crate::settings::{SettingsEvent, SettingsModel};
use crate::theme::Theme;
use crate::themes::{ThemeEntry, ThemeManager};
use crate::views::app_view::AppView;
use crate::views::scrollbar::{overlay_scrollbar, ScrollbarDrag, ScrollbarGeometry, ScrollbarStyle};
use crate::views::settings_view::ThemeSlot;
use crate::views::text_input::TextInput;
use gpui::prelude::*;
use gpui::{
    div, point, px, rgb, AnyElement, Context, FocusHandle, InteractiveElement, IntoElement,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, ParentElement, Render,
    ScrollHandle, StatefulInteractiveElement, Styled, Subscription, WeakEntity, Window,
    WindowControlArea,
};
use std::collections::{HashMap, HashSet};

use super::state::ThemeCatalogState;

const THEME_ROW_H: f32 = 86.0;
const THEME_OVERSCAN_ROWS: usize = 4;

/// Standalone OS window for browsing, installing, updating, and removing Obsidian community themes.
pub struct ThemeCatalogView {
    pub focus_handle: FocusHandle,
    pub search_focus_handle: FocusHandle,
    pub scroll_handle: ScrollHandle,
    pub scrollbar_drag: ScrollbarDrag,
    pub weak_app: WeakEntity<AppView>,
    pub settings_model: Option<gpui::Entity<SettingsModel>>,
    pub slot: ThemeSlot,
    pub theme: Theme,
    pub language: String,
    pub light_theme: String,
    pub dark_theme: String,
    /// Mirrors `config.ui.window_border`; the app entity must not be read
    /// while this window renders, so the flag is kept here.
    pub window_border: bool,
    /// Mirrors `config.ui.window_shadow`.
    pub window_shadow: bool,
    pub applied_window_shadow: Option<bool>,
    pub search_input: TextInput,
    pub is_hovering_close: bool,
    pub installed_only: bool,
    pub state: ThemeCatalogState,
    pub preview_paths: HashMap<String, Option<std::path::PathBuf>>,
    pub preview_in_flight: HashSet<String>,
    _sub: Option<Subscription>,
}

impl ThemeCatalogView {
    pub fn new(
        weak_app: WeakEntity<AppView>,
        settings_model: gpui::Entity<SettingsModel>,
        slot: ThemeSlot,
        theme: Theme,
        language: String,
        light_theme: String,
        dark_theme: String,
        cx: &mut Context<Self>,
    ) -> Self {
        let ui_cfg = &settings_model.read(cx).config.ui;
        let window_border = ui_cfg.window_border;
        let window_shadow = ui_cfg.window_shadow;

        let _sub = Some(cx.subscribe(&settings_model, |this, model, event: &SettingsEvent, cx| {
            match event {
                SettingsEvent::ThemeChanged => {
                    let ui = model.read(cx).config.ui.clone();
                    this.light_theme = ui.light_theme.clone();
                    this.dark_theme = ui.dark_theme.clone();
                    this.theme = Theme::from_ui(&ui, None);
                    cx.notify();
                }
                SettingsEvent::ConfigChanged => {
                    let ui = &model.read(cx).config.ui;
                    this.window_border = ui.window_border;
                    this.window_shadow = ui.window_shadow;
                    cx.notify();
                }
                _ => {}
            }
        }));

        let search_focus_handle = cx.focus_handle();
        let mut search_input = TextInput::new(search_focus_handle.clone());
        search_input.enable_blink(|v: &mut Self| &mut v.search_input.blink, cx);

        let installed = ThemeManager::new(&crate::state::app_data_dir()).installed();
        let mut view = Self {
            focus_handle: cx.focus_handle(),
            search_focus_handle,
            scroll_handle: ScrollHandle::new(),
            scrollbar_drag: ScrollbarDrag::default(),
            weak_app,
            settings_model: Some(settings_model),
            slot,
            theme,
            language,
            light_theme,
            dark_theme,
            window_border,
            window_shadow,
            applied_window_shadow: None,
            search_input,
            is_hovering_close: false,
            installed_only: false,
            state: ThemeCatalogState {
                installed,
                ..Default::default()
            },
            preview_paths: HashMap::new(),
            preview_in_flight: HashSet::new(),
            _sub,
        };
        view.load_catalog(false, cx);
        view
    }

    fn scrollbar_style() -> ScrollbarStyle {
        ScrollbarStyle {
            track_w: 12.0,
            thumb_w: 5.0,
            thumb_w_active: 7.0,
            thumb_inset: 2.0,
            min_thumb_h: 24.0,
            track_right_offset: 2.0,
        }
    }

    fn handle_scrollbar_drag(&mut self, pointer_y: f32, cx: &mut Context<Self>) {
        if !self.scrollbar_drag.active {
            return;
        }
        let style = Self::scrollbar_style();
        let Some(geometry) = ScrollbarGeometry::from_handle(&self.scroll_handle, &style) else {
            return;
        };
        geometry.apply_drag(&self.scroll_handle, &self.scrollbar_drag, pointer_y);
        cx.notify();
    }

    pub fn set_slot(&mut self, slot: ThemeSlot, cx: &mut Context<Self>) {
        self.slot = slot;
        cx.notify();
    }

    fn t(&self, key: &str) -> String {
        crate::i18n::t(key, &self.language)
    }

    fn t_fmt(&self, key: &str, args: &[&str]) -> String {
        crate::i18n::t_fmt(key, &self.language, args)
    }

    fn apply_theme_to_slot(&mut self, slot: ThemeSlot, name: String, cx: &mut Context<Self>) {
        if let Some(model) = &self.settings_model {
            model.update(cx, |m, cx| {
                match slot {
                    ThemeSlot::Light => m.config.ui.light_theme = name.clone(),
                    ThemeSlot::Dark => m.config.ui.dark_theme = name.clone(),
                }
                m.save(cx);
                cx.emit(SettingsEvent::ThemeChanged);
            });
        }
        cx.notify();
    }

    fn clear_theme_if_active(&mut self, name: &str, cx: &mut Context<Self>) {
        if let Some(model) = &self.settings_model {
            model.update(cx, |m, cx| {
                let mut changed = false;
                if m.config.ui.light_theme == name {
                    m.config.ui.light_theme = "light".to_string();
                    changed = true;
                }
                if m.config.ui.dark_theme == name {
                    m.config.ui.dark_theme = "dark".to_string();
                    changed = true;
                }
                if changed {
                    m.save(cx);
                    cx.emit(SettingsEvent::ThemeChanged);
                }
            });
        }
    }

    pub fn load_catalog(&mut self, force: bool, cx: &mut Context<Self>) {
        if self.state.loading {
            return;
        }
        self.state.loading = true;
        self.state.error = None;
        cx.notify();

        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let mgr = ThemeManager::new(&crate::state::app_data_dir());
                    let catalog = mgr.catalog(force)?;
                    let installed = mgr.installed();
                    Ok::<_, String>((catalog, installed))
                })
                .await;

            let _ = this.update(cx, |this, cx| {
                this.state.loading = false;
                match res {
                    Ok((catalog, installed)) => {
                        this.state.catalog = catalog;
                        this.state.installed = installed;
                    }
                    Err(err) => {
                        this.state.error = Some(err);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn check_updates(&mut self, cx: &mut Context<Self>) {
        if self.state.checking_updates || self.state.installed.is_empty() {
            return;
        }
        self.state.checking_updates = true;
        self.state.error = None;
        let catalog = self.state.catalog.clone();
        cx.notify();

        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let mgr = ThemeManager::new(&crate::state::app_data_dir());
                    let entries = if catalog.is_empty() {
                        mgr.catalog(false)?
                    } else {
                        catalog
                    };
                    let installed_now = mgr.installed();
                    let updates = mgr.updates(&installed_now, &entries);
                    Ok::<_, String>((entries, installed_now, updates))
                })
                .await;

            let _ = this.update(cx, |this, cx| {
                this.state.checking_updates = false;
                match res {
                    Ok((entries, installed_now, updates)) => {
                        this.state.catalog = entries;
                        this.state.installed = installed_now;
                        this.state.updates = updates;
                    }
                    Err(err) => {
                        this.state.error = Some(err);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn install_or_update(&mut self, entry: ThemeEntry, activate_in_slot: bool, cx: &mut Context<Self>) {
        if self.state.busy_theme.is_some() {
            return;
        }
        let name = entry.name.clone();
        let slot = self.slot;
        self.state.busy_theme = Some(name.clone());
        self.state.error = None;
        cx.notify();

        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let mgr = ThemeManager::new(&crate::state::app_data_dir());
                    mgr.install(&entry)?;
                    Ok::<_, String>(mgr.installed())
                })
                .await;

            let _ = this.update(cx, |this, cx| {
                this.state.busy_theme = None;
                match res {
                    Ok(installed) => {
                        crate::theme::invalidate_community_theme_cache(&name);
                        this.state.installed = installed;
                        this.state.updates.remove(&name);
                        if activate_in_slot {
                            this.apply_theme_to_slot(slot, name, cx);
                        } else if let Some(model) = &this.settings_model {
                            model.update(cx, |_, cx| {
                                cx.emit(SettingsEvent::ThemeChanged);
                            });
                        }
                    }
                    Err(err) => {
                        this.state.error = Some(err);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn uninstall_theme(&mut self, name: String, cx: &mut Context<Self>) {
        if self.state.busy_theme.is_some() {
            return;
        }
        self.state.busy_theme = Some(name.clone());
        self.state.error = None;
        cx.notify();

        let name_bg = name.clone();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let mgr = ThemeManager::new(&crate::state::app_data_dir());
                    mgr.remove(&name_bg)?;
                    Ok::<_, String>(mgr.installed())
                })
                .await;

            let _ = this.update(cx, |this, cx| {
                this.state.busy_theme = None;
                match res {
                    Ok(installed) => {
                        crate::theme::invalidate_community_theme_cache(&name);
                        this.state.installed = installed;
                        this.state.updates.remove(&name);
                        this.clear_theme_if_active(&name, cx);
                    }
                    Err(err) => {
                        this.state.error = Some(err);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn preview_key(entry: &ThemeEntry) -> Option<String> {
        let repo = entry.repo.trim();
        let shot = entry.screenshot.trim();
        if repo.is_empty() || shot.is_empty() {
            None
        } else {
            Some(format!("{repo}/{shot}"))
        }
    }

    fn ensure_previews_loaded(&mut self, visible_slice: &[ThemeEntry], cx: &mut Context<Self>) {
        for entry in visible_slice {
            if self.preview_in_flight.len() >= 8 {
                break;
            }
            let Some(key) = Self::preview_key(entry) else {
                continue;
            };
            if self.preview_paths.contains_key(&key) || self.preview_in_flight.contains(&key) {
                continue;
            }
            self.preview_in_flight.insert(key.clone());
            let repo = entry.repo.clone();
            let shot = entry.screenshot.clone();
            cx.spawn(async move |this, cx| {
                let path = cx
                    .background_executor()
                    .spawn(async move {
                        ThemeManager::new(&crate::state::app_data_dir()).fetch_preview(&repo, &shot)
                    })
                    .await;
                let _ = this.update(cx, |this, cx| {
                    this.preview_in_flight.remove(&key);
                    this.preview_paths.insert(key, path);
                    cx.notify();
                });
            })
            .detach();
        }
    }

    fn visible_entries(&self) -> Vec<ThemeEntry> {
        let installed_by_name: HashMap<&str, &crate::themes::InstalledTheme> = self
            .state
            .installed
            .iter()
            .map(|t| (t.name.as_str(), t))
            .collect();

        let mut merged: Vec<ThemeEntry> = Vec::new();
        let mut seen = HashSet::new();

        for entry in &self.state.catalog {
            seen.insert(entry.name.as_str());
            let mut item = entry.clone();
            if let Some(inst) = installed_by_name.get(entry.name.as_str()) {
                item.installed_version = Some(inst.version().to_string());
                item.update_version = self.state.updates.get(&entry.name).cloned();
            }
            merged.push(item);
        }

        for inst in &self.state.installed {
            if seen.contains(inst.name.as_str()) {
                continue;
            }
            let mut item = inst.entry.clone().unwrap_or_else(|| ThemeEntry {
                name: inst.name.clone(),
                author: inst.author().to_string(),
                repo: String::new(),
                screenshot: String::new(),
                modes: Vec::new(),
                downloads: 0,
                installed_version: None,
                update_version: None,
                legacy: inst.legacy,
            });
            item.installed_version = Some(inst.version().to_string());
            item.update_version = self.state.updates.get(&inst.name).cloned();
            merged.push(item);
        }

        let needle = self.search_input.text().trim().to_lowercase();
        let mut visible: Vec<ThemeEntry> = merged
            .into_iter()
            .filter(|e| {
                (!self.installed_only || e.is_installed())
                    && (needle.is_empty()
                        || e.name.to_lowercase().contains(&needle)
                        || e.author.to_lowercase().contains(&needle))
            })
            .collect();

        visible.sort_by(|a, b| {
            b.is_installed()
                .cmp(&a.is_installed())
                .then_with(|| b.downloads.cmp(&a.downloads))
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        visible
    }

    fn handle_search_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.key == "escape" {
            if !self.search_input.is_empty() {
                self.search_input.clear();
                self.scroll_handle.set_offset(point(px(0.0), px(0.0)));
                self.search_input.pause_and_show(|v: &mut Self| &mut v.search_input.blink, cx);
                cx.notify();
            } else {
                window.remove_window();
            }
            return;
        }
        let changed = self.search_input.handle_key_down(event, cx);
        self.search_input.pause_and_show(|v: &mut Self| &mut v.search_input.blink, cx);
        if changed {
            self.scroll_handle.set_offset(point(px(0.0), px(0.0)));
        }
        cx.notify();
    }

    fn render_titlebar(&self, window: &Window, cx: &Context<Self>) -> impl IntoElement {
        let theme = &self.theme;
        let is_maximized = window.is_maximized();
        let macos_inset = crate::views::app_view::macos_traffic_light_inset(window);
        let slot_label = match self.slot {
            ThemeSlot::Light => self.t("settings.ui.light_theme"),
            ThemeSlot::Dark => self.t("settings.ui.dark_theme"),
        };
        let title = format!("{} — {} — Aquilum", self.t("settings.ui.theme_catalog_title"), slot_label);

        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .h(px(34.0))
            .w_full()
            .bg(theme.bg_sidebar)
            .border_b_1()
            .border_color(theme.border_subtle)
            .flex_shrink_0()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .items_center()
                    .h_full()
                    .window_control_area(WindowControlArea::Drag)
                    .occlude()
                    .on_mouse_down(MouseButton::Left, cx.listener(|_, event: &MouseDownEvent, window, _| {
                        if event.click_count >= 2 {
                            window.prevent_default();
                            if event.click_count == 2 {
                                window.zoom_window();
                            }
                        }
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .w(px(138.0))
                            .when(macos_inset == 0.0, |d| d.px_3())
                            .when(macos_inset > 0.0, |d| d.pl(px(macos_inset)).pr_3())
                            .gap_2()
                            .h_full()
                            .child(icons::icon(icons::ICON_PIPETTE, 14.0, theme.accent)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .items_center()
                            .justify_center()
                            .h_full()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme.text_secondary)
                                    .child(title),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .h_full()
                    .w(px(138.0))
                    .flex_shrink_0()
                    .child(
                        div()
                            .id("theme-win-ctrl-min")
                            .flex()
                            .items_center()
                            .justify_center()
                            .w(px(46.0))
                            .h_full()
                            .cursor_pointer()
                            .window_control_area(WindowControlArea::Min)
                            .hover(|h| h.bg(theme.bg_hover))
                            .child(icons::icon(icons::ICON_MINIMIZE, 11.0, theme.text_secondary))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(|_, _, window, _| window.minimize_window())),
                    )
                    .child(
                        div()
                            .id("theme-win-ctrl-max")
                            .flex()
                            .items_center()
                            .justify_center()
                            .w(px(46.0))
                            .h_full()
                            .cursor_pointer()
                            .window_control_area(WindowControlArea::Max)
                            .hover(|h| h.bg(theme.bg_hover))
                            .child(icons::icon(
                                if is_maximized { icons::ICON_RESTORE } else { icons::ICON_MAXIMIZE },
                                11.0,
                                theme.text_secondary,
                            ))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(|_, _, window, _| window.zoom_window())),
                    )
                    .child({
                        let hovering = self.is_hovering_close;
                        div()
                            .id("theme-win-ctrl-close")
                            .flex()
                            .items_center()
                            .justify_center()
                            .w(px(46.0))
                            .h_full()
                            .cursor_pointer()
                            .window_control_area(WindowControlArea::Close)
                            .hover(|h| h.bg(rgb(0xe81123)))
                            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                                if this.is_hovering_close != *hovered {
                                    this.is_hovering_close = *hovered;
                                    cx.notify();
                                }
                            }))
                            .child(icons::icon(
                                icons::ICON_WINDOW_CLOSE,
                                11.0,
                                if hovering { rgb(0xffffff) } else { theme.text_secondary },
                            ))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(|_, _, window, _| window.remove_window()))
                    }),
            )
    }
}

impl Render for ThemeCatalogView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::window_ops::sync_window_shadow(
            window,
            &mut self.applied_window_shadow,
            self.window_shadow,
        );
        let window_border = self.window_border;
        let visible = self.visible_entries();
        let total_items = visible.len();
        let total_height = total_items as f32 * THEME_ROW_H;
        let viewport_h = f32::from(self.scroll_handle.bounds().size.height).max(400.0);
        let max_offset = f32::from(self.scroll_handle.max_offset().height).max(0.0);
        let current_scroll_y = (-f32::from(self.scroll_handle.offset().y)).clamp(0.0, max_offset);
        let start_row = (current_scroll_y / THEME_ROW_H).floor() as usize;
        let visible_count = (viewport_h / THEME_ROW_H).ceil() as usize;
        let visible_start = start_row.saturating_sub(THEME_OVERSCAN_ROWS);
        let visible_end = (start_row + visible_count + THEME_OVERSCAN_ROWS).min(total_items);
        let top_spacer_h = visible_start as f32 * THEME_ROW_H;
        let bottom_spacer_h = (total_height - (visible_end as f32 * THEME_ROW_H)).max(0.0);

        self.ensure_previews_loaded(&visible[visible_start..visible_end], cx);

        let theme = &self.theme;
        let pixel_scale = window.scale_factor();
        let is_search_focused = self.search_input.is_focused(window);
        let search_placeholder = self.t("settings.ui.theme_search");
        let search_rendered = self.search_input.render(
            &search_placeholder,
            theme,
            window,
            pixel_scale,
            13.0,
            crate::fonts::ui_font_family(),
        );

        let mut list_items: Vec<AnyElement> =
            Vec::with_capacity((visible_end - visible_start) + 2);
        if top_spacer_h > 0.0 {
            list_items.push(
                div()
                    .id("theme-top-spacer")
                    .w_full()
                    .h(px(top_spacer_h))
                    .flex_shrink_0()
                    .into_any_element(),
            );
        }
        for (rel_idx, entry) in visible[visible_start..visible_end].iter().enumerate() {
            let actual_idx = visible_start + rel_idx;
            list_items.push(self.render_entry_row(actual_idx, entry, cx).into_any_element());
        }
        if bottom_spacer_h > 0.0 {
            list_items.push(
                div()
                    .id("theme-bottom-spacer")
                    .w_full()
                    .h(px(bottom_spacer_h))
                    .flex_shrink_0()
                    .into_any_element(),
            );
        }

        div()
            .id("theme-catalog-root")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    this.handle_search_key_down(event, window, cx);
                }
            }))
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                if this.scrollbar_drag.active {
                    this.handle_scrollbar_drag(f32::from(event.position.y), cx);
                    cx.stop_propagation();
                } else if this.search_input.is_mouse_selecting {
                    this.search_input
                        .handle_mouse_move(event, window, 13.0, crate::fonts::ui_font_family());
                    cx.notify();
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, cx| {
                let mut changed = false;
                if this.scrollbar_drag.active {
                    this.scrollbar_drag.end();
                    changed = true;
                }
                if this.search_input.is_mouse_selecting {
                    this.search_input.handle_mouse_up();
                    changed = true;
                }
                if changed {
                    cx.notify();
                }
            }))
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.bg_app)
            .text_color(theme.text_primary)
            .font_family(crate::fonts::ui_font_family())
            .child(self.render_titlebar(window, cx))
            // Toolbar + search
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2p5()
                    .px_4()
                    .py_3()
                    .border_b_1()
                    .border_color(theme.border_subtle)
                    .bg(theme.bg_sidebar)
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(gpui::FontWeight::BOLD)
                                            .child(self.t("settings.ui.theme_catalog_title")),
                                    )
                                    .child(
                                        div()
                                            .px_2()
                                            .py_0p5()
                                            .rounded_md()
                                            .bg(theme.bg_card)
                                            .border_1()
                                            .border_color(theme.border)
                                            .text_xs()
                                            .text_color(theme.text_muted)
                                            .child(format!("{total_items}")),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .id("btn-theme-slot-light")
                                            .px_2p5()
                                            .py_1()
                                            .rounded_md()
                                            .cursor_pointer()
                                            .text_xs()
                                            .when(self.slot == ThemeSlot::Light, |d| {
                                                d.bg(theme.accent).text_color(theme.text_on_accent)
                                            })
                                            .when(self.slot != ThemeSlot::Light, |d| {
                                                d.bg(theme.bg_card)
                                                    .border_1()
                                                    .border_color(theme.border)
                                                    .text_color(theme.text_secondary)
                                                    .hover(|h| h.bg(theme.bg_hover))
                                            })
                                            .child(self.t("settings.ui.theme_light"))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.set_slot(ThemeSlot::Light, cx);
                                            })),
                                    )
                                    .child(
                                        div()
                                            .id("btn-theme-slot-dark")
                                            .px_2p5()
                                            .py_1()
                                            .rounded_md()
                                            .cursor_pointer()
                                            .text_xs()
                                            .when(self.slot == ThemeSlot::Dark, |d| {
                                                d.bg(theme.accent).text_color(theme.text_on_accent)
                                            })
                                            .when(self.slot != ThemeSlot::Dark, |d| {
                                                d.bg(theme.bg_card)
                                                    .border_1()
                                                    .border_color(theme.border)
                                                    .text_color(theme.text_secondary)
                                                    .hover(|h| h.bg(theme.bg_hover))
                                            })
                                            .child(self.t("settings.ui.theme_dark"))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.set_slot(ThemeSlot::Dark, cx);
                                            })),
                                    )
                                    .child(
                                        div()
                                            .id("btn-theme-installed-only")
                                            .px_2p5()
                                            .py_1()
                                            .rounded_md()
                                            .cursor_pointer()
                                            .text_xs()
                                            .when(self.installed_only, |d| {
                                                d.bg(theme.accent).text_color(theme.text_on_accent)
                                            })
                                            .when(!self.installed_only, |d| {
                                                d.bg(theme.bg_card)
                                                    .border_1()
                                                    .border_color(theme.border)
                                                    .text_color(theme.text_secondary)
                                                    .hover(|h| h.bg(theme.bg_hover))
                                            })
                                            .child(self.t("settings.ui.theme_installed_only"))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.installed_only = !this.installed_only;
                                                this.scroll_handle.set_offset(point(px(0.0), px(0.0)));
                                                cx.notify();
                                            })),
                                    )
                                    .child(
                                        div()
                                            .id("btn-theme-check-updates")
                                            .px_2p5()
                                            .py_1()
                                            .rounded_md()
                                            .bg(theme.bg_card)
                                            .border_1()
                                            .border_color(theme.border)
                                            .text_xs()
                                            .text_color(theme.text_secondary)
                                            .when(!self.state.installed.is_empty() && !self.state.checking_updates, |d| {
                                                d.cursor_pointer().hover(|h| h.bg(theme.bg_hover))
                                            })
                                            .when(self.state.installed.is_empty() || self.state.checking_updates, |d| {
                                                d.opacity(0.5)
                                            })
                                            .child(if self.state.checking_updates {
                                                self.t("settings.ui.theme_checking_updates")
                                            } else {
                                                self.t("settings.ui.theme_check_updates")
                                            })
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.check_updates(cx);
                                            })),
                                    )
                                    .child(
                                        div()
                                            .id("btn-theme-refresh")
                                            .w(px(28.0))
                                            .h(px(28.0))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .rounded_md()
                                            .cursor_pointer()
                                            .hover(|h| h.bg(theme.bg_hover))
                                            .child(icons::icon(icons::ICON_REFRESH, 14.0, theme.text_secondary))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.load_catalog(true, cx);
                                            })),
                                    ),
                            ),
                    )
                    // Search input box using shared TextInput component
                    .child(
                        div()
                            .id("theme-search-box")
                            .track_focus(&self.search_focus_handle)
                            .on_key_down(cx.listener(Self::handle_search_key_down))
                            .flex()
                            .flex_row()
                            .items_center()
                            .h(px(34.0))
                            .gap_2()
                            .px_3()
                            .rounded_md()
                            .bg(theme.bg_card)
                            .border_1()
                            .border_color(if is_search_focused { theme.accent } else { theme.border })
                            .cursor(gpui::CursorStyle::IBeam)
                            .on_mouse_down(MouseButton::Left, cx.listener(|this, event: &MouseDownEvent, window, cx| {
                                cx.stop_propagation();
                                window.focus(&this.search_focus_handle);
                                this.search_input
                                    .handle_mouse_down(event, window, 13.0, crate::fonts::ui_font_family());
                                this.search_input.pause_and_show(|v: &mut Self| &mut v.search_input.blink, cx);
                                cx.notify();
                            }))
                            .child(icons::icon(icons::ICON_SEARCH, 14.0, theme.text_muted))
                            .child(search_rendered)
                            .when(!self.search_input.is_empty(), |d| {
                                d.child(
                                    div()
                                        .id("btn-theme-search-clear")
                                        .cursor_pointer()
                                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                        .child(icons::icon(icons::ICON_CLOSE, 12.0, theme.text_muted))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.search_input.clear();
                                            this.scroll_handle.set_offset(point(px(0.0), px(0.0)));
                                            window.focus(&this.search_focus_handle);
                                            this.search_input.pause_and_show(|v: &mut Self| &mut v.search_input.blink, cx);
                                            cx.notify();
                                        })),
                                )
                            }),
                    ),
            )
            // Error banner
            .when_some(self.state.error.clone(), |d, err| {
                d.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .px_4()
                        .py_2()
                        .bg(gpui::rgba(0xe9314722))
                        .border_b_1()
                        .border_color(rgb(0xe93147))
                        .child(div().text_xs().text_color(theme.text_primary).child(err))
                        .child(
                            div()
                                .id("btn-theme-error-dismiss")
                                .cursor_pointer()
                                .text_xs()
                                .text_color(theme.accent)
                                .child("OK")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.error = None;
                                    cx.notify();
                                })),
                        ),
                )
            })
            // Loading status
            .when(self.state.loading, |d| {
                d.child(
                    div()
                        .px_4()
                        .py_2()
                        .text_xs()
                        .text_color(theme.text_muted)
                        .child(self.t("settings.ui.theme_loading_catalog")),
                )
            })
            // Virtualized scrollable list + overlay scrollbar
            .child({
                let scroll_style = Self::scrollbar_style();
                let scroll_container = div()
                    .id("theme-catalog-list")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll_handle)
                    .pl(px(16.0))
                    .pr(px(18.0))
                    .py_2()
                    .flex()
                    .flex_col()
                    .when(total_items == 0 && !self.state.loading, |d| {
                        d.child(
                            div()
                                .py_8()
                                .text_center()
                                .text_sm()
                                .text_color(theme.text_muted)
                                .child(self.t("settings.ui.theme_empty")),
                        )
                    })
                    .children(list_items);

                let mut viewport = div()
                    .id("theme-catalog-viewport")
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(scroll_container);

                if let Some(geometry) = ScrollbarGeometry::from_handle(&self.scroll_handle, &scroll_style) {
                    let dragging = self.scrollbar_drag.active;
                    viewport = viewport.child(overlay_scrollbar(
                        "theme-catalog-scrollbar-track",
                        &geometry,
                        &scroll_style,
                        theme,
                        dragging,
                        cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            let pointer_y: f32 = event.position.y.into();
                            let target_y = geometry.offset_for_track_click(pointer_y);
                            this.scroll_handle.set_offset(point(px(0.0), px(-target_y)));
                            this.scrollbar_drag.begin(pointer_y, target_y);
                            cx.notify();
                        }),
                        cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            this.scrollbar_drag.begin(event.position.y.into(), geometry.scroll_y);
                            cx.notify();
                        }),
                    ));
                }

                viewport
            })
            .when(
                !window.is_maximized() && window_border,
                |this| {
                    let line_px = crate::snap::frame_border_px(window.scale_factor());
                    this.child(crate::window_ops::window_border_overlay(theme.border, line_px))
                },
            )
    }
}

impl ThemeCatalogView {
    fn render_entry_row(&self, idx: usize, entry: &ThemeEntry, cx: &Context<Self>) -> impl IntoElement {
        let theme = &self.theme;
        let light_active = self.light_theme == entry.name;
        let dark_active = self.dark_theme == entry.name;
        let active_in_slot = match self.slot {
            ThemeSlot::Light => light_active,
            ThemeSlot::Dark => dark_active,
        };
        let is_busy = self.state.busy_theme.as_deref() == Some(entry.name.as_str());
        let is_installed = entry.is_installed();
        let has_update = entry.update_version.is_some();

        let badge: Option<(String, bool)> = if active_in_slot {
            Some((self.t("settings.ui.theme_badge_active"), true))
        } else if light_active && dark_active {
            Some((
                format!("{} + {}", self.t("settings.ui.theme_light"), self.t("settings.ui.theme_dark")),
                false,
            ))
        } else if light_active {
            Some((self.t("settings.ui.theme_light"), false))
        } else if dark_active {
            Some((self.t("settings.ui.theme_dark"), false))
        } else if is_installed {
            Some((self.t("settings.ui.theme_badge_installed"), false))
        } else {
            None
        };

        let has_dark = entry.modes.iter().any(|m| m.eq_ignore_ascii_case("dark"));
        let has_light = entry.modes.iter().any(|m| m.eq_ignore_ascii_case("light"));
        let modes_label = match (has_dark, has_light) {
            (true, true) => format!(
                "{} + {}",
                self.t("settings.ui.theme_dark"),
                self.t("settings.ui.theme_light")
            ),
            (true, false) => self.t("settings.ui.theme_dark"),
            (false, true) => self.t("settings.ui.theme_light"),
            (false, false) => String::new(),
        };

        let mut meta_parts: Vec<String> = Vec::new();
        if !entry.author.trim().is_empty() {
            meta_parts.push(entry.author.clone());
        }
        if !modes_label.is_empty() {
            meta_parts.push(modes_label);
        }
        if entry.downloads > 0 {
            meta_parts.push(format!("{} ↓", entry.downloads));
        }
        let meta_line = meta_parts.join(" · ");

        let entry_install = entry.clone();
        let entry_update = entry.clone();
        let name_select = entry.name.clone();
        let name_remove = entry.name.clone();
        let slot = self.slot;
        let preview_state = Self::preview_key(entry).map(|k| self.preview_paths.get(&k).cloned());

        div()
            .id(("theme-catalog-row-wrap", idx))
            .w_full()
            .h(px(THEME_ROW_H))
            .pb(px(6.0))
            .flex_shrink_0()
            .child(
                div()
                    .id(("theme-catalog-row", idx))
                    .size_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .px_3()
                    .rounded_lg()
                    .bg(theme.bg_card)
                    .border_1()
                    .border_color(if active_in_slot { theme.accent } else { theme.border_subtle })
                    .child(
                        div()
                            .w(px(84.0))
                            .h(px(60.0))
                            .flex_shrink_0()
                            .rounded_md()
                            .overflow_hidden()
                            .bg(theme.bg_sidebar)
                            .border_1()
                            .border_color(theme.border_subtle)
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(match preview_state {
                                Some(Some(Some(path))) => gpui::img(path)
                                    .w_full()
                                    .h_full()
                                    .object_fit(gpui::ObjectFit::Cover)
                                    .into_any_element(),
                                Some(Some(None)) | None => div()
                                    .text_size(px(10.0))
                                    .text_color(theme.text_muted)
                                    .child("—")
                                    .into_any_element(),
                                Some(None) => div()
                                    .text_size(px(10.0))
                                    .text_color(theme.text_muted)
                                    .child("…")
                                    .into_any_element(),
                            }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(theme.text_primary)
                                            .child(entry.name.clone()),
                                    )
                                    .when_some(badge, |d, (label, is_primary)| {
                                        d.child(
                                            div()
                                                .px_1p5()
                                                .py_0p5()
                                                .rounded_sm()
                                                .text_size(px(10.0))
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .bg(if is_primary { theme.accent } else { theme.bg_hover })
                                                .text_color(if is_primary {
                                                    theme.text_on_accent
                                                } else {
                                                    theme.text_secondary
                                                })
                                                .child(label),
                                        )
                                    })
                                    .when_some(entry.installed_version.clone(), |d, ver| {
                                        d.child(
                                            div()
                                                .text_size(px(11.0))
                                                .text_color(theme.text_muted)
                                                .child(format!("v{ver}")),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.text_muted)
                                    .child(meta_line),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .when(has_update, |d| {
                                let uv = entry.update_version.clone().unwrap_or_default();
                                d.child(
                                    div()
                                        .id(("btn-theme-update", idx))
                                        .px_2p5()
                                        .py_1()
                                        .rounded_md()
                                        .bg(theme.accent)
                                        .text_color(theme.text_on_accent)
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .cursor_pointer()
                                        .child(self.t_fmt("settings.ui.theme_update_btn", &[&uv]))
                                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.install_or_update(entry_update.clone(), false, cx);
                                        })),
                                )
                            })
                            .when(!is_installed, |d| {
                                d.child(
                                    div()
                                        .id(("btn-theme-install", idx))
                                        .px_2p5()
                                        .py_1()
                                        .rounded_md()
                                        .bg(theme.accent)
                                        .text_color(theme.text_on_accent)
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .when(!is_busy, |b| b.cursor_pointer().hover(|h| h.bg(theme.accent_hover)))
                                        .when(is_busy, |b| b.opacity(0.6))
                                        .child(if is_busy {
                                            self.t("settings.ui.theme_installing")
                                        } else {
                                            self.t("settings.ui.theme_install_btn")
                                        })
                                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.install_or_update(entry_install.clone(), true, cx);
                                        })),
                                )
                            })
                            .when(is_installed && !active_in_slot, |d| {
                                d.child(
                                    div()
                                        .id(("btn-theme-use", idx))
                                        .px_2p5()
                                        .py_1()
                                        .rounded_md()
                                        .bg(theme.bg_sidebar)
                                        .border_1()
                                        .border_color(theme.border)
                                        .text_color(theme.text_primary)
                                        .text_xs()
                                        .cursor_pointer()
                                        .hover(|h| h.bg(theme.bg_hover))
                                        .child(self.t("settings.ui.theme_use_btn"))
                                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.apply_theme_to_slot(slot, name_select.clone(), cx);
                                        })),
                                )
                            })
                            .when(is_installed, |d| {
                                d.child(
                                    div()
                                        .id(("btn-theme-remove", idx))
                                        .px_2p5()
                                        .py_1()
                                        .rounded_md()
                                        .bg(theme.bg_sidebar)
                                        .border_1()
                                        .border_color(theme.border)
                                        .text_color(rgb(0xe93147))
                                        .text_xs()
                                        .when(!is_busy, |b| b.cursor_pointer().hover(|h| h.bg(theme.bg_hover)))
                                        .when(is_busy, |b| b.opacity(0.6))
                                        .child(self.t("settings.ui.theme_remove_btn"))
                                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.uninstall_theme(name_remove.clone(), cx);
                                        })),
                                )
                            }),
                    ),
            )
    }
}
