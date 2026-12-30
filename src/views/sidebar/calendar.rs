//! Left-sidebar Single Calendar view linked to Daily Notes.
//!
//! Adapted from the `gpui-examples/gpui-kit` Single Calendar layout to match
//! Aquilum's local GPUI `Theme`, `icons`, `i18n`, and `time` types.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use gpui::{div, prelude::*, px, Context, ElementId, MouseButton, MouseDownEvent, Window};
use time::{Date, Duration, Month, OffsetDateTime, Weekday};

use crate::icons;
use crate::plugins::calendar::{
    build_daily_notes_index, load_plugin_data, FirstDayOfWeek, CALENDAR_PLUGIN_ID,
};
use crate::state::FileNode;
use crate::theme::Theme;
use crate::views::app_view::note_preview::PreviewTarget;
use crate::views::app_view::AppView;
use crate::views::settings_view::SettingsTab;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum CalendarViewMode {
    #[default]
    Day,
    Month,
    Year,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct CalendarIndexCacheKey {
    workspace_path: Option<PathBuf>,
    file_tree_version: u64,
    daily_folder: String,
    daily_format: String,
}

#[derive(Clone, Debug)]
pub struct CalendarSidebarState {
    pub view: CalendarViewMode,
    pub selected_date: Option<Date>,
    pub current_year: i32,
    pub current_month: u8,
    years: Vec<Vec<i32>>,
    year_page: usize,
    pub first_day_of_week: FirstDayOfWeek,
    pub notes_by_date: HashMap<Date, Vec<PathBuf>>,
    pub months_with_notes: HashSet<(i32, u8)>,
    pub years_with_notes: HashSet<i32>,
    cache_key: Option<CalendarIndexCacheKey>,
    pub preview_note_idx: usize,
    pub clock_label: String,
}

impl CalendarSidebarState {
    pub fn new(vault_root: Option<&Path>) -> Self {
        let today = local_today();
        let data = load_plugin_data(vault_root);
        let years = build_year_pages(today.year());
        let year_page = find_year_page(&years, today.year());
        Self {
            view: CalendarViewMode::Day,
            selected_date: Some(today),
            current_year: today.year(),
            current_month: u8::from(today.month()),
            years,
            year_page,
            first_day_of_week: data.settings.first_day_of_week,
            notes_by_date: HashMap::new(),
            months_with_notes: HashSet::new(),
            years_with_notes: HashSet::new(),
            cache_key: None,
            preview_note_idx: 0,
            clock_label: String::new(),
        }
    }

    pub fn reload_settings(&mut self, vault_root: Option<&Path>) {
        let data = load_plugin_data(vault_root);
        self.first_day_of_week = data.settings.first_day_of_week;
    }

    pub fn invalidate_cache(&mut self) {
        self.cache_key = None;
    }

    pub fn ensure_notes_index(
        &mut self,
        workspace_path: Option<&Path>,
        file_tree: &[FileNode],
        file_tree_version: u64,
        daily_folder: &str,
        daily_format: &str,
    ) {
        let next_key = CalendarIndexCacheKey {
            workspace_path: workspace_path.map(Path::to_path_buf),
            file_tree_version,
            daily_folder: daily_folder.to_string(),
            daily_format: daily_format.to_string(),
        };
        if self.cache_key.as_ref() == Some(&next_key) {
            return;
        }
        self.notes_by_date =
            build_daily_notes_index(workspace_path, file_tree, daily_folder, daily_format);
        self.months_with_notes.clear();
        self.years_with_notes.clear();
        for date in self.notes_by_date.keys() {
            self.months_with_notes.insert((date.year(), u8::from(date.month())));
            self.years_with_notes.insert(date.year());
        }
        self.cache_key = Some(next_key);
    }

    pub fn go_to_today(&mut self) {
        let today = local_today();
        self.view = CalendarViewMode::Day;
        self.current_year = today.year();
        self.current_month = u8::from(today.month());
        self.selected_date = Some(today);
        self.preview_note_idx = 0;
        self.year_page = find_year_page(&self.years, today.year());
    }

    pub fn prev_month(&mut self) {
        if self.current_month == 1 {
            self.current_year -= 1;
            self.current_month = 12;
        } else {
            self.current_month -= 1;
        }
        self.sync_year_page();
    }

    pub fn next_month(&mut self) {
        if self.current_month == 12 {
            self.current_year += 1;
            self.current_month = 1;
        } else {
            self.current_month += 1;
        }
        self.sync_year_page();
    }

    pub fn has_prev_year_page(&self) -> bool {
        self.year_page > 0
    }

    pub fn has_next_year_page(&self) -> bool {
        self.year_page + 1 < self.years.len()
    }

    pub fn prev_year_page(&mut self) {
        if self.has_prev_year_page() {
            self.year_page -= 1;
        }
    }

    pub fn next_year_page(&mut self) {
        if self.has_next_year_page() {
            self.year_page += 1;
        }
    }

    pub fn years_on_page(&self) -> &[i32] {
        self.years
            .get(self.year_page)
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    pub fn select_month(&mut self, month: u8) {
        self.current_month = month.clamp(1, 12);
        self.view = CalendarViewMode::Day;
    }

    pub fn select_year(&mut self, year: i32) {
        self.current_year = year;
        self.sync_year_page();
        self.view = CalendarViewMode::Day;
    }

    fn sync_year_page(&mut self) {
        if let Some(pos) = self.years.iter().position(|p| p.contains(&self.current_year)) {
            self.year_page = pos;
        }
    }
}

fn local_today() -> Date {
    OffsetDateTime::now_local()
        .unwrap_or_else(|_| OffsetDateTime::now_utc())
        .date()
}

fn build_year_pages(center_year: i32) -> Vec<Vec<i32>> {
    ((center_year - 50)..(center_year + 50))
        .collect::<Vec<_>>()
        .chunks(20)
        .map(<[_]>::to_vec)
        .collect()
}

fn find_year_page(years: &[Vec<i32>], year: i32) -> usize {
    years
        .iter()
        .position(|page| page.contains(&year))
        .unwrap_or(0)
}

fn days_in_month(year: i32, month: u8, first_day: Weekday) -> Vec<Vec<Date>> {
    let month_enum = Month::try_from(month.clamp(1, 12)).unwrap_or(Month::January);
    let first = Date::from_calendar_date(year, month_enum, 1)
        .unwrap_or_else(|_| local_today());
    let next_month_first = if month == 12 {
        Date::from_calendar_date(year + 1, Month::January, 1)
    } else {
        let next_m = Month::try_from(month + 1).unwrap_or(Month::January);
        Date::from_calendar_date(year, next_m, 1)
    }
    .unwrap_or(first);

    let offset =
        (first.weekday().number_days_from_sunday() + 7 - first_day.number_days_from_sunday()) % 7;
    let start = first - Duration::days(offset as i64);
    let total_days = (next_month_first - start).whole_days().max(1) as usize;
    let count = total_days.div_ceil(7) * 7;

    (0..count)
        .map(|n| start + Duration::days(n as i64))
        .collect::<Vec<_>>()
        .chunks(7)
        .map(<[_]>::to_vec)
        .collect()
}

fn month_i18n_key(month: u8) -> &'static str {
    match month {
        1 => "calendar.month.january",
        2 => "calendar.month.february",
        3 => "calendar.month.march",
        4 => "calendar.month.april",
        5 => "calendar.month.may",
        6 => "calendar.month.june",
        7 => "calendar.month.july",
        8 => "calendar.month.august",
        9 => "calendar.month.september",
        10 => "calendar.month.october",
        11 => "calendar.month.november",
        _ => "calendar.month.december",
    }
}

fn weekday_i18n_key(sunday_index: u8) -> &'static str {
    match sunday_index % 7 {
        0 => "calendar.week.sun",
        1 => "calendar.week.mon",
        2 => "calendar.week.tue",
        3 => "calendar.week.wed",
        4 => "calendar.week.thu",
        5 => "calendar.week.fri",
        _ => "calendar.week.sat",
    }
}

