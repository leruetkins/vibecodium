use crate::sync::apply::{local_hash, present, remember, stage, upload, whole};
use crate::sync::cycle::{Facts, Vault};
use crate::sync::merge::{apply_edits, merge_external_change};
use crate::sync::records::Record;
use crate::sync::remote::{FileContent, RemoteError, RemoteFile};
use crate::sync::scan::{absolute, service, stat, UNKNOWN};
use crate::sync::write::{create_bytes, create_content, write_content_checked, WriteOutcome};
use crate::sync::SyncError;
use std::fs;
use std::path::{Path, PathBuf};
use time::OffsetDateTime;

const MERGE_LIMIT: u64 = 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConflictCause {
    Diverged,
    Displaced,
}

pub struct ConflictReport {
    pub cause: ConflictCause,
    #[allow(dead_code)]
    pub synced_hash: Option<String>,
}

impl ConflictCause {
    fn title(self) -> &'static str {
        match self {
            Self::Diverged => "the file and the editor changed at the same time",
            Self::Displaced => "lines did not fit during the merge",
        }
    }

    fn explanation(self) -> &'static str {
        match self {
            Self::Diverged => {
                "Both the file on disk and the open document changed after the last sync. \
                 The editor version could not be merged without a common base, so it is preserved here."
            }
            Self::Displaced => {
                "An external change was merged into the note and displaced local lines. \
                 The rest of the note is intact; the displaced lines are preserved here."
            }
        }
    }
}

pub struct LocalMinute {
    pub date: String,
    pub time: String,
}

impl LocalMinute {
    pub fn now() -> Self {
        let at = OffsetDateTime::now_local().unwrap_or_else(|_| OffsetDateTime::now_utc());
        Self {
            date: format!("{:04}-{:02}-{:02}", at.year(), u8::from(at.month()), at.day()),
            time: format!("{:02}:{:02}", at.hour(), at.minute()),
        }
    }
}

fn is_note(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|ext| ext.to_str()).map(|ext| ext.to_ascii_lowercase()).as_deref(),
        Some("md") | Some("markdown") | Some("txt")
    )
}

fn title(path: &Path) -> String {
    path.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default()
}

fn copy_stem(stem: &str, moment: &LocalMinute, device: &str, language: &str) -> String {
    let label = crate::i18n::t_args(
        "settings.sync.conflict_copy",
        language,
        &[
            ("date", &moment.date),
            ("time", &moment.time.replace(':', "-")),
            ("device", device),
        ],
    );
    format!("{stem} ({label})")
}

pub fn resolve(vault: &Vault<'_>, facts: &Facts<'_>) -> Result<(), SyncError> {
    let remote = present(facts.remote)?;
    let path = absolute(vault.root, facts.path);
    if vault.log.enabled() {
        let local = match facts.local {
            Some(file) => format!("size={} modified={}", file.size, file.modified),
            None => "none".to_owned(),
        };
        let record = facts.record.map(record_summary).unwrap_or_else(|| "none".to_owned());
        vault.log.line(format_args!(
            "conflict_start path={:?} remote=({}) local=({}) record=({})",
            facts.path,
            remote_summary(remote),
            local,
            record
        ));
    }
    match texts(vault, facts, &path, remote)? {
        Some(texts) => merge(vault, facts, &path, remote, &texts),
        None => keep_both(vault, facts, &path, remote),
    }
}

fn remote_summary(file: &RemoteFile) -> String {
    format!(
        "rev={} checksum={} size={} modified={}",
        file.rev, file.checksum, file.size, file.modified
    )
}

fn record_summary(record: &Record) -> String {
    format!(
        "hash={} size={} modified={} remote=[{}]",
        record.hash,
        record.size,
        record.modified,
        remote_summary(&record.remote)
    )
}

fn truncate_line(line: &str, limit: usize) -> String {
    let trimmed = line.trim();
    if trimmed.chars().count() <= limit {
        return trimmed.to_owned();
    }
    let mut out: String = trimmed.chars().take(limit).collect();
    out.push('…');
    out
}

