use gpui::Rgba;
use std::collections::{HashMap, HashSet};

const MAX_CSS_BYTES: usize = 2_000_000;

/// Result of resolving an Obsidian `theme.css` for a given appearance.
#[derive(Clone, Debug)]
pub struct CssResolveResult {
    pub theme: crate::theme::Theme,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug)]
struct Chosen {
    specificity: u32,
    order: usize,
    value: String,
}

/// Resolves an Obsidian `theme.css` into a [`crate::theme::Theme`] for `is_dark`.
pub fn resolve_theme_css(css: &str, is_dark: bool) -> CssResolveResult {
    let mut warnings = Vec::new();
    let truncated = if css.len() > MAX_CSS_BYTES {
        warnings.push(format!(
            "Theme is larger than {} MB; only its root tokens were read.",
            MAX_CSS_BYTES / 1_000_000
        ));
        let mut end = MAX_CSS_BYTES;
        while end > 0 && !css.is_char_boundary(end) {
            end -= 1;
        }
        &css[..end]
    } else {
        css
    };

    let source = strip_comments(truncated);
    let mut chosen: HashMap<String, Chosen> = HashMap::new();
    let mut order = 0usize;
    let mut skipped_dom_rules = 0usize;

    parse_block(&source, is_dark, &mut chosen, &mut order, &mut skipped_dom_rules);

    if chosen.is_empty() {
        warnings.push("No root theme variables were found; the built-in palette is used.".to_string());
    }
    if skipped_dom_rules > 0 {
        warnings.push(format!(
            "{skipped_dom_rules} rules target Obsidian-only selectors and were skipped."
        ));
    }

    let mut merged = base_variables(is_dark);
    for (k, v) in chosen {
        merged.insert(k, v.value);
    }

    let mut resolved = HashMap::with_capacity(merged.len());
    for key in merged.keys() {
        let mut visiting = HashSet::new();
        if let Some(val) = resolve_var_expr(key, &merged, &mut visiting, 0) {
            if !val.trim().is_empty() {
                resolved.insert(key.clone(), val);
            }
        }
    }

    let base = if is_dark {
        crate::theme::Theme::obsidian_dark()
    } else {
        crate::theme::Theme::obsidian_light()
    };
    let theme = build_theme(&resolved, is_dark, base);
    CssResolveResult { theme, warnings }
}

/// Collapses duplicate light/dark skipped-rule warnings into a single summary.
pub fn collapse_warnings(warnings: &[String]) -> Vec<String> {
    let mut max_skipped = 0usize;
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for w in warnings {
        if let Some(count) = parse_skipped_count(w) {
            max_skipped = max_skipped.max(count);
        } else if seen.insert(w.clone()) {
            out.push(w.clone());
        }
    }
    if max_skipped > 0 {
        out.push(format!(
            "{max_skipped} rules target Obsidian-only selectors and were skipped."
        ));
    }
    out
}

fn parse_skipped_count(w: &str) -> Option<usize> {
    let rest = w.strip_suffix(" rules target Obsidian-only selectors and were skipped.")?;
    rest.trim().parse::<usize>().ok()
}

