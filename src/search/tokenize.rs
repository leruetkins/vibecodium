//! Body tokenizer for the in-memory search index (stage B).
//!
//! Splits text into alphanumeric tokens, case-folds them with the stage-A
//! matcher and counts frequencies per field (title / path / body). No
//! stemming: prefix queries cover word starts, and per the plan single-char
//! tokens are kept (dropping them would kill one-letter body queries).

use std::collections::HashMap;

/// Index format version. Bumping it invalidates a persisted index so it is
/// rebuilt with the updated tokenization rules.
pub const ANALYZER_VERSION: u32 = 2;

/// A single tag value inside a YAML frontmatter `tags:` / `tag:` property,
/// with byte offsets into the source text and its line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrontmatterTagSpan<'a> {
    /// 1-based line number in `text`.
    pub line_number: usize,
    /// Byte offset where this line starts in `text`.
    pub line_start: usize,
    /// The raw line content (without trailing `\r` / `\n`).
    pub line: &'a str,
    /// Byte offset of the tag value start relative to `line`.
    pub start_in_line: usize,
    /// Byte offset of the tag value end relative to `line`.
    pub end_in_line: usize,
    /// Cleaned tag text (leading `#` and surrounding quotes/whitespace stripped).
    pub tag: &'a str,
}

/// Returns `(fm_end_line_0based, tag_spans)` for YAML frontmatter in `text`.
///
/// Reuses [`crate::markdown::parse_frontmatter`] to recognize frontmatter
/// boundaries and `tags:` / `tag:` properties, then locates exact byte ranges
/// of each tag value on its original line for match counts and jumping.
pub fn frontmatter_tags(text: &str) -> (Option<usize>, Vec<FrontmatterTagSpan<'_>>) {
    let Some(block) = crate::markdown::parse_frontmatter(text) else {
        return (None, Vec::new());
    };
    let end_line = block.end_line;
    if !block
        .properties
        .iter()
        .any(|p| p.prop_type == crate::markdown::PropertyType::Tags)
    {
        return (Some(end_line), Vec::new());
    }

    let mut spans = Vec::new();
    let mut in_tags_list = false;
    let mut line_start = 0usize;

    for (line_idx, raw) in text.split('\n').enumerate() {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        let cur_start = line_start;
        line_start += raw.len() + 1;

        if line_idx == 0 {
            continue;
        }
        if line_idx >= end_line {
            break;
        }

        let is_indented = line.starts_with(' ') || line.starts_with('\t');
        let trimmed = line.trim();
        if !is_indented {
            if let Some(colon_idx) = line.find(':') {
                let key = line[..colon_idx].trim();
                if key.eq_ignore_ascii_case("tags") || key.eq_ignore_ascii_case("tag") {
                    let after_colon = colon_idx + 1;
                    let rest = &line[after_colon..];
                    let rest_trim = rest.trim();
                    if rest_trim.is_empty() {
                        in_tags_list = true;
                    } else {
                        in_tags_list = false;
                        push_inline_yaml_tag_spans(
                            line_idx + 1,
                            cur_start,
                            line,
                            after_colon,
                            &mut spans,
                        );
                    }
                    continue;
                }
            }
            in_tags_list = false;
            continue;
        }

        if !in_tags_list || trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some(dash_rel) = trimmed.strip_prefix('-') {
            let leading_ws = line.len() - line.trim_start().len();
            let after_dash = leading_ws + 1 + (dash_rel.len() - dash_rel.trim_start().len());
            push_yaml_scalar_tag_span(line_idx + 1, cur_start, line, after_dash, line.len(), &mut spans);
        } else {
            in_tags_list = false;
        }
    }

    (Some(end_line), spans)
}

