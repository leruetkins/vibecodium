use super::models::{ThemeConfig, ThemeEntry, ThemeManifest, InstalledTheme, THEME_CONFIG_SCHEMA};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

const CATALOG_INFO_FILE: &str = ".catalog_info.json";
const THEME_CONFIG_FILE: &str = "theme.vibecodium.json";

/// Local storage for installed community themes under `app_data_dir/themes/`.
///
/// Layout mirrors Obsidian's:
///   `themes/<Name>/manifest.json`
///   `themes/<Name>/theme.css`
/// Plus `<Name>.css` in `themes/` for legacy themes.
#[derive(Clone, Debug)]
pub struct ThemeStore {
    root: PathBuf,
}

impl ThemeStore {
    pub fn new(app_data_dir: &Path) -> Self {
        Self {
            root: app_data_dir.join("themes"),
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn list_installed(&self) -> Vec<InstalledTheme> {
        let _ = fs::create_dir_all(&self.root);
        let Ok(entries) = fs::read_dir(&self.root) else {
            return Vec::new();
        };

        let mut result = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(file_name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if file_name.starts_with('.') {
                continue;
            }
            if path.is_dir() {
                let css_path = path.join("theme.css");
                if !css_path.is_file() {
                    continue;
                }
                let Some(manifest) = read_manifest_file(&path.join("manifest.json")) else {
                    continue;
                };
                if manifest.name != file_name {
                    continue;
                }
                let catalog_entry = read_catalog_info(&path.join(CATALOG_INFO_FILE));
                let legacy = catalog_entry.as_ref().is_some_and(|e| e.legacy);
                result.push(InstalledTheme {
                    name: manifest.name.clone(),
                    css_path,
                    manifest: Some(manifest),
                    entry: catalog_entry,
                    legacy,
                });
            } else if path.is_file()
                && path
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("css"))
            {
                if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                    result.push(InstalledTheme {
                        name: stem.to_string(),
                        css_path: path,
                        manifest: None,
                        entry: None,
                        legacy: true,
                    });
                }
            }
        }

        result.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        result
    }

    pub fn css_file(&self, name: &str) -> Option<PathBuf> {
        if name.trim().is_empty() || !is_safe_name(name) {
            return None;
        }
        let themed = self.root.join(name).join("theme.css");
        if themed.is_file() {
            return Some(themed);
        }
        let legacy = self.root.join(format!("{name}.css"));
        if legacy.is_file() {
            return Some(legacy);
        }
        None
    }

    pub fn read_css(&self, name: &str) -> Option<String> {
        let path = self.css_file(name)?;
        fs::read_to_string(path).ok()
    }

