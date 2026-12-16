//! Flexible date extraction from daily note filenames and subfolders.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use time::{Date, Month};

use crate::settings::{daily_note_file_stem, normalize_vault_relative};
use crate::state::FileNode;

const MIN_YEAR: i32 = 1900;
const MAX_YEAR: i32 = 2100;

/// Builds a map from calendar `Date` to matching markdown note paths inside `daily_folder`.
///
/// Returns an empty map when `daily_folder` is blank/unconfigured so dots are never
/// shown until the user explicitly chooses a daily-notes folder in Templates settings.
pub fn build_daily_notes_index(
    workspace_path: Option<&Path>,
    file_tree: &[FileNode],
    daily_folder: &str,
    daily_format: &str,
) -> HashMap<Date, Vec<PathBuf>> {
    let mut index: HashMap<Date, Vec<PathBuf>> = HashMap::new();
    let Some(ws) = workspace_path else {
        return index;
    };
    let norm_folder = normalize_vault_relative(daily_folder);
    if norm_folder.is_empty() {
        return index;
    }

    let prefer_mdy = format_prefers_mdy(daily_format);
    let folder_prefix = format!("{norm_folder}/");
    let mut md_files: Vec<(String, PathBuf)> = Vec::new();
    collect_files_in_daily_folder(ws, file_tree, &folder_prefix, &mut md_files);

    for (rel_inside_daily, abs_path) in md_files {
        if let Some(date) = parse_date_from_relative_path_with_pref(
            &rel_inside_daily,
            daily_format,
            prefer_mdy,
        ) {
            index.entry(date).or_default().push(abs_path);
        }
    }

    // Prioritize the file whose stem matches the active configured format for that date.
    for (date, paths) in &mut index {
        if paths.len() > 1 {
            let dt = time::OffsetDateTime::new_utc(*date, time::Time::MIDNIGHT);
            let canonical_stem = daily_note_file_stem(daily_format, dt);
            paths.sort_by(|a, b| {
                let a_match = a
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .is_some_and(|s| s.eq_ignore_ascii_case(&canonical_stem));
                let b_match = b
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .is_some_and(|s| s.eq_ignore_ascii_case(&canonical_stem));
                b_match.cmp(&a_match).then_with(|| a.cmp(b))
            });
        }
    }

    index
}

fn collect_files_in_daily_folder(
    workspace_path: &Path,
    nodes: &[FileNode],
    folder_prefix: &str,
    out: &mut Vec<(String, PathBuf)>,
) {
    for node in nodes {
        match node {
            FileNode::Folder { path, children, .. } => {
                // Prune subtrees that cannot possibly intersect `folder_prefix`.
                if let Some(rel) = relative_forward_slashes(workspace_path, path) {
                    let rel_slash = format!("{rel}/");
                    if paths_can_overlap(&rel_slash, folder_prefix) {
                        collect_files_in_daily_folder(workspace_path, children, folder_prefix, out);
                    }
                } else {
                    collect_files_in_daily_folder(workspace_path, children, folder_prefix, out);
                }
            }
            FileNode::File { name, path } => {
                if !name.to_ascii_lowercase().ends_with(".md") {
                    continue;
                }
                let Some(rel) = relative_forward_slashes(workspace_path, path) else {
                    continue;
                };
                if let Some(inside) = strip_folder_prefix(&rel, folder_prefix) {
                    out.push((inside.to_string(), path.clone()));
                }
            }
        }
    }
}

fn relative_forward_slashes(base: &Path, target: &Path) -> Option<String> {
    let rel = target.strip_prefix(base).ok()?;
    let mut parts = Vec::new();
    for comp in rel.components() {
        if let std::path::Component::Normal(s) = comp {
            parts.push(s.to_string_lossy().into_owned());
        }
    }
    Some(parts.join("/"))
}

fn paths_can_overlap(folder_rel_slash: &str, target_prefix: &str) -> bool {
    if cfg!(windows) {
        let a = folder_rel_slash.to_lowercase();
        let b = target_prefix.to_lowercase();
        a.starts_with(&b) || b.starts_with(&a)
    } else {
        folder_rel_slash.starts_with(target_prefix) || target_prefix.starts_with(folder_rel_slash)
    }
}

fn strip_folder_prefix<'a>(rel: &'a str, folder_prefix: &str) -> Option<&'a str> {
    if cfg!(windows) {
        let prefix_len = folder_prefix.len();
        if rel.len() > prefix_len
            && rel.is_char_boundary(prefix_len)
            && rel[..prefix_len].eq_ignore_ascii_case(folder_prefix)
        {
            return Some(&rel[prefix_len..]);
        }
        None
    } else {
        rel.strip_prefix(folder_prefix)
    }
}

