//! Obsidian-compatible graph filter query parser and filter configuration.

/// Configuration for filtering which nodes and edges appear in a graph tab.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct GraphFilterConfig {
    /// One query per filter field; a note matches when any field matches.
    pub(crate) queries: Vec<String>,
    /// Per-field flags aligned with `queries`: when set, the field's whole value
    /// must equal the note title instead of matching as a query.
    pub(crate) query_exact: Vec<bool>,
    /// Per-field enable flags aligned with `queries`. A disabled field keeps
    /// its text but does not take part in filtering.
    pub(crate) query_enabled: Vec<bool>,
    /// One query per inverse-filter field; matches are removed from the graph.
    pub(crate) exclude_queries: Vec<String>,
    /// Per-field flags aligned with `exclude_queries`.
    pub(crate) exclude_exact: Vec<bool>,
    /// Per-field enable flags aligned with `exclude_queries`.
    pub(crate) exclude_enabled: Vec<bool>,
    /// Whether the include block filters the graph. Disabling keeps its
    /// queries so they can be switched back on without retyping.
    pub(crate) filters_enabled: bool,
    /// Whether the inverse-filter block filters the graph.
    pub(crate) exclude_filters_enabled: bool,
    /// Master switch for the whole panel. Turning it off keeps both blocks'
    /// queries and their own switches, but stops filtering entirely.
    pub(crate) enabled: bool,
    pub(crate) show_tags: bool,
    pub(crate) show_attachments: bool,
    pub(crate) existing_files_only: bool,
    pub(crate) show_orphans: bool,
    pub(crate) include_neighbors: bool,
}

impl Default for GraphFilterConfig {
    fn default() -> Self {
        Self {
            queries: Vec::new(),
            query_exact: Vec::new(),
            query_enabled: Vec::new(),
            exclude_queries: Vec::new(),
            exclude_exact: Vec::new(),
            exclude_enabled: Vec::new(),
            filters_enabled: true,
            exclude_filters_enabled: true,
            enabled: true,
            show_tags: false,
            show_attachments: false,
            existing_files_only: false,
            show_orphans: true,
            include_neighbors: false,
        }
    }
}

impl GraphFilterConfig {
    pub(crate) fn is_default(&self) -> bool {
        self.queries.iter().all(|query| query.trim().is_empty())
            && self
                .exclude_queries
                .iter()
                .all(|query| query.trim().is_empty())
            && !self.show_tags
            && !self.show_attachments
            && !self.existing_files_only
            && self.show_orphans
            && !self.include_neighbors
    }

    /// Whether the panel currently changes the graph: its master switch is on
    /// and some query/option actually takes part in filtering.
    pub(crate) fn is_active(&self) -> bool {
        if !self.enabled {
            return false;
        }
        let include = self.filters_enabled
            && self.queries.iter().enumerate().any(|(index, query)| {
                !query.trim().is_empty()
                    && self.query_enabled.get(index).copied().unwrap_or(true)
            });
        let exclude = self.exclude_filters_enabled
            && self.exclude_queries.iter().enumerate().any(|(index, query)| {
                !query.trim().is_empty()
                    && self.exclude_enabled.get(index).copied().unwrap_or(true)
            });
        include
            || exclude
            || self.show_tags
            || self.show_attachments
            || self.existing_files_only
            || !self.show_orphans
            || self.include_neighbors
    }

