//! SQLite-backed hierarchy link discovery and tree construction.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{BufRead, BufReader};
use std::path::Path;

use crate::markdown::{parse_frontmatter, NoteProperty, PropertyValue};
use crate::search::wiki::{extract_links, GraphData, VaultTargets, WikiIndex};

use super::config::{FolderHierarchySettings, Journal, LinkFormat};
use super::model::{folder_note_path, is_ancestor_note, normalize_path, parent_dir, FolderNode};

pub const LINKS_PROPERTY_KEY: &str = "Ссылки";
const MAX_HEADER_LINES: usize = 512;

pub fn is_link_property_key(key: &str) -> bool {
    matches!(
        key.trim().to_lowercase().as_str(),
        "ссылки" | "ссылка" | "links" | "link"
    )
}

/// Reads at most the YAML frontmatter header from disk, stopping right after `---`.
pub fn read_frontmatter_header(path: &Path) -> Option<String> {
    let file = std::fs::File::open(path).ok()?;
    let mut reader = BufReader::new(file);
    let mut out = String::new();
    let mut line = String::new();
    let first_len = reader.read_line(&mut line).ok()?;
    if first_len == 0 {
        return None;
    }
    let clean_first = line.trim_start_matches('\u{FEFF}').trim();
    if clean_first != "---" {
        return None;
    }
    out.push_str(line.trim_start_matches('\u{FEFF}'));
    for _ in 1..MAX_HEADER_LINES {
        line.clear();
        let n = reader.read_line(&mut line).ok()?;
        if n == 0 {
            break;
        }
        out.push_str(&line);
        let trimmed = line.trim();
        if trimmed == "---" || trimmed == "..." {
            return Some(out);
        }
    }
    None
}

pub fn property_link_items(props: &[NoteProperty]) -> Vec<String> {
    let mut items = Vec::new();
    for prop in props {
        if !is_link_property_key(&prop.key) {
            continue;
        }
        match &prop.value {
            PropertyValue::List(list) => items.extend(list.iter().cloned()),
            PropertyValue::Text(text) if !text.trim().is_empty() => items.push(text.clone()),
            _ => {}
        }
    }
    items
}

pub fn is_vc_generated_props(props: &[NoteProperty]) -> bool {
    props.iter().any(|prop| {
        prop.key.trim() == "vc-generated"
            && matches!(prop.value, PropertyValue::Bool(true))
    })
}

pub fn path_is_excluded(path: &str, exclusions: &[String]) -> bool {
    let normalized = normalize_path(path).to_lowercase();
    let parts: Vec<&str> = normalized.split('/').collect();
    exclusions.iter().any(|raw| {
        let entry = normalize_path(raw.trim()).to_lowercase();
        if entry.is_empty() {
            return false;
        }
        normalized == entry
            || normalized.starts_with(&format!("{entry}/"))
            || parts.iter().any(|p| *p == entry)
    })
}

/// Collects all markdown relative paths in the vault: prefers SQLite `wiki_documents`
/// and falls back to filesystem walk when the index is not populated yet.
pub(crate) fn collect_markdown_rel_paths(
    vault_root: &Path,
    graph: &GraphData,
    open_rel_paths: impl IntoIterator<Item = String>,
) -> Vec<String> {
    let mut set: HashSet<String> = HashSet::new();
    if !graph.documents.is_empty() {
        for rel in &graph.documents {
            let norm = normalize_path(rel);
            if norm.to_ascii_lowercase().ends_with(".md") {
                set.insert(norm);
            }
        }
    } else {
        walk_markdown_rel_paths(vault_root, vault_root, &mut set);
    }
    for rel in open_rel_paths {
        let norm = normalize_path(&rel);
        if norm.to_ascii_lowercase().ends_with(".md") {
            set.insert(norm);
        }
    }
    let mut list: Vec<String> = set.into_iter().collect();
    list.sort();
    list
}