fn strip_comments(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let bytes = css.as_bytes();
    let mut i = 0;
    let mut quote: Option<u8> = None;
    while i < bytes.len() {
        if let Some(q) = quote {
            out.push(bytes[i] as char);
            if bytes[i] == b'\\' && i + 1 < bytes.len() {
                i += 1;
                out.push(bytes[i] as char);
            } else if bytes[i] == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        if bytes[i] == b'"' || bytes[i] == b'\'' {
            quote = Some(bytes[i]);
            out.push(bytes[i] as char);
            i += 1;
            continue;
        }
        if bytes[i] == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            continue;
        }
        // Preserve multi-byte UTF-8 safely
        let ch = css[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn parse_block(
    css: &str,
    is_dark: bool,
    chosen: &mut HashMap<String, Chosen>,
    order: &mut usize,
    skipped_dom_rules: &mut usize,
) {
    let bytes = css.as_bytes();
    let mut i = 0;
    let len = bytes.len();

    while i < len {
        while i < len && (bytes[i].is_ascii_whitespace() || bytes[i] == b';') {
            i += 1;
        }
        if i >= len {
            break;
        }

        // Read header up to '{' or ';'
        let start = i;
        let mut quote: Option<u8> = None;
        let mut paren_depth = 0usize;
        let mut found_brace = false;
        while i < len {
            let b = bytes[i];
            if let Some(q) = quote {
                if b == b'\\' && i + 1 < len {
                    i += 2;
                    continue;
                }
                if b == q {
                    quote = None;
                }
                i += 1;
                continue;
            }
            match b {
                b'"' | b'\'' => quote = Some(b),
                b'(' => paren_depth += 1,
                b')' => paren_depth = paren_depth.saturating_sub(1),
                b'{' if paren_depth == 0 => {
                    found_brace = true;
                    break;
                }
                b';' if paren_depth == 0 => {
                    break;
                }
                _ => {}
            }
            i += 1;
        }

        let header = css[start..i].trim();
        if !found_brace {
            i += 1;
            continue;
        }

        // Find matching '}'
        let body_start = i + 1;
        let mut depth = 1usize;
        i = body_start;
        quote = None;
        while i < len && depth > 0 {
            let b = bytes[i];
            if let Some(q) = quote {
                if b == b'\\' && i + 1 < len {
                    i += 2;
                    continue;
                }
                if b == q {
                    quote = None;
                }
                i += 1;
                continue;
            }
            match b {
                b'"' | b'\'' => quote = Some(b),
                b'{' => depth += 1,
                b'}' => depth -= 1,
                _ => {}
            }
            i += 1;
        }
        let body_end = if depth == 0 { i - 1 } else { len };
        let body = &css[body_start..body_end];

        if header.starts_with('@') {
            let lower = header.to_ascii_lowercase();
            if lower.starts_with("@media") {
                if media_matches(&lower, is_dark) {
                    parse_block(body, is_dark, chosen, order, skipped_dom_rules);
                }
            } else if lower.starts_with("@supports") || lower.starts_with("@layer") {
                parse_block(body, is_dark, chosen, order, skipped_dom_rules);
            }
        } else if let Some(spec) = match_root_selectors(header, is_dark) {
            extract_custom_properties(body, spec, chosen, order);
        } else if !header.is_empty() && match_root_selectors(header, !is_dark).is_none() {
            *skipped_dom_rules += 1;
        }
    }
}

fn media_matches(header_lower: &str, is_dark: bool) -> bool {
    if header_lower.contains("prefers-color-scheme: dark")
        || header_lower.contains("prefers-color-scheme:dark")
    {
        return is_dark;
    }
    if header_lower.contains("prefers-color-scheme: light")
        || header_lower.contains("prefers-color-scheme:light")
    {
        return !is_dark;
    }
    if header_lower.contains("print") && !header_lower.contains("screen") {
        return false;
    }
    true
}

fn match_root_selectors(selector_list: &str, is_dark: bool) -> Option<u32> {
    let mut best: Option<u32> = None;
    for sel in selector_list.split(',') {
        if let Some(spec) = match_single_root_selector(sel.trim(), is_dark) {
            best = Some(best.map_or(spec, |b| b.max(spec)));
        }
    }
    best
}

fn match_single_root_selector(sel: &str, is_dark: bool) -> Option<u32> {
    if sel.is_empty()
        || sel.contains('>')
        || sel.contains('+')
        || sel.contains('~')
        || sel.contains(' ')
    {
        return None;
    }

    // Strip :where(...) or :is(...) wrapper if simple
    let cleaned = sel
        .replace(":where(", "")
        .replace(":is(", "")
        .replace(')', "");

    let mut specificity = 0u32;
    let mut rest = cleaned.as_str();
    let mut has_root_token = false;

    while !rest.is_empty() {
        if let Some(r) = rest.strip_prefix(":root") {
            has_root_token = true;
            specificity += 10;
            rest = r;
        } else if let Some(r) = rest.strip_prefix("html") {
            has_root_token = true;
            specificity += 1;
            rest = r;
        } else if let Some(r) = rest.strip_prefix("body") {
            has_root_token = true;
            specificity += 1;
            rest = r;
        } else if let Some(r) = rest.strip_prefix(".theme-dark") {
            if !is_dark {
                return None;
            }
            has_root_token = true;
            specificity += 10;
            rest = r;
        } else if let Some(r) = rest.strip_prefix(".theme-light") {
            if is_dark {
                return None;
            }
            has_root_token = true;
            specificity += 10;
            rest = r;
        } else if let Some(r) = rest
            .strip_prefix(".is-desktop")
            .or_else(|| rest.strip_prefix(".is-focused"))
            .or_else(|| rest.strip_prefix(".show-view-header"))
            .or_else(|| rest.strip_prefix(".show-ribbon"))
            .or_else(|| rest.strip_prefix(".show-inline-title"))
        {
            has_root_token = true;
            specificity += 10;
            rest = r;
        } else if rest.starts_with(".is-mobile")
            || rest.starts_with(".is-phone")
            || rest.starts_with(".is-tablet")
            || rest.starts_with(".is-android")
            || rest.starts_with(".is-ios")
        {
            return None;
        } else {
            return None;
        }
    }

    has_root_token.then_some(specificity)
}

fn extract_custom_properties(
    body: &str,
    specificity: u32,
    chosen: &mut HashMap<String, Chosen>,
    order: &mut usize,
) {
    for decl in split_top_level(body, b';') {
        let Some((prop, raw_val)) = decl.split_once(':') else {
            continue;
        };
        let prop = prop.trim();
        if !prop.starts_with("--") {
            continue;
        }
        let mut val = raw_val.trim();
        let mut important_boost = 0u32;
        if let Some(stripped) = val.strip_suffix("!important") {
            val = stripped.trim();
            important_boost = 1000;
        }
        if val.is_empty() {
            continue;
        }
        *order += 1;
        let eff_spec = specificity + important_boost;
        let replace = chosen
            .get(prop)
            .is_none_or(|prev| eff_spec > prev.specificity || (eff_spec == prev.specificity && *order > prev.order));
        if replace {
            chosen.insert(
                prop.to_string(),
                Chosen {
                    specificity: eff_spec,
                    order: *order,
                    value: val.to_string(),
                },
            );
        }
    }
}

fn split_top_level(input: &str, sep: u8) -> Vec<&str> {
    let mut parts = Vec::new();
    let bytes = input.as_bytes();
    let mut start = 0usize;
    let mut paren = 0usize;
    let mut quote: Option<u8> = None;
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if b == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' | b'\'' => quote = Some(b),
            b'(' => paren += 1,
            b')' => paren = paren.saturating_sub(1),
            _ if b == sep && paren == 0 => {
                parts.push(&input[start..i]);
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    if start < input.len() {
        parts.push(&input[start..]);
    }
    parts
}

fn resolve_var_expr(
    name: &str,
    vars: &HashMap<String, String>,
    visiting: &mut HashSet<String>,
    depth: usize,
) -> Option<String> {
    if depth > 16 || !visiting.insert(name.to_string()) {
        return None;
    }
    let raw = vars.get(name)?.clone();
    let resolved = expand_vars_in_value(&raw, vars, visiting, depth + 1);
    visiting.remove(name);
    Some(resolved)
}

fn expand_vars_in_value(
    value: &str,
    vars: &HashMap<String, String>,
    visiting: &mut HashSet<String>,
    depth: usize,
) -> String {
    if depth > 16 || !value.contains("var(") {
        return value.to_string();
    }
    let mut out = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(idx) = rest.find("var(") {
        out.push_str(&rest[..idx]);
        let after = &rest[idx + 4..];
        let Some(close) = find_matching_paren(after) else {
            out.push_str(&rest[idx..]);
            return out;
        };
        let inner = &after[..close];
        let parts = split_top_level(inner, b',');
        let var_name = parts.first().map(|s| s.trim()).unwrap_or("");
        let resolved = if var_name.starts_with("--") {
            resolve_var_expr(var_name, vars, visiting, depth)
        } else {
            None
        };
        if let Some(v) = resolved {
            out.push_str(&v);
        } else if parts.len() > 1 {
            let fallback = inner[parts[0].len() + 1..].trim();
            out.push_str(&expand_vars_in_value(fallback, vars, visiting, depth + 1));
        }
        rest = &after[close + 1..];
    }
    out.push_str(rest);
    out
}

fn find_matching_paren(s: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut depth = 1usize;
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn base_variables(is_dark: bool) -> HashMap<String, String> {
    let mut m = HashMap::new();
    let pairs: &[(&str, &str)] = if is_dark {
        &[
            ("--mono-rgb-0", "0, 0, 0"),
            ("--mono-rgb-100", "255, 255, 255"),
            ("--color-base-00", "#1e1e1e"),
            ("--color-base-05", "#212121"),
            ("--color-base-10", "#242424"),
            ("--color-base-20", "#262626"),
            ("--color-base-25", "#2a2a2a"),
            ("--color-base-30", "#363636"),
            ("--color-base-35", "#3f3f3f"),
            ("--color-base-40", "#555555"),
            ("--color-base-50", "#666666"),
            ("--color-base-60", "#999999"),
            ("--color-base-70", "#b3b3b3"),
            ("--color-base-100", "#dadada"),
            ("--background-primary", "#1e1e1e"),
            ("--background-secondary", "#262626"),
            ("--background-modifier-hover", "rgba(255, 255, 255, 0.075)"),
            ("--background-modifier-border", "#363636"),
            ("--text-normal", "#dadada"),
            ("--text-muted", "#b3b3b3"),
            ("--text-faint", "#666666"),
            ("--interactive-accent", "#8b5cf6"),
            ("--text-on-accent", "#ffffff"),
            ("--color-green", "#44cf6e"),
        ]
    } else {
        &[
            ("--mono-rgb-0", "255, 255, 255"),
            ("--mono-rgb-100", "0, 0, 0"),
            ("--color-base-00", "#ffffff"),
            ("--color-base-05", "#fcfcfc"),
            ("--color-base-10", "#fafafa"),
            ("--color-base-20", "#f6f6f6"),
            ("--color-base-25", "#e3e3e3"),
            ("--color-base-30", "#e0e0e0"),
            ("--color-base-35", "#d4d4d4"),
            ("--color-base-40", "#bdbdbd"),
            ("--color-base-50", "#ababab"),
            ("--color-base-60", "#707070"),
            ("--color-base-70", "#5c5c5c"),
            ("--color-base-100", "#222222"),
            ("--background-primary", "#ffffff"),
            ("--background-secondary", "#f6f6f6"),
            ("--background-modifier-hover", "rgba(0, 0, 0, 0.067)"),
            ("--background-modifier-border", "#e0e0e0"),
            ("--text-normal", "#222222"),
            ("--text-muted", "#5c5c5c"),
            ("--text-faint", "#ababab"),
            ("--interactive-accent", "#7c3aed"),
            ("--text-on-accent", "#ffffff"),
            ("--color-green", "#08b94e"),
        ]
    };
    for &(k, v) in pairs {
        m.insert(k.to_string(), v.to_string());
    }
    m
}

fn build_theme(vars: &HashMap<String, String>, is_dark: bool, base: crate::theme::Theme) -> crate::theme::Theme {
    let pick = |keys: &[&str]| -> Option<Rgba> {
        for k in keys {
            if let Some(raw) = vars.get(*k) {
                if let Some(c) = parse_css_color(raw) {
                    if c.a > 0.01 {
                        return Some(c);
                    }
                }
            }
        }
        None
    };

    let bg_editor = pick(&["--background-primary"]).unwrap_or(base.bg_editor);
    let bg_app = pick(&["--background-primary"]).unwrap_or(base.bg_app);
    let bg_sidebar = pick(&["--background-secondary", "--ribbon-background"]).unwrap_or(base.bg_sidebar);
    let bg_card = pick(&["--background-secondary-alt", "--background-secondary"]).unwrap_or(base.bg_card);

    let bg_hover = pick(&["--background-modifier-hover"])
        .map(|c| composite_over(c, bg_editor))
        .unwrap_or(base.bg_hover);
    let bg_selected = pick(&["--background-modifier-active-hover", "--background-modifier-hover"])
        .map(|c| composite_over(c, bg_editor))
        .unwrap_or(base.bg_selected);

    let border = pick(&["--background-modifier-border"]).unwrap_or(base.border);
    let border_subtle = pick(&["--divider-color", "--background-modifier-border"])
        .map(|c| composite_over(c, bg_editor))
        .unwrap_or(base.border_subtle);

    let text_primary = pick(&["--text-normal"]).unwrap_or(base.text_primary);
    let text_secondary = pick(&["--text-muted"]).unwrap_or(base.text_secondary);
    let text_muted = pick(&["--text-faint", "--text-muted"]).unwrap_or(base.text_muted);

    let accent = pick(&["--interactive-accent", "--color-accent", "--text-accent"]).unwrap_or(base.accent);
    let accent_hover = pick(&["--interactive-accent-hover"]).unwrap_or_else(|| Rgba {
        r: (accent.r + 0.08).min(1.0),
        g: (accent.g + 0.08).min(1.0),
        b: (accent.b + 0.08).min(1.0),
        a: accent.a,
    });
    let text_on_accent = pick(&["--text-on-accent"]).unwrap_or_else(|| {
        let lum = 0.2126 * accent.r + 0.7152 * accent.g + 0.0722 * accent.b;
        if lum > 0.55 {
            gpui::rgb(0x11111b)
        } else {
            gpui::rgb(0xffffff)
        }
    });

    let selection_bg = pick(&["--text-selection"]).unwrap_or(Rgba {
        r: accent.r,
        g: accent.g,
        b: accent.b,
        a: 0.20,
    });
    let tag_bg = pick(&["--tag-background"]).unwrap_or(base.tag_bg);
    let code_bg = pick(&["--code-background"]).unwrap_or(base.code_bg);
    let success = pick(&["--color-green"]).unwrap_or(base.success);

    crate::theme::Theme {
        is_dark,
        bg_app,
        bg_sidebar,
        bg_editor,
        bg_card,
        bg_hover,
        bg_selected,
        border,
        border_subtle,
        text_primary,
        text_secondary,
        text_muted,
        accent,
        accent_hover,
        text_on_accent,
        selection_bg,
        tag_bg,
        code_bg,
        success,
    }
}

fn composite_over(fg: Rgba, bg: Rgba) -> Rgba {
    if fg.a >= 0.999 {
        return fg;
    }
    let a = fg.a.clamp(0.0, 1.0);
    Rgba {
        r: fg.r * a + bg.r * (1.0 - a),
        g: fg.g * a + bg.g * (1.0 - a),
        b: fg.b * a + bg.b * (1.0 - a),
        a: 1.0,
    }
}

pub(crate) fn parse_css_color(raw: &str) -> Option<Rgba> {
    let s = raw.trim();
    if s.eq_ignore_ascii_case("transparent") {
        return Some(gpui::rgba(0x00000000));
    }
    if s.eq_ignore_ascii_case("white") {
        return Some(gpui::rgb(0xffffff));
    }
    if s.eq_ignore_ascii_case("black") {
        return Some(gpui::rgb(0x000000));
    }
    if let Some(hex) = s.strip_prefix('#') {
        return parse_hex(hex);
    }
    let lower = s.to_ascii_lowercase();
    if let Some(inner) = lower.strip_prefix("rgb(").or_else(|| lower.strip_prefix("rgba(")) {
        let inner = inner.strip_suffix(')')?;
        return parse_rgb_fn(inner);
    }
    if let Some(inner) = lower.strip_prefix("hsl(").or_else(|| lower.strip_prefix("hsla(")) {
        let inner = inner.strip_suffix(')')?;
        return parse_hsl_fn(inner);
    }
    None
}

fn parse_hex(hex: &str) -> Option<Rgba> {
    let bytes = hex.as_bytes();
    let digit = |b: u8| -> Option<u8> {
        match b {
            b'0'..=b'9' => Some(b - b'0'),
            b'a'..=b'f' => Some(b - b'a' + 10),
            b'A'..=b'F' => Some(b - b'A' + 10),
            _ => None,
        }
    };
    match bytes.len() {
        3 | 4 => {
            let r = digit(bytes[0])? * 17;
            let g = digit(bytes[1])? * 17;
            let b = digit(bytes[2])? * 17;
            let a = if bytes.len() == 4 { digit(bytes[3])? * 17 } else { 255 };
            Some(Rgba {
                r: r as f32 / 255.0,
                g: g as f32 / 255.0,
                b: b as f32 / 255.0,
                a: a as f32 / 255.0,
            })
        }
        6 | 8 => {
            let val = u32::from_str_radix(hex, 16).ok()?;
            if bytes.len() == 6 {
                Some(gpui::rgb(val))
            } else {
                Some(gpui::rgba(val))
            }
        }
        _ => None,
    }
}

fn parse_rgb_fn(inner: &str) -> Option<Rgba> {
    let (rgb_part, alpha_part) = if let Some((l, r)) = inner.split_once('/') {
        (l, Some(r.trim()))
    } else {
        (inner, None)
    };
    let nums: Vec<&str> = if rgb_part.contains(',') {
        rgb_part.split(',').map(str::trim).collect()
    } else {
        rgb_part.split_whitespace().collect()
    };
    if nums.len() < 3 {
        return None;
    }
    let parse_chan = |t: &str| -> Option<f32> {
        if let Some(pct) = t.strip_suffix('%') {
            Some((pct.trim().parse::<f32>().ok()? / 100.0).clamp(0.0, 1.0))
        } else {
            Some((t.parse::<f32>().ok()? / 255.0).clamp(0.0, 1.0))
        }
    };
    let r = parse_chan(nums[0])?;
    let g = parse_chan(nums[1])?;
    let b = parse_chan(nums[2])?;
    let a_str = alpha_part.or_else(|| nums.get(3).copied());
    let a = if let Some(at) = a_str {
        if let Some(pct) = at.strip_suffix('%') {
            (pct.trim().parse::<f32>().ok()? / 100.0).clamp(0.0, 1.0)
        } else {
            at.parse::<f32>().ok()?.clamp(0.0, 1.0)
        }
    } else {
        1.0
    };
    Some(Rgba { r, g, b, a })
}

fn parse_hsl_fn(inner: &str) -> Option<Rgba> {
    let (hsl_part, alpha_part) = if let Some((l, r)) = inner.split_once('/') {
        (l, Some(r.trim()))
    } else {
        (inner, None)
    };
    let nums: Vec<&str> = if hsl_part.contains(',') {
        hsl_part.split(',').map(str::trim).collect()
    } else {
        hsl_part.split_whitespace().collect()
    };
    if nums.len() < 3 {
        return None;
    }
    let h_str = nums[0].trim_end_matches("deg").trim();
    let h = h_str.parse::<f32>().ok()?.rem_euclid(360.0) / 360.0;
    let s = (nums[1].trim_end_matches('%').trim().parse::<f32>().ok()? / 100.0).clamp(0.0, 1.0);
    let l = (nums[2].trim_end_matches('%').trim().parse::<f32>().ok()? / 100.0).clamp(0.0, 1.0);
    let a_str = alpha_part.or_else(|| nums.get(3).copied());
    let a = if let Some(at) = a_str {
        if let Some(pct) = at.strip_suffix('%') {
            (pct.trim().parse::<f32>().ok()? / 100.0).clamp(0.0, 1.0)
        } else {
            at.parse::<f32>().ok()?.clamp(0.0, 1.0)
        }
    } else {
        1.0
    };

    let (r, g, b) = hsl_to_rgb(h, s, l);
    Some(Rgba { r, g, b, a })
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> (f32, f32, f32) {
    if s == 0.0 {
        return (l, l, l);
    }
    let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
    let p = 2.0 * l - q;
    let hue2rgb = |mut t: f32| -> f32 {
        if t < 0.0 {
            t += 1.0;
        }
        if t > 1.0 {
            t -= 1.0;
        }
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 1.0 / 2.0 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };
    (hue2rgb(h + 1.0 / 3.0), hue2rgb(h), hue2rgb(h - 1.0 / 3.0))
}