fn push_yaml_scalar_tag_span<'a>(
    line_number: usize,
    line_start: usize,
    line: &'a str,
    raw_start: usize,
    raw_end: usize,
    out: &mut Vec<FrontmatterTagSpan<'a>>,
) {
    let slice = &line[raw_start..raw_end];
    let trim_start = slice.len() - slice.trim_start().len();
    let trimmed = slice.trim();
    if trimmed.is_empty() {
        return;
    }
    let mut s = raw_start + trim_start;
    let mut e = s + trimmed.len();
    let inner = &line[s..e];
    if (inner.starts_with('"') && inner.ends_with('"') && inner.len() >= 2)
        || (inner.starts_with('\'') && inner.ends_with('\'') && inner.len() >= 2)
    {
        s += 1;
        e -= 1;
    }
    while s < e && line[s..e].starts_with('#') {
        s += 1;
    }
    let final_slice = &line[s..e];
    let final_trim_start = final_slice.len() - final_slice.trim_start().len();
    let final_trimmed = final_slice.trim();
    if final_trimmed.is_empty() {
        return;
    }
    s += final_trim_start;
    e = s + final_trimmed.len();
    out.push(FrontmatterTagSpan {
        line_number,
        line_start,
        line,
        start_in_line: s,
        end_in_line: e,
        tag: final_trimmed,
    });
}

fn push_inline_yaml_tag_spans<'a>(
    line_number: usize,
    line_start: usize,
    line: &'a str,
    after_colon: usize,
    out: &mut Vec<FrontmatterTagSpan<'a>>,
) {
    let rest = &line[after_colon..];
    let lead_ws = rest.len() - rest.trim_start().len();
    let trimmed = rest.trim();
    let mut base = after_colon + lead_ws;
    let mut end = base + trimmed.len();
    if line[base..end].starts_with('[') && line[base..end].ends_with(']') && end - base >= 2 {
        base += 1;
        end -= 1;
    }
    let content = &line[base..end];
    let mut tok_start: Option<usize> = None;
    let mut in_quote: Option<char> = None;
    for (rel, c) in content.char_indices() {
        if let Some(q) = in_quote {
            if c == q {
                in_quote = None;
            }
            continue;
        }
        if c == '"' || c == '\'' {
            if tok_start.is_none() {
                tok_start = Some(rel);
            }
            in_quote = Some(c);
            continue;
        }
        if c == ',' || c.is_whitespace() {
            if let Some(st) = tok_start.take() {
                push_yaml_scalar_tag_span(line_number, line_start, line, base + st, base + rel, out);
            }
        } else if tok_start.is_none() {
            tok_start = Some(rel);
        }
    }
    if let Some(st) = tok_start {
        push_yaml_scalar_tag_span(line_number, line_start, line, base + st, end, out);
    }
}

/// Field slots inside a token's counts: `[title, path, body]`.
pub type FieldCounts = [u16; 3];

fn count_token(buf: &str, field: usize, counts: &mut HashMap<String, FieldCounts>) {
    if buf.is_empty() {
        return;
    }
    let entry = counts.entry(buf.to_owned()).or_insert([0; 3]);
    entry[field] = entry[field].saturating_add(1);
}

fn tokenize_text_into(
    text: &str,
    field: usize,
    force_hash_prefix: bool,
    buf: &mut String,
    counts: &mut HashMap<String, FieldCounts>,
) {
    let mut preceded_by_hash = force_hash_prefix;
    for c in text.chars() {
        if c.is_alphanumeric() {
            // Fold on the fly into the reusable buffer (one allocation
            // per document instead of one per token).
            for fc in c.to_lowercase() {
                buf.push(fc);
            }
        } else {
            if !buf.is_empty() {
                count_token(buf, field, counts);
                if field == 2 && preceded_by_hash {
                    let tag = format!("#{}", buf);
                    count_token(&tag, field, counts);
                }
                buf.clear();
            }
            preceded_by_hash = field == 2 && c == '#';
        }
    }
    if !buf.is_empty() {
        count_token(buf, field, counts);
        if field == 2 && preceded_by_hash {
            let tag = format!("#{}", buf);
            count_token(&tag, field, counts);
        }
        buf.clear();
    }
}