impl AppView {
    /// Returns true if the built-in `calendar` core plugin is enabled in the active vault.
    pub fn is_calendar_plugin_enabled(&self) -> bool {
        self.state
            .vault
            .as_ref()
            .is_some_and(|v| v.is_core_plugin_enabled(CALENDAR_PLUGIN_ID))
    }

    /// Reloads `calendar` plugin settings from disk and reconciles active sidebar mode.
    pub fn refresh_calendar_plugin_settings(&mut self) {
        let root = self.state.workspace_path.as_deref();
        self.calendar.reload_settings(root);
        self.calendar.invalidate_cache();
        if !self.is_calendar_plugin_enabled()
            && self.sidebar_mode == crate::views::sidebar::SidebarMode::Calendar
        {
            self.sidebar_mode = crate::views::sidebar::SidebarMode::Files;
            self.state.session.sidebar_mode = crate::views::sidebar::SidebarMode::Files;
            self.state.save_session_state();
        }
    }

    /// Rebuilds the cached daily-notes-by-date index only when vault tree or template settings changed.
    pub fn sync_calendar_notes_index(&mut self) {
        self.calendar.ensure_notes_index(
            self.state.workspace_path.as_deref(),
            &self.state.file_tree,
            self.state.file_tree_version,
            &self.config.daily_notes.folder,
            &self.config.daily_notes.format,
        );
    }