fn walk_markdown_rel_paths(root: &Path, dir: &Path, out: &mut HashSet<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str.starts_with('.') {
            continue;
        }
        if path.is_dir() {
            walk_markdown_rel_paths(root, &path, out);
        } else if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
        {
            if let Ok(rel) = path.strip_prefix(root) {
                out.insert(normalize_path(&rel.to_string_lossy()));
            }
        }
    }
}

/// Builds a `FolderNode` tree directly from relative markdown paths without scanning disk.
pub fn build_tree_from_paths(
    rel_paths: &[String],
    vault_name: &str,
    exclusions: &[String],
    scope_path: &str,
) -> Option<FolderNode> {
    let mut folder_files: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut folder_children: BTreeMap<String, HashSet<String>> = BTreeMap::new();

    for raw in rel_paths {
        let rel = normalize_path(raw);
        let file_name = rel.rsplit('/').next().unwrap_or(&rel);
        if file_name.starts_with('.') {
            continue;
        }
        let dir = parent_dir(&rel);
        if !dir.is_empty()
            && (dir.split('/').any(|seg| seg.starts_with('.')) || path_is_excluded(dir, exclusions))
        {
            continue;
        }
        folder_files
            .entry(dir.to_string())
            .or_default()
            .push(rel.clone());

        let mut cur = dir.to_string();
        while !cur.is_empty() {
            let parent = parent_dir(&cur).to_string();
            folder_children
                .entry(parent.clone())
                .or_default()
                .insert(cur.clone());
            cur = parent;
        }
        folder_files.entry(String::new()).or_default();
    }

    if folder_files.is_empty() {
        return None;
    }

    let root = build_folder_node("", vault_name, &folder_files, &folder_children)?;
    let scope = normalize_path(scope_path);
    if scope.is_empty() {
        Some(root)
    } else {
        find_folder(&root, &scope)
    }
}

fn build_folder_node(
    path: &str,
    vault_name: &str,
    folder_files: &BTreeMap<String, Vec<String>>,
    folder_children: &BTreeMap<String, HashSet<String>>,
) -> Option<FolderNode> {
    let name = if path.is_empty() {
        vault_name.to_string()
    } else {
        path.rsplit('/').next().unwrap_or(path).to_string()
    };
    let note_path = folder_note_path(path, vault_name);
    let mut files = folder_files.get(path).cloned().unwrap_or_default();
    files.sort();
    let mut child_paths: Vec<String> = folder_children
        .get(path)
        .map(|s| s.iter().cloned().collect())
        .unwrap_or_default();
    child_paths.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| a.cmp(b)));
    let mut children = Vec::new();
    for cp in child_paths {
        if let Some(child) = build_folder_node(&cp, vault_name, folder_files, folder_children) {
            children.push(child);
        }
    }
    let total_notes =
        files.len() + children.iter().map(|c| c.total_notes).sum::<usize>();
    if total_notes == 0 {
        return None;
    }
    Some(FolderNode {
        path: path.to_string(),
        name,
        note_path,
        files,
        children,
        expanded: true,
        total_notes,
    })
}

fn find_folder(node: &FolderNode, scope: &str) -> Option<FolderNode> {
    if node.path == scope {
        return Some(node.clone());
    }
    for child in &node.children {
        if let Some(found) = find_folder(child, scope) {
            return Some(found);
        }
    }
    None
}

