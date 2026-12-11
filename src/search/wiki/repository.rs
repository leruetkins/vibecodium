//! SQLite storage for note links (the `wiki_documents` / `wiki_links` tables).

use rusqlite::{params, Connection, OptionalExtension};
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
             CREATE INDEX IF NOT EXISTS wiki_links_target ON wiki_links(target_path);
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
        }
        drop(stmt);
        tx.commit()
    }

    pub(crate) fn remove_document(&self, path: &str) -> rusqlite::Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("DELETE FROM wiki_links WHERE page = ?1", params![path])?;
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
            "SELECT page, target_path, target_key, target_raw, target_kind
             FROM wiki_links
             ORDER BY page, byte_offset",
        )?;
        let rows = stmt.query_map([], |row| {
            let kind: String = row.get(4)?;
            Ok(GraphLinkRow {
                page: row.get(0)?,
                target_path: row.get(1)?,
                target_key: row.get(2)?,
                target_raw: row.get(3)?,
                kind: if kind == "wiki" {
                    LinkKind::Wiki
                } else {
                    LinkKind::Markdown
                },
            })
        })?;
        rows.collect()
    }
}
