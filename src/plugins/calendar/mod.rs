//! Built-in `calendar` Core Plugin.
//!
//! Displays a single-month calendar in the left sidebar linked to Daily Notes
//! configured in Templates settings, marking dates that have matching notes
//! (across any filename date format and subfolders).

pub mod config;
pub mod date_parse;

#[cfg(test)]
mod tests;

pub use config::{
    data_file_path, load_plugin_data, save_plugin_data, CalendarPluginDataFile,
    CalendarSettings, FirstDayOfWeek, CALENDAR_PLUGIN_ID,
};
pub use date_parse::{build_daily_notes_index, parse_date_from_relative_path};
