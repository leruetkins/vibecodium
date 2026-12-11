//! Vault-wide tag collection for the Properties `tags` autocomplete dropdown.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::BufRead;
use std::path::{Path, PathBuf};

use crate::document_buffer::{DocumentBuffer, DocumentId};
use crate::markdown::{
    parse_frontmatter, parse_frontmatter_from_doc, CodeScanner, PropertyType, PropertyValue,
};
use crate::state::FileNode;

fn insert_tag(out: &mut BTreeMap<String, String>, raw: &str) {
    let cleaned = raw.trim().trim_start_matches('#').trim();
    if cleaned.is_empty() || cleaned.chars().all(|c| c.is_ascii_digit()) {
        return;
    }
    let key = cleaned.to_lowercase();
    out.entry(key).or_insert_with(|| cleaned.to_string());
}

fn scan_inline_tags_in_line(line: &str, out: &mut BTreeMap<String, String>) {
    let mut in_code = false;
    let mut chars = line.char_indices().peekable();
    let mut prev_ok = true;

    while let Some((idx, ch)) = chars.next() {
        if ch == '`' {
            in_code = !in_code;
            prev_ok = false;
            continue;
        }
        if in_code {
            continue;
        }
        if ch == '\\' {
            let _ = chars.next();
            prev_ok = false;
            continue;
        }
        if ch == '#' && prev_ok {
            let rest = &line[idx + 1..];
            let mut end = 0usize;
            for (rel_idx, c) in rest.char_indices() {
                if c.is_alphanumeric() || c == '_' || c == '-' || c == '/' {
                    end = rel_idx + c.len_utf8();
                } else {
                    break;
                }
            }
            if end > 0 {
                let candidate = &rest[..end];
                insert_tag(out, candidate);
                while let Some(&(next_idx, _)) = chars.peek() {
                    if next_idx < idx + 1 + end {
                        chars.next();
                    } else {
                        break;
                    }
                }
                prev_ok = false;
                continue;
            }
        }
        prev_ok = !ch.is_alphanumeric() && ch != '#' && ch != '/' && ch != '\\';
    }
}

pub(crate) fn collect_tags_from_text(text: &str, out: &mut BTreeMap<String, String>) {
    let fm_end_line = if let Some(block) = parse_frontmatter(text) {
        for prop in &block.properties {
            if prop.prop_type == PropertyType::Tags {
                match &prop.value {
                    PropertyValue::List(items) => {
                        for item in items {
                            insert_tag(out, item);
                        }
                    }
                    PropertyValue::Text(s) => insert_tag(out, s),
                    _ => {}
                }
            }
        }
        Some(block.end_line)
    } else {
        None
    };

    let mut scanner = CodeScanner::new();
    for (line_idx, raw_line) in text.lines().enumerate() {
        if fm_end_line.is_some_and(|end| line_idx <= end) {
            continue;
        }
        let code_state = scanner.step(raw_line);
        if code_state.is_some() {
            continue;
        }
        scan_inline_tags_in_line(raw_line, out);
    }
}

/// Extracts unique cleaned tags (frontmatter + inline) from markdown note text.
pub(crate) fn extract_note_tags(text: &str) -> Vec<String> {
    let mut map = BTreeMap::new();
    collect_tags_from_text(text, &mut map);
    map.into_values().collect()
}

fn collect_tags_from_doc(doc: &DocumentBuffer, out: &mut BTreeMap<String, String>) {
    if let Some(block) = crate::markdown::parse_frontmatter_from_doc(doc) {
        for prop in &block.properties {
            if prop.prop_type == PropertyType::Tags {
                match &prop.value {
                    PropertyValue::List(items) => {
                        for item in items {
                            insert_tag(out, item);
                        }
                    }
                    PropertyValue::Text(s) => insert_tag(out, s),
                    _ => {}
                }
            }
        }
    }
    let total = doc.line_index.lines();
    let fm_end = crate::markdown::frontmatter_end_line_from_doc(doc);
    let mut scanner = CodeScanner::new();
    for line_idx in 0..total {
        if fm_end.is_some_and(|end| line_idx <= end) {
            continue;
        }
        let line = doc.line_text(line_idx);
        if scanner.step(&line).is_some() {
            continue;
        }
        scan_inline_tags_in_line(&line, out);
    }
}

fn walk_note_paths(nodes: &[FileNode], out: &mut Vec<PathBuf>) {
    for node in nodes {
        match node {
            FileNode::Folder { children, .. } => walk_note_paths(children, out),
            FileNode::File { path, .. } => {
                if path
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("md") || e.eq_ignore_ascii_case("markdown"))
                {
                    out.push(path.clone());
                }
            }
        }
    }
}

pub(crate) fn collect_vault_tags(
    file_tree: &[FileNode],
    documents: &HashMap<DocumentId, DocumentBuffer>,
) -> Vec<String> {
    let mut tags: BTreeMap<String, String> = BTreeMap::new();
    let mut open_by_path: HashMap<&Path, &DocumentBuffer> = HashMap::new();
    for doc in documents.values() {
        open_by_path.insert(doc.path.as_path(), doc);
        collect_tags_from_doc(doc, &mut tags);
    }

    let mut paths = Vec::new();
    walk_note_paths(file_tree, &mut paths);
    for path in paths {
        if open_by_path.contains_key(path.as_path()) {
            continue;
        }
        if let Ok(text) = std::fs::read_to_string(&path) {
            collect_tags_from_text(&text, &mut tags);
        }
    }

    tags.into_values().collect()
}

