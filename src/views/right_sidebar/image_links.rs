//! Extracts and resolves local image references from the active note for the right sidebar.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::document_buffer::DocumentBuffer;
use crate::images::{resolve_attachment, IMAGE_EXTENSIONS};
use crate::markdown::percent_decode;
use crate::views::app_view::lexical_normalize;

use super::links::LinkEntry;

fn has_image_extension(target: &str) -> bool {
    let name = target.rsplit(['/', '\\']).next().unwrap_or(target);
    let Some((_, ext)) = name.rsplit_once('.') else {
        return false;
    };
    IMAGE_EXTENSIONS.iter().any(|k| k.eq_ignore_ascii_case(ext)) || ext.eq_ignore_ascii_case("svg")
}

fn has_image_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| {
            IMAGE_EXTENSIONS.iter().any(|known| known.eq_ignore_ascii_case(e))
                || e.eq_ignore_ascii_case("svg")
        })
}

fn is_remote_or_fragment(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    lower.starts_with("https://")
        || lower.starts_with("http://")
        || lower.starts_with("mailto:")
        || lower.starts_with("data:")
        || lower.contains("://")
        || lower.starts_with('#')
}

fn strip_markdown_url_title(raw: &str) -> &str {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix('<') {
        if let Some(end_angle) = rest.find('>') {
            return rest[..end_angle].trim();
        }
        return rest.trim();
    }
    if let Some(quote) = trimmed.chars().last().filter(|&c| c == '"' || c == '\'') {
        for (idx, ch) in trimmed.char_indices() {
            if ch == quote
                && idx > 0
                && idx < trimmed.len() - quote.len_utf8()
                && trimmed[..idx].chars().last().is_some_and(char::is_whitespace)
            {
                return trimmed[..idx].trim_end();
            }
        }
    }
    trimmed
}

fn clean_image_target(raw: &str, markdown: bool) -> Option<String> {
    let cleaned = if markdown {
        strip_markdown_url_title(raw)
            .trim_matches('"')
            .trim_matches('\'')
            .trim()
    } else {
        raw.split('|').next().unwrap_or("").trim()
    };
    if cleaned.is_empty() || is_remote_or_fragment(cleaned) {
        return None;
    }
    let path_part = cleaned.split('#').next().unwrap_or("").trim();
    let decoded = percent_decode(path_part);
    (!decoded.is_empty()).then_some(decoded)
}

