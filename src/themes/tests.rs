use super::catalog::{compare_versions, parse_catalog, resolve_version_with};
use super::css::{collapse_warnings, resolve_theme_css};
use super::models::{ThemeEntry, ThemeManifest};
use super::ThemeManager;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_dir(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("vibecodium_themes_{label}_{nanos}"));
    let _ = fs::create_dir_all(&dir);
    dir
}

#[test]
fn css_resolver_applies_dark_and_light_variables_and_vars() {
    let css = r#"
        :root {
            --accent-hex: #ff5500;
        }
        .theme-dark {
            --background-primary: #101216;
            --background-secondary: #181b20;
            --text-normal: #f0f2f5;
            --interactive-accent: var(--accent-hex);
        }
        .theme-light {
            --background-primary: #fafafa;
            --text-normal: #111111;
            --interactive-accent: hsl(210, 90%, 50%);
        }
        .workspace-leaf-content { color: red; }
    "#;

    let dark = resolve_theme_css(css, true);
    assert_eq!(dark.theme.bg_editor, gpui::rgb(0x101216));
    assert_eq!(dark.theme.bg_sidebar, gpui::rgb(0x181b20));
    assert_eq!(dark.theme.text_primary, gpui::rgb(0xf0f2f5));
    assert_eq!(dark.theme.accent, gpui::rgb(0xff5500));
    assert!(dark
        .warnings
        .iter()
        .any(|w| w.contains("1 rules target Obsidian-only selectors")));

    let light = resolve_theme_css(css, false);
    assert_eq!(light.theme.bg_editor, gpui::rgb(0xfafafa));
    assert_eq!(light.theme.text_primary, gpui::rgb(0x111111));
    assert_ne!(light.theme.accent, gpui::rgb(0xff5500));
}

#[test]
fn collapse_warnings_keeps_largest_skipped_count() {
    let warnings = vec![
        "12 rules target Obsidian-only selectors and were skipped.".to_string(),
        "18 rules target Obsidian-only selectors and were skipped.".to_string(),
        "Custom warning".to_string(),
        "Custom warning".to_string(),
    ];
    let collapsed = collapse_warnings(&warnings);
    assert_eq!(
        collapsed,
        vec![
            "Custom warning".to_string(),
            "18 rules target Obsidian-only selectors and were skipped.".to_string(),
        ]
    );
}

#[test]
fn store_installs_caches_config_and_removes_theme() {
    let dir = temp_dir("store");
    let mgr = ThemeManager::new(&dir);
    let entry = ThemeEntry {
        name: "Sample Theme".to_string(),
        author: "Tester".to_string(),
        repo: "owner/sample-theme".to_string(),
        screenshot: String::new(),
        modes: vec!["dark".to_string(), "light".to_string()],
        downloads: 42,
        installed_version: None,
        update_version: None,
        legacy: false,
    };
    let manifest = r#"{"name":"Sample Theme","version":"1.2.3","author":"Tester"}"#;
    let css = ".theme-dark { --background-primary: #121314; --interactive-accent: #e93147; }";

    mgr.store().install(&entry, manifest, css, false).expect("install");
    let installed = mgr.installed();
    assert_eq!(installed.len(), 1);
    assert_eq!(installed[0].name, "Sample Theme");
    assert_eq!(installed[0].version(), "1.2.3");

    let cfg = mgr.ensure_config("Sample Theme").expect("config");
    assert_eq!(cfg.palette(true).bg_editor, gpui::rgb(0x121314));
    assert_eq!(cfg.palette(true).accent, gpui::rgb(0xe93147));
    assert!(mgr.store().read_config("Sample Theme").is_some());

    mgr.remove("Sample Theme").expect("remove");
    assert!(mgr.installed().is_empty());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn catalog_parsing_and_version_resolution() {
    let raw = r#"[
        {"name":"Minimal","author":"kepano","repo":"kepano/obsidian-minimal","screenshot":"minimal.png","modes":["dark","light"]},
        {"name":"","author":"bad","repo":"a/b","modes":["dark"]}
    ]"#;
    let entries = parse_catalog(raw);
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].name, "Minimal");

    assert_eq!(compare_versions("1.2.0", "1.10.0"), std::cmp::Ordering::Less);
    assert_eq!(compare_versions("1.15.0", "1.15.0"), std::cmp::Ordering::Equal);

    let m = ThemeManifest {
        name: "Minimal".to_string(),
        version: "8.0.0".to_string(),
        min_app_version: Some("9.99.0".to_string()),
        author: "kepano".to_string(),
    };
    let resolved = resolve_version_with(&m, || {
        Some(r#"{"7.1.0":"1.10.0","8.0.0":"9.99.0","7.2.0":"1.15.0"}"#.to_string())
    });
    assert_eq!(resolved.as_deref(), Some("7.2.0"));
}
