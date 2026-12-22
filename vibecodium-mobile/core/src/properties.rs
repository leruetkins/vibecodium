//! Obsidian-compatible YAML frontmatter properties for the mobile reading
//! view.
//!
//! The subset parser mirrors the desktop `markdown/frontmatter` module: the
//! same fence detection (`---` … `---`/`...`, 512-line cap), quoted scalars,
//! flow arrays, block lists, and the `tags`/`aliases`/`cssclasses` key types.
//! The mobile core also rewrites single properties when the editor dialog
//! saves or deletes a row.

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
    pub fn is_list(self) -> bool {
        matches!(self, Self::Multitext | Self::Tags | Self::Aliases)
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
    /// First document line of the property (the key line).
    pub line_start: usize,
    /// Last document line of the property, including block-list items.
    pub line_end: usize,
    /// Char column on `line_start` where the value starts (after `key: `).
    pub value_col: usize,
}

impl NoteProperty {
    /// Editable value text used by the property dialog. Unlike
    /// [`Self::display_text`] it keeps wikilinks/markdown links intact and
    /// spells lists as YAML flow arrays, so saving the field parses back into
    /// the same value.
    pub fn edit_text(&self) -> String {
        match &self.value {
            PropertyValue::Empty => String::new(),
            PropertyValue::Text(text) => text.clone(),
            PropertyValue::List(items) => {
                if self.prop_type == PropertyType::Tags {
                    items
                        .iter()
                        .map(|item| item.trim_start_matches('#'))
                        .collect::<Vec<_>>()
                        .join(" ")
                } else {
                    // Quote items so a wikilink like [[Note]] survives the
                    // flow-array syntax the parser reads back.
                    let quoted: Vec<String> = items
                        .iter()
                        .map(|item| {
                            let escaped =
                                item.replace('\\', "\\\\").replace('"', "\\\"");
                            format!("\"{escaped}\"")
                        })
                        .collect();
                    format!("[{}]", quoted.join(", "))
                }
            }
            PropertyValue::Bool(checked) => checked.to_string(),
        }
    }

    /// Text painted in the read-only value column. Lists join with commas,
    /// tags keep their `#`, an empty value is an empty string, and the renderer
    /// shows a checkbox for booleans instead of this text.
    pub fn display_text(&self) -> String {
        match &self.value {
            PropertyValue::Empty => String::new(),
            PropertyValue::Text(text) => display_property_item(text),
            PropertyValue::List(items) => {
                if self.prop_type == PropertyType::Tags {
                    items
                        .iter()
                        .map(|item| {
                            if item.starts_with('#') {
                                item.clone()
                            } else {
                                format!("#{item}")
                            }
                        })
                        .collect::<Vec<_>>()
                        .join(" ")
                } else {
                    items
                        .iter()
                        .map(|item| display_property_item(item))
                        .collect::<Vec<_>>()
                        .join(", ")
                }
            }
            PropertyValue::Bool(checked) => checked.to_string(),
        }
    }

