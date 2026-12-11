pub mod catalog;
pub mod css;
pub mod models;
pub mod store;
#[cfg(test)]
mod tests;

pub use catalog::ThemeCatalogClient;
pub use models::{
    InstalledTheme, ThemeConfig, ThemeEntry, ThemeInstallPayload, ThemeManifest,
    ThemePaletteData, THEME_CONFIG_SCHEMA,
};
pub use store::ThemeStore;

use std::collections::HashMap;
use std::path::Path;

/// Coordinates installed community themes, the GitHub catalog, and CSS config caching.
#[derive(Clone, Debug)]
pub struct ThemeManager {
    store: ThemeStore,
    catalog: ThemeCatalogClient,
}

impl ThemeManager {
    pub fn new(app_data_dir: &Path) -> Self {
        Self {
            store: ThemeStore::new(app_data_dir),
            catalog: ThemeCatalogClient::new(app_data_dir),
        }
    }

    pub fn store(&self) -> &ThemeStore {
        &self.store
    }

    pub fn installed(&self) -> Vec<InstalledTheme> {
        self.store.list_installed()
    }

    pub fn catalog(&self, force: bool) -> Result<Vec<ThemeEntry>, String> {
        self.catalog.catalog(force)
    }

    pub fn fetch_preview(&self, repo: &str, screenshot: &str) -> Option<std::path::PathBuf> {
        self.catalog.fetch_preview(repo, screenshot)
    }

    pub fn install(&self, entry: &ThemeEntry) -> Result<InstalledTheme, String> {
        let payload = self.catalog.install(entry)?;
        self.store
            .install(entry, &payload.manifest_text, &payload.css_text, payload.legacy)?;
        let config = self.build_config(&entry.name);
        let _ = self.store.write_config(&entry.name, &config);
        self.store
            .list_installed()
            .into_iter()
            .find(|t| t.name == entry.name)
            .ok_or_else(|| format!("Theme “{}” was installed but could not be read back.", entry.name))
    }

    pub fn remove(&self, name: &str) -> Result<(), String> {
        self.store.remove(name)
    }

    pub fn updates(
        &self,
        installed: &[InstalledTheme],
        entries: &[ThemeEntry],
    ) -> HashMap<String, String> {
        self.catalog.updates(installed, entries)
    }

    /// Reads the cached `ThemeConfig` or builds & persists it from `theme.css`.
    pub fn ensure_config(&self, name: &str) -> Option<ThemeConfig> {
        if name.trim().is_empty() || self.store.css_file(name).is_none() {
            return None;
        }
        if let Some(cached) = self.store.read_config(name) {
            return Some(cached);
        }
        let built = self.build_config(name);
        let _ = self.store.write_config(name, &built);
        Some(built)
    }

    /// Builds `ThemeConfig` from `theme.css` for both light and dark modes.
    pub fn build_config(&self, name: &str) -> ThemeConfig {
        let css = if name.trim().is_empty() {
            None
        } else {
            self.store.read_css(name)
        };
        let stamp = self.store.css_stamp(name);
        let mut warnings = Vec::new();
        if !name.trim().is_empty() && css.is_none() {
            warnings.push(format!(
                "Theme “{name}” is missing its theme.css; using the built-in palette."
            ));
        }
        let Some(css_text) = css.filter(|s| !s.trim().is_empty()) else {
            return ThemeConfig {
                schema: THEME_CONFIG_SCHEMA,
                css_stamp: stamp,
                warnings,
                light: ThemePaletteData::from_theme(&crate::theme::Theme::obsidian_light()),
                dark: ThemePaletteData::from_theme(&crate::theme::Theme::obsidian_dark()),
            };
        };

        let light_res = css::resolve_theme_css(&css_text, false);
        let dark_res = css::resolve_theme_css(&css_text, true);
        warnings.extend(light_res.warnings);
        warnings.extend(dark_res.warnings);

        ThemeConfig {
            schema: THEME_CONFIG_SCHEMA,
            css_stamp: stamp,
            warnings: css::collapse_warnings(&warnings),
            light: ThemePaletteData::from_theme(&light_res.theme),
            dark: ThemePaletteData::from_theme(&dark_res.theme),
        }
    }
}
