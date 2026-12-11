//! Rewrites wiki and markdown links in referencing notes when a note is renamed.

use super::index::VaultTargets;
use super::parser::{extract_links, relative_key, short_key, LinkKind};

fn trim_span(text: &str, mut start: usize, mut end: usize) -> Option<(usize, usize)> {
    while start < end {
        let ch = text[start..end].chars().next()?;
        if ch.is_whitespace() {
            start += ch.len_utf8();
        } else {
            break;
        }
    }
    while end > start {
        let ch = text[start..end].chars().next_back()?;
        if ch.is_whitespace() {
            end -= ch.len_utf8();
        } else {
            break;
        }
    }
    (start < end).then_some((start, end))
}

fn wiki_target_span(text: &str, byte_offset: usize) -> Option<(usize, usize)> {
    let tail = text.get(byte_offset..)?;
    let close_rel = tail.find("]]")?;
    let inner = &tail[..close_rel];
    let target_end = inner.find('|').unwrap_or(inner.len());
    let path_end = inner[..target_end].find('#').unwrap_or(target_end);
    trim_span(text, byte_offset, byte_offset + path_end)
}

fn strip_trailing_title_len(trimmed: &str) -> usize {
    let Some(quote) = trimmed.chars().last().filter(|&c| c == '"' || c == '\'') else {
        return trimmed.len();
    };
    for (idx, ch) in trimmed.char_indices() {
        if ch == quote && idx > 0 && idx < trimmed.len() - quote.len_utf8() {
            if trimmed[..idx].chars().last().is_some_and(char::is_whitespace) {
                return trimmed[..idx].trim_end().len();
            }
        }
    }
    trimmed.len()
}

fn markdown_target_span(text: &str, byte_offset: usize) -> Option<(usize, usize)> {
    let tail = text.get(byte_offset..)?;
    let bytes = tail.as_bytes();
    let mut depth = 1usize;
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'\\' {
            i = (i + 2).min(bytes.len());
            continue;
        }
        if bytes[i] == b'(' {
            depth += 1;
        } else if bytes[i] == b')' {
            depth -= 1;
            if depth == 0 {
                break;
            }
        }
        i += 1;
    }
    if depth != 0 {
        return None;
    }

    let raw_region = &tail[..i];
    let lead = raw_region.len() - raw_region.trim_start().len();
    let after_lead = &raw_region[lead..];
    if let Some(rest) = after_lead.strip_prefix('<') {
        let gt_rel = rest.find('>')?;
        let inner = &rest[..gt_rel];
        let path_len = inner.find('#').unwrap_or(inner.len());
        let start = byte_offset + lead + 1;
        return trim_span(text, start, start + path_len);
    }

    let trimmed = after_lead.trim_end();
    let no_title_len = strip_trailing_title_len(trimmed);
    let url_slice = &trimmed[..no_title_len];
    let path_len = url_slice.find('#').unwrap_or(url_slice.len());
    let mut start = byte_offset + lead;
    let mut end = start + path_len;
    if text[start..end].starts_with('"') || text[start..end].starts_with('\'') {
        start += 1;
    }
    if end > start && (text[start..end].ends_with('"') || text[start..end].ends_with('\'')) {
        end -= 1;
    }
    trim_span(text, start, end)
}

fn strip_note_ext(path: &str) -> &str {
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".markdown") {
        &path[..path.len() - ".markdown".len()]
    } else if lower.ends_with(".md") {
        &path[..path.len() - ".md".len()]
    } else if lower.ends_with(".txt") {
        &path[..path.len() - ".txt".len()]
    } else {
        path
    }
}

fn note_stem_from_name(name: &str) -> &str {
    strip_note_ext(name)
}

fn has_note_extension(tail: &str) -> bool {
    let lower = tail.to_ascii_lowercase();
    lower.ends_with(".md") || lower.ends_with(".markdown") || lower.ends_with(".txt")
}

fn rel_parent(rel: &str) -> &str {
    rel.rsplit_once('/').map(|(p, _)| p).unwrap_or("")
}

pub(crate) fn relative_link_between(from_rel: &str, to_rel: &str, keep_ext: bool) -> String {
    let from_parts: Vec<&str> = rel_parent(from_rel)
        .split('/')
        .filter(|s| !s.is_empty())
        .collect();
    let to_parent_parts: Vec<&str> = rel_parent(to_rel)
        .split('/')
        .filter(|s| !s.is_empty())
        .collect();
    let mut common = 0usize;
    while common < from_parts.len()
        && common < to_parent_parts.len()
        && from_parts[common] == to_parent_parts[common]
    {
        common += 1;
    }
    let mut segments: Vec<&str> = Vec::new();
    for _ in common..from_parts.len() {
        segments.push("..");
    }
    segments.extend_from_slice(&to_parent_parts[common..]);
    let to_leaf = to_rel.rsplit('/').next().unwrap_or(to_rel);
    segments.push(if keep_ext {
        to_leaf
    } else {
        note_stem_from_name(to_leaf)
    });
    segments.join("/")
}