    /// Opens the left sidebar in Calendar mode.
    pub fn open_sidebar_calendar(&mut self, cx: &mut Context<Self>) {
        if !self.is_calendar_plugin_enabled() {
            return;
        }
        self.sync_calendar_notes_index();
        self.sidebar_mode = crate::views::sidebar::SidebarMode::Calendar;
        self.sidebar_collapsed = false;
        self.state.session.sidebar_mode = crate::views::sidebar::SidebarMode::Calendar;
        self.state.save_session_state();
        cx.notify();
    }

    /// Jumps the sidebar calendar back to today's month and selects today.
    pub fn calendar_go_to_today(&mut self, cx: &mut Context<Self>) {
        self.calendar.go_to_today();
        if let Some(preview) = self.calendar_note_preview.as_mut() {
            preview.scroll_top = 0.0;
        }
        self.sync_calendar_notes_index();
        self.sync_calendar_preview();
        cx.notify();
    }

    /// Ensures the read-only note preview state matches the currently selected date's note.
    pub fn sync_calendar_preview(&mut self) {
        let target = (self.calendar.view == CalendarViewMode::Day)
            .then_some(self.calendar.selected_date)
            .flatten()
            .and_then(|date| {
                let paths = self.calendar.notes_by_date.get(&date)?;
                if paths.is_empty() {
                    return None;
                }
                let idx = self.calendar.preview_note_idx.min(paths.len() - 1);
                self.calendar.preview_note_idx = idx;
                Some(paths[idx].clone())
            });

        let Some(path) = target else {
            self.calendar_note_preview = None;
            self.state.sidebar_preview_doc_id = None;
            self.state.sidebar_preview_edits.clear();
            self.calendar_preview_scrollbar_drag.end();
            return;
        };

        self.sync_note_preview_for(PreviewTarget::Calendar, &path, self.state.file_tree_version);
    }

    /// Refreshes the live clock label on today's calendar preview button when
    /// the formatted time changes.
    pub fn poll_calendar_clock(&mut self, cx: &mut Context<Self>) {
        if self.sidebar_mode != crate::views::sidebar::SidebarMode::Calendar
            || self.sidebar_collapsed
            || self.calendar.view != CalendarViewMode::Day
        {
            return;
        }
        let today = local_today();
        if self.calendar.selected_date != Some(today)
            || !self.calendar.notes_by_date.contains_key(&today)
        {
            return;
        }
        let now = OffsetDateTime::now_local()
            .unwrap_or_else(|_| OffsetDateTime::now_utc());
        let label = crate::settings::format_daily_time_text(
            &self.config.templates.time_format,
            now,
        );
        if self.calendar.clock_label != label {
            self.calendar.clock_label = label;
            cx.notify();
        }
    }

