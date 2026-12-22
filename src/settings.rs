use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

mod typography;
pub use typography::*;

// =========================================================================
// Settings Models
// =========================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Bm25fParams {
    pub k1: f32,
    pub k3: f32,
    pub b_title: f32,
    pub b_body: f32,
    pub title_weight: f32,
}

impl Default for Bm25fParams {
    fn default() -> Self {
        Self {
            k1: 1.2,
            k3: 8.0,
            b_title: 0.3,
            b_body: 0.75,
            title_weight: 2.5,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AnalysisSettings {
    pub bm25f_params: Bm25fParams,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SearchIndexSettings {
    pub candidate_pool_size: usize,
    pub max_query_terms: usize,
}

impl Default for SearchIndexSettings {
    fn default() -> Self {
        Self {
            candidate_pool_size: 256,
            max_query_terms: 64,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FontSettings {
    pub font_family: String,
    pub font_weight: u32,
    pub font_size_base: u32,
}

impl Default for FontSettings {
    fn default() -> Self {
        Self {
            font_family: "Inter".to_string(),
            font_weight: 400,
            font_size_base: 14,
        }
    }
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct HeadingStyle {
    pub font_size: u32,
    pub color_name: String,
    #[serde(default = "default_true")]
    pub bold: bool,
    #[serde(default)]
    pub italic: bool,
}

impl HeadingStyle {
    pub fn new(font_size: u32, color_name: &str) -> Self {
        Self {
            font_size,
            color_name: color_name.to_string(),
            bold: true,
            italic: false,
        }
    }

    pub fn with_style(font_size: u32, color_name: &str, bold: bool, italic: bool) -> Self {
        Self {
            font_size,
            color_name: color_name.to_string(),
            bold,
            italic,
        }
    }
}

impl Default for HeadingStyle {
    fn default() -> Self {
        Self {
            font_size: 16,
            color_name: "blue".to_string(),
            bold: true,
            italic: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct HeadingsSettings {
    pub h1: HeadingStyle,
    pub h2: HeadingStyle,
    pub h3: HeadingStyle,
    pub h4: HeadingStyle,
    pub h5: HeadingStyle,
    pub h6: HeadingStyle,
}

impl Default for HeadingsSettings {
    fn default() -> Self {
        Self {
            h1: HeadingStyle::new(22, "blue"),
            h2: HeadingStyle::new(19, "sky_blue"),
            h3: HeadingStyle::new(17, "bluish_green"),
            h4: HeadingStyle::new(15, "orange"),
            h5: HeadingStyle::new(14, "vermilion"),
            h6: HeadingStyle::new(13, "reddish_purple"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum NoteAlignment {
    #[default]
    Center,
    Left,
}

impl NoteAlignment {
    pub fn is_left(&self) -> bool {
        matches!(self, Self::Left)
    }

    pub fn is_center(&self) -> bool {
        matches!(self, Self::Center)
    }
}

/// Where the note's frontmatter properties are displayed: inside the note page
/// (the default) or in the right sidebar's Properties panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum PropertiesPosition {
    #[default]
    Inline,
    Sidebar,
}

impl PropertiesPosition {
    pub fn is_sidebar(&self) -> bool {
        matches!(self, Self::Sidebar)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TitleAlignment {
    #[serde(alias = "left")]
    WindowLeft,
    #[serde(alias = "center")]
    WindowCenter,
    EditorLeft,
    EditorCenter,
}

impl Default for TitleAlignment {
    fn default() -> Self {
        Self::WindowLeft
    }
}

impl TitleAlignment {
    pub fn is_window_left(&self) -> bool {
        matches!(self, Self::WindowLeft)
    }

    pub fn is_window_center(&self) -> bool {
        matches!(self, Self::WindowCenter)
    }

    pub fn is_editor_left(&self) -> bool {
        matches!(self, Self::EditorLeft)
    }

    pub fn is_editor_center(&self) -> bool {
        matches!(self, Self::EditorCenter)
    }
}

/// The note column is 500 px at slider position 0. Positions 1..=98
/// interpolate linearly towards the display-dependent maximum; position 99 is
/// that maximum; position 100 takes the window's full editor width.
pub const NOTE_WIDTH_MIN_PX: u32 = 500;

/// Slider-99 maximum on a display whose logical width is
/// [`NOTE_WIDTH_REFERENCE_PX`] or narrower.
pub const NOTE_WIDTH_MAX_AT_REFERENCE_PX: u32 = 1700;
pub const NOTE_WIDTH_REFERENCE_PX: f32 = 1920.0;
pub const NOTE_WIDTH_EXTRA_RATIO: f32 = 0.25;
pub const NOTE_WIDTH_EXTRA_CAP_PX: f32 = 400.0;

/// Slider positions the status-bar badge cycles through on click.
pub const NOTE_WIDTH_PRESETS: [u32; 4] = [30, 45, 80, 100];

/// Slider-99 width for this display. The width is logical (physical resolution
/// divided by the OS scale), so 4K at 175 % behaves like a 2194 px display.
/// Ultrawide and other wide displays get `(logical_width - 1920) * 0.25` extra
/// pixels, capped at 400.
pub fn note_width_max_px(display_width: f32) -> u32 {
    let extra = ((display_width - NOTE_WIDTH_REFERENCE_PX).max(0.0) * NOTE_WIDTH_EXTRA_RATIO)
        .min(NOTE_WIDTH_EXTRA_CAP_PX)
        .round() as u32;
    NOTE_WIDTH_MAX_AT_REFERENCE_PX + extra
}

/// `display_width` is the logical width of the monitor; `window_max_width` is
/// the slider-100 width for the current window (measured from the window, not
/// from a split pane).
pub fn note_width_px(slider: u32, display_width: f32, window_max_width: f32) -> u32 {
    let slider = slider.min(100);
    let table_max = note_width_max_px(display_width);
    if slider == 100 {
        return (window_max_width.round() as u32).max(table_max);
    }
    if slider == 99 {
        return table_max;
    }
    let min = NOTE_WIDTH_MIN_PX as f32;
    (min + (table_max as f32 - min) * slider as f32 / 100.0).round() as u32
}

/// Next preset in the click cycle. A position that is not a preset (set by
/// dragging or scrolling the slider) snaps back to the first preset.
pub fn next_note_width_preset(current: u32) -> u32 {
    NOTE_WIDTH_PRESETS
        .iter()
        .position(|&preset| preset == current)
        .map(|index| NOTE_WIDTH_PRESETS[(index + 1) % NOTE_WIDTH_PRESETS.len()])
        .unwrap_or(NOTE_WIDTH_PRESETS[0])
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct EditorSettings {
    pub save_debounce_ms: u32,
    pub line_height: f32,
    pub max_width_ch: u32,
    pub word_wrap: bool,
    pub smart_dashes: bool,
    pub list_callouts: bool,
    pub auto_link_title: bool,
    pub live_tabs: u32,
    pub link_suggest: bool,
    pub link_suggest_min_chars: u32,
    pub headings: HeadingsSettings,
    pub hide_current_line_on_selection: bool,
    /// Short wheel ease (~90 ms, hard landing) instead of instant steps.
    /// Off by default: when the wheel stops, the text stops.
    pub wheel_smooth_scroll: bool,
    /// Overview-ruler marks on the editor scrollbar: cursor line + selection
    /// span. On by default.
    pub scrollbar_ruler: bool,
    /// Wide Zed-style editor scrollbar: a 16 px lane with a visible track and
    /// a full-width square thumb instead of the floating pill. Off by default.
    pub wide_scrollbar: bool,
    /// Whether to keep cursor column stable when clicking on collapsed markdown tags or headings.
    /// Default is true.
    #[serde(default = "default_true")]
    pub exact_reveal_cursor: bool,
    /// Whether to use adaptive debouncing and deadline based on document size.
    /// On by default.
    pub adaptive_save: bool,
    /// Automatically save dirty notes when the application window loses focus.
    /// On by default.
    pub save_on_blur: bool,
    /// Whether to display invisible characters (spaces, line breaks, EOF) in red.
    /// Off by default.
    #[serde(default)]
    pub show_invisibles: bool,
    /// Status-bar slider position (0..=100). Positions 1..=98 follow the
    /// display-dependent table, 99 is its maximum, and 100 takes the window's
    /// full editor width. Default is 100.
    pub editor_width_pct: u32,
    /// Pale bands marking the editor area excluded by the width limit. On by
    /// default; when off, the current-line wash spans the whole editor pane.
    pub show_width_limit_zones: bool,
    /// Note alignment inside the editor pane (Center or Left). Default is Center.
    pub note_align: NoteAlignment,
    /// Where properties are displayed: inline in the note (default) or in the
    /// right sidebar. In sidebar mode the note keeps a right-aligned
    /// `Properties >` entry point instead of the block.
    pub properties_position: PropertiesPosition,
    /// Note title alignment (WindowLeft, WindowCenter, EditorLeft, EditorCenter). Default is WindowLeft.
    #[serde(default)]
    pub title_align: TitleAlignment,
    /// Font size (in px) of the document title input above the editor.
    #[serde(default = "default_title_font_size")]
    pub title_font_size: u32,
    /// Color (hex or preset name) of the document title input above the editor.
    #[serde(default = "default_title_color")]
    pub title_color: String,
    /// Font size (px) of code block body lines. `None` follows the editor base
    /// size, so code blocks keep scaling with the note until a size is chosen.
    pub code_font_size: Option<u32>,
    /// Font family of code block body lines. `None` follows the editor font
    /// family, so code blocks keep the editor typeface until a family is chosen.
    pub code_font_family: Option<String>,
    /// Font size (px) of table cell text. `None` follows the editor base size,
    /// so tables keep scaling with the note until a size is chosen.
    pub table_font_size: Option<u32>,
    /// Font family of table cell text. `None` follows the editor font family,
    /// so tables keep the editor typeface until a family is chosen.
    pub table_font_family: Option<String>,
    #[serde(flatten)]
    pub font: FontSettings,
}

fn default_title_font_size() -> u32 {
    28
}

fn default_title_color() -> String {
    "#f44336".to_string()
}

impl Default for EditorSettings {
    fn default() -> Self {
        Self {
            save_debounce_ms: 1000,
            line_height: 1.8,
            max_width_ch: 65,
            word_wrap: true,
            smart_dashes: true,
            list_callouts: true,
            auto_link_title: true,
            live_tabs: 3,
            link_suggest: true,
            link_suggest_min_chars: 2,
            headings: HeadingsSettings::default(),
            hide_current_line_on_selection: true,
            wheel_smooth_scroll: false,
            scrollbar_ruler: true,
            wide_scrollbar: false,
            exact_reveal_cursor: true,
            adaptive_save: true,
            save_on_blur: true,
            show_invisibles: false,
            editor_width_pct: 100,
            show_width_limit_zones: true,
            note_align: NoteAlignment::Center,
            properties_position: PropertiesPosition::Inline,
            title_align: TitleAlignment::WindowLeft,
            title_font_size: default_title_font_size(),
            title_color: default_title_color(),
            code_font_size: None,
            code_font_family: None,
            table_font_size: None,
            table_font_family: None,
            font: FontSettings {
                font_family: "iA Writer Mono".to_string(),
                font_weight: 400,
                font_size_base: 16,
            },
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ReaderSettings {
    pub line_height: f32,
    pub max_width_ch: u32,
    pub margin_px: u32,
    pub justify: bool,
    pub hyphenate: bool,
    pub flow: String,
    #[serde(flatten)]
    pub font: FontSettings,
}

impl Default for ReaderSettings {
    fn default() -> Self {
        Self {
            line_height: 1.6,
            max_width_ch: 65,
            margin_px: 48,
            justify: true,
            hyphenate: true,
            flow: "paginated".to_string(),
            font: FontSettings {
                font_family: "iA Writer Quattro".to_string(),
                font_weight: 400,
                font_size_base: 18,
            },
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct UiSettings {
    pub theme: String,
    /// Preset id used when the light appearance is active.
    pub light_theme: String,
    /// Preset id used when the dark appearance is active.
    pub dark_theme: String,
    pub language: String,
    pub primary_color: String,
    pub sidebar_smart_scroll: bool,
    /// Read-only preview card below the file tree: a single click previews a
    /// note, a double click opens it in the editor.
    pub explorer_preview: bool,
    pub swap_tab_bar_buttons: bool,
    /// Draw a hairline frame around the window while it is not maximized.
    pub window_border: bool,
    /// Show the OS drop shadow around the window (Windows).
    pub window_shadow: bool,
    pub combine_right_sidebar_links: bool,
    /// Hide backlinks / outgoing / images sections that have no entries in the combined links panel.
    pub hide_empty_link_sections: bool,
    /// Animate shared-node edges in the graph view with marching dashes.
    pub graph_animate_common_links: bool,
    /// Show link directions for the highlighted graph node as small arrows
    /// beside each edge.
    pub graph_link_direction_markers: bool,
    /// Render the graph in interactive 3D orbit perspective mode instead of 2D.
    pub graph_3d_mode: bool,
    /// Visual and force parameters tuned in the graph settings panel.
    pub graph_params: crate::graph::GraphDisplayParams,
    #[serde(flatten)]
    pub font: FontSettings,
}

impl Default for UiSettings {
    fn default() -> Self {
        Self {
            theme: "system".to_string(),
            light_theme: "light".to_string(),
            dark_theme: "dark".to_string(),
            language: String::new(),
            primary_color: String::new(),
            sidebar_smart_scroll: false,
            explorer_preview: false,
            swap_tab_bar_buttons: true,
            window_border: true,
            window_shadow: true,
            combine_right_sidebar_links: false,
            hide_empty_link_sections: false,
            graph_animate_common_links: true,
            graph_link_direction_markers: true,
            graph_3d_mode: false,
            graph_params: crate::graph::GraphDisplayParams::default(),
            font: FontSettings {
                font_family: "Inter".to_string(),
                font_weight: 400,
                font_size_base: 14,
            },
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TrashSettings {
    pub retention_days: u32,
}

impl Default for TrashSettings {
    fn default() -> Self {
        Self {
            retention_days: 30,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct TemplateSettings {
    pub folder: String,
    pub date_format: String,
    pub time_format: String,
}

impl Default for TemplateSettings {
    fn default() -> Self {
        Self {
            folder: "Templates".to_string(),
            date_format: "YYYY-MM-DD".to_string(),
            time_format: "HH:mm".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct DailyNoteSettings {
    /// Whether the daily-note action is offered in the UI.
    pub enabled: bool,
    /// File name format. `{{TOKEN}}` placeholders are replaced with the
    /// current date and time; everything else is used literally.
    pub format: String,
    /// Folder relative to the vault root. Empty means the vault root.
    pub folder: String,
    /// Vault-relative path of the note copied into a new daily note.
    pub template: String,
}

impl Default for DailyNoteSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            format: "{{YYYY}}-{{MM}}-{{DD}}".to_string(),
            folder: String::new(),
            template: String::new(),
        }
    }
}

/// Normalizes a vault-relative path to forward slashes, skipping `.`, `..`,
/// empty segments and anything that is not a plain name, so the result can
/// never leave the vault root.
pub fn normalize_vault_relative(relative: &str) -> String {
    relative
        .split(['/', '\\'])
        .map(str::trim)
        .filter(|part| {
            !part.is_empty()
                && *part != "."
                && *part != ".."
                && matches!(
                    Path::new(*part).components().next(),
                    Some(std::path::Component::Normal(_))
                )
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// Joins a vault-relative path onto the vault root.
pub fn vault_relative_path(root: &Path, relative: &str) -> PathBuf {
    let mut path = root.to_path_buf();
    for part in normalize_vault_relative(relative).split('/') {
        if !part.is_empty() {
            path.push(part);
        }
    }
    path
}

/// Resolves a single Moment-style date/time token against `now`.
fn moment_token_value(token: &str, now: time::OffsetDateTime) -> Option<String> {
    let day = now.day();
    let hour12 = match now.hour() % 12 {
        0 => 12,
        h => h,
    };
    let weekday_num = now.weekday().number_days_from_sunday();
    Some(match token {
        "YYYY" => format!("{:04}", now.year()),
        "YY" => format!("{:02}", now.year().rem_euclid(100)),
        "MMMM" => match now.month() {
            time::Month::January => "January",
            time::Month::February => "February",
            time::Month::March => "March",
            time::Month::April => "April",
            time::Month::May => "May",
            time::Month::June => "June",
            time::Month::July => "July",
            time::Month::August => "August",
            time::Month::September => "September",
            time::Month::October => "October",
            time::Month::November => "November",
            time::Month::December => "December",
        }
        .to_string(),
        "MMM" => match now.month() {
            time::Month::January => "Jan",
            time::Month::February => "Feb",
            time::Month::March => "Mar",
            time::Month::April => "Apr",
            time::Month::May => "May",
            time::Month::June => "Jun",
            time::Month::July => "Jul",
            time::Month::August => "Aug",
            time::Month::September => "Sep",
            time::Month::October => "Oct",
            time::Month::November => "Nov",
            time::Month::December => "Dec",
        }
        .to_string(),
        "MM" => format!("{:02}", u8::from(now.month())),
        "M" => u8::from(now.month()).to_string(),
        "DD" => format!("{day:02}"),
        "Do" => {
            let suffix = match (day % 10, day % 100) {
                (_, 11..=13) => "th",
                (1, _) => "st",
                (2, _) => "nd",
                (3, _) => "rd",
                _ => "th",
            };
            format!("{day}{suffix}")
        }
        "D" => day.to_string(),
        "dddd" => match now.weekday() {
            time::Weekday::Sunday => "Sunday",
            time::Weekday::Monday => "Monday",
            time::Weekday::Tuesday => "Tuesday",
            time::Weekday::Wednesday => "Wednesday",
            time::Weekday::Thursday => "Thursday",
            time::Weekday::Friday => "Friday",
            time::Weekday::Saturday => "Saturday",
        }
        .to_string(),
        "ddd" => match now.weekday() {
            time::Weekday::Sunday => "Sun",
            time::Weekday::Monday => "Mon",
            time::Weekday::Tuesday => "Tue",
            time::Weekday::Wednesday => "Wed",
            time::Weekday::Thursday => "Thu",
            time::Weekday::Friday => "Fri",
            time::Weekday::Saturday => "Sat",
        }
        .to_string(),
        "dd" => match now.weekday() {
            time::Weekday::Sunday => "Su",
            time::Weekday::Monday => "Mo",
            time::Weekday::Tuesday => "Tu",
            time::Weekday::Wednesday => "We",
            time::Weekday::Thursday => "Th",
            time::Weekday::Friday => "Fr",
            time::Weekday::Saturday => "Sa",
        }
        .to_string(),
        "d" => weekday_num.to_string(),
        "WW" => format!("{:02}", now.iso_week()),
        "W" => now.iso_week().to_string(),
        "HH" => format!("{:02}", now.hour()),
        "H" => now.hour().to_string(),
        "hh" => format!("{hour12:02}"),
        "h" => hour12.to_string(),
        "mm" => format!("{:02}", now.minute()),
        "m" => now.minute().to_string(),
        "ss" => format!("{:02}", now.second()),
        "s" => now.second().to_string(),
        "A" => if now.hour() < 12 { "AM" } else { "PM" }.to_string(),
        "a" => if now.hour() < 12 { "am" } else { "pm" }.to_string(),
        "X" => now.unix_timestamp().to_string(),
        "x" => (now.unix_timestamp_nanos() / 1_000_000).to_string(),
        _ => return None,
    })
}

/// Formats `dt` using Moment.js-style format tokens (used by Obsidian template
/// placeholders like `{{date:DD.MM.YYYY}}` and `{{time:hh:mm A}}`), supporting
/// `[...]` bracket-escaped literals.
pub fn format_moment_datetime(format: &str, dt: time::OffsetDateTime) -> String {
    if format.contains("{{") {
        return expand_daily_note_format(format, dt);
    }

    const TOKENS: &[&str] = &[
        "YYYY", "MMMM", "dddd", "MMM", "ddd", "YY", "MM", "DD", "Do", "dd", "WW", "HH", "hh",
        "mm", "ss", "M", "D", "d", "W", "H", "h", "m", "s", "A", "a", "X", "x",
    ];

    let mut out = String::with_capacity(format.len());
    let mut rest = format;
    while !rest.is_empty() {
        if let Some(after_open) = rest.strip_prefix('[') {
            if let Some(close) = after_open.find(']') {
                out.push_str(&after_open[..close]);
                rest = &after_open[close + 1..];
                continue;
            }
        }
        if let Some(tok) = TOKENS.iter().find(|tok| rest.starts_with(**tok)) {
            if let Some(val) = moment_token_value(tok, dt) {
                out.push_str(&val);
                rest = &rest[tok.len()..];
                continue;
            }
        }
        let ch = rest.chars().next().unwrap();
        out.push(ch);
        rest = &rest[ch.len_utf8()..];
    }
    out
}

fn days_in_calendar_month(year: i32, month: time::Month) -> u8 {
    let is_leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    match month {
        time::Month::January
        | time::Month::March
        | time::Month::May
        | time::Month::July
        | time::Month::August
        | time::Month::October
        | time::Month::December => 31,
        time::Month::April | time::Month::June | time::Month::September | time::Month::November => {
            30
        }
        time::Month::February => {
            if is_leap {
                29
            } else {
                28
            }
        }
    }
}

fn shift_template_datetime(
    dt: time::OffsetDateTime,
    amount: i64,
    unit: char,
) -> Option<time::OffsetDateTime> {
    match unit {
        'd' | 'D' => dt.checked_add(time::Duration::days(amount)),
        'w' | 'W' => amount
            .checked_mul(7)
            .and_then(|d| dt.checked_add(time::Duration::days(d))),
        'h' | 'H' => dt.checked_add(time::Duration::hours(amount)),
        'm' => dt.checked_add(time::Duration::minutes(amount)),
        's' | 'S' => dt.checked_add(time::Duration::seconds(amount)),
        'M' => {
            let total_months = i64::from(dt.year()) * 12 + i64::from(u8::from(dt.month()) - 1)
                + amount;
            let year = i32::try_from(total_months.div_euclid(12)).ok()?;
            let month_num = (total_months.rem_euclid(12) + 1) as u8;
            let month = time::Month::try_from(month_num).ok()?;
            let day = dt.day().min(days_in_calendar_month(year, month));
            let date = time::Date::from_calendar_date(year, month, day).ok()?;
            Some(time::PrimitiveDateTime::new(date, dt.time()).assume_offset(dt.offset()))
        }
        'y' | 'Y' => {
            let year = dt.year().checked_add(i32::try_from(amount).ok()?)?;
            let month = dt.month();
            let day = dt.day().min(days_in_calendar_month(year, month));
            let date = time::Date::from_calendar_date(year, month, day).ok()?;
            Some(time::PrimitiveDateTime::new(date, dt.time()).assume_offset(dt.offset()))
        }
        _ => None,
    }
}

fn parse_relative_date_expr(key: &str, base: &str) -> Option<(i64, char)> {
    if key.len() <= base.len() || !key[..base.len()].eq_ignore_ascii_case(base) {
        return None;
    }
    let expr = key[base.len()..].trim();
    if !expr.starts_with(['+', '-']) {
        return None;
    }
    let unit = expr.chars().last()?;
    let num_str = expr[..expr.len() - unit.len_utf8()].trim();
    let amount: i64 = num_str.parse().ok()?;
    Some((amount, unit))
}

/// Values available when expanding template variables.
pub struct TemplateContext<'a> {
    pub title: &'a str,
    pub folder: &'a str,
    pub now: time::OffsetDateTime,
    pub date_format: &'a str,
    pub time_format: &'a str,
}

/// Expands Obsidian-style template variables in `raw` in a single pass:
/// `{{title}}`, `{{folder}}`, `{{date}}`, `{{date:<format>}}`, `{{time}}`,
/// `{{time:<format>}}`, `{{yesterday}}`/`{{tomorrow}}` (with optional `:<format>`),
/// relative offsets like `{{date-1d}}` / `{{date+1w:DD.MM.YYYY}}`, and braced
/// date/time tokens (`{{YYYY}}`, `{{MM}}`, `{{DD}}`, etc.).
pub fn expand_template_content(raw: &str, ctx: &TemplateContext<'_>) -> String {
    let default_date_fmt = if ctx.date_format.trim().is_empty() {
        "YYYY-MM-DD"
    } else {
        ctx.date_format.trim()
    };
    let default_time_fmt = if ctx.time_format.trim().is_empty() {
        "HH:mm"
    } else {
        ctx.time_format.trim()
    };

    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else {
            out.push_str(&rest[start..]);
            return out;
        };
        let raw_token = &after[..end];
        let inner = raw_token.trim();

        let replacement = if inner.eq_ignore_ascii_case("title") {
            Some(ctx.title.to_string())
        } else if inner.eq_ignore_ascii_case("folder") {
            Some(ctx.folder.to_string())
        } else {
            let (key, custom_fmt) = match inner.split_once(':') {
                Some((k, f)) => (k.trim(), Some(f.trim())),
                None => (inner, None),
            };
            let fmt_for_date = custom_fmt.filter(|s| !s.is_empty()).unwrap_or(default_date_fmt);
            let fmt_for_time = custom_fmt.filter(|s| !s.is_empty()).unwrap_or(default_time_fmt);

            if key.eq_ignore_ascii_case("date") {
                Some(format_moment_datetime(fmt_for_date, ctx.now))
            } else if key.eq_ignore_ascii_case("time") {
                Some(format_moment_datetime(fmt_for_time, ctx.now))
            } else if key.eq_ignore_ascii_case("yesterday") {
                shift_template_datetime(ctx.now, -1, 'd')
                    .map(|dt| format_moment_datetime(fmt_for_date, dt))
            } else if key.eq_ignore_ascii_case("tomorrow") {
                shift_template_datetime(ctx.now, 1, 'd')
                    .map(|dt| format_moment_datetime(fmt_for_date, dt))
            } else if let Some((amount, unit)) = parse_relative_date_expr(key, "date") {
                shift_template_datetime(ctx.now, amount, unit)
                    .map(|dt| format_moment_datetime(fmt_for_date, dt))
            } else if let Some((amount, unit)) = parse_relative_date_expr(key, "time") {
                shift_template_datetime(ctx.now, amount, unit)
                    .map(|dt| format_moment_datetime(fmt_for_time, dt))
            } else {
                moment_token_value(raw_token, ctx.now)
            }
        };

        match replacement {
            Some(value) => out.push_str(&value),
            None => {
                out.push_str("{{");
                out.push_str(raw_token);
                out.push_str("}}");
            }
        }
        rest = &after[end + 2..];
    }
    out.push_str(rest);
    out
}

/// Expands `{{TOKEN}}` date/time placeholders in the daily-note name format.
///
/// Unknown placeholders are kept verbatim, so literal text stays untouched.
pub fn expand_daily_note_format(format: &str, now: time::OffsetDateTime) -> String {
    let mut out = String::with_capacity(format.len());
    let mut rest = format;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else {
            out.push_str(&rest[start..]);
            return out;
        };
        let token = &after[..end];
        match moment_token_value(token, now) {
            Some(value) => out.push_str(&value),
            None => {
                out.push_str("{{");
                out.push_str(token);
                out.push_str("}}");
            }
        }
        rest = &after[end + 2..];
    }
    out.push_str(rest);
    out
}

/// Resolves the daily-note file stem for `now`.
///
/// Characters that are not allowed in file names are replaced with `-`, a
/// trailing `.md` is dropped, and an empty result falls back to the ISO date.
pub fn daily_note_file_stem(format: &str, now: time::OffsetDateTime) -> String {
    let expanded = expand_daily_note_format(format, now);
    let sanitized: String = expanded
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '-',
            c if c.is_control() => '-',
            c => c,
        })
        .collect();
    let trimmed = sanitized.trim();
    let without_ext = if trimmed.to_lowercase().ends_with(".md") {
        &trimmed[..trimmed.len() - 3]
    } else {
        trimmed
    };
    let stem = without_ext.trim().trim_end_matches('.').trim();
    if stem.is_empty() {
        format!(
            "{:04}-{:02}-{:02}",
            now.year(),
            u8::from(now.month()),
            now.day()
        )
    } else {
        stem.to_string()
    }
}

/// Formats the current time using `time_format` (defaulting to `"HH:mm"` when empty).
pub fn format_daily_time_text(time_format: &str, now: time::OffsetDateTime) -> String {
    let fmt = if time_format.trim().is_empty() {
        "HH:mm"
    } else {
        time_format.trim()
    };
    format_moment_datetime(fmt, now)
}

/// Formats a Markdown heading (`## <time>`) for an entry in today's daily note
/// using the configured `time_format` (defaulting to `"HH:mm"` when empty).
pub fn format_daily_time_heading(time_format: &str, now: time::OffsetDateTime) -> String {
    let formatted = format_daily_time_text(time_format, now);
    format!("## {formatted}")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ImagesSettings {
    /// Default corner radius, percent of the shorter visible side (0–50).
    pub corner_radius: u32,
    /// `{n}` is the figure number, `{text}` the caption text.
    pub caption_template: String,
    /// `below` or `above`.
    pub caption_position: String,
    pub caption_numbered: bool,
    /// Open the image editor right after an import.
    pub open_editor_after_insert: bool,
    /// Above this size the import toast suggests compression.
    pub large_file_mb: u32,
    /// Attachment trash retention.
    pub trash_days: u32,
}

impl Default for ImagesSettings {
    fn default() -> Self {
        Self {
            corner_radius: 0,
            caption_template: "Рис. {n}. {text}".to_string(),
            caption_position: "below".to_string(),
            caption_numbered: true,
            open_editor_after_insert: false,
            large_file_mb: 20,
            trash_days: 30,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FilesSettings {
    pub folder: String,
    pub close_deleted_tabs: bool,
    pub keep_modified_on_delete: bool,
    /// Show the attachment folder as a regular node in the file explorer.
    /// Off by default: the folder is storage, not a note folder.
    pub show_attachments_folder: bool,
    /// Automatically move attachments to trash when their references are removed from notes.
    #[serde(default = "default_true")]
    pub auto_trash_attachments: bool,
}

impl Default for FilesSettings {
    fn default() -> Self {
        Self {
            folder: "attachments".to_string(),
            close_deleted_tabs: true,
            keep_modified_on_delete: true,
            show_attachments_folder: false,
            auto_trash_attachments: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CommunityPluginSettings {
    /// Safe mode disables execution of all community plugins.
    pub safe_mode: bool,
}

impl Default for CommunityPluginSettings {
    fn default() -> Self {
        Self { safe_mode: false }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct SyncSettings {
    /// Enables Dropbox sync for this workspace.
    pub enabled: bool,
    /// Include the vault trash (`.trash`) in sync.
    #[serde(default = "default_true")]
    pub trash: bool,
    /// Include `.vault/history` in sync when the vault has one.
    #[serde(default = "default_true")]
    pub history: bool,
    /// Automatic pass interval in seconds. `0` disables automatic passes;
    /// synchronization then runs only when triggered manually.
    pub interval: u64,
    /// Optional Dropbox app-folder name for this workspace. `None` uses the
    /// workspace directory name.
    #[serde(default)]
    pub remote_folder: Option<String>,
    /// Writes a detailed diagnostic log of every sync pass to a file.
    #[serde(default)]
    pub verbose_log: bool,
}

impl Default for SyncSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            trash: true,
            history: true,
            interval: 300,
            remote_folder: None,
            verbose_log: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct DictationSettings {
    /// Model bundle: `light` or `accurate`.
    pub model: String,
    /// Sound source: `microphone`, `system`, or `both`.
    pub source: String,
    /// Capture device id; empty means the system default.
    pub microphone: String,
    /// Playback device id for computer audio on Windows; empty listens to all outputs.
    pub playback: String,
    pub show_button: bool,
    /// Show the streaming draft inline in the editor, underlined, instead of
    /// only in the status bar.
    pub inline_preview: bool,
}

impl Default for DictationSettings {
    fn default() -> Self {
        Self {
            model: crate::speech::Tier::Accurate.key().to_owned(),
            source: "microphone".to_owned(),
            microphone: String::new(),
            playback: String::new(),
            show_button: true,
            inline_preview: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct AppConfig {
    pub analysis: AnalysisSettings,
    pub trash: TrashSettings,
    pub search: SearchIndexSettings,
    pub editor: EditorSettings,
    pub reader: ReaderSettings,
    pub ui: UiSettings,
    pub templates: TemplateSettings,
    pub daily_notes: DailyNoteSettings,
    pub files: FilesSettings,
    pub images: ImagesSettings,
    pub community_plugins: CommunityPluginSettings,
    /// Default Dropbox sync settings for workspaces without an entry in
    /// `sync_vaults`.
    pub sync: SyncSettings,
    /// Per-workspace Dropbox sync settings keyed by the normalized workspace
    /// path.
    #[serde(default)]
    pub sync_vaults: HashMap<String, SyncSettings>,
    pub dictation: DictationSettings,
}

// =========================================================================
// Settings Manager
// =========================================================================

pub struct SettingsManager {
    config_path: PathBuf,
    current_config: RwLock<AppConfig>,
}

impl SettingsManager {
    pub fn new(app_data_dir: &Path) -> Self {
        let config_path = app_data_dir.join("settings.json");
        let current_config = Self::load_or_default(&config_path);
        Self {
            config_path,
            current_config: RwLock::new(current_config),
        }
    }

    fn load_or_default(path: &Path) -> AppConfig {
        match fs::read_to_string(path) {
            Ok(content) => match serde_json::from_str(&content) {
                Ok(config) => return config,
                Err(error) => {
                    eprintln!("[settings] не удалось распарсить {}: {error}", path.display());
                }
            },
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => eprintln!("[settings] не удалось прочитать {}: {error}", path.display()),
        }
        let default_config = AppConfig::default();
        if let Err(error) = write_config(path, &default_config) {
            eprintln!("[settings] не удалось записать настройки по умолчанию: {error}");
        }
        default_config
    }

    pub fn get_config(&self) -> AppConfig {
        self.current_config.read().unwrap().clone()
    }

    pub fn update_config(&self, new_config: AppConfig) -> Result<(), String> {
        write_config(&self.config_path, &new_config)?;
        *self.current_config.write().unwrap() = new_config;
        Ok(())
    }
}

fn write_config(path: &Path, config: &AppConfig) -> Result<(), String> {
    let json = serde_json::to_string_pretty(config).map_err(|error| error.to_string())?;
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let temp_path = path.with_extension("tmp");
    fs::write(&temp_path, json.as_bytes()).map_err(|e| e.to_string())?;
    fs::rename(&temp_path, path).map_err(|e| e.to_string())?;
    Ok(())
}

// =========================================================================
// Multi-Window Shared Settings Model & Events
// =========================================================================

pub const APP_URL_SCHEME: &str = "vibecodium";
pub const APP_IPC_PIPE_NAME: &str = r"\\.\pipe\vibecodium-ipc";

#[derive(Debug, Clone)]
pub enum SettingsEvent {
    ConfigChanged,
    ThemeChanged,
    PluginToggled { plugin_id: String, enabled: bool },
    WordWrapToggled(bool),
}

pub struct SettingsModel {
    pub config: AppConfig,
    pub manager: std::sync::Arc<SettingsManager>,
}

impl SettingsModel {
    pub fn new(manager: std::sync::Arc<SettingsManager>) -> Self {
        let config = manager.get_config();
        Self { config, manager }
    }

    pub fn save(&mut self, cx: &mut gpui::Context<Self>) {
        if let Err(e) = self.manager.update_config(self.config.clone()) {
            eprintln!("[settings] error saving config: {}", e);
        }
        cx.emit(SettingsEvent::ConfigChanged);
        cx.notify();
    }

    pub fn set_theme(&mut self, theme_name: String, cx: &mut gpui::Context<Self>) {
        self.config.ui.theme = theme_name;
        self.save(cx);
        cx.emit(SettingsEvent::ThemeChanged);
    }

    pub fn set_word_wrap(&mut self, word_wrap: bool, cx: &mut gpui::Context<Self>) {
        self.config.editor.word_wrap = word_wrap;
        self.save(cx);
        cx.emit(SettingsEvent::WordWrapToggled(word_wrap));
    }

    pub fn set_show_invisibles(&mut self, show: bool, cx: &mut gpui::Context<Self>) {
        self.config.editor.show_invisibles = show;
        self.save(cx);
    }
}

impl gpui::EventEmitter<SettingsEvent> for SettingsModel {}

// =========================================================================
// Setting Registry & JsonPath Accessor
// =========================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingType {
    Bool,
    String,
    U32,
    Usize,
    F32,
}

#[derive(Debug, Clone)]
pub struct SettingDescriptor {
    pub id: &'static str,
    pub tab_id: &'static str,
    pub title_key: &'static str,
    pub desc_key: &'static str,
    pub keywords: &'static [&'static str],
    pub aliases: &'static [&'static str],
    pub setting_type: SettingType,
}

impl SettingDescriptor {
    pub fn url(&self) -> String {
        format!("{}://settings/{}", APP_URL_SCHEME, self.id)
    }

    pub fn title(&self, lang: &str) -> String {
        crate::i18n::t(self.title_key, lang)
    }

    pub fn description(&self, lang: &str) -> String {
        crate::i18n::t(self.desc_key, lang)
    }
}

pub static SETTINGS: &[SettingDescriptor] = &[
    SettingDescriptor {
        id: "ui.theme",
        tab_id: "ui",
        title_key: "settings.registry.ui.theme.title",
        desc_key: "settings.registry.ui.theme.desc",
        keywords: &["theme", "dark", "light", "тема", "тёмная", "светлая"],
        aliases: &["appearance.theme"],
        setting_type: SettingType::String,
    },
    SettingDescriptor {
        id: "ui.lightTheme",
        tab_id: "ui",
        title_key: "settings.registry.ui.lightTheme.title",
        desc_key: "settings.registry.ui.lightTheme.desc",
        keywords: &["theme", "light", "palette", "тема", "светлая", "палитра"],
        aliases: &[],
        setting_type: SettingType::String,
    },
    SettingDescriptor {
        id: "ui.darkTheme",
        tab_id: "ui",
        title_key: "settings.registry.ui.darkTheme.title",
        desc_key: "settings.registry.ui.darkTheme.desc",
        keywords: &["theme", "dark", "palette", "тема", "тёмная", "темная", "палитра"],
        aliases: &[],
        setting_type: SettingType::String,
    },
    SettingDescriptor {
        id: "ui.language",
        tab_id: "ui",
        title_key: "settings.registry.ui.language.title",
        desc_key: "settings.registry.ui.language.desc",
        keywords: &["language", "locale", "язык", "локализация", "русский", "english"],
        aliases: &["system.language"],
        setting_type: SettingType::String,
    },
    SettingDescriptor {
        id: "ui.primaryColor",
        tab_id: "ui",
        title_key: "settings.registry.ui.primaryColor.title",
        desc_key: "settings.registry.ui.primaryColor.desc",
        keywords: &["color", "accent", "цвет", "акцент", "hex"],
        aliases: &["appearance.accent"],
        setting_type: SettingType::String,
    },
    SettingDescriptor {
        id: "ui.sidebarSmartScroll",
        tab_id: "ui",
        title_key: "settings.registry.ui.sidebarSmartScroll.title",
        desc_key: "settings.registry.ui.sidebarSmartScroll.desc",
        keywords: &["sidebar", "scroll", "сайдбар", "прокрутка", "проводник"],
        aliases: &[],
        setting_type: SettingType::Bool,
    },
    SettingDescriptor {
        id: "ui.explorerPreview",
        tab_id: "ui",
        title_key: "settings.registry.ui.explorerPreview.title",
        desc_key: "settings.registry.ui.explorerPreview.desc",
        keywords: &[
            "preview",
            "explorer",
            "files",
            "превью",
            "предпросмотр",
            "проводник",
            "файлы",
        ],
        aliases: &[],
        setting_type: SettingType::Bool,
    },
    SettingDescriptor {
        id: "ui.swapTabBarButtons",
        tab_id: "ui",
        title_key: "settings.registry.ui.swapTabBarButtons.title",
        desc_key: "settings.registry.ui.swapTabBarButtons.desc",
        keywords: &["tabs", "buttons", "swap", "вкладки", "кнопки", "плюс", "заметка"],
        aliases: &[],
        setting_type: SettingType::Bool,
    },
    SettingDescriptor {
        id: "ui.windowBorder",
        tab_id: "ui",
        title_key: "settings.registry.ui.windowBorder.title",
        desc_key: "settings.registry.ui.windowBorder.desc",
        keywords: &[
            "border",
            "frame",
            "window",
            "edge",
            "граница",
            "рамка",
            "окно",
            "край",
        ],
        aliases: &[],
        setting_type: SettingType::Bool,
    },
    SettingDescriptor {
        id: "ui.windowShadow",
        tab_id: "ui",
        title_key: "settings.registry.ui.windowShadow.title",
        desc_key: "settings.registry.ui.windowShadow.desc",
        keywords: &[
            "shadow",
            "drop shadow",
            "window",
            "тень",
            "окно",
        ],
        aliases: &[],
        setting_type: SettingType::Bool,
    },
    SettingDescriptor {
        id: "ui.combineRightSidebarLinks",
        tab_id: "ui",
        title_key: "settings.registry.ui.combineRightSidebarLinks.title",
        desc_key: "settings.registry.ui.combineRightSidebarLinks.desc",
        keywords: &[
            "links",
            "backlinks",
            "outgoing",
            "sidebar",
            "combine",
            "ссылки",
            "обратные",
            "исходящие",
            "сайдбар",
            "объединить",
        ],
        aliases: &[],
        setting_type: SettingType::Bool,
    },
    SettingDescriptor {
        id: "ui.hideEmptyLinkSections",
        tab_id: "ui",
        title_key: "settings.registry.ui.hideEmptyLinkSections.title",
        desc_key: "settings.registry.ui.hideEmptyLinkSections.desc",
        keywords: &["links", "backlinks", "outgoing", "sidebar", "empty", "hide"],
        aliases: &[],
        setting_type: SettingType::Bool,
    },
    SettingDescriptor {
        id: "editor.fontSizeBase",
        tab_id: "editor",
        title_key: "settings.registry.editor.fontSizeBase.title",
        desc_key: "settings.registry.editor.fontSizeBase.desc",
        keywords: &["font", "size", "editor", "шрифт", "размер", "кегль"],
        aliases: &["editor.font.font_size_base"],
        setting_type: SettingType::U32,
    },
    SettingDescriptor {
        id: "editor.codeFontSize",
        tab_id: "editor",
        title_key: "settings.registry.editor.codeFontSize.title",
        desc_key: "settings.registry.editor.codeFontSize.desc",
        keywords: &["code", "font", "size", "block", "код", "шрифт", "размер", "блок"],
        aliases: &["editor.code_font_size"],
        setting_type: SettingType::U32,
    },
    SettingDescriptor {
        id: "editor.codeFontFamily",
        tab_id: "editor",
        title_key: "settings.editor.code_font_family",
        desc_key: "settings.editor.code_font_family_desc",
        keywords: &["code", "font", "family", "block", "код", "шрифт", "гарнитура", "блок"],
        aliases: &["editor.code_font_family"],
        setting_type: SettingType::String,
    },
    SettingDescriptor {
        id: "editor.tableFontSize",
        tab_id: "editor",
        title_key: "settings.registry.editor.tableFontSize.title",
        desc_key: "settings.registry.editor.tableFontSize.desc",
        keywords: &["table", "font", "size", "cell", "таблица", "шрифт", "размер", "ячейка"],
        aliases: &["editor.table_font_size"],
        setting_type: SettingType::U32,
    },
    SettingDescriptor {
        id: "editor.tableFontFamily",
        tab_id: "editor",
        title_key: "settings.editor.table_font_family",
        desc_key: "settings.editor.table_font_family_desc",
        keywords: &["table", "font", "family", "cell", "таблица", "шрифт", "гарнитура", "ячейка"],
        aliases: &["editor.table_font_family"],
        setting_type: SettingType::String,
    },
    SettingDescriptor {
        id: "editor.fontFamily",
        tab_id: "editor",
        title_key: "settings.registry.editor.fontFamily.title",
        desc_key: "settings.registry.editor.fontFamily.desc",
        keywords: &["font", "family", "гарнитура", "моноширинный", "monospace"],
        aliases: &["editor.font.font_family"],
        setting_type: SettingType::String,
    },
    SettingDescriptor {
        id: "editor.wordWrap",
        tab_id: "editor",
        title_key: "settings.registry.editor.wordWrap.title",
        desc_key: "settings.registry.editor.wordWrap.desc",
        keywords: &["wrap", "word", "lines", "перенос", "строки"],
        aliases: &["editor.wrap"],
        setting_type: SettingType::Bool,
    },
    SettingDescriptor {
        id: "editor.liveTabs",
        tab_id: "editor",
        title_key: "settings.registry.editor.liveTabs.title",
        desc_key: "settings.registry.editor.liveTabs.desc",
        keywords: &["tabs", "live", "вкладки", "память"],
        aliases: &[],
        setting_type: SettingType::Usize,
    },
    SettingDescriptor {
        id: "editor.hideCurrentLineOnSelection",
        tab_id: "editor",
        title_key: "settings.registry.editor.hideCurrentLineOnSelection.title",
        desc_key: "settings.registry.editor.hideCurrentLineOnSelection.desc",
        keywords: &["selection", "highlight", "выделение", "подсветка"],
        aliases: &[],
        setting_type: SettingType::Bool,
    },
    SettingDescriptor {
        id: "editor.wheelSmoothScroll",
        tab_id: "editor",
        title_key: "settings.registry.editor.wheelSmoothScroll.title",
        desc_key: "settings.registry.editor.wheelSmoothScroll.desc",
        keywords: &["scroll", "smooth", "wheel", "прокрутка", "плавная", "колесо", "ease"],
        aliases: &[],
        setting_type: SettingType::Bool,
    },
    SettingDescriptor {
        id: "editor.scrollbarRuler",
        tab_id: "editor",
        title_key: "settings.registry.editor.scrollbarRuler.title",
        desc_key: "settings.registry.editor.scrollbarRuler.desc",
        keywords: &["scrollbar", "ruler", "cursor", "selection", "скроллбар", "курсор", "выделение", "метки"],
        aliases: &[],
        setting_type: SettingType::Bool,
    },
    SettingDescriptor {
        id: "editor.wideScrollbar",
        tab_id: "editor",
        title_key: "settings.registry.editor.wideScrollbar.title",
        desc_key: "settings.registry.editor.wideScrollbar.desc",
        keywords: &["scrollbar", "wide", "zed", "скроллбар", "широкий", "ползунок"],
        aliases: &[],
        setting_type: SettingType::Bool,
    },
    SettingDescriptor {
        id: "editor.showWidthLimitZones",
        tab_id: "editor",
        title_key: "settings.registry.editor.showWidthLimitZones.title",
        desc_key: "settings.registry.editor.showWidthLimitZones.desc",
        keywords: &["width", "zone", "band", "limit", "ширина", "зона", "ограничение", "полоса"],
        aliases: &[],
        setting_type: SettingType::Bool,
    },
    SettingDescriptor {
        id: "editor.noteWidth",
        tab_id: "ui",
        title_key: "settings.registry.editor.noteWidth.title",
        desc_key: "settings.registry.editor.noteWidth.desc",
        keywords: &["width", "note", "slider", "ширина", "заметка", "ползунок"],
        aliases: &["ui.noteWidth"],
        setting_type: SettingType::U32,
    },
    SettingDescriptor {
        id: "editor.noteAlign",
        tab_id: "ui",
        title_key: "settings.registry.editor.noteAlign.title",
        desc_key: "settings.registry.editor.noteAlign.desc",
        keywords: &["align", "center", "left", "выравнивание", "центр", "левый край"],
        aliases: &["ui.noteAlign"],
        setting_type: SettingType::String,
    },
    SettingDescriptor {
        id: "editor.propertiesPosition",
        tab_id: "editor",
        title_key: "settings.editor.properties_position",
        desc_key: "settings.editor.properties_position_desc",
        keywords: &[
            "properties", "frontmatter", "sidebar", "panel",
            "свойства", "сайдбар", "панель", "фронтматтер",
        ],
        aliases: &[],
        setting_type: SettingType::String,
    },
    SettingDescriptor {
        id: "editor.titleAlign",
        tab_id: "ui",
        title_key: "settings.registry.editor.titleAlign.title",
        desc_key: "settings.registry.editor.titleAlign.desc",
        keywords: &["title", "align", "filename", "заголовок", "имя файла", "окно"],
        aliases: &["ui.titleAlign", "editor.titleAlignWindow"],
        setting_type: SettingType::String,
    },
    SettingDescriptor {
        id: "editor.titleAlignEditor",
        tab_id: "ui",
        title_key: "settings.registry.editor.titleAlignEditor.title",
        desc_key: "settings.registry.editor.titleAlignEditor.desc",
        keywords: &["title", "align", "editor", "заметка", "редактор", "колонка"],
        aliases: &["ui.titleAlignEditor"],
        setting_type: SettingType::String,
    },
    SettingDescriptor {
        id: "editor.titleFontSize",
        tab_id: "ui",
        title_key: "settings.registry.editor.titleFontSize.title",
        desc_key: "settings.registry.editor.titleFontSize.desc",
        keywords: &["title", "font", "size", "filename", "заголовок", "имя файла", "размер"],
        aliases: &["ui.titleFontSize"],
        setting_type: SettingType::U32,
    },
    SettingDescriptor {
        id: "editor.titleColor",
        tab_id: "ui",
        title_key: "settings.registry.editor.titleColor.title",
        desc_key: "settings.registry.editor.titleColor.desc",
        keywords: &["title", "color", "filename", "заголовок", "имя файла", "цвет"],
        aliases: &["ui.titleColor"],
        setting_type: SettingType::String,
    },
    SettingDescriptor {
        id: "reader.lineHeight",
        tab_id: "reader",
        title_key: "settings.registry.reader.lineHeight.title",
        desc_key: "settings.registry.reader.lineHeight.desc",
        keywords: &["reader", "line", "height", "чтение", "интервал"],
        aliases: &[],
        setting_type: SettingType::F32,
    },
    SettingDescriptor {
        id: "reader.maxWidthCh",
        tab_id: "reader",
        title_key: "settings.registry.reader.maxWidthCh.title",
        desc_key: "settings.registry.reader.maxWidthCh.desc",
        keywords: &["width", "reader", "ширина", "колонка", "символы"],
        aliases: &[],
        setting_type: SettingType::U32,
    },
    SettingDescriptor {
        id: "communityPlugins.safeMode",
        tab_id: "community-plugins",
        title_key: "settings.registry.communityPlugins.safeMode.title",
        desc_key: "settings.registry.communityPlugins.safeMode.desc",
        keywords: &["safe", "mode", "plugins", "безопасный", "режим", "плагины"],
        aliases: &[],
        setting_type: SettingType::Bool,
    },
    SettingDescriptor {
        id: "trash.retentionDays",
        tab_id: "trash",
        title_key: "settings.registry.trash.retentionDays.title",
        desc_key: "settings.registry.trash.retentionDays.desc",
        keywords: &["trash", "retention", "days", "корзина", "дни", "очистка"],
        aliases: &[],
        setting_type: SettingType::U32,
    },

    SettingDescriptor {
        id: "files.autoTrashAttachments",
        tab_id: "files",
        title_key: "settings.registry.files.autoTrashAttachments.title",
        desc_key: "settings.registry.files.autoTrashAttachments.desc",
        keywords: &["attachments", "trash", "auto", "вложения", "корзина", "изображения", "удаление"],
        aliases: &["files.autoTrash"],
        setting_type: SettingType::Bool,
    },
    SettingDescriptor {
        id: "files.attachmentsFolder",
        tab_id: "files",
        title_key: "settings.files.attachments_folder",
        desc_key: "settings.files.attachments_folder_desc",
        keywords: &["attachments", "folder", "name", "вложения", "папка", "имя", "изображения"],
        aliases: &["files.attachmentsPath"],
        setting_type: SettingType::String,
    },
    SettingDescriptor {
        id: "files.showAttachmentsFolder",
        tab_id: "files",
        title_key: "settings.files.show_attachments_folder",
        desc_key: "settings.files.show_attachments_folder_desc",
        keywords: &["attachments", "folder", "tree", "вложения", "папка", "проводник"],
        aliases: &[],
        setting_type: SettingType::Bool,
    },
    SettingDescriptor {
        id: "files.closeDeletedTabs",
        tab_id: "files",
        title_key: "settings.files.close_deleted_tabs",
        desc_key: "settings.files.close_deleted_tabs_desc",
        keywords: &["delete", "tabs", "close", "удаление", "вкладки", "закрыть"],
        aliases: &[],
        setting_type: SettingType::Bool,
    },
    SettingDescriptor {
        id: "files.keepModifiedOnDelete",
        tab_id: "files",
        title_key: "settings.files.keep_modified_on_delete",
        desc_key: "settings.files.keep_modified_on_delete_desc",
        keywords: &["delete", "modified", "dirty", "удаление", "изменённые", "несохранённые"],
        aliases: &[],
        setting_type: SettingType::Bool,
    },
    SettingDescriptor {
        id: "images.cornerRadius",
        tab_id: "files",
        title_key: "editor.image.images_radius",
        desc_key: "editor.image.images_radius_desc",
        keywords: &["image", "radius", "corners", "изображение", "скругление", "углы"],
        aliases: &[],
        setting_type: SettingType::U32,
    },
    SettingDescriptor {
        id: "images.captionTemplate",
        tab_id: "files",
        title_key: "editor.image.caption_template",
        desc_key: "editor.image.caption_template_desc",
        keywords: &["image", "caption", "template", "подпись", "шаблон", "изображение"],
        aliases: &[],
        setting_type: SettingType::String,
    },
    SettingDescriptor {
        id: "images.captionPosition",
        tab_id: "files",
        title_key: "editor.image.caption_position_default",
        desc_key: "editor.image.caption_position_default_desc",
        keywords: &["image", "caption", "position", "подпись", "положение", "сверху", "снизу"],
        aliases: &[],
        setting_type: SettingType::String,
    },
    SettingDescriptor {
        id: "images.captionNumbered",
        tab_id: "files",
        title_key: "editor.image.caption_numbered_default",
        desc_key: "editor.image.caption_numbered_default_desc",
        keywords: &["image", "caption", "number", "подпись", "нумерация", "изображение"],
        aliases: &[],
        setting_type: SettingType::Bool,
    },
    SettingDescriptor {
        id: "images.openEditorAfterInsert",
        tab_id: "files",
        title_key: "editor.image.open_editor_after_insert",
        desc_key: "editor.image.open_editor_after_insert_desc",
        keywords: &["image", "editor", "insert", "изображение", "редактор", "вставка"],
        aliases: &[],
        setting_type: SettingType::Bool,
    },
    SettingDescriptor {
        id: "images.largeFileMb",
        tab_id: "files",
        title_key: "editor.image.large_file_mb",
        desc_key: "editor.image.large_file_mb_desc",
        keywords: &["image", "large", "size", "изображение", "размер", "порог"],
        aliases: &[],
        setting_type: SettingType::U32,
    },
    SettingDescriptor {
        id: "images.trashDays",
        tab_id: "files",
        title_key: "editor.image.trash_days",
        desc_key: "editor.image.trash_days_desc",
        keywords: &["image", "trash", "retention", "корзина", "хранение", "дни"],
        aliases: &[],
        setting_type: SettingType::U32,
    },
    SettingDescriptor {
        id: "images.clearTrash",
        tab_id: "files",
        title_key: "editor.image.clear_trash",
        desc_key: "editor.image.clear_trash_desc",
        keywords: &["image", "trash", "clear", "корзина", "очистить", "изображения"],
        aliases: &[],
        setting_type: SettingType::Bool,
    },
    SettingDescriptor {
        id: "editorToolbar.alignment",
        tab_id: "editor-toolbar",
        title_key: "settings.toolbar.alignment",
        desc_key: "settings.toolbar.desc",
        keywords: &["toolbar", "align", "position", "панель", "выравнивание", "расположение"],
        aliases: &["toolbar.alignment"],
        setting_type: SettingType::String,
    },
    SettingDescriptor {
        id: "ui.fontFamily",
        tab_id: "ui",
        title_key: "settings.ui.font_family",
        desc_key: "settings.ui.font_family_desc",
        keywords: &[],
        aliases: &[],
        setting_type: SettingType::String,
    },
    SettingDescriptor {
        id: "ui.fontWeight",
        tab_id: "ui",
        title_key: "settings.ui.font_weight",
        desc_key: "settings.ui.font_weight_desc",
        keywords: &[],
        aliases: &[],
        setting_type: SettingType::String,
    },
    SettingDescriptor {
        id: "ui.fontSize",
        tab_id: "ui",
        title_key: "settings.ui.font_size",
        desc_key: "settings.ui.font_size_desc",
        keywords: &[],
        aliases: &[],
        setting_type: SettingType::U32,
    },
    SettingDescriptor {
        id: "editor.heading1",
        tab_id: "editor",
        title_key: "settings.editor.h1_title",
        desc_key: "settings.editor.h1_desc",
        keywords: &[],
        aliases: &[],
        setting_type: SettingType::Bool,
    },
    SettingDescriptor {
        id: "editor.heading2",
        tab_id: "editor",
        title_key: "settings.editor.h2_title",
        desc_key: "settings.editor.h2_desc",
        keywords: &[],
        aliases: &[],
        setting_type: SettingType::Bool,
    },
    SettingDescriptor {
        id: "editor.heading3",
        tab_id: "editor",
        title_key: "settings.editor.h3_title",
        desc_key: "settings.editor.h3_desc",
        keywords: &[],
        aliases: &[],
        setting_type: SettingType::Bool,
    },
    SettingDescriptor {
        id: "editor.heading4",
        tab_id: "editor",
        title_key: "settings.editor.h4_title",
        desc_key: "settings.editor.h4_desc",
        keywords: &[],
        aliases: &[],
        setting_type: SettingType::Bool,
    },
    SettingDescriptor {
        id: "editor.heading5",
        tab_id: "editor",
        title_key: "settings.editor.h5_title",
        desc_key: "settings.editor.h5_desc",
        keywords: &[],
        aliases: &[],
        setting_type: SettingType::Bool,
    },
    SettingDescriptor {
        id: "editor.heading6",
        tab_id: "editor",
        title_key: "settings.editor.h6_title",
        desc_key: "settings.editor.h6_desc",
        keywords: &[],
        aliases: &[],
        setting_type: SettingType::Bool,
    },
    SettingDescriptor {
        id: "editor.lineHeight",
        tab_id: "editor",
        title_key: "settings.editor.line_height",
        desc_key: "settings.editor.line_height_desc",
        keywords: &[],
        aliases: &[],
        setting_type: SettingType::F32,
    },
    SettingDescriptor {
        id: "editor.maxWidth",
        tab_id: "editor",
        title_key: "settings.editor.max_width",
        desc_key: "settings.editor.max_width_desc",
        keywords: &[],
        aliases: &[],
        setting_type: SettingType::U32,
    },
    SettingDescriptor {
        id: "editor.smartDashes",
        tab_id: "editor",
        title_key: "settings.editor.smart_dashes",
        desc_key: "settings.editor.smart_dashes_desc",
        keywords: &[],
        aliases: &[],
        setting_type: SettingType::Bool,
    },
    SettingDescriptor {
        id: "editor.listCallouts",
        tab_id: "editor",
        title_key: "settings.editor.list_callouts",
        desc_key: "settings.editor.list_callouts_desc",
        keywords: &[],
        aliases: &[],
        setting_type: SettingType::Bool,
    },
    SettingDescriptor {
        id: "editor.linkSuggest",
        tab_id: "editor",
        title_key: "settings.editor.link_suggest",
        desc_key: "settings.editor.link_suggest_desc",
        keywords: &[],
        aliases: &[],
        setting_type: SettingType::Bool,
    },
    SettingDescriptor {
        id: "editor.debounce",
        tab_id: "editor",
        title_key: "settings.editor.debounce",
        desc_key: "settings.editor.debounce_desc",
        keywords: &[],
        aliases: &[],
        setting_type: SettingType::U32,
    },
    SettingDescriptor {
        id: "reader.fontFamily",
        tab_id: "reader",
        title_key: "settings.reader.font_family",
        desc_key: "settings.reader.font_family_desc",
        keywords: &[],
        aliases: &[],
        setting_type: SettingType::String,
    },
    SettingDescriptor {
        id: "reader.justify",
        tab_id: "reader",
        title_key: "settings.reader.justify",
        desc_key: "settings.reader.justify_desc",
        keywords: &[],
        aliases: &[],
        setting_type: SettingType::Bool,
    },
    SettingDescriptor {
        id: "reader.hyphenate",
        tab_id: "reader",
        title_key: "settings.reader.hyphenate",
        desc_key: "settings.reader.hyphenate_desc",
        keywords: &[],
        aliases: &[],
        setting_type: SettingType::Bool,
    },
    SettingDescriptor {
        id: "search.candidatePool",
        tab_id: "search",
        title_key: "settings.search.candidate_pool",
        desc_key: "settings.search.candidate_pool_desc",
        keywords: &[],
        aliases: &[],
        setting_type: SettingType::U32,
    },
    SettingDescriptor {
        id: "search.maxTerms",
        tab_id: "search",
        title_key: "settings.search.max_terms",
        desc_key: "settings.search.max_terms_desc",
        keywords: &[],
        aliases: &[],
        setting_type: SettingType::U32,
    },
    SettingDescriptor {
        id: "templates.folder",
        tab_id: "templates",
        title_key: "settings.templates.folder",
        desc_key: "settings.templates.folder_desc",
        keywords: &[],
        aliases: &[],
        setting_type: SettingType::String,
    },
    SettingDescriptor {
        id: "templates.dateFormat",
        tab_id: "templates",
        title_key: "settings.templates.date_format",
        desc_key: "settings.templates.date_format_desc",
        keywords: &["template", "date", "format", "шаблон", "дата", "формат"],
        aliases: &["templates.date_format"],
        setting_type: SettingType::String,
    },
    SettingDescriptor {
        id: "templates.timeFormat",
        tab_id: "templates",
        title_key: "settings.templates.time_format",
        desc_key: "settings.templates.time_format_desc",
        keywords: &["template", "time", "format", "шаблон", "время", "формат"],
        aliases: &["templates.time_format"],
        setting_type: SettingType::String,
    },
    SettingDescriptor {
        id: "dailyNotes.format",
        tab_id: "templates",
        title_key: "settings.templates.daily_format",
        desc_key: "settings.templates.daily_format_desc",
        keywords: &["daily", "note", "format", "date", "time", "ежедневная", "заметка", "формат", "дата", "время"],
        aliases: &["dailyNote.format"],
        setting_type: SettingType::String,
    },
    SettingDescriptor {
        id: "dailyNotes.folder",
        tab_id: "templates",
        title_key: "settings.templates.daily_folder",
        desc_key: "settings.templates.daily_folder_desc",
        keywords: &["daily", "note", "folder", "path", "ежедневная", "заметка", "папка", "путь"],
        aliases: &["dailyNote.folder"],
        setting_type: SettingType::String,
    },
    SettingDescriptor {
        id: "dailyNotes.enabled",
        tab_id: "templates",
        title_key: "settings.templates.daily_enabled",
        desc_key: "settings.templates.daily_enabled_desc",
        keywords: &["daily", "note", "enable", "ribbon", "ежедневная", "заметка", "включить"],
        aliases: &["dailyNote.enabled"],
        setting_type: SettingType::Bool,
    },
    SettingDescriptor {
        id: "dailyNotes.template",
        tab_id: "templates",
        title_key: "settings.templates.daily_template",
        desc_key: "settings.templates.daily_template_desc",
        keywords: &["daily", "note", "template", "ежедневная", "заметка", "шаблон"],
        aliases: &["dailyNote.template"],
        setting_type: SettingType::String,
    },
    SettingDescriptor {
        id: "trash.autoDelete",
        tab_id: "trash",
        title_key: "settings.trash.auto_delete",
        desc_key: "settings.trash.auto_delete_desc",
        keywords: &[],
        aliases: &[],
        setting_type: SettingType::Bool,
    },
    SettingDescriptor {
        id: "trash.folder",
        tab_id: "trash",
        title_key: "settings.trash.folder",
        desc_key: "settings.trash.folder_desc",
        keywords: &[],
        aliases: &[],
        setting_type: SettingType::String,
    },
    SettingDescriptor {
        id: "corePlugins.commandPalette",
        tab_id: "core-plugins",
        title_key: "settings.plugins.core.command_palette.name",
        desc_key: "settings.plugins.core.command_palette.desc",
        keywords: &[],
        aliases: &[],
        setting_type: SettingType::Bool,
    },
    SettingDescriptor {
        id: "corePlugins.wordCounter",
        tab_id: "core-plugins",
        title_key: "settings.plugins.core.word_counter.name",
        desc_key: "settings.plugins.core.word_counter.desc",
        keywords: &[],
        aliases: &[],
        setting_type: SettingType::Bool,
    },
    SettingDescriptor {
        id: "corePlugins.editorToolbar",
        tab_id: "core-plugins",
        title_key: "settings.plugins.core.editor_toolbar.name",
        desc_key: "settings.plugins.core.editor_toolbar.desc",
        keywords: &[],
        aliases: &[],
        setting_type: SettingType::Bool,
    },
    SettingDescriptor {
        id: "corePlugins.fileRecovery",
        tab_id: "core-plugins",
        title_key: "settings.plugins.core.file_recovery.name",
        desc_key: "settings.plugins.core.file_recovery.desc",
        keywords: &[],
        aliases: &[],
        setting_type: SettingType::Bool,
    },
    SettingDescriptor {
        id: "corePlugins.folderHierarchy",
        tab_id: "core-plugins",
        title_key: "settings.plugins.core.folder_hierarchy.name",
        desc_key: "settings.plugins.core.folder_hierarchy.desc",
        keywords: &[],
        aliases: &[],
        setting_type: SettingType::Bool,
    },
    SettingDescriptor {
        id: "corePlugins.calendar",
        tab_id: "core-plugins",
        title_key: "settings.plugins.core.calendar.name",
        desc_key: "settings.plugins.core.calendar.desc",
        keywords: &["calendar", "daily", "календарь", "ежедневные"],
        aliases: &[],
        setting_type: SettingType::Bool,
    },
    SettingDescriptor {
        id: "calendar.firstDayOfWeek",
        tab_id: "calendar",
        title_key: "settings.calendar.first_day",
        desc_key: "settings.calendar.first_day_desc",
        keywords: &["calendar", "week", "monday", "sunday", "календарь", "неделя"],
        aliases: &[],
        setting_type: SettingType::String,
    },
    SettingDescriptor {
        id: "folderHierarchy.linkFormat",
        tab_id: "folder-hierarchy",
        title_key: "settings.folder_hierarchy.link_format",
        desc_key: "settings.folder_hierarchy.link_format_desc",
        keywords: &[],
        aliases: &[],
        setting_type: SettingType::String,
    },
    SettingDescriptor {
        id: "folderHierarchy.excludeFolders",
        tab_id: "folder-hierarchy",
        title_key: "settings.folder_hierarchy.exclude_folders",
        desc_key: "settings.folder_hierarchy.exclude_folders_desc",
        keywords: &[],
        aliases: &[],
        setting_type: SettingType::String,
    },
    SettingDescriptor {
        id: "folderHierarchy.autoLinkNewFiles",
        tab_id: "folder-hierarchy",
        title_key: "settings.folder_hierarchy.auto_link_new_files",
        desc_key: "settings.folder_hierarchy.auto_link_new_files_desc",
        keywords: &["auto", "link", "create", "hierarchy"],
        aliases: &[],
        setting_type: SettingType::Bool,
    },
    SettingDescriptor {
        id: "editor.exactRevealCursor",
        tab_id: "editor",
        title_key: "settings.editor.exact_reveal_cursor",
        desc_key: "settings.editor.exact_reveal_cursor_desc",
        keywords: &[],
        aliases: &[],
        setting_type: SettingType::Bool,
    },
    SettingDescriptor {
        id: "dictation.model",
        tab_id: "dictation",
        title_key: "dictation.settings.model",
        desc_key: "dictation.settings.modelHint",
        keywords: &["dictation", "speech", "model", "accuracy", "диктовка", "речь", "модель"],
        aliases: &[],
        setting_type: SettingType::String,
    },
    SettingDescriptor {
        id: "dictation.source",
        tab_id: "dictation",
        title_key: "dictation.settings.source.label",
        desc_key: "dictation.settings.sourceHint",
        keywords: &["dictation", "microphone", "system audio", "source", "диктовка", "микрофон", "звук"],
        aliases: &[],
        setting_type: SettingType::String,
    },
    SettingDescriptor {
        id: "dictation.microphone",
        tab_id: "dictation",
        title_key: "dictation.settings.microphone",
        desc_key: "dictation.settings.microphoneHint",
        keywords: &["dictation", "microphone", "device", "диктовка", "микрофон", "устройство"],
        aliases: &[],
        setting_type: SettingType::String,
    },
    SettingDescriptor {
        id: "dictation.showButton",
        tab_id: "dictation",
        title_key: "dictation.settings.showButton",
        desc_key: "dictation.settings.showButtonHint",
        keywords: &["dictation", "button", "toolbar", "диктовка", "кнопка"],
        aliases: &[],
        setting_type: SettingType::Bool,
    },
    SettingDescriptor {
        id: "dictation.inlinePreview",
        tab_id: "dictation",
        title_key: "dictation.settings.inlinePreview",
        desc_key: "dictation.settings.inlinePreviewHint",
        keywords: &["dictation", "preview", "underline", "live text", "диктовка", "черновик", "подчёркивание"],
        aliases: &[],
        setting_type: SettingType::Bool,
    },
];

// Lookup
pub fn get_setting_by_id(id_or_alias: &str) -> Option<&'static SettingDescriptor> {
    SETTINGS.iter().find(|s| {
        s.id.eq_ignore_ascii_case(id_or_alias)
            || s.aliases.iter().any(|a| a.eq_ignore_ascii_case(id_or_alias))
    })
}

pub fn get_config_value(config: &AppConfig, path: &str) -> Option<serde_json::Value> {
    let json = serde_json::to_value(config).ok()?;
    let parts: Vec<&str> = path.split('.').collect();
    let mut current = &json;
    for part in parts {
        current = current.get(part)?;
    }
    Some(current.clone())
}

pub fn set_config_value(config: &mut AppConfig, path: &str, value: serde_json::Value) -> Result<(), String> {
    let mut json = serde_json::to_value(&*config).map_err(|e| e.to_string())?;
    let parts: Vec<&str> = path.split('.').collect();
    if parts.is_empty() {
        return Err("Empty path".to_string());
    }
    let mut current = &mut json;
    for &part in &parts[..parts.len() - 1] {
        if !current.is_object() {
            return Err(format!("Expected object at part {}", part));
        }
        current = current.get_mut(part).ok_or_else(|| format!("Key not found: {}", part))?;
    }
    let last = parts[parts.len() - 1];
    if let Some(target) = current.get_mut(last) {
        *target = value;
    } else {
        return Err(format!("Leaf key not found: {}", last));
    }
    *config = serde_json::from_value(json).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn is_setting_modified(config: &AppConfig, path: &str) -> bool {
    let default_config = AppConfig::default();
    let cur = get_config_value(config, path);
    let def = get_config_value(&default_config, path);
    cur != def
}

/// Finds settings matching `query` for the settings search box.
///
/// Titles and descriptions are matched in the requested language plus the
/// English and Russian translations, so a query typed in either language is
/// still found when the interface uses a third one.
pub fn search_settings(query: &str, lang: &str) -> Vec<&'static SettingDescriptor> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Vec::new();
    }

    // Direct link or ID match
    let direct_id = if let Some(stripped) = q.strip_prefix(&format!("{}://settings/", APP_URL_SCHEME)) {
        stripped
    } else {
        &q
    };

    if let Some(s) = get_setting_by_id(direct_id) {
        return vec![s];
    }

    let terms: Vec<&str> = q.split_whitespace().collect();
    let mut matches = Vec::new();

    for setting in SETTINGS {
        let id_lower = setting.id.to_lowercase();
        let mut titles = Vec::with_capacity(3);
        let mut descs = Vec::with_capacity(3);
        for code in [lang, "en", "ru"] {
            titles.push(crate::i18n::t(setting.title_key, code).to_lowercase());
            descs.push(crate::i18n::t(setting.desc_key, code).to_lowercase());
        }

        let mut score = 0i32;

        if id_lower == q || titles.iter().any(|title| title == &q) {
            score += 1000;
        } else if id_lower.contains(&q) || titles.iter().any(|title| title.contains(&q)) {
            score += 500;
        }

        let all_matched = terms.iter().all(|term| {
            id_lower.contains(term)
                || titles.iter().any(|title| title.contains(term))
                || descs.iter().any(|desc| desc.contains(term))
                || setting.keywords.iter().any(|kw| kw.to_lowercase().contains(term))
                || setting.aliases.iter().any(|al| al.to_lowercase().contains(term))
        });

        if all_matched {
            for term in &terms {
                if id_lower.contains(term) { score += 50; }
                if titles.iter().any(|title| title.contains(term)) { score += 40; }
                if setting.keywords.iter().any(|kw| kw.to_lowercase().contains(term)) { score += 30; }
                if descs.iter().any(|desc| desc.contains(term)) { score += 10; }
            }
            matches.push((score, setting));
        }
    }

    matches.sort_by(|a, b| b.0.cmp(&a.0));
    matches.into_iter().map(|(_, s)| s).collect()
}

#[cfg(test)]
mod tests;

