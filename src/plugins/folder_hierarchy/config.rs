//! Configuration and journal persistence for the built-in `folder-hierarchy` plugin.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const FOLDER_HIERARCHY_PLUGIN_ID: &str = "folder-hierarchy";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum LinkFormat {
    #[default]
    #[serde(rename = "markdown")]
    MarkdownEncoded,
    #[serde(rename = "markdown-plain")]
    MarkdownPlain,
    #[serde(rename = "wikilink")]
    Wikilink,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderHierarchySettings {
    #[serde(default)]
    pub link_format: LinkFormat,
    #[serde(default = "default_exclude_folders")]
    pub exclude_folders: Vec<String>,
    #[serde(default)]
    pub auto_link_new_files: bool,
}

pub fn default_exclude_folders() -> Vec<String> {
    vec![
        ".git".to_string(),
        ".obsidian".to_string(),
        ".vault".to_string(),
        ".trash".to_string(),
        "target".to_string(),
        "node_modules".to_string(),
    ]
}

impl Default for FolderHierarchySettings {
    fn default() -> Self {
        Self {
            link_format: LinkFormat::MarkdownEncoded,
            exclude_folders: default_exclude_folders(),
            auto_link_new_files: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Journal {
    #[serde(default = "default_journal_version")]
    pub version: u32,
    #[serde(default)]
    pub links: HashMap<String, Vec<String>>,
    #[serde(default)]
    pub generated_notes: Vec<String>,
    #[serde(default)]
    pub created_frontmatter: Vec<String>,
    #[serde(default)]
    pub created_links_property: Vec<String>,
    /// Exact link strings written by the plugin: source -> target -> raw string.
    #[serde(default)]
    pub values: HashMap<String, HashMap<String, String>>,
    /// Ancestor targets selected manually by drag-and-drop: source -> target.
    #[serde(default)]
    pub manual: HashMap<String, String>,
}

fn default_journal_version() -> u32 {
    1
}

impl Default for Journal {
    fn default() -> Self {
        Self {
            version: 1,
            links: HashMap::new(),
            generated_notes: Vec::new(),
            created_frontmatter: Vec::new(),
            created_links_property: Vec::new(),
            values: HashMap::new(),
            manual: HashMap::new(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginDataFile {
    #[serde(default)]
    pub settings: FolderHierarchySettings,
    #[serde(default)]
    pub journal: Journal,
    #[serde(default)]
    pub has_saved_settings: bool,
}

pub fn data_file_path(vault_root: &Path) -> PathBuf {
    vault_root
        .join(".vault")
        .join("plugins")
        .join(FOLDER_HIERARCHY_PLUGIN_ID)
        .join("data.json")
}

pub fn load_plugin_data(vault_root: Option<&Path>) -> PluginDataFile {
    let Some(root) = vault_root else {
        return PluginDataFile::default();
    };
    let path = data_file_path(root);
    let Ok(content) = std::fs::read_to_string(&path) else {
        return PluginDataFile::default();
    };
    let mut data: PluginDataFile = serde_json::from_str(&content).unwrap_or_default();
    if data.journal.version != 1 {
        data.journal = Journal::default();
    }
    data
}

pub fn save_plugin_data(vault_root: &Path, data: &PluginDataFile) -> Result<(), String> {
    let path = data_file_path(vault_root);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(data).map_err(|e| e.to_string())?;
    crate::save_manager::safe_write(&path, &json).map_err(|e| e.to_string())
}