    pub(crate) fn needs_tags(&self) -> bool {
        self.enabled
            && (self.show_tags
                || (self.filters_enabled
                    && compile_filter_queries(&self.queries, &self.query_exact, &self.query_enabled)
                        .is_some_and(|expr| expr.uses_tags()))
                || (self.exclude_filters_enabled
                    && compile_exclude_queries(
                        &self.exclude_queries,
                        &self.exclude_exact,
                        &self.exclude_enabled,
                    )
                    .is_some_and(|expr| expr.uses_tags())))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum FilterTerm {
    Text(String),
    Path(String),
    File(String),
    Tag(String),
    /// Exact note title match (case-insensitive), used by exact-title fields.
    Title(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum FilterExpr {
    Term(FilterTerm),
    Not(Box<FilterExpr>),
    And(Vec<FilterExpr>),
    Or(Vec<FilterExpr>),
}

impl FilterExpr {
    pub(crate) fn uses_tags(&self) -> bool {
        match self {
            Self::Term(FilterTerm::Tag(_)) => true,
            Self::Term(_) => false,
            Self::Not(inner) => inner.uses_tags(),
            Self::And(items) | Self::Or(items) => items.iter().any(Self::uses_tags),
        }
    }

    pub(crate) fn matches(&self, id: &str, title: &str, tags: &[String]) -> bool {
        match self {
            Self::Term(term) => match term {
                FilterTerm::Text(needle) => {
                    let id_norm = id.replace('\\', "/").to_lowercase();
                    let title_l = title.to_lowercase();
                    id_norm.contains(needle) || title_l.contains(needle)
                }
                FilterTerm::Path(needle) => {
                    id.replace('\\', "/").to_lowercase().contains(needle)
                }
                FilterTerm::File(needle) => title.to_lowercase().contains(needle),
                FilterTerm::Tag(target) => tags.iter().any(|t| tag_matches(t, target)),
                FilterTerm::Title(needle) => title.trim().to_lowercase() == *needle,
            },
            Self::Not(inner) => !inner.matches(id, title, tags),
            Self::And(items) => items.iter().all(|item| item.matches(id, title, tags)),
            Self::Or(items) => items.iter().any(|item| item.matches(id, title, tags)),
        }
    }
}

fn tag_matches(note_tag: &str, query_tag: &str) -> bool {
    if query_tag.is_empty() {
        return true;
    }
    let note_l = note_tag.trim().trim_start_matches('#').to_lowercase();
    if note_l == query_tag {
        return true;
    }
    note_l
        .strip_prefix(query_tag)
        .is_some_and(|rest| rest.starts_with('/'))
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Token {
    LParen,
    RParen,
    Minus,
    Or,
    Word(String),
    Quoted(String),
}

fn tokenize(input: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        let ch = chars[i];
        if ch.is_whitespace() {
            i += 1;
            continue;
        }
        match ch {
            '(' => {
                tokens.push(Token::LParen);
                i += 1;
            }
            ')' => {
                tokens.push(Token::RParen);
                i += 1;
            }
            '-' => {
                tokens.push(Token::Minus);
                i += 1;
            }
            '"' => {
                i += 1;
                let mut buf = String::new();
                while i < chars.len() && chars[i] != '"' {
                    buf.push(chars[i]);
                    i += 1;
                }
                if i < chars.len() && chars[i] == '"' {
                    i += 1;
                }
                if !buf.is_empty() {
                    tokens.push(Token::Quoted(buf));
                }
            }
            _ => {
                let mut word = String::new();
                while i < chars.len() {
                    let c = chars[i];
                    if c.is_whitespace() || c == '(' || c == ')' {
                        break;
                    }
                    if c == '"' {
                        // Support prefixes immediately followed by quotes, e.g. `path:"my folder"`.
                        i += 1;
                        while i < chars.len() && chars[i] != '"' {
                            word.push(chars[i]);
                            i += 1;
                        }
                        if i < chars.len() && chars[i] == '"' {
                            i += 1;
                        }
                        break;
                    }
                    word.push(c);
                    i += 1;
                }
                if word == "OR" {
                    tokens.push(Token::Or);
                } else if !word.is_empty() {
                    tokens.push(Token::Word(word));
                }
            }
        }
    }

    tokens
}

fn parse_term(raw: &str, was_quoted: bool) -> Option<FilterExpr> {
    if was_quoted {
        let trimmed = raw.trim().to_lowercase();
        return (!trimmed.is_empty()).then_some(FilterExpr::Term(FilterTerm::Text(trimmed)));
    }
    let lower = raw.to_lowercase();
    if let Some(rest) = lower.strip_prefix("path:") {
        let val = rest.trim().replace('\\', "/");
        if !val.is_empty() {
            return Some(FilterExpr::Term(FilterTerm::Path(val)));
        }
    } else if let Some(rest) = lower.strip_prefix("file:") {
        let val = rest.trim().to_string();
        if !val.is_empty() {
            return Some(FilterExpr::Term(FilterTerm::File(val)));
        }
    } else if let Some(rest) = lower.strip_prefix("tag:") {
        let val = rest.trim().trim_start_matches('#').to_string();
        if !val.is_empty() {
            return Some(FilterExpr::Term(FilterTerm::Tag(val)));
        }
    } else if let Some(rest) = lower.strip_prefix('#') {
        let val = rest.trim().trim_start_matches('#').to_string();
        if !val.is_empty() {
            return Some(FilterExpr::Term(FilterTerm::Tag(val)));
        }
    }
    let val = lower.trim().to_string();
    (!val.is_empty()).then_some(FilterExpr::Term(FilterTerm::Text(val)))
}

struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn parse_or(&mut self) -> Option<FilterExpr> {
        let first = self.parse_and()?;
        let mut parts = vec![first];
        while matches!(self.peek(), Some(Token::Or)) {
            self.pos += 1;
            if let Some(rhs) = self.parse_and() {
                parts.push(rhs);
            }
        }
        if parts.len() == 1 {
            parts.pop()
        } else {
            Some(FilterExpr::Or(parts))
        }
    }

    fn parse_and(&mut self) -> Option<FilterExpr> {
        let mut parts = Vec::new();
        while let Some(tok) = self.peek() {
            if matches!(tok, Token::RParen | Token::Or) {
                break;
            }
            if let Some(item) = self.parse_unary() {
                parts.push(item);
            } else {
                // Skip unmatched token to keep partial queries forgiving while typing.
                self.pos += 1;
            }
        }
        match parts.len() {
            0 => None,
            1 => parts.pop(),
            _ => Some(FilterExpr::And(parts)),
        }
    }

    fn parse_unary(&mut self) -> Option<FilterExpr> {
        if matches!(self.peek(), Some(Token::Minus)) {
            self.pos += 1;
            return self.parse_unary().map(|inner| FilterExpr::Not(Box::new(inner)));
        }
        self.parse_primary()
    }

    fn parse_primary(&mut self) -> Option<FilterExpr> {
        match self.peek()?.clone() {
            Token::LParen => {
                self.pos += 1;
                let inner = self.parse_or();
                if matches!(self.peek(), Some(Token::RParen)) {
                    self.pos += 1;
                }
                inner
            }
            Token::Word(w) => {
                self.pos += 1;
                parse_term(&w, false)
            }
            Token::Quoted(q) => {
                self.pos += 1;
                parse_term(&q, true)
            }
            Token::RParen | Token::Or | Token::Minus => None,
        }
    }
}

/// Compiles an Obsidian-style filter string into a predicate tree.
/// Returns `None` when the query contains no effective terms.
pub(crate) fn compile_filter_query(query: &str) -> Option<FilterExpr> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return None;
    }
    let tokens = tokenize(trimmed);
    if tokens.is_empty() {
        return None;
    }
    let mut parser = Parser {
        tokens: &tokens,
        pos: 0,
    };
    let mut parts = Vec::new();
    while parser.pos < parser.tokens.len() {
        if let Some(expr) = parser.parse_or() {
            parts.push(expr);
        } else {
            parser.pos += 1;
        }
    }
    match parts.len() {
        0 => None,
        1 => parts.pop(),
        _ => Some(FilterExpr::And(parts)),
    }
}

/// Compiles an exclusion query where comma/semicolon-separated clauses act as
/// `OR` branches (e.g. `"Все персоны, Индекс"` excludes notes matching either).
pub(crate) fn compile_exclude_query(query: &str) -> Option<FilterExpr> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut clauses = Vec::new();
    let mut start = 0usize;
    let mut in_quotes = false;
    for (idx, ch) in trimmed.char_indices() {
        if ch == '"' {
            in_quotes = !in_quotes;
        } else if !in_quotes && (ch == ',' || ch == ';') {
            clauses.push(&trimmed[start..idx]);
            start = idx + ch.len_utf8();
        }
    }
    clauses.push(&trimmed[start..]);