    /// Handles double-click on a calendar day: opens an existing matching daily note.
    /// Does not create new notes; creation is triggered explicitly via the empty-date button.
    fn activate_calendar_date(&mut self, date: Date, window: &mut Window, cx: &mut Context<Self>) {
        self.calendar.selected_date = Some(date);
        self.calendar.current_year = date.year();
        self.calendar.current_month = u8::from(date.month());
        self.sync_calendar_notes_index();

        if let Some(existing) = self
            .calendar
            .notes_by_date
            .get(&date)
            .and_then(|paths| paths.first())
            .cloned()
        {
            self.select_note(existing, true, window, cx);
        } else {
            self.calendar.preview_note_idx = 0;
            self.sync_calendar_preview();
            cx.notify();
        }
    }

    /// Creates or opens the calendar note for `date` from the empty-date card button,
    /// without inserting a timestamp entry.
    fn create_calendar_note(&mut self, date: Date, window: &mut Window, cx: &mut Context<Self>) {
        if self.config.daily_notes.folder.trim().is_empty() {
            self.state.status_text = self.t("calendar.no_folder_status");
            cx.notify();
            return;
        }
        self.calendar.selected_date = Some(date);
        self.calendar.current_year = date.year();
        self.calendar.current_month = u8::from(date.month());
        self.open_or_create_daily_note_for_date(date, window, cx);
        self.sync_calendar_notes_index();
        self.sync_calendar_preview();
        cx.notify();
    }