    /// The type shown in the property type menu. Tags/aliases are lists too.
    pub fn type_id(&self) -> &'static str {
        match self.prop_type {
            PropertyType::Text => "text",
            PropertyType::Multitext | PropertyType::Tags | PropertyType::Aliases => "list",
            PropertyType::Number => "number",
            PropertyType::Checkbox => "checkbox",
            PropertyType::Date | PropertyType::Datetime => "date",
        }
    }

    /// Keys whose type Obsidian reserves (tags/aliases/cssclasses stay lists).
    pub fn is_reserved(&self) -> bool {
        let key = self.key.as_str();
        key.eq_ignore_ascii_case("tags")
            || key.eq_ignore_ascii_case("tag")
            || key.eq_ignore_ascii_case("aliases")
            || key.eq_ignore_ascii_case("alias")
            || key.eq_ignore_ascii_case("cssclasses")
            || key.eq_ignore_ascii_case("cssclass")
    }

    /// One label per list item, formatted like the painted pills.
    pub fn display_items(&self) -> Vec<String> {
        match &self.value {
            PropertyValue::List(items) => {
                if self.prop_type == PropertyType::Tags {
                    items
                        .iter()
                        .map(|item| {
                            if item.starts_with('#') {
                                item.clone()
                            } else {
                                format!("#{item}")
                            }
                        })
                        .collect()
                } else {
                    items
                        .iter()
                        .map(|item| display_property_item(item))
                        .collect()
                }
            }
            _ => Vec::new(),
        }
    }

    /// One label per list item, formatted like the painted pills. Unlike
    /// [`Self::display_items`] this also renders a scalar value assigned the
    /// List type as a one-item list.
    pub fn list_display_items(&self) -> Vec<String> {
        match &self.value {
            PropertyValue::List(_) => self.display_items(),
            PropertyValue::Text(text) => {
                if text.is_empty() {
                    Vec::new()
                } else if self.prop_type == PropertyType::Tags {
                    vec![format!("#{text}")]
                } else {
                    vec![display_property_item(text)]
                }
            }
            PropertyValue::Bool(checked) => vec![checked.to_string()],
            PropertyValue::Empty => Vec::new(),
        }
    }

    /// Converts the value to the YAML spelling that makes the parser report
    /// [target]. Returns `None` for an unknown type.
    pub fn value_for_type(&self, target: &str, default_date: &str) -> Option<String> {
        match target {
            "text" => Some(quote_yaml(&self.raw_text())),
            "list" => Some(flow_list(&self.edit_items())),
            "number" => {
                let raw = self.scalar_text();
                if looks_like_number(&raw) {
                    Some(raw)
                } else {
                    Some("0".to_string())
                }
            }
            "checkbox" => {
                let checked = match &self.value {
                    PropertyValue::Bool(checked) => *checked,
                    _ => self.scalar_text().eq_ignore_ascii_case("true"),
                };
                Some(checked.to_string())
            }
            "date" => {
                let raw = self.scalar_text();
                let candidate = raw.get(..10).unwrap_or(raw.as_str());
                if looks_like_date(candidate) {
                    Some(candidate.to_string())
                } else if default_date.is_empty() {
                    None
                } else {
                    Some(default_date.to_string())
                }
            }
            _ => None,
        }
    }

    /// Raw value without display unwrapping: links keep their syntax.
    fn raw_text(&self) -> String {
        match &self.value {
            PropertyValue::Empty => String::new(),
            PropertyValue::Text(text) => text.clone(),
            PropertyValue::List(items) => items.join(", "),
            PropertyValue::Bool(checked) => checked.to_string(),
        }
    }

    /// The value a scalar widget (number/date) should look at.
    fn scalar_text(&self) -> String {
        match &self.value {
            PropertyValue::Empty => String::new(),
            PropertyValue::Text(text) => text.clone(),
            PropertyValue::List(items) => items.first().cloned().unwrap_or_default(),
            PropertyValue::Bool(checked) => checked.to_string(),
        }
    }

    /// Raw items for the list editor; links keep their syntax.
    pub fn edit_items(&self) -> Vec<String> {
        match &self.value {
            PropertyValue::Empty => Vec::new(),
            PropertyValue::Text(text) => {
                if text.is_empty() {
                    Vec::new()
                } else {
                    vec![text.clone()]
                }
            }
            PropertyValue::List(items) => items.clone(),
            PropertyValue::Bool(checked) => vec![checked.to_string()],
        }
    }
}

/// Quotes one scalar so the parser always reports `Text`, even for values that
/// look like numbers, booleans or dates.
fn quote_yaml(value: &str) -> String {
    format!(
        "\"{}\"",
        value.replace('\\', "\\\\").replace('"', "\\\"")
    )
}

/// A YAML flow list with quoted items; the parser reads it back as a list.
pub(crate) fn flow_list(items: &[String]) -> String {
    let quoted: Vec<String> = items.iter().map(|item| quote_yaml(item)).collect();
    format!("[{}]", quoted.join(", "))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PropertiesBlock {
    /// Index of the closing fence line; the block spans `0..=end_line`.
    pub end_line: usize,
    pub properties: Vec<NoteProperty>,
}

/// Parses the properties block of a markdown document. Returns `None` when the
/// first line is not a `---` fence or the fence is never closed.
pub fn parse(text: &str) -> Option<PropertiesBlock> {
    let mut lines = text.lines().enumerate();
    let (_, first) = lines.next()?;
    if first.trim_end_matches('\r').trim() != "---" {
        return None;
    }
    let mut inner: Vec<&str> = Vec::new();
    let mut end_line = None;
    for (index, line) in lines.take(MAX_FRONTMATTER_LINES) {
        let trimmed = line.trim_end_matches('\r').trim();
        if trimmed == "---" || trimmed == "..." {
            end_line = Some(index);
            break;
        }
        inner.push(line);
    }
    let end_line = end_line?;
    Some(PropertiesBlock {
        end_line,
        properties: parse_yaml_lines(&inner),
    })
}

/// Reading-view label of one property value: wikilinks show their alias or the
/// note name, markdown links show their label, everything else stays literal.
fn display_property_item(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(inner) = trimmed
        .strip_prefix("[[")
        .and_then(|rest| rest.strip_suffix("]]"))
    {
        let (target, label) = match inner.split_once('|') {
            Some((target, label)) => (target.trim(), Some(label.trim())),
            None => (inner.trim(), None),
        };
        if let Some(label) = label.filter(|label| !label.is_empty()) {
            return label.to_string();
        }
        if target.is_empty() {
            return trimmed.to_string();
        }
        let name = target.rsplit('/').next().unwrap_or(target);
        let name = name.strip_suffix(".md").unwrap_or(name);
        return name.to_string();
    }
    if trimmed.starts_with('[') && !trimmed.starts_with("[[") {
        if let Some(rest) = trimmed.strip_prefix('[') {
            if let Some((label, target)) = rest.split_once("](") {
                let target = target.strip_suffix(')').unwrap_or(target).trim();
                let external = target.starts_with("http://")
                    || target.starts_with("https://")
                    || target.starts_with("mailto:");
                if !external && !label.trim().is_empty() {
                    return label.trim().to_string();
                }
            }
        }
    }
    trimmed.to_string()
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
    // Unquoted wikilinks like `[[Note]]` are not YAML flow lists.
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

/// Splits a top-level `key: value` line. The third value is the char column on
/// the line where the value text starts.
fn split_key_value(line: &str) -> Option<(String, &str, usize)> {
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
                    let value_byte = i + 1 + (after.len() - after.trim_start().len());
                    let value_col = line[..value_byte].chars().count();
                    return Some((raw_key, after.trim_start(), value_col));
                }
            }
            _ => {}
        }
    }
    None
}