/// Synchronizes the journal using the SQLite link index (`graph.links`) and
/// open unsaved document buffers (`open_texts`), reading only frontmatter headers
/// of candidate files rather than scanning the entire vault.
pub(crate) fn sync_journal_from_index(
    vault_root: &Path,
    vault_name: &str,
    graph: &GraphData,
    all_rel_paths: &[String],
    open_texts: &HashMap<String, String>,
    old: &Journal,
    settings: &mut FolderHierarchySettings,
    has_saved_settings: &mut bool,
) -> Journal {
    let existing_set: HashSet<&str> = all_rel_paths.iter().map(String::as_str).collect();
    let targets = VaultTargets::from_rel_paths(all_rel_paths.iter().cloned());

    // 1. Collect candidate pages from SQLite (`graph.links`) and open buffers (`open_texts`).
    let mut candidate_pages: HashSet<String> = HashSet::new();
    for row in &graph.links {
        let page = normalize_path(&row.page);
        if open_texts.contains_key(&page) || row.target_path.is_empty() {
            continue;
        }
        let target = normalize_path(&row.target_path);
        let dir = parent_dir(&page);
        let is_note = folder_note_path(dir, vault_name) == page;
        if is_ancestor_note(&page, &target, vault_name, is_note) {
            candidate_pages.insert(page);
        }
    }

    for (page, text) in open_texts {
        let norm_page = normalize_path(page);
        let dir = parent_dir(&norm_page);
        let is_note = folder_note_path(dir, vault_name) == norm_page;
        for parsed in extract_links(text) {
            if let Some(target) = targets.resolve(&norm_page, &parsed.target) {
                if is_ancestor_note(&norm_page, &target, vault_name, is_note) {
                    candidate_pages.insert(norm_page.clone());
                }
            }
        }
    }

    // Also include existing folder notes (`folder/folder.md`) to detect `vc-generated: true`.
    let mut folder_note_paths: HashSet<String> = HashSet::new();
    for rel in all_rel_paths {
        let dir = parent_dir(rel);
        if folder_note_path(dir, vault_name) == *rel {
            folder_note_paths.insert(rel.clone());
        }
    }

    let mut files_to_inspect: HashSet<String> = candidate_pages;
    files_to_inspect.extend(folder_note_paths);

    let mut links: HashMap<String, Vec<String>> = HashMap::new();
    let mut values: HashMap<String, HashMap<String, String>> = HashMap::new();
    let mut manual: HashMap<String, String> = HashMap::new();
    let mut generated: HashSet<String> = HashSet::new();
    let mut sole_links: HashSet<String> = HashSet::new();
    let mut raws: Vec<String> = Vec::new();

    for rel in files_to_inspect {
        let header_owned: Option<String> = if let Some(text) = open_texts.get(&rel) {
            Some(text.clone())
        } else {
            read_frontmatter_header(&vault_root.join(&rel))
        };
        let Some(header) = header_owned else {
            continue;
        };
        let Some(fm) = parse_frontmatter(&header) else {
            continue;
        };

        let dir = parent_dir(&rel);
        let is_note = folder_note_path(dir, vault_name) == rel;
        if is_note && is_vc_generated_props(&fm.properties) {
            generated.insert(rel.clone());
        }

        let mut best: Option<(String, String)> = None;
        for raw in property_link_items(&fm.properties) {
            for parsed in extract_links(&raw) {
                let resolved = targets.resolve(&rel, &parsed.target).or_else(|| {
                    let candidate = normalize_path(&parsed.target);
                    let with_md = if candidate.to_ascii_lowercase().ends_with(".md") {
                        candidate
                    } else {
                        format!("{candidate}.md")
                    };
                    existing_set.contains(with_md.as_str()).then_some(with_md)
                });
                let Some(target) = resolved else {
                    continue;
                };
                if !is_ancestor_note(&rel, &target, vault_name, is_note) {
                    continue;
                }
                let replace = match &best {
                    None => true,
                    Some((best_target, _)) => {
                        parent_dir(&target).len() > parent_dir(best_target).len()
                    }
                };
                if replace {
                    best = Some((target, raw.clone()));
                }
            }
        }

        if let Some((best_target, best_raw)) = best {
            links.insert(rel.clone(), vec![best_target.clone()]);
            values
                .entry(rel.clone())
                .or_default()
                .insert(best_target.clone(), best_raw.clone());
            raws.push(best_raw);

            if fm.properties.iter().all(|p| is_link_property_key(&p.key)) {
                sole_links.insert(rel.clone());
            }

            let usual = if is_note {
                if dir.is_empty() {
                    None
                } else {
                    Some(folder_note_path(parent_dir(dir), vault_name))
                }
            } else {
                Some(folder_note_path(dir, vault_name))
            };
            if usual.as_deref() != Some(best_target.as_str()) {
                manual.insert(rel.clone(), best_target);
            }
        }
    }

    let mut generated_notes: Vec<String> = generated
        .into_iter()
        .filter(|p| existing_set.contains(p.as_str()))
        .collect();
    generated_notes.sort();

    let mut created_frontmatter: HashSet<String> = old
        .created_frontmatter
        .iter()
        .filter(|p| links.contains_key(*p))
        .cloned()
        .collect();
    created_frontmatter.extend(sole_links.iter().cloned());

    let mut created_links_property: HashSet<String> = old
        .created_links_property
        .iter()
        .filter(|p| links.contains_key(*p))
        .cloned()
        .collect();
    created_links_property.extend(sole_links);

    if !*has_saved_settings && !raws.is_empty() {
        let wiki = raws.iter().filter(|r| r.starts_with("[[")).count();
        let encoded = raws
            .iter()
            .filter(|r| has_percent_encoding(r))
            .count();
        let plain = raws.len().saturating_sub(wiki + encoded);
        settings.link_format = if wiki >= encoded && wiki >= plain {
            LinkFormat::Wikilink
        } else if encoded >= plain {
            LinkFormat::MarkdownEncoded
        } else {
            LinkFormat::MarkdownPlain
        };
        *has_saved_settings = true;
    }

    Journal {
        version: 1,
        links,
        generated_notes,
        created_frontmatter: created_frontmatter.into_iter().collect(),
        created_links_property: created_links_property.into_iter().collect(),
        values,
        manual,
    }
}