/// Parses a `Date` from a markdown path relative to the daily-notes folder
/// (e.g., `"2026/2026-05-12.md"`, `"2025/05/12.md"`, `"12.05.2026 - Note.md"`).
pub fn parse_date_from_relative_path(rel_path: &str, configured_format: &str) -> Option<Date> {
    let prefer_mdy = format_prefers_mdy(configured_format);
    parse_date_from_relative_path_with_pref(rel_path, configured_format, prefer_mdy)
}

fn parse_date_from_relative_path_with_pref(
    rel_path: &str,
    configured_format: &str,
    prefer_mdy: bool,
) -> Option<Date> {
    let norm = rel_path.replace('\\', "/");
    let parts: Vec<&str> = norm.split('/').filter(|s| !s.is_empty()).collect();
    let filename = *parts.last()?;
    let stem = filename
        .strip_suffix(".md")
        .or_else(|| filename.strip_suffix(".MD"))
        .unwrap_or(filename)
        .trim();
    if stem.is_empty() {
        return None;
    }
    let parent_dirs = &parts[..parts.len().saturating_sub(1)];

    // 1. Exact match against the user's configured daily-note format.
    if !configured_format.trim().is_empty() {
        if let Some(date) = match_configured_format(stem, configured_format, parent_dirs) {
            return Some(date);
        }
    }

    // 2. Full date in the filename stem (any common separator or month name).
    if let Some(date) = parse_full_date_from_text(stem, prefer_mdy) {
        return Some(date);
    }

    // 3. Full YYYY/MM/DD path across subfolders + filename (e.g. `2026/05/12.md`).
    if let Some(date) = parse_date_with_subfolders(parent_dirs, stem, prefer_mdy) {
        return Some(date);
    }

    None
}

fn format_prefers_mdy(format: &str) -> bool {
    let y_pos = format.find("{{YYYY}}").or_else(|| format.find("{{YY}}"));
    let m_pos = format
        .find("{{MM}}")
        .or_else(|| format.find("{{M}}"))
        .or_else(|| format.find("{{MMM}}"))
        .or_else(|| format.find("{{MMMM}}"));
    let d_pos = format
        .find("{{DD}}")
        .or_else(|| format.find("{{D}}"))
        .or_else(|| format.find("{{Do}}"));
    match (m_pos, d_pos) {
        (Some(m), Some(d)) => m < d && y_pos.is_none_or(|y| m < y),
        _ => false,
    }
}

fn match_configured_format(stem: &str, format: &str, parent_dirs: &[&str]) -> Option<Date> {
    let mut fmt_rest = format.trim();
    if let Some(stripped) = fmt_rest
        .strip_suffix(".md")
        .or_else(|| fmt_rest.strip_suffix(".MD"))
    {
        fmt_rest = stripped;
    }

    let mut s_rest = stem;
    let mut year: Option<i32> = None;
    let mut month: Option<u8> = None;
    let mut day: Option<u8> = None;

    while let Some(open) = fmt_rest.find("{{") {
        let lit = sanitize_format_literal(&fmt_rest[..open]);
        if !s_rest.starts_with(&lit) {
            return None;
        }
        s_rest = &s_rest[lit.len()..];
        let after = &fmt_rest[open + 2..];
        let close = after.find("}}")?;
        let token = &after[..close];
        fmt_rest = &after[close + 2..];

        match token {
            "YYYY" => {
                let (val, rem) = take_exact_digits(s_rest, 4)?;
                year = Some(val as i32);
                s_rest = rem;
            }
            "YY" => {
                let (val, rem) = take_exact_digits(s_rest, 2)?;
                let y = if val <= 79 { 2000 + val as i32 } else { 1900 + val as i32 };
                year = Some(y);
                s_rest = rem;
            }
            "MM" => {
                let (val, rem) = take_exact_digits(s_rest, 2)?;
                month = Some(val as u8);
                s_rest = rem;
            }
            "M" => {
                let (val, rem) = take_1_or_2_digits(s_rest)?;
                month = Some(val as u8);
                s_rest = rem;
            }
            "DD" => {
                let (val, rem) = take_exact_digits(s_rest, 2)?;
                day = Some(val as u8);
                s_rest = rem;
            }
            "D" => {
                let (val, rem) = take_1_or_2_digits(s_rest)?;
                day = Some(val as u8);
                s_rest = rem;
            }
            "Do" => {
                let (val, rem) = take_1_or_2_digits(s_rest)?;
                day = Some(val as u8);
                let rem = rem
                    .strip_prefix("st")
                    .or_else(|| rem.strip_prefix("nd"))
                    .or_else(|| rem.strip_prefix("rd"))
                    .or_else(|| rem.strip_prefix("th"))?;
                s_rest = rem;
            }
            "MMMM" | "MMM" => {
                let (m, rem) = take_month_name_prefix(s_rest)?;
                month = Some(m);
                s_rest = rem;
            }
            "HH" | "hh" | "mm" | "ss" | "WW" | "dd" => {
                let (_, rem) = take_alpha_or_digits(s_rest, 2)?;
                s_rest = rem;
            }
            "H" | "h" | "m" | "s" | "W" | "d" => {
                let (_, rem) = take_1_or_2_digits(s_rest)?;
                s_rest = rem;
            }
            "dddd" | "ddd" => {
                let (_, rem) = take_word_prefix(s_rest)?;
                s_rest = rem;
            }
            "A" | "a" => {
                if s_rest.len() >= 2
                    && (s_rest[..2].eq_ignore_ascii_case("am")
                        || s_rest[..2].eq_ignore_ascii_case("pm"))
                {
                    s_rest = &s_rest[2..];
                } else {
                    return None;
                }
            }
            _ => return None,
        }
    }

    let tail_lit = sanitize_format_literal(fmt_rest);
    if s_rest != tail_lit {
        return None;
    }

    let y = year.or_else(|| extract_year_from_folders(parent_dirs))?;
    let m = month.or_else(|| extract_month_from_folders(parent_dirs))?;
    let d = day?;
    make_valid_date(y, m as u32, d as u32)
}