fn rewrite_target_path(
    raw_target: &str,
    kind: LinkKind,
    pre_source_rel: &str,
    post_source_rel: &str,
    old_rel: &str,
    new_rel: &str,
    post_targets: &VaultTargets,
) -> String {
    let new_file_name = new_rel.rsplit('/').next().unwrap_or(new_rel);
    let new_stem = note_stem_from_name(new_file_name);
    let old_file_name = old_rel.rsplit('/').next().unwrap_or(old_rel);
    let old_parent = rel_parent(old_rel);
    let new_parent = rel_parent(new_rel);

    let uses_backslash = raw_target.contains('\\') && !raw_target.contains('/');
    let norm_raw = raw_target.replace('\\', "/");
    let keep_ext = has_note_extension(&norm_raw);
    let encode_spaces = raw_target.contains("%20");

    let out = if old_parent == new_parent {
        let split_pos = raw_target.rfind(['/', '\\']).map(|idx| idx + 1).unwrap_or(0);
        let prefix = &raw_target[..split_pos];
        let base_new = if keep_ext { new_file_name } else { new_stem };
        let final_tail = if encode_spaces {
            base_new.replace(' ', "%20")
        } else {
            base_new.to_string()
        };
        return format!("{prefix}{final_tail}");
    } else {
        let had_dot_slash = norm_raw.starts_with("./");
        let had_dot_dot = norm_raw.starts_with("../");
        let had_explicit_folder = norm_raw.contains('/');
        let pre_source_parent = rel_parent(pre_source_rel);

        if had_dot_slash || had_dot_dot {
            let rel = relative_link_between(post_source_rel, new_rel, keep_ext);
            if had_dot_slash && !rel.starts_with("../") && !rel.starts_with("./") {
                format!("./{rel}")
            } else {
                rel
            }
        } else if had_explicit_folder {
            let decoded = norm_raw.replace("%20", " ");
            let is_source_relative = !pre_source_parent.is_empty()
                && relative_key(&format!("{pre_source_parent}/{decoded}")) == relative_key(old_rel)
                && relative_key(&decoded) != relative_key(old_rel);
            if is_source_relative {
                relative_link_between(post_source_rel, new_rel, keep_ext)
            } else if keep_ext {
                new_rel.to_string()
            } else {
                strip_note_ext(new_rel).to_string()
            }
        } else if kind == LinkKind::Markdown
            && pre_source_parent == old_parent
            && rel_parent(post_source_rel) != new_parent
        {
            relative_link_between(post_source_rel, new_rel, keep_ext)
        } else if old_file_name != new_file_name {
            if keep_ext {
                new_file_name.to_string()
            } else {
                new_stem.to_string()
            }
        } else {
            let decoded = norm_raw.replace("%20", " ");
            let still_resolves = post_targets
                .resolve(post_source_rel, &decoded)
                .is_some_and(|resolved| resolved == new_rel);
            if still_resolves {
                return raw_target.to_string();
            } else if keep_ext {
                new_rel.to_string()
            } else {
                strip_note_ext(new_rel).to_string()
            }
        }
    };

    let encoded = if encode_spaces {
        out.replace(' ', "%20")
    } else {
        out
    };
    if uses_backslash {
        encoded.replace('/', "\\")
    } else {
        encoded
    }
}

/// Collects non-overlapping `(start_byte, end_byte, replacement)` edits for every
/// link inside `text` that points to `old_rel`.
#[cfg(test)]
pub(crate) fn collect_link_rewrite_edits(
    text: &str,
    source_rel: &str,
    old_rel: &str,
    new_rel: &str,
    targets: &VaultTargets,
) -> Vec<(usize, usize, String)> {
    let moved = vec![(old_rel.to_string(), new_rel.to_string())];
    let post_targets = targets.with_moved(&moved);
    collect_multi_link_rewrite_edits(text, source_rel, source_rel, &moved, targets, &post_targets)
}

/// Collects non-overlapping `(start_byte, end_byte, replacement)` edits for every
/// link inside `text` that points to any moved file in `moved_pairs`.
pub(crate) fn collect_multi_link_rewrite_edits(
    text: &str,
    pre_source_rel: &str,
    post_source_rel: &str,
    moved_pairs: &[(String, String)],
    pre_targets: &VaultTargets,
    post_targets: &VaultTargets,
) -> Vec<(usize, usize, String)> {
    let mut edits = Vec::new();
    if moved_pairs.is_empty() {
        return edits;
    }

    for parsed in extract_links(text) {
        let resolved_opt = pre_targets.resolve(pre_source_rel, &parsed.target);
        let matched = moved_pairs.iter().find(|(old_rel, _)| match &resolved_opt {
            Some(resolved) => resolved == old_rel,
            None => {
                let k = relative_key(&parsed.target);
                k == relative_key(old_rel)
                    || (!parsed.target.contains(['/', '\\']) && k == short_key(old_rel))
            }
        });
        let Some((old_rel, new_rel)) = matched else {
            continue;
        };

        let span = match parsed.kind {
            LinkKind::Wiki => wiki_target_span(text, parsed.byte_offset),
            LinkKind::Markdown => markdown_target_span(text, parsed.byte_offset),
        };
        let Some((start, end)) = span else {
            continue;
        };
        let replacement = rewrite_target_path(
            &text[start..end],
            parsed.kind,
            pre_source_rel,
            post_source_rel,
            old_rel,
            new_rel,
            post_targets,
        );
        if replacement != text[start..end] {
            edits.push((start, end, replacement));
        }
    }

    edits
}

/// Applies sorted non-overlapping byte edits to `text`.
pub(crate) fn apply_link_rewrite_edits(text: &str, edits: &[(usize, usize, String)]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0usize;
    for (start, end, replacement) in edits {
        if *start < cursor || *end > text.len() || *start > *end {
            continue;
        }
        out.push_str(&text[cursor..*start]);
        out.push_str(replacement);
        cursor = *end;
    }
    out.push_str(&text[cursor..]);
    out
}