    /// Renders the Single Calendar panel in the left sidebar.
    pub fn render_sidebar_calendar(
        &self,
        theme: &Theme,
        window: &mut Window,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let cal = &self.calendar;
        let today = local_today();
        let view = cal.view;
        let prev_disabled = view == CalendarViewMode::Month
            || (view == CalendarViewMode::Year && !cal.has_prev_year_page());
        let next_disabled = view == CalendarViewMode::Month
            || (view == CalendarViewMode::Year && !cal.has_next_year_page());

        let header = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .pb_1p5()
            .child(
                div()
                    .id("calendar-prev")
                    .flex()
                    .items_center()
                    .justify_center()
                    .w(px(26.0))
                    .h(px(26.0))
                    .rounded_md()
                    .when(prev_disabled, |d| d.opacity(0.4))
                    .when(!prev_disabled, |d| {
                        d.cursor_pointer()
                            .hover(|h| h.bg(theme.bg_hover))
                            .on_click(cx.listener(|this, _, _, cx| {
                                match this.calendar.view {
                                    CalendarViewMode::Day => this.calendar.prev_month(),
                                    CalendarViewMode::Year => this.calendar.prev_year_page(),
                                    CalendarViewMode::Month => {}
                                }
                                cx.notify();
                            }))
                    })
                    .child(icons::icon(
                        icons::ICON_CHEVRON_LEFT,
                        14.0,
                        theme.text_secondary,
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .child(
                        div()
                            .id("calendar-month-toggle")
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .cursor_pointer()
                            .text_xs()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .when(view == CalendarViewMode::Month, |d| {
                                d.bg(theme.accent).text_color(theme.text_on_accent)
                            })
                            .when(view != CalendarViewMode::Month, |d| {
                                d.text_color(theme.text_primary)
                                    .hover(|h| h.bg(theme.bg_hover))
                            })
                            .child(self.t(month_i18n_key(cal.current_month)))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.calendar.view = if this.calendar.view == CalendarViewMode::Month {
                                    CalendarViewMode::Day
                                } else {
                                    CalendarViewMode::Month
                                };
                                cx.notify();
                            })),
                    )
                    .child(
                        div()
                            .id("calendar-year-toggle")
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .cursor_pointer()
                            .text_xs()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .when(view == CalendarViewMode::Year, |d| {
                                d.bg(theme.accent).text_color(theme.text_on_accent)
                            })
                            .when(view != CalendarViewMode::Year, |d| {
                                d.text_color(theme.text_primary)
                                    .hover(|h| h.bg(theme.bg_hover))
                            })
                            .child(cal.current_year.to_string())
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.calendar.view = if this.calendar.view == CalendarViewMode::Year {
                                    CalendarViewMode::Day
                                } else {
                                    CalendarViewMode::Year
                                };
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .id("calendar-next")
                    .flex()
                    .items_center()
                    .justify_center()
                    .w(px(26.0))
                    .h(px(26.0))
                    .rounded_md()
                    .when(next_disabled, |d| d.opacity(0.4))
                    .when(!next_disabled, |d| {
                        d.cursor_pointer()
                            .hover(|h| h.bg(theme.bg_hover))
                            .on_click(cx.listener(|this, _, _, cx| {
                                match this.calendar.view {
                                    CalendarViewMode::Day => this.calendar.next_month(),
                                    CalendarViewMode::Year => this.calendar.next_year_page(),
                                    CalendarViewMode::Month => {}
                                }
                                cx.notify();
                            }))
                    })
                    .child(icons::icon(
                        icons::ICON_CHEVRON_RIGHT,
                        14.0,
                        theme.text_secondary,
                    )),
            );

        let body = match view {
            CalendarViewMode::Day => self.render_calendar_day_grid(today, theme, cx),
            CalendarViewMode::Month => self.render_calendar_month_grid(theme, cx),
            CalendarViewMode::Year => self.render_calendar_year_grid(theme, cx),
        };

        let card = div()
            .id("sidebar-calendar-card")
            .w_full()
            .rounded_lg()
            .border_1()
            .border_color(theme.border)
            .bg(theme.bg_card)
            .p_2()
            .flex()
            .flex_col()
            .gap_1()
            .child(header)
            .child(body);

        let folder_configured = !self.config.daily_notes.folder.trim().is_empty();
        let is_selected_today = cal.selected_date == Some(today);
        let selected_day = (view == CalendarViewMode::Day)
            .then_some(cal.selected_date)
            .flatten();
        let selected_paths = selected_day.and_then(|date| cal.notes_by_date.get(&date));
        let empty_date = (folder_configured && selected_paths.is_none())
            .then_some(selected_day)
            .flatten();

        div()
            .id("sidebar-calendar-panel")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap_2()
            .child(card)
            .when_some(selected_paths, |d, paths| {
                d.child(self.render_calendar_note_preview(
                    paths,
                    is_selected_today,
                    theme,
                    window,
                    cx,
                ))
            })
            .when_some(empty_date, |d, date| {
                let now = OffsetDateTime::now_local()
                    .unwrap_or_else(|_| OffsetDateTime::now_utc());
                let date_label = crate::settings::daily_note_file_stem(
                    &self.config.daily_notes.format,
                    now.replace_date(date),
                );
                d.child(
                    div()
                        .id("calendar-empty-date-card")
                        .w_full()
                        .rounded_lg()
                        .border_1()
                        .border_color(theme.border)
                        .bg(theme.bg_card)
                        .px_2p5()
                        .py_2()
                        .flex()
                        .flex_col()
                        .gap_1p5()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_0p5()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(theme.text_primary)
                                        .truncate()
                                        .child(date_label),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(theme.text_muted)
                                        .child(self.t("calendar.no_daily_note")),
                                ),
                        )
                        .child(
                            div().flex().flex_row().child(
                                div()
                                    .id("btn-calendar-create-note")
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap_1()
                                    .px_2()
                                    .py_1()
                                    .rounded_md()
                                    .bg(theme.bg_hover)
                                    .cursor_pointer()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(theme.accent)
                                    .hover(|h| h.bg(theme.bg_selected))
                                    .child(icons::icon(icons::ICON_PLUS, 12.0, theme.accent))
                                    .child(self.t("calendar.create_note"))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.create_calendar_note(date, window, cx);
                                    })),
                            ),
                        ),
                )
            })
            .when(!folder_configured, |d| {
                d.child(
                    div()
                        .id("calendar-no-folder-hint")
                        .p_2()
                        .rounded_md()
                        .border_1()
                        .border_color(theme.border_subtle)
                        .bg(theme.bg_app)
                        .flex()
                        .flex_col()
                        .gap_1p5()
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.text_muted)
                                .child(self.t("calendar.no_folder_hint")),
                        )
                        .child(
                            div().flex().flex_row().child(
                                div()
                                    .id("btn-calendar-open-templates-settings")
                                    .px_2()
                                    .py_1()
                                    .rounded_md()
                                    .bg(theme.bg_hover)
                                    .cursor_pointer()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(theme.accent)
                                    .hover(|h| h.bg(theme.bg_selected))
                                    .child(self.t("calendar.configure_folder"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.open_settings(Some(SettingsTab::Templates), cx);
                                    })),
                            ),
                        ),
                )
            })
    }

    fn render_calendar_day_grid(
        &self,
        today: Date,
        theme: &Theme,
        cx: &Context<Self>,
    ) -> gpui::Div {
        let cal = &self.calendar;
        let first_day = cal.first_day_of_week.weekday();
        let first_sunday_offset = first_day.number_days_from_sunday();
        let weeks = days_in_month(cal.current_year, cal.current_month, first_day);

        let weekday_row = div()
            .flex()
            .flex_row()
            .w_full()
            .children((0..7u8).map(|idx| {
                let day_idx = (idx + first_sunday_offset) % 7;
                div()
                    .id(ElementId::Name(format!("calendar-weekday-{day_idx}").into()))
                    .flex_1()
                    .h(px(22.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(11.0))
                    .text_color(theme.text_muted)
                    .child(self.t(weekday_i18n_key(day_idx)))
            }));

        let week_rows = weeks.into_iter().map(|week| {
            div()
                .flex()
                .flex_row()
                .w_full()
                .gap(px(1.0))
                .children(week.into_iter().map(|date| {
                    let is_active = cal.selected_date == Some(date);
                    let is_today = date == today;
                    let is_other_month = u8::from(date.month()) != cal.current_month;
                    let has_note = cal.notes_by_date.contains_key(&date);

                    div()
                        .id(ElementId::Name(format!("calendar-day-{date}").into()))
                        .flex_1()
                        .h(px(31.0))
                        .rounded_md()
                        .flex()
                        .flex_col()
                        .gap(px(1.5))
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .when(is_active, |d| {
                            d.bg(theme.accent).text_color(theme.text_on_accent)
                        })
                        .when(is_today && !is_active, |d| {
                            d.border_1()
                                .border_color(theme.accent)
                                .text_color(theme.accent)
                        })
                        .when(!is_active && !is_today && is_other_month, |d| {
                            d.text_color(theme.text_muted).opacity(0.55)
                        })
                        .when(!is_active && !is_today && !is_other_month, |d| {
                            d.text_color(theme.text_primary)
                        })
                        .when(!is_active, |d| d.hover(|h| h.bg(theme.bg_hover)))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                                if event.click_count >= 2 {
                                    this.activate_calendar_date(date, window, cx);
                                } else {
                                    if this.calendar.selected_date != Some(date) {
                                        this.calendar.selected_date = Some(date);
                                        this.calendar.preview_note_idx = 0;
                                        this.sync_calendar_preview();
                                    }
                                    cx.notify();
                                }
                            }),
                        )
                        .child(
                            div()
                                .text_xs()
                                .line_height(px(14.0))
                                .when(is_active || is_today || has_note, |d| {
                                    d.font_weight(gpui::FontWeight::MEDIUM)
                                })
                                .child(date.day().to_string()),
                        )
                        .child(calendar_dot_slot(has_note, is_active, theme))
                }))
        });

        div()
            .flex()
            .flex_col()
            .w_full()
            .gap(px(2.0))
            .child(weekday_row)
            .children(week_rows)
    }

    fn render_calendar_month_grid(&self, theme: &Theme, cx: &Context<Self>) -> gpui::Div {
        let current = self.calendar.current_month;
        let current_year = self.calendar.current_year;
        let months: Vec<u8> = (1..=12).collect();
        div().flex().flex_col().w_full().gap_1().children(
            months.chunks(3).map(|row| {
                div().flex().flex_row().w_full().gap_1().children(
                    row.iter().map(|&month| {
                        let is_active = month == current;
                        let has_note = self
                            .calendar
                            .months_with_notes
                            .contains(&(current_year, month));
                        div()
                            .id(ElementId::Name(format!("calendar-month-{month}").into()))
                            .flex_1()
                            .h(px(36.0))
                            .rounded_md()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .text_xs()
                            .when(is_active, |d| {
                                d.bg(theme.accent)
                                    .text_color(theme.text_on_accent)
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                            })
                            .when(!is_active, |d| {
                                d.text_color(theme.text_primary)
                                    .hover(|h| h.bg(theme.bg_hover))
                            })
                            .child(
                                div()
                                    .line_height(px(14.0))
                                    .when(!is_active && has_note, |d| {
                                        d.font_weight(gpui::FontWeight::MEDIUM)
                                    })
                                    .child(self.t(month_i18n_key(month))),
                            )
                            .child(calendar_dot_slot(has_note, is_active, theme))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.calendar.select_month(month);
                                cx.notify();
                            }))
                    }),
                )
            }),
        )
    }

    fn render_calendar_year_grid(&self, theme: &Theme, cx: &Context<Self>) -> gpui::Div {
        let current = self.calendar.current_year;
        let years = self.calendar.years_on_page().to_vec();
        div().flex().flex_col().w_full().gap_1().children(
            years.chunks(4).map(|row| {
                div().flex().flex_row().w_full().gap_1().children(
                    row.iter().map(|&year| {
                        let is_active = year == current;
                        let has_note = self.calendar.years_with_notes.contains(&year);
                        div()
                            .id(ElementId::Name(format!("calendar-year-{year}").into()))
                            .flex_1()
                            .h(px(32.0))
                            .rounded_md()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .text_xs()
                            .when(is_active, |d| {
                                d.bg(theme.accent)
                                    .text_color(theme.text_on_accent)
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                            })
                            .when(!is_active, |d| {
                                d.text_color(theme.text_primary)
                                    .hover(|h| h.bg(theme.bg_hover))
                            })
                            .child(
                                div()
                                    .line_height(px(14.0))
                                    .when(!is_active && has_note, |d| {
                                        d.font_weight(gpui::FontWeight::MEDIUM)
                                    })
                                    .child(year.to_string()),
                            )
                            .child(calendar_dot_slot(has_note, is_active, theme))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.calendar.select_year(year);
                                cx.notify();
                            }))
                    }),
                )
            }),
        )
    }
}