/// Folds `body` into token frequencies.
///
/// Sanitization before splitting (idea from the reference `analyzer/sanitize.rs`,
/// reimplemented): leading YAML frontmatter is cut (except `tags:` / `tag:`
/// values, which are indexed with `#` so the `tag:` operator finds them), and
/// markdown link/image URLs `](…)` are dropped so file paths inside links do
/// not pollute the body terms. A token immediately preceded by `#` is
/// additionally indexed as `#<token>` so the `tag:` operator keeps matching
/// literal hash mentions.
pub fn tokenize_document(title: &str, rel: &str, body: &str) -> HashMap<String, FieldCounts> {
    let mut counts: HashMap<String, FieldCounts> = HashMap::new();
    let mut buf = String::new();

    let (fm_end_line, fm_tags) = frontmatter_tags(body);
    let body_after_fm = match fm_end_line {
        Some(end_line) => body_after_frontmatter_line(body, end_line),
        None => body,
    };
    let body_clean = strip_markdown_urls(body_after_fm);

    tokenize_text_into(title, 0, false, &mut buf, &mut counts);
    tokenize_text_into(rel, 1, false, &mut buf, &mut counts);
    for span in fm_tags {
        tokenize_text_into(span.tag, 2, true, &mut buf, &mut counts);
    }
    tokenize_text_into(&body_clean, 2, false, &mut buf, &mut counts);
    counts
}

/// Splits a user query term into the token units the index stores: runs of
/// alphanumeric chars, lowercased (same rule as [`tokenize_document`]).
///
/// The index has no `set-hostname` token — only `set` and `hostname` — so a
/// raw query term must be expanded this way before the postings lookup or
/// every hyphenated word comes back empty.
pub fn query_terms(term: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut buf = String::new();
    for c in term.chars() {
        if c.is_alphanumeric() {
            for fc in c.to_lowercase() {
                buf.push(fc);
            }
        } else if !buf.is_empty() {
            out.push(std::mem::take(&mut buf));
        }
    }
    if !buf.is_empty() {
        out.push(buf);
    }
    out
}

/// Splits a `tag:` query term into index tokens while keeping `#` on the first
/// alphanumeric segment so postings lookup hits only real tag tokens (`#rust`
/// instead of every plain word `rust` in the vault).
///
/// Examples:
/// - `#rust` / `rust` → `["#rust"]`
/// - `#work/rust` → `["#work", "rust"]`
/// - `#my-tag` → `["#my", "tag"]`
/// - `#` → `[]`
pub fn tag_query_terms(term: &str) -> Vec<String> {
    let bare = term.trim_start_matches('#');
    let mut parts = query_terms(bare);
    if !parts.is_empty() && bare.chars().next().is_some_and(char::is_alphanumeric) {
        parts[0].insert(0, '#');
    }
    parts
}

/// Returns the slice of `body` strictly after 0-based line `end_line`
/// (the closing `---` / `...` fence of YAML frontmatter).
fn body_after_frontmatter_line(body: &str, end_line: usize) -> &str {
    let mut offset = 0usize;
    for (idx, chunk) in body.split_inclusive('\n').enumerate() {
        offset += chunk.len();
        if idx == end_line {
            return &body[offset..];
        }
    }
    ""
}

