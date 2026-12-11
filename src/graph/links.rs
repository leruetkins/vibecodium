//! Pure helpers for writing graph-created note links into YAML frontmatter properties.

use crate::markdown::{
    build_frontmatter_edit_for_text, parse_frontmatter, NoteProperty, PropertyType, PropertyValue,
};
use crate::search::wiki::{
    extract_links, relative_link_between, LinkKind as IndexLinkKind, VaultTargets,
};
#[cfg(test)]
use crate::search::wiki::apply_link_rewrite_edits;
use crate::views::app_view::link_picker::{format_link_target, LinkKind};
use crate::views::properties_panel::apply_add_list_item;

const LINK_PROPERTY_KEYS: [&str; 4] = ["ссылки", "ссылка", "links", "link"];

pub(crate) fn default_link_property_key(lang: &str) -> &'static str {
    if lang.eq_ignore_ascii_case("ru") {
        "Ссылки"
    } else {
        "links"
    }
}

fn is_link_property_key(key: &str) -> bool {
    let lower = key.trim().to_lowercase();
    LINK_PROPERTY_KEYS.contains(&lower.as_str())
}

pub(crate) fn find_or_create_link_property(
    props: &mut Vec<NoteProperty>,
    default_key: &str,
) -> usize {
    if let Some(idx) = props.iter().position(|p| is_link_property_key(&p.key)) {
        return idx;
    }
    props.push(NoteProperty {
        key: default_key.to_string(),
        prop_type: PropertyType::Multitext,
        value: PropertyValue::List(Vec::new()),
    });
    props.len() - 1
}

/// Checks if `items` already contains any wiki or markdown link resolving to
/// `target_rel` (or matching `target_rel` when `targets` is unavailable).
pub(crate) fn has_link_to_target(
    items: &[String],
    source_rel: &str,
    target_rel: &str,
    targets: Option<&VaultTargets>,
) -> bool {
    let target_no_ext = format_link_target(LinkKind::Wiki, target_rel, false);
    for item in items {
        for parsed in extract_links(item) {
            if let Some(t) = targets {
                if t.resolve(source_rel, &parsed.target)
                    .is_some_and(|resolved| resolved == target_rel)
                {
                    return true;
                }
            } else {
                let normalized = parsed.target.replace('\\', "/");
                if normalized == target_rel || normalized == target_no_ext {
                    return true;
                }
            }
        }
    }
    false
}

/// Formats a link item for a property list: preserves Markdown style if the
/// existing property already uses Markdown links (`[label](path)`), otherwise
/// writes an Obsidian-compatible `[[...]]` wikilink.
pub(crate) fn format_graph_property_link(
    source_rel: &str,
    target_rel: &str,
    existing_items: &[String],
) -> String {
    let has_markdown_only = !existing_items.is_empty()
        && existing_items
            .iter()
            .all(|s| !s.trim().starts_with("[["))
        && existing_items.iter().any(|s| s.contains("]("));

    if has_markdown_only {
        let rel = if source_rel.is_empty() {
            target_rel.to_string()
        } else {
            relative_link_between(source_rel, target_rel, true)
        };
        let label = crate::markdown::short_note_name(target_rel);
        format!("[{label}]({rel})")
    } else {
        let target = format_link_target(LinkKind::Wiki, target_rel, false);
        format!("[[{target}]]")
    }
}

/// Mutates `props` to include a link from `source_rel` to `target_rel` inside
/// the note's link-list property. Returns `false` if the link is already present.
pub(crate) fn add_link_to_properties(
    props: &mut Vec<NoteProperty>,
    default_key: &str,
    source_rel: &str,
    target_rel: &str,
    targets: Option<&VaultTargets>,
) -> bool {
    let idx = find_or_create_link_property(props, default_key);
    let existing_items: Vec<String> = match &props[idx].value {
        PropertyValue::List(items) => items.clone(),
        PropertyValue::Text(t) if !t.trim().is_empty() => vec![t.clone()],
        _ => Vec::new(),
    };
    if has_link_to_target(&existing_items, source_rel, target_rel, targets) {
        return false;
    }
    let formatted = format_graph_property_link(source_rel, target_rel, &existing_items);
    apply_add_list_item(&mut props[idx], &formatted)
}

