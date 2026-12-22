use crate::settings::SyncSettings;
use crate::sync::decide::{settle, Action};
use crate::sync::halt::Halt;
use crate::sync::log::Log;
use crate::sync::measure::survey;
use crate::sync::progress::Progress;
use crate::sync::records::{Large, Record, Records, Size};
use crate::sync::remote::{Remote, RemoteError, RemoteFile};
use crate::sync::scan::{absolute, service, LocalFile};
use crate::sync::transfer::{execute, fail, Net};
use crate::sync::view::observe;
use crate::sync::SyncError;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::time::Instant;

pub trait Watch: Sync {
    fn measured(&self, large: Vec<Large>, size: Size);
    fn progress(&self, progress: Progress);
    fn stopped(&self) -> bool;
}

pub struct Vault<'a> {
    pub root: &'a Path,
    pub remote: &'a dyn Remote,
    pub records: &'a Records,
    pub staging: &'a Path,
    pub scope: SyncSettings,
    pub watch: &'a dyn Watch,
    pub allow_deletions: bool,
    pub allowed: &'a [String],
    pub ignored: &'a [String],
    pub device: &'a str,
    pub language: &'a str,
    pub log: &'a Log,
}

impl Vault<'_> {
    pub fn net(&self) -> Net<'_> {
        Net { root: self.root, remote: self.remote, staging: self.staging, watch: self.watch, log: self.log }
    }
}

pub struct Facts<'a> {
    pub path: &'a str,
    pub local: Option<LocalFile>,
    pub hash: Option<String>,
    pub remote: Option<&'a RemoteFile>,
    pub record: Option<&'a Record>,
}

pub const LARGE: u64 = 10 * 1024 * 1024;
const GUARDED_FROM: usize = 10;

#[derive(Default)]
pub struct Outcome {
    pub progress: Progress,
    pub failed: Vec<(String, SyncError)>,
    pub stopped: bool,
}

