use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Current on-disk schema version for pre-parsed `theme.vibecodium.json` caches.
pub const THEME_CONFIG_SCHEMA: u32 = 1;

/// One row of Obsidian's `community-css-themes.json`, enriched with local state.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ThemeEntry {
    pub name: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub repo: String,
    #[serde(default)]
    pub screenshot: String,
    #[serde(default)]
    pub modes: Vec<String>,
    #[serde(default)]
    pub downloads: u64,
    #[serde(default)]
    pub installed_version: Option<String>,
    #[serde(default)]
    pub update_version: Option<String>,
    #[serde(default)]
    pub legacy: bool,
}

impl ThemeEntry {
    pub fn is_installed(&self) -> bool {
        self.installed_version.is_some()
    }
}

/// Parsed `manifest.json` inside an installed theme folder.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ThemeManifest {
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub min_app_version: Option<String>,
    #[serde(default)]
    pub author: String,
}

/// Locally installed theme discovered by `ThemeStore`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstalledTheme {
    pub name: String,
    pub css_path: PathBuf,
    pub manifest: Option<ThemeManifest>,
    pub entry: Option<ThemeEntry>,
    pub legacy: bool,
}

impl InstalledTheme {
    pub fn version(&self) -> &str {
        if self.legacy {
            return "legacy";
        }
        self.manifest
            .as_ref()
            .map(|m| m.version.as_str())
            .filter(|v| !v.is_empty())
            .unwrap_or("0.0.0")
    }

    pub fn author(&self) -> &str {
        self.manifest
            .as_ref()
            .map(|m| m.author.as_str())
            .filter(|a| !a.is_empty())
            .or_else(|| self.entry.as_ref().map(|e| e.author.as_str()))
            .unwrap_or("")
    }
}

/// Payload downloaded from GitHub for a theme installation or update.
#[derive(Clone, Debug)]
pub struct ThemeInstallPayload {
    pub manifest_text: String,
    pub css_text: String,
    pub legacy: bool,
}

/// Serializable `0xRRGGBBAA` representation of [`crate::theme::Theme`].
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ThemePaletteData {
    pub is_dark: bool,
    pub bg_app: u32,
    pub bg_sidebar: u32,
    pub bg_editor: u32,
    pub bg_card: u32,
    pub bg_hover: u32,
    pub bg_selected: u32,
    pub border: u32,
    pub border_subtle: u32,
    pub text_primary: u32,
    pub text_secondary: u32,
    pub text_muted: u32,
    pub accent: u32,
    pub accent_hover: u32,
    pub text_on_accent: u32,
    pub selection_bg: u32,
    pub tag_bg: u32,
    pub code_bg: u32,
    pub success: u32,
}

fn rgba_to_u32(c: gpui::Rgba) -> u32 {
    let r = (c.r.clamp(0.0, 1.0) * 255.0).round() as u32;
    let g = (c.g.clamp(0.0, 1.0) * 255.0).round() as u32;
    let b = (c.b.clamp(0.0, 1.0) * 255.0).round() as u32;
    let a = (c.a.clamp(0.0, 1.0) * 255.0).round() as u32;
    (r << 24) | (g << 16) | (b << 8) | a
}

impl ThemePaletteData {
    pub fn from_theme(t: &crate::theme::Theme) -> Self {
        Self {
            is_dark: t.is_dark,
            bg_app: rgba_to_u32(t.bg_app),
            bg_sidebar: rgba_to_u32(t.bg_sidebar),
            bg_editor: rgba_to_u32(t.bg_editor),
            bg_card: rgba_to_u32(t.bg_card),
            bg_hover: rgba_to_u32(t.bg_hover),
            bg_selected: rgba_to_u32(t.bg_selected),
            border: rgba_to_u32(t.border),
            border_subtle: rgba_to_u32(t.border_subtle),
            text_primary: rgba_to_u32(t.text_primary),
            text_secondary: rgba_to_u32(t.text_secondary),
            text_muted: rgba_to_u32(t.text_muted),
            accent: rgba_to_u32(t.accent),
            accent_hover: rgba_to_u32(t.accent_hover),
            text_on_accent: rgba_to_u32(t.text_on_accent),
            selection_bg: rgba_to_u32(t.selection_bg),
            tag_bg: rgba_to_u32(t.tag_bg),
            code_bg: rgba_to_u32(t.code_bg),
            success: rgba_to_u32(t.success),
        }
    }

    pub fn to_theme(&self) -> crate::theme::Theme {
        crate::theme::Theme {
            is_dark: self.is_dark,
            bg_app: gpui::rgba(self.bg_app),
            bg_sidebar: gpui::rgba(self.bg_sidebar),
            bg_editor: gpui::rgba(self.bg_editor),
            bg_card: gpui::rgba(self.bg_card),
            bg_hover: gpui::rgba(self.bg_hover),
            bg_selected: gpui::rgba(self.bg_selected),
            border: gpui::rgba(self.border),
            border_subtle: gpui::rgba(self.border_subtle),
            text_primary: gpui::rgba(self.text_primary),
            text_secondary: gpui::rgba(self.text_secondary),
            text_muted: gpui::rgba(self.text_muted),
            accent: gpui::rgba(self.accent),
            accent_hover: gpui::rgba(self.accent_hover),
            text_on_accent: gpui::rgba(self.text_on_accent),
            selection_bg: gpui::rgba(self.selection_bg),
            tag_bg: gpui::rgba(self.tag_bg),
            code_bg: gpui::rgba(self.code_bg),
            success: gpui::rgba(self.success),
        }
    }
}

/// Pre-parsed theme artifact persisted next to `theme.css`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ThemeConfig {
    pub schema: u32,
    pub css_stamp: String,
    #[serde(default)]
    pub warnings: Vec<String>,
    pub light: ThemePaletteData,
    pub dark: ThemePaletteData,
}

impl ThemeConfig {
    pub fn palette(&self, is_dark: bool) -> crate::theme::Theme {
        if is_dark {
            self.dark.to_theme()
        } else {
            self.light.to_theme()
        }
    }
}