fn parse_yaml_lines(lines: &[&str]) -> Vec<NoteProperty> {
    let mut properties = Vec::new();
    let mut idx = 0usize;

    while idx < lines.len() {
        let line = lines[idx];
        let Some((key, rest, value_col)) = split_key_value(line) else {
            idx += 1;
            continue;
        };

        let rest_clean = strip_inline_yaml_comment(rest);
        let known_type = classify_key(&key);

        if rest_clean.is_empty() {
            let key_line = idx + 1;
            let mut items = Vec::new();
            let mut has_block_list = false;
            let mut scan = idx + 1;
            while scan < lines.len() {
                let next_line = lines[scan];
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
                line_start: key_line,
                line_end: scan, // scan is the next unread line; the last item is scan-1
                value_col,
            });
            continue;
        }

        if let Some(items) = parse_flow_array(rest_clean) {
            let prop_type = known_type.unwrap_or(PropertyType::Multitext);
            properties.push(NoteProperty {
                key,
                prop_type,
                value: PropertyValue::List(items),
                line_start: idx + 1,
                line_end: idx + 1,
                value_col,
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
                line_start: idx + 1,
                line_end: idx + 1,
                value_col,
            });
        } else if !was_quoted && matches!(scalar.to_ascii_lowercase().as_str(), "true" | "false") {
            let checked = scalar.eq_ignore_ascii_case("true");
            properties.push(NoteProperty {
                key,
                prop_type: PropertyType::Checkbox,
                value: PropertyValue::Bool(checked),
                line_start: idx + 1,
                line_end: idx + 1,
                value_col,
            });
        } else if !was_quoted && looks_like_number(&scalar) {
            properties.push(NoteProperty {
                key,
                prop_type: PropertyType::Number,
                value: PropertyValue::Text(scalar),
                line_start: idx + 1,
                line_end: idx + 1,
                value_col,
            });
        } else if looks_like_datetime(&scalar) {
            properties.push(NoteProperty {
                key,
                prop_type: PropertyType::Datetime,
                value: PropertyValue::Text(scalar),
                line_start: idx + 1,
                line_end: idx + 1,
                value_col,
            });
        } else if looks_like_date(&scalar) {
            properties.push(NoteProperty {
                key,
                prop_type: PropertyType::Date,
                value: PropertyValue::Text(scalar),
                line_start: idx + 1,
                line_end: idx + 1,
                value_col,
            });
        } else if scalar.is_empty() && !was_quoted {
            properties.push(NoteProperty {
                key,
                prop_type: PropertyType::Text,
                value: PropertyValue::Empty,
                line_start: idx + 1,
                line_end: idx + 1,
                value_col,
            });
        } else {
            properties.push(NoteProperty {
                key,
                prop_type: PropertyType::Text,
                value: PropertyValue::Text(scalar),
                line_start: idx + 1,
                line_end: idx + 1,
                value_col,
            });
        }
        idx += 1;
    }

    properties
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_obsidian_properties_and_types() {
        let text = "---\ntags: alpha beta\naliases: \"One\"\nСсылки:\n  - \"[[Note]]\"\n  - \"[[Other|two]]\"\ndone: true\ncount: 42\ndate: 2026-12-18\nwhen: 2026-12-18T10:30\n---\n# Body\n";
        let block = parse(text).expect("properties");
        assert_eq!(block.end_line, 10);
        assert_eq!(block.properties.len(), 7);
        assert_eq!(block.properties[0].key, "tags");
        assert_eq!(block.properties[0].prop_type, PropertyType::Tags);
        assert_eq!(
            block.properties[0].value,
            PropertyValue::List(vec!["alpha".into(), "beta".into()])
        );
        assert_eq!(block.properties[2].key, "Ссылки");
        assert_eq!(block.properties[2].prop_type, PropertyType::Multitext);
        assert_eq!(block.properties[2].line_start, 3);
        assert_eq!(block.properties[2].line_end, 5);
        assert_eq!(
            block.properties[2].value,
            PropertyValue::List(vec!["[[Note]]".into(), "[[Other|two]]".into()])
        );
        assert_eq!(block.properties[3].prop_type, PropertyType::Checkbox);
        assert_eq!(block.properties[3].value, PropertyValue::Bool(true));
        assert_eq!(block.properties[4].prop_type, PropertyType::Number);
        assert_eq!(block.properties[5].prop_type, PropertyType::Date);
        assert_eq!(block.properties[6].prop_type, PropertyType::Datetime);
    }

    #[test]
    fn closing_three_dots_ends_the_block() {
        let block = parse("---\ntitle: X\n...\nbody").expect("properties");
        assert_eq!(block.end_line, 2);
        assert_eq!(block.properties.len(), 1);
    }

    #[test]
    fn missing_or_unclosed_fence_is_not_a_block() {
        assert!(parse("# Body\n---\nkey: value\n---\n").is_none());
        assert!(parse("---\nkey: value\n").is_none());
        assert!(parse("").is_none());
    }

    #[test]
    fn display_text_unwraps_wikilinks_and_markdown_links() {
        let block = parse(
            "---
Ссылки:
  - \"[[Личное|Личное дело]]\"
  - \"[[Other/Note]]\"
  - \"[Label](Other/Note.md)\"
text: \"[[Only]]\"
---
",
        )
        .expect("properties");
        assert_eq!(
            block.properties[0].display_text(),
            "Личное дело, Note, Label"
        );
        assert_eq!(block.properties[1].display_text(), "Only");
    }

    #[test]
    fn display_text_formats_tags_and_lists() {
        let block = parse("---\ntags: one two\nlinks:\n  - A\n  - B\nempty:\n---\n")
            .expect("properties");
        assert_eq!(block.properties[0].display_text(), "#one #two");
        assert_eq!(block.properties[1].display_text(), "A, B");
        assert_eq!(block.properties[2].display_text(), "");
    }

    #[test]
    fn type_conversion_spells_values_that_parse_back() {
        let block = parse(
            "---\nnum: 42\ntext: 42\nday: 2026-01-02\nflag: true\nlist: [a, b]\n---\n",
        )
        .expect("properties");
        let today = "2026-12-18";

        let text = block.properties[0]
            .value_for_type("text", today)
            .expect("text");
        assert_eq!(text, "\"42\"");
        let reparsed = parse(&format!("---\nnum: {text}\n---\n")).expect("properties");
        assert_eq!(reparsed.properties[0].prop_type, PropertyType::Text);

        assert_eq!(
            block.properties[1].value_for_type("number", today).as_deref(),
            Some("42")
        );
        assert_eq!(
            block.properties[2].value_for_type("date", today).as_deref(),
            Some("2026-01-02")
        );
        assert_eq!(
            block.properties[3].value_for_type("checkbox", today).as_deref(),
            Some("true")
        );
        assert_eq!(
            block.properties[4].value_for_type("list", today).as_deref(),
            Some("[\"a\", \"b\"]")
        );
        assert_eq!(block.properties[2].type_id(), "date");
        assert_eq!(block.properties[3].type_id(), "checkbox");

        let empty = parse("---\nwhen:\n---\n").expect("properties");
        assert_eq!(
            empty.properties[0].value_for_type("date", today).as_deref(),
            Some(today)
        );
    }

    #[test]
    fn edit_text_round_trips_links_and_lists() {
        let block = parse("---\ntags: one two\nlinks: [\"[[A|B]]\", C]\n---\n")
            .expect("properties");
        assert_eq!(block.properties[0].edit_text(), "one two");
        assert_eq!(block.properties[1].edit_text(), "[\"[[A|B]]\", \"C\"]");

        let text = format!("---\nlinks: {}\n---\n", block.properties[1].edit_text());
        let reparsed = parse(&text).expect("properties");
        assert_eq!(
            reparsed.properties[0].value,
            PropertyValue::List(vec!["[[A|B]]".into(), "C".into()])
        );
    }
}