/// Pure helper that adds a property link to raw markdown `text` (used for
/// closed files on disk and unit tests).
pub(crate) fn add_link_to_markdown_text(
    text: &str,
    default_key: &str,
    source_rel: &str,
    target_rel: &str,
    targets: Option<&VaultTargets>,
) -> Option<String> {
    let mut props = parse_frontmatter(text)
        .map(|b| b.properties)
        .unwrap_or_default();
    if !add_link_to_properties(&mut props, default_key, source_rel, target_rel, targets) {
        return None;
    }
    let (range, replacement) = build_frontmatter_edit_for_text(text, &props);
    let mut updated = String::with_capacity(text.len() + replacement.len());
    updated.push_str(&text[..range.start]);
    updated.push_str(&replacement);
    updated.push_str(&text[range.end..]);
    Some(updated)
}

/// Byte span of the whole link construct (brackets included) around `parsed`.
fn link_construct_span(
    text: &str,
    kind: IndexLinkKind,
    byte_offset: usize,
) -> Option<(usize, usize)> {
    match kind {
        IndexLinkKind::Wiki => {
            let start = byte_offset.checked_sub(2)?;
            if text.get(start..byte_offset)? != "[[" {
                return None;
            }
            let close_rel = text.get(byte_offset..)?.find("]]")?;
            Some((start, byte_offset + close_rel + 2))
        }
        IndexLinkKind::Markdown => {
            let close_bracket = byte_offset.checked_sub(2)?;
            if text.get(close_bracket..byte_offset)? != "](" {
                return None;
            }
            let start = text.get(..close_bracket)?.rfind('[')?;
            let tail = text.get(byte_offset..)?.as_bytes();
            let mut depth = 1usize;
            let mut i = 0usize;
            while i < tail.len() {
                if tail[i] == b'\\' {
                    i = (i + 2).min(tail.len());
                    continue;
                }
                match tail[i] {
                    b'(' => depth += 1,
                    b')' => {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    _ => {}
                }
                i += 1;
            }
            if depth != 0 {
                return None;
            }
            Some((start, byte_offset + i + 1))
        }
    }
}

/// Extends a link span to the whole line when the line is a YAML/Markdown list
/// item that contains nothing but the link (`  - "[[Note]]"`), so deleting the
/// link does not leave an empty bullet behind.
fn list_item_line_span(text: &str, span: (usize, usize)) -> Option<(usize, usize)> {
    let (start, end) = span;
    let line_start = text[..start].rfind('\n').map(|i| i + 1).unwrap_or(0);
    let line_end = text[end..].find('\n').map(|i| end + i).unwrap_or(text.len());
    let kept = format!("{}{}", &text[line_start..start], &text[end..line_end]);
    let trimmed = kept.trim();
    if !trimmed.starts_with(['-', '*', '+']) {
        return None;
    }
    let rest = trimmed[1..].trim();
    if !rest.chars().all(|c| c == '"' || c == '\'') {
        return None;
    }
    let remove_end = if line_end < text.len() { line_end + 1 } else { line_end };
    Some((line_start, remove_end))
}

/// Collects non-overlapping byte edits removing note links from `text`. When
/// `target_rel` is `None` every wiki/markdown note link is removed (all
/// outgoing links of a note); otherwise only links resolving to `target_rel`.
pub(crate) fn collect_link_removal_edits(
    text: &str,
    source_rel: &str,
    target_rel: Option<&str>,
    targets: &VaultTargets,
) -> Vec<(usize, usize, String)> {
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    let mut last_end = 0usize;
    for parsed in extract_links(text) {
        if let Some(target) = target_rel {
            let matches = targets
                .resolve(source_rel, &parsed.target)
                .is_some_and(|resolved| resolved == target);
            if !matches {
                continue;
            }
        }
        let Some(mut span) = link_construct_span(text, parsed.kind, parsed.byte_offset) else {
            continue;
        };
        if let Some(line_span) = list_item_line_span(text, span) {
            span = line_span;
        }
        if span.0 < last_end || span.1 > text.len() || span.0 > span.1 {
            continue;
        }
        last_end = span.1;
        edits.push((span.0, span.1, String::new()));
    }
    edits
}

/// Pure helper that removes matching note links from raw markdown `text`
/// (closed files on disk and unit tests). Returns `None` when nothing matched.
#[cfg(test)]
pub(crate) fn remove_links_from_markdown_text(
    text: &str,
    source_rel: &str,
    target_rel: Option<&str>,
    targets: &VaultTargets,
) -> Option<String> {
    let edits = collect_link_removal_edits(text, source_rel, target_rel, targets);
    if edits.is_empty() {
        return None;
    }
    Some(apply_link_rewrite_edits(text, &edits))
}
