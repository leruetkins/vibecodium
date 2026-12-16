//! Configuration persistence for the built-in `calendar` Core Plugin.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const CALENDAR_PLUGIN_ID: &str = "calendar";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FirstDayOfWeek {
    #[default]
    Monday,
    Sunday,
}

impl FirstDayOfWeek {
    pub fn weekday(self) -> time::Weekday {
        match self {
            Self::Monday => time::Weekday::Monday,
            Self::Sunday => time::Weekday::Sunday,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CalendarSettings {
    pub first_day_of_week: FirstDayOfWeek,
}

impl Default for CalendarSettings {
    fn default() -> Self {
        Self {
            first_day_of_week: FirstDayOfWeek::Monday,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct CalendarPluginDataFile {
    pub settings: CalendarSettings,
}

/// Path to `<vault>/.vault/plugins/calendar/data.json`.
pub fn data_file_path(vault_root: &Path) -> PathBuf {
    vault_root
        .join(".vault")
        .join("plugins")
        .join(CALENDAR_PLUGIN_ID)
        .join("data.json")
}

/// Loads `data.json` for `calendar`, returning defaults when missing or invalid.
pub fn load_plugin_data(vault_root: Option<&Path>) -> CalendarPluginDataFile {
    let Some(root) = vault_root else {
        return CalendarPluginDataFile::default();
    };
    let path = data_file_path(root);
    let Ok(content) = std::fs::read_to_string(&path) else {
        return CalendarPluginDataFile::default();
    };
    serde_json::from_str::<CalendarPluginDataFile>(&content).unwrap_or_default()
}

/// Saves `data.json` for `calendar` atomically enough for local settings.
pub fn save_plugin_data(vault_root: &Path, data: &CalendarPluginDataFile) -> Result<(), String> {
    let path = data_file_path(vault_root);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(data).map_err(|e| e.to_string())?;
    std::fs::write(&path, json).map_err(|e| e.to_string())
}