/// Removes markdown link/image URLs: `](url)` runs are dropped so `](docs/x)`
/// does not add path tokens to the body. Link text stays.
fn strip_markdown_urls(body: &str) -> String {
    let mut out = String::with_capacity(body.len());
    let mut rest = body;
    while let Some(ix) = rest.find("](") {
        out.push_str(&rest[..ix]);
        let after_paren = &rest[ix + 2..];
        match after_paren.find(')') {
            Some(close) => {
                // Keep the bracket, drop the URL part.
                out.push(']');
                rest = &after_paren[close + 1..];
            }
            None => {
                // Unclosed bracket: keep everything verbatim.
                out.push_str(&rest[ix..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap as M;

    fn counts(map: &M<String, FieldCounts>, key: &str) -> FieldCounts {
        *map.get(key).unwrap_or(&[0; 3])
    }

    #[test]
    fn counts_per_field() {
        let t = tokenize_document("Alpha Note", "docs/alpha note.md", "alpha beta alpha");
        assert_eq!(counts(&t, "alpha"), [1, 1, 2]);
        assert_eq!(counts(&t, "beta"), [0, 0, 1]);
        assert_eq!(counts(&t, "note"), [1, 1, 0]);
    }

    #[test]
    fn frontmatter_and_link_urls_are_stripped() {
        let body = "---\ntitle: secret\n---\nsee [docs](https://example.com/x) here";
        let t = tokenize_document("", "", body);
        assert_eq!(counts(&t, "secret"), [0, 0, 0], "frontmatter dropped");
        assert_eq!(counts(&t, "example"), [0, 0, 0], "URL dropped");
        assert_eq!(counts(&t, "docs"), [0, 0, 1], "link text kept");
        assert_eq!(counts(&t, "here"), [0, 0, 1]);
    }

    #[test]
    fn hash_tokens_are_indexed_for_tags() {
        let t = tokenize_document("", "", "tag #rust here");
        assert_eq!(counts(&t, "rust"), [0, 0, 1]);
        assert_eq!(counts(&t, "#rust"), [0, 0, 1], "#token added");
        // A `#` with no token after it must not corrupt the next word.
        let t = tokenize_document("", "", "# rust");
        assert_eq!(counts(&t, "#rust"), [0, 0, 0]);
        assert_eq!(counts(&t, "rust"), [0, 0, 1]);
    }

    #[test]
    fn tag_query_terms_keep_hash_prefix_on_first_segment() {
        assert_eq!(tag_query_terms("rust"), ["#rust"]);
        assert_eq!(tag_query_terms("#rust"), ["#rust"]);
        assert_eq!(tag_query_terms("#work/rust"), ["#work", "rust"]);
        assert_eq!(tag_query_terms("#my-tag"), ["#my", "tag"]);
        assert_eq!(tag_query_terms("#Идея"), ["#идея"]);
        assert!(tag_query_terms("#").is_empty());
    }

    #[test]
    fn query_terms_split_like_the_index() {
        assert_eq!(query_terms("set-hostname"), ["set", "hostname"]);
        assert_eq!(query_terms("Имя-Файла"), ["имя", "файла"]);
        assert_eq!(query_terms("#tag"), ["tag"]);
        assert!(query_terms("--").is_empty());
    }

    #[test]
    fn trailing_hash_tag_at_eof_is_indexed() {
        let t = tokenize_document("", "", "ends with #rust");
        assert_eq!(counts(&t, "rust"), [0, 0, 1]);
        assert_eq!(counts(&t, "#rust"), [0, 0, 1]);
    }

    #[test]
    fn frontmatter_tags_are_indexed_without_other_properties() {
        let body = "---\ntitle: secret\naliases: [hidden]\ntags:\n  - rust\n  - \"work/alpha\"\n---\nbody text";
        let t = tokenize_document("", "", body);
        assert_eq!(counts(&t, "secret"), [0, 0, 0], "title stays stripped");
        assert_eq!(counts(&t, "hidden"), [0, 0, 0], "aliases stay stripped");
        assert_eq!(counts(&t, "rust"), [0, 0, 1]);
        assert_eq!(counts(&t, "#rust"), [0, 0, 1]);
        assert_eq!(counts(&t, "work"), [0, 0, 1]);
        assert_eq!(counts(&t, "#work"), [0, 0, 1]);
        assert_eq!(counts(&t, "alpha"), [0, 0, 1]);
    }

    #[test]
    fn single_char_tokens_are_kept() {
        let t = tokenize_document("", "", "a b a");
        assert_eq!(counts(&t, "a"), [0, 0, 2]);
        assert_eq!(counts(&t, "b"), [0, 0, 1]);
    }
}
