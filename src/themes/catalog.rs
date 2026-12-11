use super::models::{InstalledTheme, ThemeEntry, ThemeInstallPayload, ThemeManifest};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const APP_API_VERSION: &str = "1.15.0";
const CATALOG_TTL_MS: u128 = 5 * 60 * 1000;
const CATALOG_URL: &str =
    "https://raw.githubusercontent.com/obsidianmd/obsidian-releases/HEAD/community-css-themes.json";
const STATS_URL: &str = "https://releases.obsidian.md/stats/theme";

/// Obsidian community theme catalog and installer over `ureq`.
///
/// URLs and fallbacks mirror Obsidian:
/// catalog -> GitHub HEAD; install -> GitHub Releases; on 404 -> raw HEAD;
/// on network failure -> `releases.obsidian.md/proxy`.
#[derive(Clone, Debug)]
pub struct ThemeCatalogClient {
    cache_file: PathBuf,
    stamp_file: PathBuf,
    sent_file: PathBuf,
}

impl ThemeCatalogClient {
    pub fn new(app_data_dir: &Path) -> Self {
        Self {
            cache_file: app_data_dir.join("theme-catalog.json"),
            stamp_file: app_data_dir.join("theme-catalog.stamp"),
            sent_file: app_data_dir.join("theme-stats-sent.json"),
        }
    }

    pub fn catalog(&self, force: bool) -> Result<Vec<ThemeEntry>, String> {
        let now = now_ms();
        if !force {
            if let (Ok(stamp_str), Ok(cache_str)) = (
                fs::read_to_string(&self.stamp_file),
                fs::read_to_string(&self.cache_file),
            ) {
                if let Ok(stamp) = stamp_str.trim().parse::<u128>() {
                    if now.saturating_sub(stamp) < CATALOG_TTL_MS {
                        if let Some(cached) = parse_cached_catalog(&cache_str) {
                            return Ok(cached);
                        }
                    }
                }
            }
        }

        let catalog_text = self
            .get_github_text(CATALOG_URL)
            .or_else(|| {
                fs::read_to_string(&self.cache_file)
                    .ok()
                    .filter(|s| !s.trim().is_empty())
            })
            .ok_or_else(|| "Could not load community themes. Check your network.".to_string())?;

        let mut entries = parse_catalog(&catalog_text);
        if entries.is_empty() {
            return Err("Could not parse community themes.".to_string());
        }

        let downloads = self.download_counts();
        for entry in &mut entries {
            if let Some(&count) = downloads.get(&entry.name) {
                entry.downloads = count;
            }
        }

        if let Some(parent) = self.cache_file.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string(&entries) {
            let _ = fs::write(&self.cache_file, json);
            let _ = fs::write(&self.stamp_file, now.to_string());
        }
        Ok(entries)
    }

    pub fn install(&self, entry: &ThemeEntry) -> Result<ThemeInstallPayload, String> {
        let head_manifest = self.manifest(entry);
        let version = head_manifest
            .as_ref()
            .and_then(|m| self.resolve_version(entry, m));

        let payload = if head_manifest.is_none() || version.is_none() {
            let css = self
                .get_github_text(&raw_url(&entry.repo, "obsidian.css"))
                .ok_or_else(|| format!("Theme “{}” has no installable files.", entry.name))?;
            let synthetic = serde_json::json!({
                "name": entry.name,
                "version": "0.0.0",
                "minAppVersion": "0.16.0",
                "author": entry.author,
            });
            ThemeInstallPayload {
                manifest_text: serde_json::to_string_pretty(&synthetic)
                    .unwrap_or_else(|_| "{}".to_string()),
                css_text: css,
                legacy: true,
            }
        } else {
            let ver = version.as_deref().unwrap_or("0.0.0");
            let mut manifest_text = self.get_github_text(&release_url(&entry.repo, ver, "manifest.json"));
            let mut css_text = self.get_github_text(&release_url(&entry.repo, ver, "theme.css"));
            if manifest_text.as_deref().is_none_or(|s| s.trim().is_empty())
                || css_text.as_deref().is_none_or(|s| s.trim().is_empty())
            {
                manifest_text = self.get_github_text(&raw_url(&entry.repo, "manifest.json"));
                css_text = self.get_github_text(&raw_url(&entry.repo, "theme.css"));
            }
            let manifest = manifest_text
                .ok_or_else(|| format!("Failed to install theme “{}”.", entry.name))?;
            let css =
                css_text.ok_or_else(|| format!("Failed to install theme “{}”.", entry.name))?;
            let parsed: ThemeManifest = serde_json::from_str(&manifest)
                .map_err(|_| "Theme name mismatch.".to_string())?;
            if parsed.name != entry.name {
                return Err("Theme name mismatch.".to_string());
            }
            ThemeInstallPayload {
                manifest_text: manifest,
                css_text: css,
                legacy: false,
            }
        };

        self.record_download(&entry.name);
        Ok(payload)
    }