struct Texts {
    base: String,
    theirs: String,
    ours: String,
}

fn texts(
    vault: &Vault<'_>,
    facts: &Facts<'_>,
    path: &Path,
    remote: &RemoteFile,
) -> Result<Option<Texts>, SyncError> {
    let (Some(record), Some(local)) = (facts.record, facts.local) else {
        if vault.log.enabled() {
            vault.log.line(format_args!(
                "conflict_merge_skip path={:?} reason=missing_base has_record={} has_local={}",
                facts.path,
                facts.record.is_some(),
                facts.local.is_some()
            ));
        }
        return Ok(None);
    };
    let small = local.size <= MERGE_LIMIT && remote.size <= MERGE_LIMIT && record.remote.size <= MERGE_LIMIT;
    if !small || !is_note(path) || service(facts.path) {
        if vault.log.enabled() {
            vault.log.line(format_args!(
                "conflict_merge_skip path={:?} reason=precondition small={} is_note={} service={} local_size={} remote_size={} base_size={}",
                facts.path,
                small,
                is_note(path),
                service(facts.path),
                local.size,
                remote.size,
                record.remote.size
            ));
        }
        return Ok(None);
    }
    let base = match text(vault, &record.remote) {
        Err(SyncError::Remote(RemoteError::Missing)) => {
            if vault.log.enabled() {
                vault.log.line(format_args!(
                    "conflict_merge_skip path={:?} reason=base_missing base_rev={} base_checksum={}",
                    facts.path, record.remote.rev, record.remote.checksum
                ));
            }
            return Ok(None);
        }
        base => base?,
    };
    let ours = match fs::read(path) {
        Ok(bytes) => String::from_utf8(bytes).ok(),
        Err(_) => None,
    };
    let theirs = text(vault, remote)?;
    match (base, theirs, ours) {
        (Some(base), Some(theirs), Some(ours)) => {
            if vault.log.enabled() {
                vault.log.line(format_args!(
                    "conflict_merge path={:?} base_bytes={} theirs_bytes={} ours_bytes={}",
                    facts.path, base.len(), theirs.len(), ours.len()
                ));
            }
            Ok(Some(Texts { base, theirs, ours }))
        }
        (base, theirs, ours) => {
            if vault.log.enabled() {
                vault.log.line(format_args!(
                    "conflict_merge_skip path={:?} reason=non_utf8 base_utf8={} theirs_utf8={} ours_utf8={}",
                    facts.path, base.is_some(), theirs.is_some(), ours.is_some()
                ));
            }
            Ok(None)
        }
    }
}

fn text(vault: &Vault<'_>, file: &RemoteFile) -> Result<Option<String>, SyncError> {
    let mut bytes = Vec::new();
    vault.remote.download(file, &mut bytes)?;
    whole(file, bytes.len())?;
    Ok(String::from_utf8(bytes).ok())
}

