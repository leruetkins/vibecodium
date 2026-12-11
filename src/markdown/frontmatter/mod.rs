//! Obsidian-compatible YAML frontmatter parsing, typing, and serialization.

use std::ops::Range;

use crate::document_buffer::DocumentBuffer;
use crate::icons;

/// Maximum frontmatter scan depth so malformed unclosed fences never scan
/// hundreds of megabytes of document lines.
const MAX_FRONTMATTER_LINES: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PropertyType {
    Text,
    Multitext,
    Tags,
    Aliases,
    Number,
    Checkbox,
    Date,
    Datetime,
}

impl PropertyType {
    pub fn icon_path(self) -> &'static str {
        match self {
            Self::Text => icons::ICON_PROPERTY_TEXT,
            Self::Multitext => icons::ICON_LIST_BULLET,
            Self::Tags => icons::ICON_TAGS,
            Self::Aliases => icons::ICON_FORWARD,
            Self::Number => icons::ICON_BINARY,
            Self::Checkbox => icons::ICON_CHECK_SQUARE,
            Self::Date => icons::ICON_CALENDAR,
            Self::Datetime => icons::ICON_CLOCK,
        }
    }

    pub fn i18n_key(self) -> &'static str {
        match self {
            Self::Text => "app.properties.type_text",
            Self::Multitext | Self::Aliases => "app.properties.type_list",
            Self::Tags => "app.properties.type_tags",
            Self::Number => "app.properties.type_number",
            Self::Checkbox => "app.properties.type_checkbox",
            Self::Date => "app.properties.type_date",
            Self::Datetime => "app.properties.type_datetime",
        }
    }

    pub fn user_selectable_types() -> &'static [Self] {
        &[
            Self::Text,
            Self::Multitext,
            Self::Tags,
            Self::Number,
            Self::Checkbox,
            Self::Date,
            Self::Datetime,
        ]
    }

    pub fn is_list(self) -> bool {
        matches!(self, Self::Multitext | Self::Tags | Self::Aliases)
    }

    pub fn default_value(self) -> PropertyValue {
        match self {
            Self::Multitext | Self::Tags | Self::Aliases => PropertyValue::List(Vec::new()),
            Self::Checkbox => PropertyValue::Bool(false),
            Self::Text | Self::Number | Self::Date | Self::Datetime => PropertyValue::Empty,
        }
    }

    pub fn convert_value(self, value: PropertyValue) -> PropertyValue {
        match self {
            Self::Multitext | Self::Tags | Self::Aliases => match value {
                PropertyValue::List(items) => PropertyValue::List(items),
                PropertyValue::Empty => PropertyValue::List(Vec::new()),
                PropertyValue::Bool(b) => PropertyValue::List(vec![b.to_string()]),
                PropertyValue::Text(t) => {
                    let trimmed = t.trim();
                    if trimmed.is_empty() {
                        PropertyValue::List(Vec::new())
                    } else {
                        PropertyValue::List(vec![trimmed.to_string()])
                    }
                }
            },
            Self::Checkbox => match value {
                PropertyValue::Bool(b) => PropertyValue::Bool(b),
                PropertyValue::Text(t) => {
                    PropertyValue::Bool(matches!(t.trim().to_ascii_lowercase().as_str(), "true" | "1" | "yes"))
                }
                PropertyValue::List(items) => PropertyValue::Bool(!items.is_empty()),
                PropertyValue::Empty => PropertyValue::Bool(false),
            },
            Self::Number => match value {
                PropertyValue::Text(t) => {
                    let trimmed = t.trim();
                    if trimmed.parse::<f64>().is_ok_and(|n| n.is_finite()) {
                        PropertyValue::Text(trimmed.to_string())
                    } else {
                        PropertyValue::Empty
                    }
                }
                PropertyValue::Bool(b) => PropertyValue::Text(if b { "1" } else { "0" }.to_string()),
                PropertyValue::List(items) => items
                    .into_iter()
                    .next()
                    .filter(|s| s.trim().parse::<f64>().is_ok_and(|n| n.is_finite()))
                    .map(PropertyValue::Text)
                    .unwrap_or(PropertyValue::Empty),
                PropertyValue::Empty => PropertyValue::Empty,
            },
            Self::Text | Self::Date | Self::Datetime => match value {
                PropertyValue::Empty => PropertyValue::Empty,
                PropertyValue::Text(t) => {
                    if t.is_empty() {
                        PropertyValue::Empty
                    } else {
                        PropertyValue::Text(t)
                    }
                }
                PropertyValue::Bool(b) => PropertyValue::Text(b.to_string()),
                PropertyValue::List(items) => {
                    if items.is_empty() {
                        PropertyValue::Empty
                    } else {
                        PropertyValue::Text(items.join(", "))
                    }
                }
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PropertyValue {
    Empty,
    Text(String),
    List(Vec<String>),
    Bool(bool),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteProperty {
    pub key: String,
    pub prop_type: PropertyType,
    pub value: PropertyValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrontmatterBlock {
    pub start_line: usize,
    pub end_line: usize,
    /// Byte range covering `---` on line 0 through closing `---` on `end_line`
    /// (excluding trailing newline).
    pub byte_range: Range<usize>,
    /// Byte offset right after closing `---`, its newline, and up to one blank
    /// separator line; used when clearing the entire frontmatter block cleanly.
    pub clear_end_byte: usize,
    pub properties: Vec<NoteProperty>,
}

/// Fast check returning only the closing line index of YAML frontmatter if
/// `lines[0]` starts a closed `---` ... `---` block.
pub fn frontmatter_end_line_in_slice(lines: &[impl AsRef<str>]) -> Option<usize> {
    let first = lines.first()?.as_ref().trim_end_matches('\r').trim();
    if first != "---" {
        return None;
    }
    let limit = lines.len().min(MAX_FRONTMATTER_LINES);
    for (idx, line) in lines.iter().enumerate().take(limit).skip(1) {
        let trimmed = line.as_ref().trim_end_matches('\r').trim();
        if trimmed == "---" || trimmed == "..." {
            return Some(idx);
        }
    }
    None
}

/// Fast O(frontmatter) check over a `DocumentBuffer` without allocating the full document.
pub fn frontmatter_end_line_from_doc(doc: &DocumentBuffer) -> Option<usize> {
    let total = doc.line_index.lines();
    if total < 2 {
        return None;
    }
    if doc.line_text(0).trim() != "---" {
        return None;
    }
    let limit = total.min(MAX_FRONTMATTER_LINES);
    for idx in 1..limit {
        let line = doc.line_text(idx);
        let trimmed = line.trim();
        if trimmed == "---" || trimmed == "..." {
            return Some(idx);
        }
    }
    None
}

/// Parses YAML frontmatter directly from `DocumentBuffer` lines without cloning the body.
pub fn parse_frontmatter_from_doc(doc: &DocumentBuffer) -> Option<FrontmatterBlock> {
    let end_line = frontmatter_end_line_from_doc(doc)?;
    let total = doc.line_index.lines();
    let end_byte = doc.line_end_byte(end_line);
    let mut clear_end_byte = if end_line + 1 < total {
        doc.line_start_byte(end_line + 1)
    } else {
        end_byte
    };
    if end_line + 1 < total && doc.line_text(end_line + 1).trim().is_empty() {
        clear_end_byte = if end_line + 2 < total {
            doc.line_start_byte(end_line + 2)
        } else {
            doc.line_end_byte(end_line + 1)
        };
    }

    let inner_lines: Vec<String> = (1..end_line).map(|idx| doc.line_text(idx)).collect();
    let properties = parse_yaml_lines(&inner_lines);

    Some(FrontmatterBlock {
        start_line: 0,
        end_line,
        byte_range: 0..end_byte,
        clear_end_byte,
        properties,
    })
}

/// Parses YAML frontmatter from raw note text (primarily for tests & helpers).
pub fn parse_frontmatter(text: &str) -> Option<FrontmatterBlock> {
    let mut raw_lines: Vec<(usize, usize, &str)> = Vec::new();
    let mut offset = 0usize;
    for chunk in text.split_inclusive('\n') {
        let end = offset + chunk.len();
        let clean = chunk.strip_suffix('\n').unwrap_or(chunk);
        let clean = clean.strip_suffix('\r').unwrap_or(clean);
        raw_lines.push((offset, offset + clean.len(), clean));
        offset = end;
        if raw_lines.len() >= MAX_FRONTMATTER_LINES {
            break;
        }
    }
    if offset < text.len() && raw_lines.len() < MAX_FRONTMATTER_LINES {
        let clean = &text[offset..];
        let clean = clean.strip_suffix('\r').unwrap_or(clean);
        raw_lines.push((offset, offset + clean.len(), clean));
    }

    if raw_lines.len() < 2 || raw_lines[0].2.trim() != "---" {
        return None;
    }

    let mut end_line = None;
    for (idx, (_, _, line)) in raw_lines.iter().enumerate().skip(1) {
        let trimmed = line.trim();
        if trimmed == "---" || trimmed == "..." {
            end_line = Some(idx);
            break;
        }
    }
    let end_line = end_line?;
    let end_byte = raw_lines[end_line].1;
    let mut clear_end_byte = if end_line + 1 < raw_lines.len() {
        raw_lines[end_line + 1].0
    } else {
        end_byte
    };
    if end_line + 1 < raw_lines.len() && raw_lines[end_line + 1].2.trim().is_empty() {
        clear_end_byte = if end_line + 2 < raw_lines.len() {
            raw_lines[end_line + 2].0
        } else {
            raw_lines[end_line + 1].1
        };
    }

    let inner: Vec<&str> = raw_lines[1..end_line].iter().map(|(_, _, s)| *s).collect();
    let properties = parse_yaml_lines(&inner);

    Some(FrontmatterBlock {
        start_line: 0,
        end_line,
        byte_range: 0..end_byte,
        clear_end_byte,
        properties,
    })
}

fn unquote_yaml(raw: &str) -> (String, bool) {
    let trimmed = raw.trim();
    if trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
        let inner = &trimmed[1..trimmed.len() - 1];
        let mut out = String::with_capacity(inner.len());
        let mut chars = inner.chars();
        while let Some(ch) = chars.next() {
            if ch == '\\' {
                match chars.next() {
                    Some('n') => out.push('\n'),
                    Some('r') => out.push('\r'),
                    Some('t') => out.push('\t'),
                    Some('"') => out.push('"'),
                    Some('\\') => out.push('\\'),
                    Some(other) => {
                        out.push('\\');
                        out.push(other);
                    }
                    None => out.push('\\'),
                }
            } else {
                out.push(ch);
            }
        }
        return (out, true);
    }
    if trimmed.len() >= 2 && trimmed.starts_with('\'') && trimmed.ends_with('\'') {
        let inner = &trimmed[1..trimmed.len() - 1];
        return (inner.replace("''", "'"), true);
    }
    (trimmed.to_string(), false)
}

fn strip_inline_yaml_comment(raw: &str) -> &str {
    let mut in_single = false;
    let mut in_double = false;
    let mut prev_space = true;
    let bytes = raw.as_bytes();
    for (i, ch) in raw.char_indices() {
        match ch {
            '\'' if !in_double => in_single = !in_single,
            '"' if !in_single && (i == 0 || bytes[i - 1] != b'\\') => in_double = !in_double,
            '#' if !in_single && !in_double && prev_space => {
                return raw[..i].trim_end();
            }
            _ => {}
        }
        prev_space = ch.is_whitespace();
    }
    raw.trim()
}

fn parse_flow_array(raw: &str) -> Option<Vec<String>> {
    let trimmed = raw.trim();
    // Do not confuse unquoted wikilinks like `[[Note]]` with YAML flow lists.
    if !trimmed.starts_with('[') || trimmed.starts_with("[[") || !trimmed.ends_with(']') {
        return None;
    }
    let inner = trimmed[1..trimmed.len() - 1].trim();
    if inner.is_empty() {
        return Some(Vec::new());
    }

    let mut items = Vec::new();
    let mut cur = String::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut bracket_depth = 0usize;
    let bytes = inner.as_bytes();
    for (i, ch) in inner.char_indices() {
        match ch {
            '\'' if !in_double => {
                in_single = !in_single;
                cur.push(ch);
            }
            '"' if !in_single && (i == 0 || bytes[i - 1] != b'\\') => {
                in_double = !in_double;
                cur.push(ch);
            }
            '[' if !in_single && !in_double => {
                bracket_depth += 1;
                cur.push(ch);
            }
            ']' if !in_single && !in_double => {
                bracket_depth = bracket_depth.saturating_sub(1);
                cur.push(ch);
            }
            ',' if !in_single && !in_double && bracket_depth == 0 => {
                let (val, _) = unquote_yaml(&cur);
                if !val.is_empty() {
                    items.push(val);
                }
                cur.clear();
            }
            _ => cur.push(ch),
        }
    }
    let (val, _) = unquote_yaml(&cur);
    if !val.is_empty() {
        items.push(val);
    }
    Some(items)
}

fn looks_like_date_bytes(b: &[u8]) -> bool {
    b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b.iter()
            .enumerate()
            .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
}

fn looks_like_date(s: &str) -> bool {
    looks_like_date_bytes(s.as_bytes())
}

fn looks_like_datetime(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 16
        && looks_like_date_bytes(&b[..10])
        && (b[10] == b'T' || b[10] == b' ')
        && b[11].is_ascii_digit()
        && b[12].is_ascii_digit()
        && b[13] == b':'
        && b[14].is_ascii_digit()
        && b[15].is_ascii_digit()
}

fn looks_like_number(s: &str) -> bool {
    if s.is_empty() || s.starts_with('+') || s.ends_with('.') || s.contains(' ') {
        return false;
    }
    s.parse::<f64>().is_ok_and(|n| n.is_finite())
}

fn classify_key(key: &str) -> Option<PropertyType> {
    if key.eq_ignore_ascii_case("tags") || key.eq_ignore_ascii_case("tag") {
        Some(PropertyType::Tags)
    } else if key.eq_ignore_ascii_case("aliases") || key.eq_ignore_ascii_case("alias") {
        Some(PropertyType::Aliases)
    } else if key.eq_ignore_ascii_case("cssclasses") || key.eq_ignore_ascii_case("cssclass") {
        Some(PropertyType::Multitext)
    } else {
        None
    }
}

fn split_key_value(line: &str) -> Option<(String, &str)> {
    let trimmed = line.trim_end();
    if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('-') {
        return None;
    }
    // Top-level YAML keys sit at column 0.
    if line.chars().next().is_some_and(char::is_whitespace) {
        return None;
    }
    let bytes = trimmed.as_bytes();
    let mut in_single = false;
    let mut in_double = false;
    for (i, ch) in trimmed.char_indices() {
        match ch {
            '\'' if !in_double => in_single = !in_single,
            '"' if !in_single && (i == 0 || bytes[i - 1] != b'\\') => in_double = !in_double,
            ':' if !in_single && !in_double => {
                let after = &trimmed[i + 1..];
                if after.is_empty() || after.starts_with(char::is_whitespace) {
                    let (raw_key, _) = unquote_yaml(&trimmed[..i]);
                    if raw_key.is_empty() {
                        return None;
                    }
                    return Some((raw_key, after.trim_start()));
                }
            }
            _ => {}
        }
    }
    None
}

pub fn parse_yaml_lines(lines: &[impl AsRef<str>]) -> Vec<NoteProperty> {
    let mut properties = Vec::new();
    let mut idx = 0usize;

    while idx < lines.len() {
        let line = lines[idx].as_ref();
        let Some((key, rest)) = split_key_value(line) else {
            idx += 1;
            continue;
        };

        let rest_clean = strip_inline_yaml_comment(rest);
        let known_type = classify_key(&key);

        if rest_clean.is_empty() {
            let mut items = Vec::new();
            let mut has_block_list = false;
            let mut scan = idx + 1;
            while scan < lines.len() {
                let next_line = lines[scan].as_ref();
                let next_trimmed = next_line.trim();
                if next_trimmed.is_empty() || next_trimmed.starts_with('#') {
                    scan += 1;
                    continue;
                }
                if next_line.chars().next().is_some_and(char::is_whitespace) {
                    if let Some(item_raw) = next_trimmed.strip_prefix('-') {
                        if item_raw.is_empty() || item_raw.starts_with(char::is_whitespace) {
                            has_block_list = true;
                            let cleaned = strip_inline_yaml_comment(item_raw.trim());
                            let (val, _) = unquote_yaml(cleaned);
                            if !val.is_empty() {
                                items.push(val);
                            }
                            scan += 1;
                            continue;
                        }
                    }
                    scan += 1;
                    continue;
                }
                break;
            }
            idx = scan;

            let prop_type = known_type.unwrap_or(if has_block_list {
                PropertyType::Multitext
            } else {
                PropertyType::Text
            });
            let value = if prop_type.is_list() {
                PropertyValue::List(items)
            } else {
                PropertyValue::Empty
            };
            properties.push(NoteProperty {
                key,
                prop_type,
                value,
            });
            continue;
        }

        if let Some(items) = parse_flow_array(rest_clean) {
            let prop_type = known_type.unwrap_or(PropertyType::Multitext);
            properties.push(NoteProperty {
                key,
                prop_type,
                value: PropertyValue::List(items),
            });
            idx += 1;
            continue;
        }

        let (scalar, was_quoted) = unquote_yaml(rest_clean);
        if let Some(list_type) = known_type {
            let items = if scalar.is_empty() {
                Vec::new()
            } else if matches!(list_type, PropertyType::Tags) {
                scalar
                    .split([',', ' '])
                    .map(|s| s.trim().trim_start_matches('#'))
                    .filter(|s| !s.is_empty())
                    .map(String::from)
                    .collect()
            } else {
                vec![scalar]
            };
            properties.push(NoteProperty {
                key,
                prop_type: list_type,
                value: PropertyValue::List(items),
            });
        } else if !was_quoted && matches!(scalar.to_ascii_lowercase().as_str(), "true" | "false") {
            let checked = scalar.eq_ignore_ascii_case("true");
            properties.push(NoteProperty {
                key,
                prop_type: PropertyType::Checkbox,
                value: PropertyValue::Bool(checked),
            });
        } else if !was_quoted && looks_like_number(&scalar) {
            properties.push(NoteProperty {
                key,
                prop_type: PropertyType::Number,
                value: PropertyValue::Text(scalar),
            });
        } else if looks_like_datetime(&scalar) {
            properties.push(NoteProperty {
                key,
                prop_type: PropertyType::Datetime,
                value: PropertyValue::Text(scalar),
            });
        } else if looks_like_date(&scalar) {
            properties.push(NoteProperty {
                key,
                prop_type: PropertyType::Date,
                value: PropertyValue::Text(scalar),
            });
        } else if scalar.is_empty() && !was_quoted {
            properties.push(NoteProperty {
                key,
                prop_type: PropertyType::Text,
                value: PropertyValue::Empty,
            });
        } else {
            properties.push(NoteProperty {
                key,
                prop_type: PropertyType::Text,
                value: PropertyValue::Text(scalar),
            });
        }
        idx += 1;
    }

    properties
}

fn needs_yaml_quotes(value: &str, force_text: bool) -> bool {
    if value.is_empty() {
        return true;
    }
    if value.starts_with(char::is_whitespace) || value.ends_with(char::is_whitespace) {
        return true;
    }
    if value.starts_with(['[', '{', '-', '*', '&', '!', '?', '|', '>', '@', '`', '\'', '"', '#']) {
        return true;
    }
    if value.contains(": ") || value.ends_with(':') || value.contains(" #") || value.contains('\n') {
        return true;
    }
    if force_text
        && (matches!(
            value.to_ascii_lowercase().as_str(),
            "true" | "false" | "null" | "~"
        ) || looks_like_number(value))
    {
        return true;
    }
    false
}

fn format_yaml_scalar(value: &str, force_text: bool) -> String {
    if !needs_yaml_quotes(value, force_text) {
        return value.to_string();
    }
    let escaped = value
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\r', "\\r");
    format!("\"{escaped}\"")
}

fn format_yaml_key(key: &str) -> String {
    let safe = !key.is_empty()
        && !key.contains(':')
        && !key.contains('\n')
        && !key.starts_with(char::is_whitespace)
        && !key.ends_with(char::is_whitespace)
        && !key.starts_with(['-', '[', '{', '#', '"', '\'']);
    if safe {
        key.to_string()
    } else {
        format_yaml_scalar(key, false)
    }
}

/// Serializes `properties` into a `---\n...\n---` block (without trailing `\n`).
pub fn serialize_frontmatter(properties: &[NoteProperty]) -> String {
    if properties.is_empty() {
        return String::new();
    }
    let mut out = String::from("---\n");
    for prop in properties {
        let key_out = format_yaml_key(&prop.key);
        match &prop.value {
            PropertyValue::Empty => {
                out.push_str(&format!("{key_out}:\n"));
            }
            PropertyValue::Bool(b) => {
                out.push_str(&format!("{key_out}: {b}\n"));
            }
            PropertyValue::Text(text) => {
                if text.is_empty() {
                    out.push_str(&format!("{key_out}:\n"));
                } else {
                    let force_text = prop.prop_type == PropertyType::Text;
                    let rendered = format_yaml_scalar(text, force_text);
                    out.push_str(&format!("{key_out}: {rendered}\n"));
                }
            }
            PropertyValue::List(items) => {
                if items.is_empty() {
                    if prop.prop_type == PropertyType::Tags {
                        out.push_str(&format!("{key_out}:\n"));
                    } else {
                        out.push_str(&format!("{key_out}: []\n"));
                    }
                } else {
                    out.push_str(&format!("{key_out}:\n"));
                    for item in items {
                        let rendered = format_yaml_scalar(item, false);
                        out.push_str(&format!("  - {rendered}\n"));
                    }
                }
            }
        }
    }
    out.push_str("---");
    out
}

fn build_frontmatter_edit_parts(
    existing: Option<FrontmatterBlock>,
    doc_is_empty: bool,
    properties: &[NoteProperty],
) -> (Range<usize>, String) {
    if properties.is_empty() {
        return match existing {
            Some(block) => (0..block.clear_end_byte, String::new()),
            None => (0..0, String::new()),
        };
    }
    let serialized = serialize_frontmatter(properties);
    match existing {
        Some(block) => (block.byte_range, serialized),
        None => {
            if doc_is_empty {
                (0..0, format!("{serialized}\n"))
            } else {
                (0..0, format!("{serialized}\n\n"))
            }
        }
    }
}

/// Computes the exact `(replace_range, replacement_text)` edit to write updated
/// `properties` back into `doc`.
pub fn build_frontmatter_edit(
    doc: &DocumentBuffer,
    properties: &[NoteProperty],
) -> (Range<usize>, String) {
    build_frontmatter_edit_parts(parse_frontmatter_from_doc(doc), doc.len() == 0, properties)
}

/// Computes the exact `(replace_range, replacement_text)` edit to write updated
/// `properties` back into raw markdown `text`.
pub fn build_frontmatter_edit_for_text(
    text: &str,
    properties: &[NoteProperty],
) -> (Range<usize>, String) {
    build_frontmatter_edit_parts(parse_frontmatter(text), text.is_empty(), properties)
}

pub fn short_note_name(target: &str) -> &str {
    let base = target.split('#').next().unwrap_or(target).trim();
    let file_part = base.rsplit(['/', '\\']).next().unwrap_or(base).trim();
    for ext in [".markdown", ".md", ".txt"] {
        if let Some(idx) = file_part.len().checked_sub(ext.len()) {
            if idx > 0
                && file_part
                    .get(idx..)
                    .is_some_and(|tail| tail.eq_ignore_ascii_case(ext))
            {
                return &file_part[..idx];
            }
        }
    }
    file_part
}

/// Parses an Obsidian wikilink (`[[target]]`, `[[target|alias]]`) or markdown
/// note link (`[label](target.md)`) into `(target_for_navigation, short_display_name)`.
pub fn parse_property_link(raw: &str) -> Option<(&str, String)> {
    let trimmed = raw.trim();
    if let Some(inner) = trimmed.strip_prefix("[[").and_then(|s| s.strip_suffix("]]")) {
        if inner.contains('\n') || inner.contains('[') || inner.contains(']') {
            return None;
        }
        let (target, alias) = match inner.split_once('|') {
            Some((t, a)) => (t.trim(), a.trim()),
            None => (inner.trim(), ""),
        };
        if target.is_empty() {
            return None;
        }
        let label = if !alias.is_empty() {
            alias.to_string()
        } else {
            let short = short_note_name(target);
            if short.is_empty() {
                target.to_string()
            } else {
                short.to_string()
            }
        };
        return Some((target, label));
    }
    if let Some(rest) = trimmed.strip_prefix('[') {
        if let Some((title, url_raw)) = rest.split_once("](") {
            if let Some(url) = url_raw.strip_suffix(')') {
                let target = url
                    .trim()
                    .trim_start_matches('<')
                    .trim_end_matches('>')
                    .trim();
                if target.is_empty()
                    || target.starts_with("http://")
                    || target.starts_with("https://")
                    || target.starts_with("mailto:")
                {
                    return None;
                }
                let clean_title = title.trim();
                let label = if !clean_title.is_empty() {
                    clean_title.to_string()
                } else {
                    crate::markdown::percent_decode(short_note_name(target))
                };
                return Some((target, label));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests;