fn parse_obsidian_property_type(raw: &str) -> Option<PropertyType> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "text" => Some(PropertyType::Text),
        "multitext" | "list" => Some(PropertyType::Multitext),
        "tags" => Some(PropertyType::Tags),
        "aliases" => Some(PropertyType::Aliases),
        "number" => Some(PropertyType::Number),
        "checkbox" => Some(PropertyType::Checkbox),
        "date" => Some(PropertyType::Date),
        "datetime" => Some(PropertyType::Datetime),
        _ => None,
    }
}

fn read_obsidian_types_json(
    workspace_root: Option<&Path>,
    out: &mut BTreeMap<String, (String, PropertyType)>,
) {
    let Some(root) = workspace_root else {
        return;
    };
    let path = root.join(".obsidian").join("types.json");
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return;
    };
    let Ok(json) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return;
    };
    let Some(types_obj) = json.get("types").and_then(|v| v.as_object()) else {
        return;
    };
    for (key, val) in types_obj {
        let trimmed = key.trim();
        let Some(type_str) = val.as_str() else {
            continue;
        };
        if trimmed.is_empty() {
            continue;
        }
        if let Some(kind) = parse_obsidian_property_type(type_str) {
            out.insert(trimmed.to_lowercase(), (trimmed.to_string(), kind));
        }
    }
}

fn record_property(
    out: &mut BTreeMap<String, (String, PropertyType)>,
    locked_types: &HashSet<String>,
    key: &str,
    prop_type: PropertyType,
) {
    let trimmed = key.trim();
    if trimmed.is_empty() {
        return;
    }
    let lower = trimmed.to_lowercase();
    let effective_type = if prop_type == PropertyType::Text
        && matches!(lower.as_str(), "ссылки" | "ссылка" | "links" | "link")
    {
        PropertyType::Multitext
    } else {
        prop_type
    };
    out.entry(lower.clone())
        .and_modify(|(_, existing)| {
            if !locked_types.contains(&lower)
                && *existing == PropertyType::Text
                && effective_type != PropertyType::Text
            {
                *existing = effective_type;
            }
        })
        .or_insert_with(|| (trimmed.to_string(), effective_type));
}

fn read_frontmatter_head_text(path: &Path) -> Option<String> {
    let file = std::fs::File::open(path).ok()?;
    let reader = std::io::BufReader::new(file);
    let mut lines = reader.lines();
    let first = lines.next()?.ok()?;
    if first.trim() != "---" {
        return None;
    }
    let mut head = String::from("---\n");
    for line in lines.take(256) {
        let Ok(line) = line else {
            break;
        };
        let trimmed = line.trim();
        head.push_str(&line);
        head.push('\n');
        if trimmed == "---" || trimmed == "..." {
            return Some(head);
        }
    }
    None
}

/// Collects known Obsidian properties (`aliases`, `cssclasses`, `tags`),
/// `.obsidian/types.json` entries, and frontmatter keys across vault notes,
/// excluding keys already present on the active document.
pub(crate) fn collect_vault_properties(
    file_tree: &[FileNode],
    documents: &HashMap<DocumentId, DocumentBuffer>,
    workspace_root: Option<&Path>,
    exclude_keys: &HashSet<String>,
) -> Vec<(String, PropertyType)> {
    let mut map: BTreeMap<String, (String, PropertyType)> = BTreeMap::new();
    for (key, kind) in [
        ("aliases", PropertyType::Aliases),
        ("cssclasses", PropertyType::Multitext),
        ("tags", PropertyType::Tags),
    ] {
        map.insert(key.to_string(), (key.to_string(), kind));
    }

    read_obsidian_types_json(workspace_root, &mut map);
    let locked_types: HashSet<String> = map.keys().cloned().collect();

    let mut open_by_path: HashMap<&Path, &DocumentBuffer> = HashMap::new();
    for doc in documents.values() {
        open_by_path.insert(doc.path.as_path(), doc);
        if let Some(block) = parse_frontmatter_from_doc(doc) {
            for prop in &block.properties {
                record_property(&mut map, &locked_types, &prop.key, prop.prop_type);
            }
        }
    }

    let mut paths = Vec::new();
    walk_note_paths(file_tree, &mut paths);
    for path in paths {
        if open_by_path.contains_key(path.as_path()) {
            continue;
        }
        if let Some(head) = read_frontmatter_head_text(&path) {
            if let Some(block) = parse_frontmatter(&head) {
                for prop in &block.properties {
                    record_property(&mut map, &locked_types, &prop.key, prop.prop_type);
                }
            }
        }
    }

    map.into_iter()
        .filter(|(lower, _)| !exclude_keys.contains(lower))
        .map(|(_, pair)| pair)
        .collect()
}