fn merge(
    vault: &Vault<'_>,
    facts: &Facts<'_>,
    path: &Path,
    remote: &RemoteFile,
    texts: &Texts,
) -> Result<(), SyncError> {
    let expected = local_hash(vault.root, facts)?;
    let merged = merge_external_change(&texts.base, &texts.theirs, &texts.ours);
    let merged_text = apply_edits(&texts.ours, &merged.edits);
    if vault.log.enabled() {
        let preview = merged
            .displaced
            .iter()
            .take(3)
            .map(|line| truncate_line(line, 120))
            .collect::<Vec<_>>()
            .join(" | ");
        vault.log.line(format_args!(
            "conflict_merge_result path={:?} base_lines={} theirs_lines={} ours_lines={} edits={} displaced={} coarse={} displaced_preview={:?}",
            facts.path,
            texts.base.split('\n').count(),
            texts.theirs.split('\n').count(),
            texts.ours.split('\n').count(),
            merged.edits.len(),
            merged.displaced.len(),
            merged.coarse,
            preview
        ));
    }
    let written = match write_content_checked(path, &merged_text, Some(&expected)) {
        WriteOutcome::Written(hash) => hash,
        WriteOutcome::Conflict { actual } => {
            if vault.log.enabled() {
                vault.log.line(format_args!(
                    "conflict_merge_write_failed path={:?} expected={} actual={}",
                    facts.path,
                    expected,
                    actual.as_deref().unwrap_or("none")
                ));
            }
            return Err(SyncError::Changed);
        }
        WriteOutcome::Failed(error) => return Err(SyncError::File(error)),
    };
    let preserved = if !merged.displaced.is_empty() {
        preserve_copy(
            vault,
            path,
            &merged.displaced.join("\n"),
            ConflictReport { cause: ConflictCause::Displaced, synced_hash: None },
        )
    } else {
        None
    };
    let modified = stat(&fs::metadata(path)?)?.modified;
    let uploaded = vault.remote.upload(facts.path, &FileContent::open(path)?, modified, Some(remote))?;
    if vault.log.enabled() {
        vault.log.line(format_args!(
            "conflict_merge_uploaded path={:?} hash={} rev={} checksum={} displaced_copy={:?}",
            facts.path, written, uploaded.rev, uploaded.checksum, preserved
        ));
    }
    remember(vault, facts.path, written, UNKNOWN, uploaded)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KeepBothWinner {
    Local,
    Remote,
}

fn choose_keep_both_winner(
    local_size: u64,
    local_modified: u64,
    remote_size: u64,
    remote_modified: u64,
) -> (KeepBothWinner, &'static str) {
    if local_size == 0 && remote_size > 0 {
        (KeepBothWinner::Remote, "empty_guard")
    } else if remote_size == 0 && local_size > 0 {
        (KeepBothWinner::Local, "empty_guard")
    } else if local_modified > 0 && remote_modified > 0 && remote_modified > local_modified {
        (KeepBothWinner::Remote, "remote_newer")
    } else if local_modified > 0 && remote_modified > 0 && local_modified > remote_modified {
        (KeepBothWinner::Local, "local_newer")
    } else {
        (KeepBothWinner::Local, "default_local")
    }
}

fn keep_both(vault: &Vault<'_>, facts: &Facts<'_>, path: &Path, remote: &RemoteFile) -> Result<(), SyncError> {
    let label = copy_stem(&title(path), &LocalMinute::now(), vault.device, vault.language);
    let extension = path
        .extension()
        .map(|ext| format!(".{}", ext.to_string_lossy()))
        .unwrap_or_else(|| ".md".to_owned());
    let local_file = facts.local;
    let (winner, reason) = match local_file {
        Some(file) => choose_keep_both_winner(file.size, file.modified, remote.size, remote.modified),
        None => (KeepBothWinner::Remote, "local_missing"),
    };
    if vault.log.enabled() {
        let local = match local_file {
            Some(file) => format!("size={} modified={}", file.size, file.modified),
            None => "none".to_owned(),
        };
        vault.log.line(format_args!(
            "conflict_keep_both path={:?} winner={:?} reason={} remote=({}) local=({}) device={} label={:?}",
            facts.path,
            winner,
            reason,
            remote_summary(remote),
            local,
            vault.device,
            label
        ));
    }
    let net = vault.net();
    let staged = stage(&net, remote)?;
    let content = staged.open()?;
    if winner == KeepBothWinner::Remote {
        let expected = local_file.map(|_| local_hash(vault.root, facts)).transpose()?;
        let copy = if let Some(local) = local_file {
            let local_content = FileContent::open(path)?;
            let created = free_copy(path, &label, &extension, |target| create_content(target, &local_content))?;
            if vault.log.enabled() {
                vault.log.line(format_args!(
                    "conflict_copy_created path={:?} copy={:?} cause=Diverged winner=Remote local_size={} remote_rev={}",
                    facts.path, created, local.size, remote.rev
                ));
            }
            Some(created)
        } else {
            None
        };
        let written = match write_content_checked(path, &content, expected.as_deref()) {
            WriteOutcome::Written(hash) => hash,
            WriteOutcome::Conflict { .. } => {
                if let Some(copy) = copy {
                    let _ = fs::remove_file(copy);
                }
                return Err(SyncError::Changed);
            }
            WriteOutcome::Failed(error) => {
                if let Some(copy) = copy {
                    let _ = fs::remove_file(copy);
                }
                return Err(SyncError::File(error));
            }
        };
        let saved = stat(&fs::metadata(path)?)?;
        if vault.log.enabled() {
            vault.log.line(format_args!(
                "conflict_keep_both_pulled path={:?} hash={} rev={} checksum={} copy={:?}",
                facts.path, written, remote.rev, remote.checksum, copy
            ));
        }
        return remember(vault, facts.path, written, saved, remote.clone());
    }
    let copy = free_copy(path, &label, &extension, |target| create_content(target, &content))?;
    if vault.log.enabled() {
        vault.log.line(format_args!(
            "conflict_copy_created path={:?} copy={:?} cause=Diverged remote_rev={}",
            facts.path, copy, remote.rev
        ));
    }
    let (hash, uploaded) = upload(&net, facts).inspect_err(|error| {
        if vault.log.enabled() {
            vault.log.line(format_args!(
                "conflict_keep_both_upload_failed path={:?} error={error}",
                facts.path
            ));
        }
        let _ = fs::remove_file(&copy);
    })?;
    if vault.log.enabled() {
        vault.log.line(format_args!(
            "conflict_keep_both_uploaded path={:?} hash={} rev={} checksum={} copy={:?}",
            facts.path, hash, uploaded.rev, uploaded.checksum, copy
        ));
    }
    remember(vault, facts.path, hash, present(facts.local)?, uploaded)
}

pub fn preserve_copy(
    vault: &Vault<'_>,
    path: &Path,
    body: &str,
    report: ConflictReport,
) -> Option<PathBuf> {
    if body.chars().all(|symbol| symbol.is_whitespace()) {
        if vault.log.enabled() {
            vault.log.line(format_args!(
                "conflict_copy_skipped path={:?} cause={:?} reason=whitespace",
                path, report.cause
            ));
        }
        return None;
    }
    let moment = LocalMinute::now();
    let stem = title(path);
    let label = copy_stem(&stem, &moment, vault.device, vault.language);
    let header = format!(
        "---\nконфликт: {} {}\nзаметка: \"{}\"\nпричина: \"{}\"\n---\n\n> This is a conflict copy. The text below was not written into the note.\n> **Why.** {}\n> **When.** {} {}\n\n## Текст, который не попал в заметку\n\n",
        moment.date,
        moment.time,
        stem,
        report.cause.title(),
        report.cause.explanation(),
        moment.date,
        moment.time,
    );
    let content = format!("{header}{body}\n");
    let created = free_copy(path, &label, ".md", |target| create_bytes(target, content.as_bytes())).ok();
    if vault.log.enabled() {
        if created.is_none() {
            vault.log.line(format_args!(
                "conflict_copy_failed path={:?} cause={:?} body_lines={}",
                path,
                report.cause,
                body.split('\n').count()
            ));
        } else {
            vault.log.line(format_args!(
                "conflict_copy_created path={:?} copy={:?} cause={:?} body_lines={} synced_hash={:?}",
                path,
                created,
                report.cause,
                body.split('\n').count(),
                report.synced_hash
            ));
        }
    }
    created
}

fn free_copy(
    note: &Path,
    label: &str,
    extension: &str,
    create: impl FnMut(&Path) -> WriteOutcome,
) -> Result<PathBuf, SyncError> {
    let mut create = create;
    for attempt in 0..1000u32 {
        let target = crate::sync::write::sibling_path(note, label, extension, attempt as usize);
        if target.exists() {
            continue;
        }
        match create(&target) {
            WriteOutcome::Written(_) => return Ok(target),
            WriteOutcome::Conflict { .. } => continue,
            WriteOutcome::Failed(error) => return Err(SyncError::File(error)),
        }
    }
    Err(SyncError::Changed)
}