pub fn run(vault: &Vault<'_>) -> Result<Outcome, SyncError> {
    let started = Instant::now();
    let _ = fs::remove_dir_all(vault.staging);
    let remote = Halt { inner: vault.remote, watch: vault.watch };
    let vault = &Vault {
        remote: &remote,
        root: vault.root,
        records: vault.records,
        staging: vault.staging,
        scope: vault.scope.clone(),
        watch: vault.watch,
        allow_deletions: vault.allow_deletions,
        allowed: vault.allowed,
        ignored: vault.ignored,
        device: vault.device,
        language: vault.language,
        log: vault.log,
    };
    if vault.log.enabled() {
        let cursor = vault.records.state("cursor").ok().flatten().unwrap_or_default();
        let scope = vault.records.state("scope").ok().flatten().unwrap_or_default();
        vault.log.line(format_args!(
            "pass_start root={:?} trash={} history={} allow_deletions={} saved_scope={:?} saved_cursor={:?}",
            vault.root.display().to_string(),
            vault.scope.trash,
            vault.scope.history,
            vault.allow_deletions,
            scope,
            cursor
        ));
    }
    let records = vault.records.all()?;
    if vault.log.enabled() {
        vault.log.line(format_args!("records count={}", records.len()));
    }
    let local = survey(vault, &records)?;
    let mut outcome = Outcome::default();
    if vault.log.enabled() {
        vault.log.line(format_args!("survey local_files={} kept={}", local.files.len(), local.kept.len()));
    }
    if stopped(vault, &mut outcome) {
        log_end(vault, &outcome, started.elapsed().as_millis(), "stopped_after_survey");
        return Ok(outcome);
    }
    let (view, cursor) = observe(vault)?;
    if view.emptied() && !records.is_empty() {
        if vault.log.enabled() {
            vault.log.line(format_args!("pass_stop reason=empty_cloud records={}", records.len()));
        }
        return Err(RemoteError::Failed(
            "the cloud folder is empty or missing while local records exist; pass stopped".into(),
        )
        .into());
    }
    let paths: BTreeSet<&String> = local
        .files
        .keys()
        .chain(view.paths())
        .chain(records.keys())
        .filter(|path| {
            !local.kept.contains(*path)
                && vault.scope.included(path)
                && !vault.ignored.contains(*path)
        })
        .collect();
    if vault.log.enabled() {
        vault.log.line(format_args!("paths considered={}", paths.len()));
    }
    let mut plan = Vec::new();
    for path in paths {
        if stopped(vault, &mut outcome) {
            log_end(vault, &outcome, started.elapsed().as_millis(), "stopped_during_plan");
            return Ok(outcome);
        }
        let record = records.get(path);
        let facts = Facts {
            path,
            local: local.files.get(path).copied(),
            hash: None,
            remote: view.get(path, record),
            record,
        };
        match settle(vault, facts) {
            Ok(step) => plan.extend(step),
            Err(error) => fail(vault, &mut outcome, path, error)?,
        }
    }
    let deletions = plan
        .iter()
        .filter(|(_, action)| matches!(action, Action::DeleteLocal | Action::DeleteRemote))
        .count();
    if vault.log.enabled() {
        let mut counts = [0usize; 7];
        for (_, action) in &plan {
            counts[action_index(*action)] += 1;
        }
        vault.log.line(format_args!(
            "plan total={} push={} pull={} delete_local={} delete_remote={} conflict={} match={} forget={} deletions={}",
            plan.len(), counts[0], counts[1], counts[2], counts[3], counts[4], counts[5], counts[6], deletions
        ));
    }
    if !vault.allow_deletions && records.len() >= GUARDED_FROM && deletions * 2 > records.len() {
        if vault.log.enabled() {
            vault.log.line(format_args!("pass_stop reason=deletion_guard deletions={} records={}", deletions, records.len()));
        }
        return Err(SyncError::Deletions { planned: deletions, synced: records.len() });
    }
    plan.sort_by_key(phase);
    outcome.progress = Progress::plan(plan.iter().map(|(_, action)| *action));
    vault.watch.progress(outcome.progress);
    make_folders(vault, &plan);
    for steps in plan.chunk_by(|left, right| phase(left) == phase(right)) {
        execute(vault, steps, &mut outcome)?;
        if outcome.stopped {
            log_end(vault, &outcome, started.elapsed().as_millis(), "stopped_during_execute");
            return Ok(outcome);
        }
    }
    if outcome.failed.is_empty() {
        vault.records.commit(&cursor, &vault.scope.fingerprint())?;
        if vault.log.enabled() {
            vault.log.line(format_args!("cursor_commit cursor={:?}", cursor));
        }
    } else if outcome
        .failed
        .iter()
        .any(|(_, error)| matches!(error, SyncError::Remote(RemoteError::Stale)))
    {
        vault.records.forget_cursor()?;
        if vault.log.enabled() {
            vault.log.line(format_args!("cursor_forget reason=stale_failure"));
        }
    }
    log_end(vault, &outcome, started.elapsed().as_millis(), "complete");
    Ok(outcome)
}

fn action_index(action: Action) -> usize {
    match action {
        Action::Push => 0,
        Action::Pull => 1,
        Action::DeleteLocal => 2,
        Action::DeleteRemote => 3,
        Action::Conflict => 4,
        Action::Match => 5,
        Action::Forget => 6,
    }
}

fn log_end(vault: &Vault<'_>, outcome: &Outcome, elapsed_ms: u128, reason: &str) {
    if !vault.log.enabled() {
        return;
    }
    vault.log.line(format_args!(
        "pass_end reason={} failed={} stopped={} elapsed_ms={}",
        reason,
        outcome.failed.len(),
        outcome.stopped,
        elapsed_ms
    ));
}

fn phase((facts, action): &(Facts<'_>, Action)) -> u8 {
    match (service(facts.path), action) {
        (false, Action::DeleteLocal) => 2,
        (service, _) => u8::from(service),
    }
}

fn make_folders(vault: &Vault<'_>, plan: &[(Facts<'_>, Action)]) {
    let arriving = plan
        .iter()
        .filter(|(facts, action)| matches!(action, Action::Pull) && facts.local.is_none() && !service(facts.path));
    let folders: BTreeSet<&str> = arriving
        .filter_map(|(facts, _)| facts.path.rsplit_once('/'))
        .map(|(folder, _)| folder)
        .collect();
    for folder in folders {
        let path = absolute(vault.root, folder);
        let _ = fs::create_dir_all(path);
    }
}

pub fn stopped(vault: &Vault<'_>, outcome: &mut Outcome) -> bool {
    outcome.stopped = vault.watch.stopped();
    outcome.stopped
}