fn sanitize_format_literal(lit: &str) -> String {
    lit.chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '-',
            c if c.is_control() => '-',
            c => c,
        })
        .collect()
}

fn take_exact_digits(s: &str, count: usize) -> Option<(u32, &str)> {
    let bytes = s.as_bytes();
    if bytes.len() < count {
        return None;
    }
    if !bytes[..count].iter().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let val = s[..count].parse::<u32>().ok()?;
    Some((val, &s[count..]))
}

fn take_1_or_2_digits(s: &str) -> Option<(u32, &str)> {
    let bytes = s.as_bytes();
    if bytes.is_empty() || !bytes[0].is_ascii_digit() {
        return None;
    }
    let len = if bytes.len() >= 2 && bytes[1].is_ascii_digit() {
        2
    } else {
        1
    };
    let val = s[..len].parse::<u32>().ok()?;
    Some((val, &s[len..]))
}

fn take_alpha_or_digits(s: &str, count: usize) -> Option<(&str, &str)> {
    let mut end = 0;
    for (idx, (_, ch)) in s.char_indices().enumerate() {
        if idx == count {
            return Some((&s[..end], &s[end..]));
        }
        if !ch.is_alphanumeric() {
            return None;
        }
        end += ch.len_utf8();
    }
    if s.chars().count() == count {
        Some((s, ""))
    } else {
        None
    }
}

fn take_word_prefix(s: &str) -> Option<(&str, &str)> {
    let mut end = 0;
    for (_, ch) in s.char_indices() {
        if ch.is_alphabetic() {
            end += ch.len_utf8();
        } else {
            break;
        }
    }
    if end == 0 {
        None
    } else {
        Some((&s[..end], &s[end..]))
    }
}

fn take_month_name_prefix(s: &str) -> Option<(u8, &str)> {
    let (word, rem) = take_word_prefix(s)?;
    let month = parse_month_name(word)?;
    Some((month, rem))
}

#[derive(Debug, Clone)]
enum Token {
    Num { value: u32, digits: usize },
    Word(String),
    Sep(char),
}

fn tokenize(text: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if ch.is_ascii_digit() {
            let start = i;
            let mut val: u32 = 0;
            let mut overflow = false;
            while i < chars.len() && chars[i].is_ascii_digit() {
                if let Some(next) = val
                    .checked_mul(10)
                    .and_then(|v| v.checked_add(chars[i] as u32 - '0' as u32))
                {
                    val = next;
                } else {
                    overflow = true;
                }
                i += 1;
            }
            if !overflow {
                tokens.push(Token::Num {
                    value: val,
                    digits: i - start,
                });
            }
        } else if ch.is_alphabetic() {
            let start = i;
            while i < chars.len() && chars[i].is_alphabetic() {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            tokens.push(Token::Word(word));
        } else {
            tokens.push(Token::Sep(ch));
            i += 1;
        }
    }
    tokens
}

fn is_date_sep(token: &Token) -> bool {
    matches!(token, Token::Sep('-' | '.' | '_' | '/' | ' '))
}