fn calendar_dot_slot(has_note: bool, is_active: bool, theme: &Theme) -> gpui::Div {
    let dot_color = if is_active {
        theme.text_on_accent
    } else {
        theme.accent
    };
    div()
        .h(px(4.0))
        .flex()
        .items_center()
        .justify_center()
        .when(has_note, |d| {
            d.child(div().w(px(4.0)).h(px(4.0)).rounded_full().bg(dot_color))
        })
}

impl AppView {
    fn render_calendar_note_preview(
        &self,
        paths: &[PathBuf],
        is_today: bool,
        theme: &Theme,
        window: &mut Window,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let idx = self.calendar.preview_note_idx.min(paths.len().saturating_sub(1));
        let path = paths[idx].clone();
        let title = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();
        let path_for_open = path.clone();
        let path_for_header = path.clone();
        let path_for_add = path.clone();
        let total = paths.len();
        let now = OffsetDateTime::now_local()
            .unwrap_or_else(|_| OffsetDateTime::now_utc());
        let time_label = crate::settings::format_daily_time_text(
            &self.config.templates.time_format,
            now,
        );

        let header = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .flex_shrink_0()
            .h(px(30.0))
            .gap_1()
            .px_2p5()
            .border_b_1()
            .border_color(theme.border_subtle)
            .bg(theme.bg_sidebar)
            .child(
                div()
                    .id("btn-calendar-preview-title")
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1p5()
                    .flex_1()
                    .min_w_0()
                    .cursor_pointer()
                    .hover(|h| h.text_color(theme.accent))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.select_note(path_for_header.clone(), true, window, cx);
                    }))
                    .child(icons::icon(icons::ICON_FILE_TEXT, 12.0, theme.text_muted))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_xs()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.text_primary)
                            .child(title),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .flex_shrink_0()
                    .when(is_today, |row| {
                        row.child(
                            div()
                                .id("btn-calendar-preview-add-entry")
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_1()
                                .px_1p5()
                                .py_0p5()
                                .rounded_md()
                                .cursor_pointer()
                                .bg(theme.bg_hover)
                                .hover(|h| h.bg(theme.bg_selected))
                                .text_xs()
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(theme.accent)
                                .child(icons::icon(icons::ICON_PLUS, 11.0, theme.accent))
                                .child(time_label)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    let now = OffsetDateTime::now_local()
                                        .unwrap_or_else(|_| OffsetDateTime::now_utc());
                                    this.open_existing_daily_note_with_entry(
                                        path_for_add.clone(),
                                        now,
                                        window,
                                        cx,
                                    );
                                })),
                        )
                    })
                    .when(total > 1, |row| {
                        row.child(
                            div()
                                .id("btn-calendar-preview-prev")
                                .p_0p5()
                                .rounded_sm()
                                .cursor_pointer()
                                .hover(|h| h.bg(theme.bg_hover))
                                .child(icons::icon(
                                    icons::ICON_CHEVRON_LEFT,
                                    12.0,
                                    theme.text_secondary,
                                ))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if this.calendar.preview_note_idx == 0 {
                                        this.calendar.preview_note_idx = total - 1;
                                    } else {
                                        this.calendar.preview_note_idx -= 1;
                                    }
                                    this.sync_calendar_preview();
                                    cx.notify();
                                })),
                        )
                        .child(
                            div()
                                .text_size(px(10.0))
                                .text_color(theme.text_muted)
                                .child(format!("{}/{}", idx + 1, total)),
                        )
                        .child(
                            div()
                                .id("btn-calendar-preview-next")
                                .p_0p5()
                                .rounded_sm()
                                .cursor_pointer()
                                .hover(|h| h.bg(theme.bg_hover))
                                .child(icons::icon(
                                    icons::ICON_CHEVRON_RIGHT,
                                    12.0,
                                    theme.text_secondary,
                                ))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.calendar.preview_note_idx =
                                        (this.calendar.preview_note_idx + 1) % total;
                                    this.sync_calendar_preview();
                                    cx.notify();
                                })),
                        )
                    })
                    .child(
                        div()
                            .id("btn-calendar-preview-open")
                            .p_0p5()
                            .rounded_sm()
                            .cursor_pointer()
                            .hover(|h| h.bg(theme.bg_hover))
                            .child(icons::icon(
                                icons::ICON_EXTERNAL_LINK,
                                12.0,
                                theme.text_muted,
                            ))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.select_note(path_for_open.clone(), true, window, cx);
                            })),
                    ),
            );

        div()
            .id("calendar-note-preview")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .rounded_lg()
            .border_1()
            .border_color(theme.border)
            .bg(theme.bg_card)
            .overflow_hidden()
            .child(header)
            .child(self.render_note_preview_body(PreviewTarget::Calendar, theme, window, cx))
    }
}
