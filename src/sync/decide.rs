use crate::sync::cycle::{Facts, Vault};
use crate::sync::hash::hash_file;
use crate::sync::records::Record;
use crate::sync::remote::{FileContent, RemoteFile};
use crate::sync::scan::{absolute, LocalFile};
use crate::sync::SyncError;
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Side {
    Absent,
    Same,
    Changed,
}

impl Side {
    fn name(self) -> &'static str {
        match self {
            Self::Absent => "absent",
            Self::Same => "same",
            Self::Changed => "changed",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Action {
    Push,
    Pull,
    DeleteLocal,
    DeleteRemote,
    Conflict,
    Match,
    Forget,
}

fn decide(local: Side, remote: Side, equal: bool) -> Option<Action> {
    match (local, remote) {
        (Side::Same, Side::Same) => None,
        (Side::Absent, Side::Absent) => Some(Action::Forget),
        (Side::Changed, Side::Changed) if equal => Some(Action::Match),
        (Side::Changed, Side::Changed) => Some(Action::Conflict),
        (Side::Changed, _) => Some(Action::Push),
        (_, Side::Changed) => Some(Action::Pull),
        (Side::Absent, Side::Same) => Some(Action::DeleteRemote),
        (Side::Same, Side::Absent) => Some(Action::DeleteLocal),
    }
}

pub fn settle<'a>(
    vault: &Vault<'_>,
    mut facts: Facts<'a>,
) -> Result<Option<(Facts<'a>, Action)>, SyncError> {
    let (local, hash) = local_change(vault.root, facts.path, facts.local, facts.record)?;
    let hash_computed = hash.is_some();
    facts.hash = hash;
    let remote = remote_side(&facts);
    let equal = local == Side::Changed && remote == Side::Changed && equal(vault, &facts)?;
    let action = decide(local, remote, equal);
    let drift = action.is_none() && drifted(&facts);
    if vault.log.enabled() && (action.is_some() || drift) {
        log_decision(vault, &facts, local, remote, equal, hash_computed, action, drift);
    }
    Ok(match action {
        Some(action) => Some((facts, action)),
        None if drift => Some((facts, Action::Match)),
        None => None,
    })
}

fn log_decision(
    vault: &Vault<'_>,
    facts: &Facts<'_>,
    local: Side,
    remote: Side,
    equal: bool,
    hash_computed: bool,
    action: Option<Action>,
    drift: bool,
) {
    let local_info = match facts.local {
        Some(file) => format!("size={} modified={}", file.size, file.modified),
        None => "none".to_owned(),
    };
    let record_info = match facts.record {
        Some(record) => format!(
            "hash={} size={} modified={} remote_rev={} remote_checksum={} remote_size={} remote_modified={}",
            record.hash,
            record.size,
            record.modified,
            record.remote.rev,
            record.remote.checksum,
            record.remote.size,
            record.remote.modified
        ),
        None => "none".to_owned(),
    };
    let remote_info = match facts.remote {
        Some(file) => format!(
            "rev={} checksum={} size={} modified={}",
            file.rev, file.checksum, file.size, file.modified
        ),
        None => "none".to_owned(),
    };
    vault.log.line(format_args!(
        "decision path={:?} local_side={} remote_side={} local=({}) local_hash={} hash_computed={} record=({}) remote=({}) equal={} action={:?} drift_refresh={}",
        facts.path,
        local.name(),
        remote.name(),
        local_info,
        facts.hash.as_deref().unwrap_or("none"),
        hash_computed,
        record_info,
        remote_info,
        equal,
        action,
        drift
    ));
}

fn local_change(
    root: &Path,
    path: &str,
    local: Option<LocalFile>,
    record: Option<&Record>,
) -> Result<(Side, Option<String>), SyncError> {
    let (Some(local), Some(record)) = (local, record) else {
        return Ok((if local.is_some() { Side::Changed } else { Side::Absent }, None));
    };
    if local.size == record.size && local.modified == record.modified {
        return Ok((Side::Same, None));
    }
    let hash = hash_file(&absolute(root, path))?;
    Ok((if hash == record.hash { Side::Same } else { Side::Changed }, Some(hash)))
}

fn remote_side(facts: &Facts<'_>) -> Side {
    match (facts.remote, facts.record) {
        (None, _) => Side::Absent,
        (Some(file), Some(record)) if same_version(file, &record.remote) => Side::Same,
        _ => Side::Changed,
    }
}

fn same_version(file: &RemoteFile, recorded: &RemoteFile) -> bool {
    file.rev == recorded.rev || (!file.checksum.is_empty() && file.checksum == recorded.checksum)
}

fn equal(vault: &Vault<'_>, facts: &Facts<'_>) -> Result<bool, SyncError> {
    let (Some(local), Some(remote)) = (facts.local, facts.remote) else {
        return Ok(false);
    };
    if local.size != remote.size {
        return Ok(false);
    }
    let content = FileContent::open(&absolute(vault.root, facts.path))?;
    let checksum = vault.remote.checksum(&content)?;
    Ok(checksum == remote.checksum)
}

fn drifted(facts: &Facts<'_>) -> bool {
    match (facts.record, facts.local, facts.remote) {
        (Some(record), Some(local), Some(remote)) => {
            local.size != record.size || local.modified != record.modified || remote.rev != record.remote.rev
        }
        _ => false,
    }
}