fn extract_image_targets_from_line(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let bytes = line.as_bytes();
    let mut i = 0usize;
    let mut inline_code = false;

    while i < bytes.len() {
        let b = bytes[i];
        if b == b'\\' && i + 1 < bytes.len() {
            i += 2;
            continue;
        }
        if b == b'`' {
            inline_code = !inline_code;
            i += 1;
            continue;
        }
        if inline_code {
            i += 1;
            continue;
        }

        // `![[...]]` or `[[...]]`
        let is_wiki_embed =
            b == b'!' && i + 2 < bytes.len() && bytes[i + 1] == b'[' && bytes[i + 2] == b'[';
        let is_wiki_link =
            !is_wiki_embed && b == b'[' && i + 1 < bytes.len() && bytes[i + 1] == b'[';
        if is_wiki_embed || is_wiki_link {
            let start = i + if is_wiki_embed { 3 } else { 2 };
            if let Some(rel) = line[start..].find("]]") {
                if let Some(target) = clean_image_target(&line[start..start + rel], false) {
                    if is_wiki_embed || has_image_extension(&target) {
                        out.push(target);
                    }
                }
                i = start + rel + 2;
                continue;
            }
        }

        // `![alt](url)` or `[alt](url)`
        let is_md_embed = b == b'!' && i + 1 < bytes.len() && bytes[i + 1] == b'[';
        let is_md_link = !is_md_embed && b == b'[' && (i == 0 || bytes[i - 1] != b'!');
        if is_md_embed || is_md_link {
            let mut close = i + if is_md_embed { 2 } else { 1 };
            while close < bytes.len() {
                if bytes[close] == b'\\' {
                    close = (close + 2).min(bytes.len());
                    continue;
                }
                if bytes[close] == b']' || bytes[close] == b'[' {
                    break;
                }
                close += 1;
            }
            if close + 1 < bytes.len() && bytes[close] == b']' && bytes[close + 1] == b'(' {
                let mut depth = 1usize;
                let mut end = close + 2;
                while end < bytes.len() {
                    if bytes[end] == b'\\' {
                        end = (end + 2).min(bytes.len());
                        continue;
                    }
                    if bytes[end] == b'(' {
                        depth += 1;
                    } else if bytes[end] == b')' {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    end += 1;
                }
                if end < bytes.len() && depth == 0 {
                    if let Some(target) = clean_image_target(&line[close + 2..end], true) {
                        if is_md_embed || has_image_extension(&target) {
                            out.push(target);
                        }
                    }
                    i = end + 1;
                    continue;
                }
            }
        }

        i += 1;
    }

    out
}

fn resolve_image_target(
    root: Option<&Path>,
    note_path: &Path,
    attachments_folder: &str,
    target: &str,
) -> Option<PathBuf> {
    if let Some(parent) = note_path.parent() {
        let relative_to_note = lexical_normalize(&parent.join(target));
        let inside_vault = root.is_none_or(|r| relative_to_note.starts_with(lexical_normalize(r)));
        if inside_vault && relative_to_note.is_file() {
            return Some(relative_to_note);
        }
    }
    if let Some(r) = root {
        let norm_root = lexical_normalize(r);
        let relative_to_root = lexical_normalize(&norm_root.join(target));
        if relative_to_root.starts_with(&norm_root) && relative_to_root.is_file() {
            return Some(relative_to_root);
        }
    }
    resolve_attachment(root, note_path, attachments_folder, target)
        .map(|p| lexical_normalize(&p))
        .filter(|p| p.is_file())
}

pub(crate) fn collect_image_link_entries(
    doc: &DocumentBuffer,
    root: Option<&Path>,
    attachments_folder: &str,
) -> Vec<LinkEntry> {
    let mut entries: Vec<LinkEntry> = Vec::new();
    let mut seen: HashMap<(bool, String), usize> = HashMap::new();
    let mut in_fence = false;
    let norm_root = root.map(lexical_normalize);

    for line_no in 0..doc.line_index.lines() {
        let text = doc.line_text(line_no);
        let trimmed = text.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }

        for target in extract_image_targets_from_line(&text) {
            let resolved = resolve_image_target(root, &doc.path, attachments_folder, &target);
            let is_known_image = has_image_extension(&target)
                || resolved.as_deref().is_some_and(has_image_path);
            if !is_known_image {
                continue;
            }

            let exists = resolved.is_some();
            let (rel_path, path) = match resolved {
                Some(abs) => {
                    let rel = norm_root
                        .as_deref()
                        .and_then(|r| abs.strip_prefix(r).ok())
                        .map(|p| p.to_string_lossy().replace('\\', "/"))
                        .unwrap_or_else(|| abs.to_string_lossy().replace('\\', "/"));
                    (rel, abs)
                }
                None => {
                    let cleaned = target.replace('\\', "/");
                    let rel = cleaned.trim_start_matches("./").to_string();
                    let p = root.map(|r| r.join(&rel)).unwrap_or_else(|| PathBuf::from(&rel));
                    (rel, p)
                }
            };

            let key = (exists, rel_path.to_lowercase());
            if let Some(&idx) = seen.get(&key) {
                entries[idx].count += 1;
                continue;
            }

            let title = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| rel_path.clone());
            seen.insert(key, entries.len());
            entries.push(LinkEntry {
                title,
                rel_path,
                path,
                anchor: None,
                line: Some(line_no),
                exists,
                count: 1,
            });
        }
    }

    entries
}