fn parse_full_date_from_text(text: &str, prefer_mdy: bool) -> Option<Date> {
    let tokens = tokenize(text);

    // A. `YYYY <sep> M <sep> D`
    for i in 0..tokens.len() {
        if let (
            Some(Token::Num { value: y, digits: 4 }),
            Some(s1),
            Some(Token::Num { value: m, digits: 1 | 2 }),
            Some(s2),
            Some(Token::Num { value: d, digits: 1 | 2 }),
        ) = (
            tokens.get(i),
            tokens.get(i + 1),
            tokens.get(i + 2),
            tokens.get(i + 3),
            tokens.get(i + 4),
        ) {
            if is_date_sep(s1) && is_date_sep(s2) {
                if let Some(date) = make_valid_date(*y as i32, *m, *d) {
                    return Some(date);
                }
            }
        }
    }

    // B. `A <sep> B <sep> YYYY` (DD.MM.YYYY / DD-MM-YYYY / MM-DD-YYYY)
    for i in 0..tokens.len() {
        if let (
            Some(Token::Num { value: a, digits: 1 | 2 }),
            Some(s1),
            Some(Token::Num { value: b, digits: 1 | 2 }),
            Some(s2),
            Some(Token::Num { value: y, digits: 4 }),
        ) = (
            tokens.get(i),
            tokens.get(i + 1),
            tokens.get(i + 2),
            tokens.get(i + 3),
            tokens.get(i + 4),
        ) {
            if is_date_sep(s1) && is_date_sep(s2) {
                if let Some(date) = resolve_two_numbers_with_year(*y as i32, *a, *b, prefer_mdy) {
                    return Some(date);
                }
            }
        }
    }

    // C. Month-name formats (`12 May 2026`, `May 12, 2026`, `2026 May 12`, `12 мая 2026`)
    if let Some(date) = parse_month_name_full_date(&tokens) {
        return Some(date);
    }

    // D. Compact 8-digit `YYYYMMDD`
    for token in &tokens {
        if let Token::Num { value, digits: 8 } = token {
            let y = (value / 10_000) as i32;
            let m = (value / 100) % 100;
            let d = value % 100;
            if let Some(date) = make_valid_date(y, m, d) {
                return Some(date);
            }
        }
    }

    None
}

fn parse_month_name_full_date(tokens: &[Token]) -> Option<Date> {
    // Strip separator/comma noise into compact non-punctuation tokens for month-name patterns.
    let compact: Vec<&Token> = tokens
        .iter()
        .filter(|t| !matches!(t, Token::Sep(' ' | '-' | '.' | '_' | ',' | '/')))
        .collect();

    for i in 0..compact.len() {
        // `D Month YYYY`
        if let (
            Some(Token::Num { value: d, digits: 1 | 2 }),
            Some(Token::Word(w)),
            Some(Token::Num { value: y, digits: 4 }),
        ) = (compact.get(i), compact.get(i + 1), compact.get(i + 2))
        {
            if let Some(m) = parse_month_name(w) {
                if let Some(date) = make_valid_date(*y as i32, m as u32, *d) {
                    return Some(date);
                }
            }
        }

        // `Month D YYYY`
        if let (
            Some(Token::Word(w)),
            Some(Token::Num { value: d, digits: 1 | 2 }),
            Some(Token::Num { value: y, digits: 4 }),
        ) = (compact.get(i), compact.get(i + 1), compact.get(i + 2))
        {
            if let Some(m) = parse_month_name(w) {
                if let Some(date) = make_valid_date(*y as i32, m as u32, *d) {
                    return Some(date);
                }
            }
        }

        // `YYYY Month D`
        if let (
            Some(Token::Num { value: y, digits: 4 }),
            Some(Token::Word(w)),
            Some(Token::Num { value: d, digits: 1 | 2 }),
        ) = (compact.get(i), compact.get(i + 1), compact.get(i + 2))
        {
            if let Some(m) = parse_month_name(w) {
                if let Some(date) = make_valid_date(*y as i32, m as u32, *d) {
                    return Some(date);
                }
            }
        }
    }

    None
}

