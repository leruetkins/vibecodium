//! Extracts note links from markdown text for the wiki index.

use crate::markdown::{percent_decode, CodeScanner};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LinkKind {
    Wiki,
    Markdown,
}

impl LinkKind {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Wiki => "wiki",
            Self::Markdown => "markdown",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ParsedLink {
    pub(crate) target: String,
    pub(crate) anchor: String,
    pub(crate) kind: LinkKind,
    pub(crate) byte_offset: usize,
    pub(crate) offset_utf16: usize,
}

/// Splits `target#anchor` and decodes percent escapes in both parts.
fn split_target(raw: &str) -> (String, String) {
    let (path, anchor) = match raw.split_once('#') {
        Some((path, anchor)) => (path, anchor),
        None => (raw, ""),
    };
    (percent_decode(path.trim()), percent_decode(anchor.trim()))
}

fn advance_to(line: &str, utf16: &mut usize, consumed: &mut usize, to: usize) {
    if to > *consumed && to <= line.len() && line.is_char_boundary(to) {
        *utf16 += line[*consumed..to].encode_utf16().count();
        *consumed = to;
    }
}

fn escaped(bytes: &[u8], at: usize) -> bool {
    let mut start = at;
    while start > 0 && bytes[start - 1] == b'\\' {
        start -= 1;
    }
    (at - start) % 2 == 1
}

fn markdown_target(url: &str) -> Option<(String, String)> {
    let clean = crate::markdown::clean_link_url(url);
    if clean.starts_with("https://")
        || clean.starts_with("http://")
        || clean.starts_with("mailto:")
        || clean.contains("://")
        || clean.starts_with('#')
    {
        return None;
    }
    let (target, anchor) = split_target(&clean);
    if target.is_empty() {
        return None;
    }
    let name = target.rsplit(['/', '\\']).next().unwrap_or(&target);
    if let Some((_, ext)) = name.rsplit_once('.') {
        if !ext.eq_ignore_ascii_case("md")
            && !ext.eq_ignore_ascii_case("markdown")
            && !ext.eq_ignore_ascii_case("txt")
        {
            return None;
        }
    }
    Some((target, anchor))
}

/// Parses `[[target#anchor|alias]]` and `[label](target)` links, skipping
/// fenced/inline code, embeds, escapes and external targets. Offsets are
/// absolute in `text`: bytes for editing, UTF-16 for LSP-style consumers.
pub(crate) fn extract_links(text: &str) -> Vec<ParsedLink> {
    let mut out = Vec::new();
    let mut fences = CodeScanner::new();
    let mut tilde_fence = false;
    let mut line_start = 0usize;
    let mut utf16_before = 0usize;

    for raw_line in text.split_inclusive('\n') {
        scan_line(
            raw_line,
            line_start,
            utf16_before,
            &mut fences,
            &mut tilde_fence,
            &mut out,
        );
        line_start += raw_line.len();
        utf16_before += raw_line.encode_utf16().count();
    }

    out
}

/// Streaming twin of [`extract_links`]: reads line by line so a huge note is
/// never materialized as one `String`. Offsets match [`extract_links`] for the
/// same text.
pub(crate) fn extract_links_reader<R: std::io::BufRead>(
    mut reader: R,
) -> std::io::Result<Vec<ParsedLink>> {
    let mut out = Vec::new();
    let mut fences = CodeScanner::new();
    let mut tilde_fence = false;
    let mut line_start = 0usize;
    let mut utf16_before = 0usize;
    let mut raw_line = String::new();

    loop {
        raw_line.clear();
        if reader.read_line(&mut raw_line)? == 0 {
            break;
        }
        scan_line(
            &raw_line,
            line_start,
            utf16_before,
            &mut fences,
            &mut tilde_fence,
            &mut out,
        );
        line_start += raw_line.len();
        utf16_before += raw_line.encode_utf16().count();
    }

    Ok(out)
}

fn scan_line(
    raw_line: &str,
    line_start: usize,
    utf16_before: usize,
    fences: &mut CodeScanner,
    tilde_fence: &mut bool,
    out: &mut Vec<ParsedLink>,
) {
    let line = raw_line
        .strip_suffix('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .unwrap_or(raw_line);
    let fence = fences.step(line);
    let trimmed = line.trim_start();
    if trimmed.starts_with("~~~") {
        *tilde_fence = !*tilde_fence;
    }
    let in_code = fence.is_some() || *tilde_fence;

    if !in_code {
        let bytes = line.as_bytes();
        let mut i = 0usize;
        let mut utf16 = 0usize;
        let mut consumed = 0usize;
        let mut inline_code = false;

        while i < bytes.len() {
            let b = bytes[i];
            if b == b'\\' && i + 1 < bytes.len() {
                advance_to(line, &mut utf16, &mut consumed, (i + 2).min(bytes.len()));
                i += 2;
                continue;
            }
            if b == b'`' && !escaped(bytes, i) {
                inline_code = !inline_code;
                advance_to(line, &mut utf16, &mut consumed, i + 1);
                i += 1;
                continue;
            }
            if inline_code {
                advance_to(line, &mut utf16, &mut consumed, i + 1);
                i += 1;
                continue;
            }

            if b == b'!' && i + 2 < bytes.len() && bytes[i + 1] == b'[' && bytes[i + 2] == b'[' {
                let end = line[i + 3..]
                    .find("]]")
                    .map(|rel| i + 3 + rel + 2)
                    .unwrap_or(bytes.len());
                advance_to(line, &mut utf16, &mut consumed, end);
                i = end;
                continue;
            }

            if b == b'[' && i + 1 < bytes.len() && bytes[i + 1] == b'[' {
                if let Some(rel) = line[i + 2..].find("]]") {
                    let close = i + 2 + rel;
                    let inner = &line[i + 2..close];
                    let raw = inner.split('|').next().unwrap_or("").trim();
                    let (target, anchor) = split_target(raw);
                    if !target.is_empty() {
                        let at = i + 2;
                        advance_to(line, &mut utf16, &mut consumed, at);
                        out.push(ParsedLink {
                            target,
                            anchor,
                            kind: LinkKind::Wiki,
                            byte_offset: line_start + at,
                            offset_utf16: utf16_before + utf16,
                        });
                    }
                    advance_to(line, &mut utf16, &mut consumed, close + 2);
                    i = close + 2;
                    continue;
                }
            }

            if b == b'[' && !escaped(bytes, i) && (i == 0 || bytes[i - 1] != b'!') {
                let mut close = i + 1;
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
                        let at = close + 2;
                        if let Some((target, anchor)) = markdown_target(&line[at..end]) {
                            advance_to(line, &mut utf16, &mut consumed, at);
                            out.push(ParsedLink {
                                target,
                                anchor,
                                kind: LinkKind::Markdown,
                                byte_offset: line_start + at,
                                offset_utf16: utf16_before + utf16,
                            });
                        }
                        advance_to(line, &mut utf16, &mut consumed, end + 1);
                        i = end + 1;
                        continue;
                    }
                }
            }

            advance_to(line, &mut utf16, &mut consumed, i + 1);
            i += 1;
        }
    }
}

/// Vault-relative key used to match a link target to a note path.
pub(crate) fn relative_key(path: &str) -> String {
    let path = path.replace('\\', "/");
    let path = path.trim_start_matches("./").trim_end_matches('/').to_lowercase();
    path.strip_suffix(".markdown")
        .or_else(|| path.strip_suffix(".md"))
        .or_else(|| path.strip_suffix(".txt"))
        .unwrap_or(&path)
        .to_string()
}

/// File-stem key without folder prefix, used for shortest-link matching.
pub(crate) fn short_key(path: &str) -> String {
    let rel = relative_key(path);
    rel.rsplit('/').next().unwrap_or(&rel).to_string()
}
