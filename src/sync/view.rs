use crate::sync::cycle::Vault;
use crate::sync::records::Record;
use crate::sync::remote::RemoteFile;
use crate::sync::SyncError;
use std::collections::{HashMap, HashSet};

pub enum View {
    Full(HashMap<String, RemoteFile>),
    Delta { changed: HashMap<String, RemoteFile>, removed: HashSet<String> },
}

impl View {
    pub fn paths(&self) -> impl Iterator<Item = &String> {
        match self {
            Self::Full(files) | Self::Delta { changed: files, .. } => files.keys(),
        }
    }

    pub fn get<'a>(&'a self, path: &str, record: Option<&'a Record>) -> Option<&'a RemoteFile> {
        match self {
            Self::Full(files) => files.get(path),
            Self::Delta { changed, removed } => {
                changed.get(path).or_else(|| record.filter(|_| !removed_with_folder(removed, path)).map(|record| &record.remote))
            }
        }
    }

    pub fn emptied(&self) -> bool {
        matches!(self, Self::Full(files) if files.is_empty())
    }
}

fn removed_with_folder(removed: &HashSet<String>, path: &str) -> bool {
    !removed.is_empty()
        && path
            .match_indices('/')
            .map(|(end, _)| &path[..end])
            .chain([path])
            .any(|prefix| removed.contains(prefix))
}

pub fn observe(vault: &Vault<'_>) -> Result<(View, String), SyncError> {
    let scope = vault.records.state("scope")?;
    let same_scope = scope.as_deref() == Some(vault.scope.fingerprint().as_str());
    let saved_cursor = vault.records.state("cursor")?;
    if vault.log.enabled() {
        vault.log.line(format_args!(
            "observe scope_match={} saved_scope={:?} saved_cursor={:?}",
            same_scope, scope, saved_cursor
        ));
    }
    let delta = match saved_cursor.as_deref() {
        Some(cursor) if same_scope => vault.remote.delta(cursor)?,
        _ => None,
    };
    let included = |files: Vec<RemoteFile>| -> HashMap<String, RemoteFile> {
        files
            .into_iter()
            .filter(|file| vault.scope.included(&file.path))
            .map(|file| (file.path.clone(), file))
            .collect()
    };
    Ok(match delta {
        Some(delta) => {
            if vault.log.enabled() {
                vault.log.line(format_args!(
                    "observe mode=delta changed={} removed={} cursor={:?}->{:?}",
                    delta.changed.len(),
                    delta.removed.len(),
                    saved_cursor.as_deref().unwrap_or("-"),
                    delta.cursor
                ));
                for file in &delta.changed {
                    vault.log.line(format_args!(
                        "observe_change path={:?} rev={} checksum={} size={} modified={}",
                        file.path, file.rev, file.checksum, file.size, file.modified
                    ));
                }
                for path in &delta.removed {
                    vault.log.line(format_args!("observe_remove path={:?}", path));
                }
            }
            (
                View::Delta {
                    changed: included(delta.changed),
                    removed: delta.removed.into_iter().collect(),
                },
                delta.cursor,
            )
        }
        None => {
            let cursor = vault.remote.cursor()?;
            let listed = vault.remote.list()?;
            if vault.log.enabled() {
                vault.log.line(format_args!(
                    "observe mode=full listed={} included={} cursor={:?}",
                    listed.len(),
                    listed.iter().filter(|file| vault.scope.included(&file.path)).count(),
                    cursor
                ));
            }
            (View::Full(included(listed)), cursor)
        }
    })
}