    pub fn updates(
        &self,
        installed: &[InstalledTheme],
        entries: &[ThemeEntry],
    ) -> HashMap<String, String> {
        let by_name: HashMap<&str, &ThemeEntry> =
            entries.iter().map(|e| (e.name.as_str(), e)).collect();
        let mut result = HashMap::new();
        for theme in installed {
            let Some(entry) = by_name
                .get(theme.name.as_str())
                .copied()
                .or(theme.entry.as_ref())
            else {
                continue;
            };
            if let Some(latest) = self.check_update(theme, entry) {
                result.insert(theme.name.clone(), latest);
            }
        }
        result
    }

    fn check_update(&self, theme: &InstalledTheme, entry: &ThemeEntry) -> Option<String> {
        let manifest = self.manifest(entry);
        let Some(manifest) = manifest else {
            if !theme.legacy {
                return None;
            }
            let remote = self.get_github_text(&raw_url(&entry.repo, "obsidian.css"))?;
            let local = fs::read_to_string(&theme.css_path).ok()?;
            return (remote != local).then(|| "legacy".to_string());
        };
        let latest = self.resolve_version(entry, &manifest)?;
        if theme.legacy {
            return Some(latest);
        }
        compare_versions(theme.version(), &latest).is_lt().then_some(latest)
    }

    fn manifest(&self, entry: &ThemeEntry) -> Option<ThemeManifest> {
        if entry.repo.trim().is_empty() {
            return None;
        }
        let text = self.get_github_text(&raw_url(&entry.repo, "manifest.json"))?;
        let parsed: ThemeManifest = serde_json::from_str(&text).ok()?;
        (parsed.name == entry.name).then_some(parsed)
    }

    fn resolve_version(&self, entry: &ThemeEntry, manifest: &ThemeManifest) -> Option<String> {
        resolve_version_with(manifest, || {
            self.get_github_text(&raw_url(&entry.repo, "versions.json"))
        })
    }

    fn download_counts(&self) -> HashMap<String, u64> {
        let Some((status, body)) = self.http_get(STATS_URL) else {
            return HashMap::new();
        };
        if !(200..300).contains(&status) {
            return HashMap::new();
        }
        let Ok(json) = serde_json::from_str::<serde_json::Value>(&body) else {
            return HashMap::new();
        };
        let Some(obj) = json.as_object() else {
            return HashMap::new();
        };
        obj.iter()
            .filter_map(|(name, val)| {
                val.get("download")
                    .and_then(|v| v.as_u64())
                    .map(|c| (name.clone(), c))
            })
            .collect()
    }

    fn record_download(&self, name: &str) {
        let mut sent: HashSet<String> = fs::read_to_string(&self.sent_file)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        if !sent.insert(name.to_string()) {
            return;
        }
        if let Some(parent) = self.sent_file.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string(&sent) {
            let _ = fs::write(&self.sent_file, json);
        }
        let url = format!("{STATS_URL}/{}/download", url_encode(name));
        let agent = http_agent();
        let _ = agent
            .post(&url)
            .set("User-Agent", "Vibecodium/0.2 (Obsidian theme manager)")
            .call();
    }

    fn get_github_text(&self, url: &str) -> Option<String> {
        if let Some((status, body)) = self.http_get(url) {
            if (200..300).contains(&status) {
                return Some(body);
            }
            if status == 404 {
                return None;
            }
        }
        if !url.starts_with("https://github.com/")
            && !url.starts_with("https://raw.githubusercontent.com/")
        {
            return None;
        }
        let proxied = format!("https://releases.obsidian.md/proxy?url={}", url_encode(url));
        let (status, body) = self.http_get(&proxied)?;
        (200..300).contains(&status).then_some(body)
    }

    fn http_get(&self, url: &str) -> Option<(u16, String)> {
        let agent = http_agent();
        let resp = agent
            .get(url)
            .set("User-Agent", "Vibecodium/0.2 (Obsidian theme manager)")
            .set("Accept", "application/json,text/css,text/plain,*/*")
            .call();
        match resp {
            Ok(ok) => {
                let status = ok.status();
                let body = ok.into_string().ok()?;
                Some((status, body))
            }
            Err(ureq::Error::Status(status, _)) => Some((status, String::new())),
            Err(_) => None,
        }
    }

