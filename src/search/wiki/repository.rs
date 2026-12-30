//! SQLite storage for note links (the `wiki_documents` / `wiki_links` tables).

use rusqlite::{params, Connection, OptionalExtension};
use std::collections::HashSet;
use std::path::Path;

use super::parser::{relative_key, LinkKind};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct IndexedLink {
    pub(crate) target_path: String,
    pub(crate) target_key: String,
    pub(crate) target_raw: String,
    pub(crate) kind: LinkKind,
    pub(crate) byte_offset: usize,
    pub(crate) offset_utf16: usize,
    pub(crate) anchor: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LinkRow {
    pub(crate) target_path: String,
    pub(crate) target_key: String,
    pub(crate) target_raw: String,
    pub(crate) kind: LinkKind,
    pub(crate) anchor: String,
    pub(crate) byte_offset: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BacklinkRow {
    pub(crate) source_path: String,
    pub(crate) count: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct GraphLinkRow {
    pub(crate) page: String,
    pub(crate) target_path: String,
    pub(crate) target_key: String,
    pub(crate) target_raw: String,
    pub(crate) kind: LinkKind,
}

pub(crate) struct Repository {
    conn: Connection,
}

impl Repository {
    pub(crate) fn open(path: &Path) -> rusqlite::Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).ok();
        }
        let conn = Connection::open(path)?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        // Both the UI reader and the worker open the same database at startup;
        // a concurrent WAL switch is not fatal, busy_timeout covers the rest.
        let _ = conn.pragma_update(None, "journal_mode", "WAL");
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS wiki_documents (
                 path TEXT PRIMARY KEY,
                 relative_key TEXT NOT NULL,
                 title_key TEXT NOT NULL,
                 signature TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS wiki_links (
                 page TEXT NOT NULL,
                 target_path TEXT NOT NULL,
                 target_key TEXT NOT NULL,
                 target_raw TEXT NOT NULL DEFAULT '',
                 target_kind TEXT NOT NULL,
                 byte_offset INTEGER NOT NULL,
                 offset_utf16 INTEGER NOT NULL,
                 anchor TEXT NOT NULL,
                 PRIMARY KEY (page, target_kind, byte_offset)
             );
             CREATE INDEX IF NOT EXISTS wiki_links_key ON wiki_links(target_key);",
        )?;
        conn.execute_batch("BEGIN IMMEDIATE;")?;
        let has_target_raw = {
            let mut stmt = conn.prepare("PRAGMA table_info(wiki_links)")?;
            let cols: Vec<String> = stmt
                .query_map([], |row| row.get(1))?
                .filter_map(Result::ok)
                .collect();
            cols.iter().any(|name| name == "target_raw")
        };
        if !has_target_raw {
            conn.execute_batch(
                "ALTER TABLE wiki_links ADD COLUMN target_raw TEXT NOT NULL DEFAULT '';
                 UPDATE wiki_documents SET signature = '';",
            )?;
        }
        // Covering index serves incoming counts and distinct source lookups
        // without touching the main table; replace the legacy single-column index.
        conn.execute_batch(
            "CREATE INDEX IF NOT EXISTS wiki_links_target_page ON wiki_links(target_path, page);
             DROP INDEX IF EXISTS wiki_links_target;",
        )?;
        let has_graph_edges: bool = conn
            .query_row(
                "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'wiki_graph_edges'",
                [],
                |_| Ok(true),
            )
            .optional()?
            .unwrap_or(false);
        if !has_graph_edges {
            // Materialized per-page distinct edge set keeps graph loads tiny
            // even when a single note repeats the same link hundreds of thousands of times.
            conn.execute_batch(
                "CREATE TABLE wiki_graph_edges (
                     page TEXT NOT NULL,
                     target_path TEXT NOT NULL,
                     target_key TEXT NOT NULL,
                     target_raw TEXT NOT NULL DEFAULT '',
                     PRIMARY KEY (page, target_path, target_key, target_raw)
                 ) WITHOUT ROWID;
                 INSERT OR IGNORE INTO wiki_graph_edges (page, target_path, target_key, target_raw)
                 SELECT DISTINCT page, target_path, target_key, target_raw FROM wiki_links;",
            )?;
        }
        conn.execute_batch("COMMIT;")?;
        Ok(Self { conn })
    }

    pub(crate) fn stored_paths(&self) -> rusqlite::Result<Vec<String>> {
        let mut stmt = self.conn.prepare("SELECT path FROM wiki_documents")?;
        let rows = stmt.query_map([], |row| row.get(0))?;
        rows.collect()
    }

    pub(crate) fn signature(&self, path: &str) -> Option<String> {
        self.conn
            .query_row(
                "SELECT signature FROM wiki_documents WHERE path = ?1",
                params![path],
                |row| row.get(0),
            )
            .optional()
            .ok()
            .flatten()
    }

    pub(crate) fn replace_document(
        &self,
        path: &str,
        signature: &str,
        links: &[IndexedLink],
    ) -> rusqlite::Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("DELETE FROM wiki_links WHERE page = ?1", params![path])?;
        tx.execute("DELETE FROM wiki_graph_edges WHERE page = ?1", params![path])?;
        tx.execute(
            "INSERT INTO wiki_documents (path, relative_key, title_key, signature)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(path) DO UPDATE SET relative_key = excluded.relative_key,
                 title_key = excluded.title_key, signature = excluded.signature",
            params![
                path,
                relative_key(path),
                relative_key(path).rsplit('/').next().unwrap_or(""),
                signature
            ],
        )?;
        let mut stmt = tx.prepare(
            "INSERT INTO wiki_links (page, target_path, target_key, target_raw, target_kind,
                                      byte_offset, offset_utf16, anchor)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        )?;
        let mut edge_stmt = tx.prepare(
            "INSERT OR IGNORE INTO wiki_graph_edges (page, target_path, target_key, target_raw)
             VALUES (?1, ?2, ?3, ?4)",
        )?;
        let mut seen_edges: HashSet<(&str, &str, &str)> = HashSet::new();
        for link in links {
            stmt.execute(params![
                path,
                link.target_path,
                link.target_key,
                link.target_raw,
                link.kind.as_str(),
                link.byte_offset as i64,
                link.offset_utf16 as i64,
                link.anchor,
            ])?;
            if seen_edges.insert((
                link.target_path.as_str(),
                link.target_key.as_str(),
                link.target_raw.as_str(),
            )) {
                edge_stmt.execute(params![
                    path,
                    link.target_path,
                    link.target_key,
                    link.target_raw,
                ])?;
            }
        }
        drop(edge_stmt);
        drop(stmt);
        tx.commit()
    }

    pub(crate) fn remove_document(&self, path: &str) -> rusqlite::Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("DELETE FROM wiki_links WHERE page = ?1", params![path])?;
        tx.execute("DELETE FROM wiki_graph_edges WHERE page = ?1", params![path])?;
        tx.execute("DELETE FROM wiki_documents WHERE path = ?1", params![path])?;
        tx.commit()
    }

    pub(crate) fn pages_with_unresolved(&self) -> rusqlite::Result<Vec<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT DISTINCT page FROM wiki_links WHERE target_path = ''")?;
        let rows = stmt.query_map([], |row| row.get(0))?;
        rows.collect()
    }

    /// Counts outgoing and incoming (excluding self-links) link rows for a note.
    pub(crate) fn link_counts(&self, node_id: &str) -> rusqlite::Result<(usize, usize)> {
        let outgoing: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM wiki_links WHERE page = ?1",
            params![node_id],
            |row| row.get(0),
        )?;
        let incoming: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM wiki_links WHERE target_path = ?1 AND page != ?1",
            params![node_id],
            |row| row.get(0),
        )?;
        Ok((outgoing as usize, incoming as usize))
    }

    pub(crate) fn pages_linking_to(&self, target_path: &str) -> rusqlite::Result<Vec<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT DISTINCT page FROM wiki_links WHERE target_path = ?1")?;
        let rows = stmt.query_map(params![target_path], |row| row.get(0))?;
        rows.collect()
    }

    #[cfg(test)]
    pub(crate) fn outgoing(&self, page: &str) -> rusqlite::Result<Vec<LinkRow>> {
        let mut stmt = self.conn.prepare(
            "SELECT target_path, target_key, target_raw, target_kind, anchor, byte_offset
             FROM wiki_links WHERE page = ?1 ORDER BY byte_offset",
        )?;
        let rows = stmt.query_map(params![page], |row| {
            let kind: String = row.get(3)?;
            Ok(LinkRow {
                target_path: row.get(0)?,
                target_key: row.get(1)?,
                target_raw: row.get(2)?,
                kind: if kind == "wiki" { LinkKind::Wiki } else { LinkKind::Markdown },
                anchor: row.get(4)?,
                byte_offset: row.get::<_, i64>(5)? as usize,
            })
        })?;
        rows.collect()
    }

    /// Backlinks are grouped by source document; unresolved short links are
    /// matched by key so `[[Note]]` finds `folder/Note.md`.
    pub(crate) fn backlinks(
        &self,
        target_path: &str,
        target_key: &str,
        short_key: &str,
        limit: usize,
    ) -> rusqlite::Result<Vec<BacklinkRow>> {
        let mut stmt = self.conn.prepare(
            "SELECT page, COUNT(*) AS mentions FROM wiki_links
             WHERE target_path = ?1
                OR (target_path = '' AND (target_key = ?2 OR (?3 != '' AND target_key = ?3)))
             GROUP BY page
             ORDER BY mentions DESC, page COLLATE NOCASE
             LIMIT ?4",
        )?;
        let rows = stmt.query_map(params![target_path, target_key, short_key, limit as i64], |row| {
            Ok(BacklinkRow {
                source_path: row.get(0)?,
                count: row.get::<_, i64>(1)? as usize,
            })
        })?;
        rows.collect()
    }

    pub(crate) fn graph_documents(&self) -> rusqlite::Result<Vec<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT path FROM wiki_documents ORDER BY path")?;
        let rows = stmt.query_map([], |row| row.get(0))?;
        rows.collect()
    }

    pub(crate) fn graph_links(&self) -> rusqlite::Result<Vec<GraphLinkRow>> {
        let mut stmt = self.conn.prepare(
            "SELECT page, target_path, target_key, target_raw
             FROM wiki_graph_edges
             ORDER BY page, target_path, target_key, target_raw",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(GraphLinkRow {
                page: row.get(0)?,
                target_path: row.get(1)?,
                target_key: row.get(2)?,
                target_raw: row.get(3)?,
                // Graph snapshots and hierarchy sync ignore link syntax kind.
                kind: LinkKind::Wiki,
            })
        })?;
        rows.collect()
    }
}