    /// Cheap change detector for config invalidation: `size:mtime_ms`.
    pub fn css_stamp(&self, name: &str) -> String {
        if name.trim().is_empty() {
            return String::new();
        }
        let Some(file) = self.css_file(name) else {
            return "missing".to_string();
        };
        let Ok(meta) = fs::metadata(file) else {
            return "missing".to_string();
        };
        let mtime_ms = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_millis())
            .unwrap_or(0);
        format!("{}:{mtime_ms}", meta.len())
    }

    fn config_file(&self, name: &str) -> PathBuf {
        let dir = self.root.join(name);
        if dir.is_dir() {
            dir.join(THEME_CONFIG_FILE)
        } else {
            self.root.join(format!("{name}.vibecodium.json"))
        }
    }

    pub fn read_config(&self, name: &str) -> Option<ThemeConfig> {
        if name.trim().is_empty() || !is_safe_name(name) {
            return None;
        }
        let file = self.config_file(name);
        let text = fs::read_to_string(file).ok()?;
        let config: ThemeConfig = serde_json::from_str(&text).ok()?;
        if config.schema != THEME_CONFIG_SCHEMA {
            return None;
        }
        if config.css_stamp != self.css_stamp(name) {
            return None;
        }
        Some(config)
    }

    pub fn write_config(&self, name: &str, config: &ThemeConfig) -> Result<(), String> {
        if name.trim().is_empty() || self.css_file(name).is_none() {
            return Ok(());
        }
        let target = self.config_file(name);
        let Some(parent) = target.parent() else {
            return Ok(());
        };
        fs::create_dir_all(parent).map_err(|e| format!("Failed to create theme config dir: {e}"))?;
        let tmp_name = format!(
            ".{}.tmp",
            target.file_name().and_then(|n| n.to_str()).unwrap_or("config")
        );
        let tmp = parent.join(tmp_name);
        let json = serde_json::to_string(config).map_err(|e| format!("Serialize config: {e}"))?;
        fs::write(&tmp, json).map_err(|e| format!("Write temp config: {e}"))?;
        if fs::rename(&tmp, &target).is_err() {
            let _ = fs::copy(&tmp, &target);
            let _ = fs::remove_file(&tmp);
        }
        Ok(())
    }

    pub fn install(
        &self,
        entry: &ThemeEntry,
        manifest_text: &str,
        css_text: &str,
        legacy: bool,
    ) -> Result<(), String> {
        if !is_safe_name(&entry.name) {
            return Err("Theme name contains unsupported characters".to_string());
        }
        let manifest: ThemeManifest = serde_json::from_str(manifest_text)
            .map_err(|e| format!("Theme manifest is not valid JSON: {e}"))?;
        if manifest.name != entry.name {
            return Err("Theme name mismatch".to_string());
        }

        fs::create_dir_all(&self.root).map_err(|e| format!("Could not create themes dir: {e}"))?;
        let dir = self.root.join(&entry.name);
        let tmp = self.root.join(format!(".{}.tmp", entry.name));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).map_err(|e| format!("Could not create temp theme folder: {e}"))?;

        let write_res = (|| -> Result<(), String> {
            fs::write(tmp.join("manifest.json"), manifest_text)
                .map_err(|e| format!("Failed to write manifest.json: {e}"))?;
            fs::write(tmp.join("theme.css"), css_text)
                .map_err(|e| format!("Failed to write theme.css: {e}"))?;
            let mut info = entry.clone();
            info.legacy = legacy;
            let info_json =
                serde_json::to_string_pretty(&info).map_err(|e| format!("Serialize info: {e}"))?;
            fs::write(tmp.join(CATALOG_INFO_FILE), info_json)
                .map_err(|e| format!("Failed to write catalog info: {e}"))?;
            Ok(())
        })();

        if let Err(err) = write_res {
            let _ = fs::remove_dir_all(&tmp);
            return Err(err);
        }

        if dir.exists() {
            let _ = fs::remove_dir_all(&dir);
        }
        if fs::rename(&tmp, &dir).is_err() {
            fs::create_dir_all(&dir).map_err(|e| format!("Create theme dir: {e}"))?;
            let _ = fs::copy(tmp.join("manifest.json"), dir.join("manifest.json"));
            let _ = fs::copy(tmp.join("theme.css"), dir.join("theme.css"));
            let _ = fs::copy(tmp.join(CATALOG_INFO_FILE), dir.join(CATALOG_INFO_FILE));
            let _ = fs::remove_dir_all(&tmp);
        }
        let legacy_file = self.root.join(format!("{}.css", entry.name));
        if legacy_file.is_file() {
            let _ = fs::remove_file(legacy_file);
        }
        Ok(())
    }

    pub fn remove(&self, name: &str) -> Result<(), String> {
        if !is_safe_name(name) {
            return Err("Invalid theme name".to_string());
        }
        let dir = self.root.join(name);
        if dir.exists() {
            fs::remove_dir_all(&dir).map_err(|e| format!("Failed to remove theme folder: {e}"))?;
        }
        let legacy = self.root.join(format!("{name}.css"));
        if legacy.is_file() {
            fs::remove_file(&legacy).map_err(|e| format!("Failed to remove legacy theme: {e}"))?;
        }
        let legacy_cfg = self.root.join(format!("{name}.vibecodium.json"));
        if legacy_cfg.is_file() {
            let _ = fs::remove_file(legacy_cfg);
        }
        Ok(())
    }
}

pub(crate) fn is_safe_name(name: &str) -> bool {
    let trimmed = name.trim();
    !trimmed.is_empty()
        && !trimmed.starts_with('.')
        && !trimmed.contains('/')
        && !trimmed.contains('\\')
        && !trimmed.contains("..")
        && !trimmed.contains('\0')
        && !trimmed.contains(':')
}

fn read_manifest_file(path: &Path) -> Option<ThemeManifest> {
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

fn read_catalog_info(path: &Path) -> Option<ThemeEntry> {
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}