    let mut exprs = Vec::new();
    for clause in clauses {
        if let Some(expr) = compile_filter_query(clause) {
            exprs.push(expr);
        }
    }
    match exprs.len() {
        0 => None,
        1 => exprs.pop(),
        _ => Some(FilterExpr::Or(exprs)),
    }
}

/// Compiles a field flagged as exact-title into a whole-title match, ignoring
/// the query syntax so the entire value must equal the note title.
fn exact_title_term(query: &str) -> Option<FilterExpr> {
    let trimmed = query.trim();
    (!trimmed.is_empty()).then(|| FilterExpr::Term(FilterTerm::Title(trimmed.to_lowercase())))
}

/// Combines the filter fields' queries with `OR`: a note is shown when at
/// least one enabled field matches it. Fields flagged in `exact` match the
/// whole title; disabled fields are skipped.
pub(crate) fn compile_filter_queries(
    queries: &[String],
    exact: &[bool],
    enabled: &[bool],
) -> Option<FilterExpr> {
    let mut exprs: Vec<FilterExpr> = Vec::new();
    for (index, query) in queries.iter().enumerate() {
        if !enabled.get(index).copied().unwrap_or(true) {
            continue;
        }
        if exact.get(index).copied().unwrap_or(false) {
            exprs.extend(exact_title_term(query));
        } else if let Some(expr) = compile_filter_query(query) {
            exprs.push(expr);
        }
    }
    match exprs.len() {
        0 => None,
        1 => exprs.pop(),
        _ => Some(FilterExpr::Or(exprs)),
    }
}

/// Combines the inverse-filter fields with `OR`: a note is removed when any
/// enabled field matches it. Comma-separated clauses inside one field stay `OR`
/// branches, as in [`compile_exclude_query`]. Fields flagged in `exact` match
/// the whole title instead; disabled fields are skipped.
pub(crate) fn compile_exclude_queries(
    queries: &[String],
    exact: &[bool],
    enabled: &[bool],
) -> Option<FilterExpr> {
    let mut exprs: Vec<FilterExpr> = Vec::new();
    for (index, query) in queries.iter().enumerate() {
        if !enabled.get(index).copied().unwrap_or(true) {
            continue;
        }
        if exact.get(index).copied().unwrap_or(false) {
            exprs.extend(exact_title_term(query));
        } else if let Some(expr) = compile_exclude_query(query) {
            exprs.push(expr);
        }
    }
    match exprs.len() {
        0 => None,
        1 => exprs.pop(),
        _ => Some(FilterExpr::Or(exprs)),
    }
}