fn parse_date_with_subfolders(
    parent_dirs: &[&str],
    stem: &str,
    prefer_mdy: bool,
) -> Option<Date> {
    let year = extract_year_from_folders(parent_dirs)?;
    let stem_tokens = tokenize(stem);

    // 1. Subfolder supplies Year; filename supplies Month + Day (`05-12`, `12.05`, `12 мая`, `May 12`).
    for i in 0..stem_tokens.len() {
        if let (
            Some(Token::Num { value: a, digits: 1 | 2 }),
            Some(sep),
            Some(Token::Num { value: b, digits: 1 | 2 }),
        ) = (stem_tokens.get(i), stem_tokens.get(i + 1), stem_tokens.get(i + 2))
        {
            if is_date_sep(sep) {
                if let Some(date) = resolve_two_numbers_with_year(year, *a, *b, prefer_mdy) {
                    return Some(date);
                }
            }
        }
    }

    let compact: Vec<&Token> = stem_tokens
        .iter()
        .filter(|t| !matches!(t, Token::Sep(' ' | '-' | '.' | '_' | ',')))
        .collect();
    for i in 0..compact.len() {
        if let (Some(Token::Num { value: d, digits: 1 | 2 }), Some(Token::Word(w))) =
            (compact.get(i), compact.get(i + 1))
        {
            if let Some(m) = parse_month_name(w) {
                if let Some(date) = make_valid_date(year, m as u32, *d) {
                    return Some(date);
                }
            }
        }
        if let (Some(Token::Word(w)), Some(Token::Num { value: d, digits: 1 | 2 })) =
            (compact.get(i), compact.get(i + 1))
        {
            if let Some(m) = parse_month_name(w) {
                if let Some(date) = make_valid_date(year, m as u32, *d) {
                    return Some(date);
                }
            }
        }
    }

    // 2. Subfolders supply Year and Month (e.g., `2026/05/12.md`); filename supplies Day.
    if let Some(month) = extract_month_from_folders(parent_dirs) {
        if let Some(Token::Num { value: d, digits: 1 | 2 }) = stem_tokens.first() {
            if let Some(date) = make_valid_date(year, month as u32, *d) {
                return Some(date);
            }
        }
    }

    None
}

fn extract_year_from_folders(parent_dirs: &[&str]) -> Option<i32> {
    for dir in parent_dirs.iter().rev() {
        for token in tokenize(dir) {
            if let Token::Num { value, digits: 4 } = token {
                let y = value as i32;
                if (MIN_YEAR..=MAX_YEAR).contains(&y) {
                    return Some(y);
                }
            }
        }
    }
    None
}

fn extract_month_from_folders(parent_dirs: &[&str]) -> Option<u8> {
    // Check innermost folder first for a month name or 1..=12 numeric segment (e.g. `05`, `2026-05`, `05 May`).
    for dir in parent_dirs.iter().rev() {
        let tokens = tokenize(dir);
        for token in &tokens {
            if let Token::Word(w) = token {
                if let Some(m) = parse_month_name(w) {
                    return Some(m);
                }
            }
        }
        for token in &tokens {
            if let Token::Num { value, digits: 1 | 2 } = token {
                if (1..=12).contains(value) {
                    return Some(*value as u8);
                }
            }
        }
    }
    None
}

fn resolve_two_numbers_with_year(
    year: i32,
    a: u32,
    b: u32,
    prefer_mdy: bool,
) -> Option<Date> {
    if prefer_mdy {
        make_valid_date(year, a, b).or_else(|| make_valid_date(year, b, a))
    } else {
        make_valid_date(year, b, a).or_else(|| make_valid_date(year, a, b))
    }
}

fn make_valid_date(year: i32, month: u32, day: u32) -> Option<Date> {
    if !(MIN_YEAR..=MAX_YEAR).contains(&year) {
        return None;
    }
    let m_u8 = u8::try_from(month).ok()?;
    let d_u8 = u8::try_from(day).ok()?;
    let m = Month::try_from(m_u8).ok()?;
    Date::from_calendar_date(year, m, d_u8).ok()
}

fn parse_month_name(word: &str) -> Option<u8> {
    let lower = word.to_lowercase();
    let month = match lower.as_str() {
        "january" | "jan" | "январь" | "января" | "янв" => 1,
        "february" | "feb" | "февраль" | "февраля" | "фев" => 2,
        "march" | "mar" | "март" | "марта" | "мар" => 3,
        "april" | "apr" | "апрель" | "апреля" | "апр" => 4,
        "may" | "май" | "мая" => 5,
        "june" | "jun" | "июнь" | "июня" | "июн" => 6,
        "july" | "jul" | "июль" | "июля" | "июл" => 7,
        "august" | "aug" | "август" | "августа" | "авг" => 8,
        "september" | "sep" | "sept" | "сентябрь" | "сентября" | "сен" | "сент" => 9,
        "october" | "oct" | "октябрь" | "октября" | "окт" => 10,
        "november" | "nov" | "ноябрь" | "ноября" | "ноя" => 11,
        "december" | "dec" | "декабрь" | "декабря" | "дек" => 12,
        _ => return None,
    };
    Some(month)
}