    /// Downloads a theme's screenshot into `app_data_dir/theme-previews/` if not already cached.
    pub fn fetch_preview(&self, repo: &str, screenshot: &str) -> Option<PathBuf> {
        let repo = repo.trim();
        let screenshot = screenshot.trim().trim_start_matches('/');
        if repo.is_empty() || screenshot.is_empty() {
            return None;
        }
        let previews_dir = self
            .cache_file
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join("theme-previews");
        let ext = Path::new(screenshot)
            .extension()
            .and_then(|e| e.to_str())
            .filter(|e| matches!(e.to_ascii_lowercase().as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif"))
            .unwrap_or("png");
        let hash = fnv1a_64(format!("{repo}/{screenshot}").as_bytes());
        let target = previews_dir.join(format!("{hash:016x}.{ext}"));
        if target.is_file() {
            return Some(target);
        }

        let url = raw_url(repo, screenshot);
        let bytes = self
            .http_get_bytes(&url)
            .or_else(|| {
                let proxied = format!("https://releases.obsidian.md/proxy?url={}", url_encode(&url));
                self.http_get_bytes(&proxied)
            })?;

        let _ = fs::create_dir_all(&previews_dir);
        let tmp = previews_dir.join(format!(".{hash:016x}.tmp"));
        if fs::write(&tmp, &bytes).is_ok() {
            if fs::rename(&tmp, &target).is_err() {
                let _ = fs::copy(&tmp, &target);
                let _ = fs::remove_file(&tmp);
            }
            return target.is_file().then_some(target);
        }
        None
    }

    fn http_get_bytes(&self, url: &str) -> Option<Vec<u8>> {
        use std::io::Read;
        let resp = http_agent()
            .get(url)
            .set("User-Agent", "Vibecodium/0.2 (Obsidian theme manager)")
            .call()
            .ok()?;
        if !(200..300).contains(&resp.status()) {
            return None;
        }
        let mut buf = Vec::new();
        resp.into_reader().take(4 * 1024 * 1024).read_to_end(&mut buf).ok()?;
        (!buf.is_empty()).then_some(buf)
    }
}

fn http_agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(25))
        .build()
}

pub(crate) fn parse_catalog(text: &str) -> Vec<ThemeEntry> {
    let Ok(arr) = serde_json::from_str::<Vec<serde_json::Value>>(text) else {
        return Vec::new();
    };
    arr.into_iter()
        .filter_map(|item| {
            let name = item.get("name")?.as_str()?.trim().to_string();
            let author = item.get("author")?.as_str()?.trim().to_string();
            let repo = item.get("repo")?.as_str()?.trim().to_string();
            let modes: Vec<String> = item
                .get("modes")?
                .as_array()?
                .iter()
                .filter_map(|m| m.as_str().map(|s| s.trim().to_string()))
                .filter(|s| !s.is_empty())
                .collect();
            if name.is_empty() || author.is_empty() || repo.is_empty() || modes.is_empty() {
                return None;
            }
            Some(ThemeEntry {
                name,
                author,
                repo,
                screenshot: item
                    .get("screenshot")
                    .and_then(|s| s.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string(),
                modes,
                downloads: item.get("downloads").and_then(|d| d.as_u64()).unwrap_or(0),
                installed_version: None,
                update_version: None,
                legacy: item.get("legacy").and_then(|b| b.as_bool()).unwrap_or(false),
            })
        })
        .collect()
}

fn parse_cached_catalog(text: &str) -> Option<Vec<ThemeEntry>> {
    let entries: Vec<ThemeEntry> = serde_json::from_str(text).ok()?;
    (!entries.is_empty()).then_some(entries)
}

pub(crate) fn resolve_version_with(
    manifest: &ThemeManifest,
    fetch_versions: impl FnOnce() -> Option<String>,
) -> Option<String> {
    let minimum = manifest
        .min_app_version
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if minimum.is_none_or(|min| compare_versions(APP_API_VERSION, min).is_ge()) {
        let v = manifest.version.trim();
        return (!v.is_empty()).then(|| v.to_string());
    }
    let text = fetch_versions()?;
    let json: serde_json::Value = serde_json::from_str(&text).ok()?;
    let obj = json.as_object()?;
    let mut best: Option<String> = None;
    for (release, req) in obj {
        let Some(req_str) = req.as_str().map(str::trim).filter(|s| !s.is_empty()) else {
            continue;
        };
        if compare_versions(APP_API_VERSION, req_str).is_lt() {
            continue;
        }
        if best
            .as_deref()
            .is_none_or(|b| compare_versions(release, b).is_gt())
        {
            best = Some(release.clone());
        }
    }
    best
}

pub(crate) fn compare_versions(left: &str, right: &str) -> std::cmp::Ordering {
    let parse = |s: &str| -> Vec<u64> {
        s.split('.')
            .map(|part| {
                part.chars()
                    .take_while(|c| c.is_ascii_digit())
                    .collect::<String>()
                    .parse::<u64>()
                    .unwrap_or(0)
            })
            .collect()
    };
    let a = parse(left);
    let b = parse(right);
    let len = a.len().max(b.len());
    for i in 0..len {
        let x = a.get(i).copied().unwrap_or(0);
        let y = b.get(i).copied().unwrap_or(0);
        match x.cmp(&y) {
            std::cmp::Ordering::Equal => continue,
            non_eq => return non_eq,
        }
    }
    std::cmp::Ordering::Equal
}

fn raw_url(repo: &str, file: &str) -> String {
    format!("https://raw.githubusercontent.com/{repo}/HEAD/{file}")
}

fn release_url(repo: &str, version: &str, file: &str) -> String {
    format!("https://github.com/{repo}/releases/download/{version}/{file}")
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

fn url_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char);
            }
            _ => {
                out.push_str(&format!("%{byte:02X}"));
            }
        }
    }
    out
}