fn has_percent_encoding(raw: &str) -> bool {
    let bytes = raw.as_bytes();
    bytes.windows(3).any(|w| {
        w[0] == b'%' && w[1].is_ascii_hexdigit() && w[2].is_ascii_hexdigit()
    })
}

/// Checks via SQLite `wiki_links` + dirty open buffers whether any note other than
/// `target_rel` (and excluding notes already trashed/unlinked) references `target_rel`.
pub(crate) fn has_incoming_links(
    target_rel: &str,
    vault_root: &Path,
    wiki_index: Option<&WikiIndex>,
    graph: &GraphData,
    open_texts: &HashMap<String, String>,
    rewritten_texts: &HashMap<String, String>,
    gone: &HashSet<String>,
) -> bool {
    let targets = VaultTargets::from_rel_paths(
        graph.documents.iter().map(|s| normalize_path(s)),
    );

    // 1. Check rewritten/open buffers first.
    for (src, text) in rewritten_texts.iter().chain(open_texts.iter()) {
        let norm_src = normalize_path(src);
        if norm_src == target_rel || gone.contains(&norm_src) {
            continue;
        }
        if extract_links(text)
            .into_iter()
            .any(|p| targets.resolve(&norm_src, &p.target).as_deref() == Some(target_rel))
        {
            return true;
        }
    }

    // 2. Query SQLite backlinks index for all remaining files (zero disk reads).
    if let Some(index) = wiki_index {
        let abs_target = vault_root.join(target_rel);
        for row in index.all_backlinks(&abs_target) {
            let norm_src = normalize_path(&row.source_path);
            if norm_src == target_rel
                || gone.contains(&norm_src)
                || open_texts.contains_key(&norm_src)
                || rewritten_texts.contains_key(&norm_src)
            {
                continue;
            }
            return true;
        }
        return false;
    }

    // 3. Fallback when WikiIndex is not provided (e.g. pure unit tests using GraphData).
    for row in &graph.links {
        let norm_src = normalize_path(&row.page);
        if norm_src == target_rel
            || gone.contains(&norm_src)
            || open_texts.contains_key(&norm_src)
            || rewritten_texts.contains_key(&norm_src)
        {
            continue;
        }
        if normalize_path(&row.target_path) == target_rel {
            return true;
        }
    }
    false
}
