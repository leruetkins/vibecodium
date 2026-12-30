//! Per-vault SQLite link index and its background builder.

use std::cell::{Ref, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::parser::{extract_links, extract_links_reader, relative_key, short_key};
use super::repository::{BacklinkRow, GraphLinkRow, IndexedLink, LinkRow, Repository};

#[derive(Clone, Debug, Default)]
pub(crate) struct GraphData {
    pub(crate) documents: Vec<String>,
    pub(crate) links: Vec<GraphLinkRow>,
}

enum Job {
    Reset {
        workspace: Option<PathBuf>,
        files: Vec<PathBuf>,
    },
    SetFiles(Vec<PathBuf>),
    Update {
        paths: Vec<PathBuf>,
        force: bool,
    },
}

/// Read side of the link index. Queries run on the UI thread against a small
/// WAL database; a background thread owns all writes.
pub(crate) struct WikiIndex {
    jobs: Sender<Job>,
    read: RefCell<Option<Repository>>,
    root: Option<PathBuf>,
    revision: Arc<AtomicU64>,
}

impl WikiIndex {
    pub(crate) fn spawn(workspace: Option<PathBuf>) -> Self {
        let (jobs_tx, jobs_rx) = std::sync::mpsc::channel();
        let revision = Arc::new(AtomicU64::new(0));
        let worker_revision = Arc::clone(&revision);
        let worker_workspace = workspace.clone();
        std::thread::Builder::new()
            .name("wiki-index".into())
            .spawn(move || run_worker(jobs_rx, worker_workspace, worker_revision))
            .expect("spawn wiki index worker");
        Self {
            jobs: jobs_tx,
            read: RefCell::new(None),
            root: workspace,
            revision,
        }
    }

    /// Opens the read connection on first query, never during a tree reload.
    fn repository(&self) -> Option<Ref<'_, Repository>> {
        let missing = { self.read.borrow().is_none() };
        if missing {
            *self.read.borrow_mut() = self.root.as_deref().map(open_db);
        }
        let read = self.read.borrow();
        if read.is_some() {
            Some(Ref::map(read, |repo| repo.as_ref().unwrap()))
        } else {
            None
        }
    }

    pub(crate) fn set_files(&mut self, workspace: &Path, files: Vec<PathBuf>) {
        if self.root.as_deref() != Some(workspace) {
            *self.read.borrow_mut() = None;
            self.root = Some(workspace.to_path_buf());
            let _ = self.jobs.send(Job::Reset {
                workspace: Some(workspace.to_path_buf()),
                files,
            });
        } else {
            let _ = self.jobs.send(Job::SetFiles(files));
        }
    }

    pub(crate) fn reset(&mut self, workspace: Option<PathBuf>) {
        *self.read.borrow_mut() = None;
        self.root = workspace.clone();
        let _ = self.jobs.send(Job::Reset { workspace, files: Vec::new() });
    }

    pub(crate) fn update_paths(&self, paths: Vec<PathBuf>) {
        let _ = self.jobs.send(Job::Update { paths, force: true });
    }

    pub(crate) fn refresh_paths(&self, paths: Vec<PathBuf>) {
        let _ = self.jobs.send(Job::Update { paths, force: false });
    }

    pub(crate) fn revision(&self) -> u64 {
        self.revision.load(Ordering::Relaxed)
    }

    #[cfg(test)]
    pub(crate) fn outgoing(&self, path: &Path) -> Vec<LinkRow> {
        let Some((read, root)) = self.repository().zip(self.root.as_deref()) else {
            return Vec::new();
        };
        let Some(rel) = relative_path(path, root) else {
            return Vec::new();
        };
        read.outgoing(&rel).unwrap_or_default()
    }

    /// Extracts outgoing links directly from an in-memory note buffer so UI
    /// updates immediately without waiting for auto-save and SQLite indexing.
    pub(crate) fn outgoing_from_text(&self, path: &Path, text: &str) -> Vec<LinkRow> {
        let Some(root) = self.root.as_deref() else {
            return Vec::new();
        };
        let Some(rel) = relative_path(path, root) else {
            return Vec::new();
        };
        let targets = self.vault_targets();
        let mut rows = Vec::new();
        for parsed in extract_links(text) {
            let target_path = targets.resolve(&rel, &parsed.target).unwrap_or_default();
            if target_path == rel {
                continue;
            }
            rows.push(LinkRow {
                target_path,
                target_key: relative_key(&parsed.target),
                target_raw: parsed.target,
                kind: parsed.kind,
                anchor: parsed.anchor,
                byte_offset: parsed.byte_offset,
            });
        }
        rows
    }

    pub(crate) fn backlinks(&self, path: &Path) -> Vec<BacklinkRow> {
        self.backlinks_limited(path, 200)
    }

    pub(crate) fn all_backlinks(&self, path: &Path) -> Vec<BacklinkRow> {
        self.backlinks_limited(path, 100_000)
    }

    fn backlinks_limited(&self, path: &Path, limit: usize) -> Vec<BacklinkRow> {
        let Some((read, root)) = self.repository().zip(self.root.as_deref()) else {
            return Vec::new();
        };
        let Some(rel) = relative_path(path, root) else {
            return Vec::new();
        };
        read.backlinks(&rel, &relative_key(&rel), &short_key(&rel), limit)
            .unwrap_or_default()
    }

    pub(crate) fn vault_targets(&self) -> VaultTargets {
        let stored = self
            .repository()
            .and_then(|read| read.stored_paths().ok())
            .unwrap_or_default();
        VaultTargets::from_rel_paths(stored)
    }

    pub(crate) fn node_link_counts(&self, node_id: &str) -> (usize, usize) {
        self.repository()
            .and_then(|read| read.link_counts(node_id).ok())
            .unwrap_or((0, 0))
    }

    pub(crate) fn pages_linking_to(&self, target_path: &str) -> Vec<String> {
        self.repository()
            .and_then(|read| read.pages_linking_to(target_path).ok())
            .unwrap_or_default()
    }

    pub(crate) fn graph_data(&self) -> GraphData {
        let Some(read) = self.repository() else {
            return GraphData::default();
        };
        GraphData {
            documents: read.graph_documents().unwrap_or_default(),
            links: read.graph_links().unwrap_or_default(),
        }
    }
}

fn open_db(workspace: &Path) -> Repository {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    workspace.to_string_lossy().hash(&mut hasher);
    let path = crate::state::app_data_dir()
        .join("wiki-index")
        .join(format!("{:016x}.sqlite3", hasher.finish()));
    Repository::open(&path).expect("open wiki link index")
}

fn relative_path(path: &Path, root: &Path) -> Option<String> {
    path.strip_prefix(root)
        .ok()
        .map(|p| p.to_string_lossy().replace('\\', "/"))
}

fn normalize_rel(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for component in Path::new(path).components() {
        match component {
            Component::Normal(part) => parts.push(part.to_str().unwrap_or("")),
            Component::ParentDir => {
                parts.pop();
            }
            Component::CurDir => {}
            _ => {}
        }
    }
    parts.join("/")
}

fn with_extension(path: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or(path);
    if name.contains('.') {
        path.to_string()
    } else {
        format!("{path}.md")
    }
}

fn signature(path: &Path) -> String {
    match crate::save_manager::file_stamp(path) {
        Some((len, modified)) => {
            let nanos = modified
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            format!("{len}:{nanos}")
        }
        None => String::new(),
    }
}

/// Tree reloads arrive in bursts (save, fs watcher, tab switch); one short
/// debounce keeps a burst from re-reading the whole vault several times.
const INDEX_DEBOUNCE: Duration = Duration::from_millis(600);

fn candidate_rank(p: &str) -> (usize, usize, String) {
    let depth = p.bytes().filter(|&b| b == b'/').count();
    let lower = p.to_ascii_lowercase();
    let ext_rank = if lower.ends_with(".md") || lower.ends_with(".markdown") {
        0usize
    } else {
        1usize
    };
    (depth, ext_rank, p.to_string())
}

fn prefer_candidate(existing: &str, candidate: &str) -> bool {
    candidate_rank(candidate) < candidate_rank(existing)
}

fn insert_preferred(map: &mut HashMap<String, String>, key: String, value: String) {
    match map.get_mut(&key) {
        Some(existing) if prefer_candidate(existing, &value) => *existing = value,
        Some(_) => {}
        None => {
            map.insert(key, value);
        }
    }
}

#[derive(Default)]
pub(crate) struct VaultTargets {
    live: HashSet<String>,
    live_lower: HashMap<String, String>,
    rel_keys: HashMap<String, String>,
    file_names: HashMap<String, String>,
    title_keys: HashMap<String, String>,
}

impl VaultTargets {
    pub(crate) fn from_rel_paths(rels: impl IntoIterator<Item = String>) -> Self {
        let mut out = Self::default();
        for rel in rels {
            out.insert(rel);
        }
        out
    }

    pub(crate) fn with_moved(&self, moved: &[(String, String)]) -> Self {
        let map: HashMap<&str, &str> = moved
            .iter()
            .map(|(old_rel, new_rel)| (old_rel.as_str(), new_rel.as_str()))
            .collect();
        let next_rels = self.live.iter().map(|rel| {
            map.get(rel.as_str())
                .map(|new_rel| (*new_rel).to_string())
                .unwrap_or_else(|| rel.clone())
        });
        Self::from_rel_paths(next_rels)
    }

    fn clear(&mut self) {
        self.live.clear();
        self.live_lower.clear();
        self.rel_keys.clear();
        self.file_names.clear();
        self.title_keys.clear();
    }

    fn insert(&mut self, rel: String) {
        self.live_lower
            .entry(rel.to_lowercase())
            .or_insert_with(|| rel.clone());
        insert_preferred(&mut self.rel_keys, relative_key(&rel), rel.clone());
        let file_name = rel.rsplit('/').next().unwrap_or(&rel).to_lowercase();
        insert_preferred(&mut self.file_names, file_name, rel.clone());
        insert_preferred(&mut self.title_keys, short_key(&rel), rel.clone());
        self.live.insert(rel);
    }

    /// Whether the index knows at least one vault note. An empty target set
    /// usually means the background index has not finished its first pass yet.
    pub(crate) fn is_empty(&self) -> bool {
        self.live.is_empty()
    }

    pub(crate) fn resolve(&self, source_rel: &str, target: &str) -> Option<String> {
        let raw = target.trim_start_matches("./");
        if raw.is_empty() || raw.starts_with('#') {
            return None;
        }
        let parent = source_rel.rsplit_once('/').map(|(p, _)| p).unwrap_or("");
        let candidates = [
            normalize_rel(&format!("{parent}/{raw}")),
            normalize_rel(raw),
        ];
        for candidate in &candidates {
            let with_ext = with_extension(candidate);
            if self.live.contains(&with_ext) {
                return Some(with_ext);
            }
            if let Some(exact) = self.live_lower.get(&with_ext.to_lowercase()) {
                return Some(exact.clone());
            }
            let name = candidate.rsplit('/').next().unwrap_or(candidate);
            if !name.contains('.') {
                if let Some(exact) = self.rel_keys.get(&relative_key(candidate)) {
                    return Some(exact.clone());
                }
            }
        }
        let norm_raw = normalize_rel(raw);
        if !norm_raw.contains('/') {
            if norm_raw.contains('.') {
                if let Some(exact) = self.file_names.get(&norm_raw.to_lowercase()) {
                    return Some(exact.clone());
                }
            } else if let Some(exact) = self.title_keys.get(&relative_key(&norm_raw)) {
                return Some(exact.clone());
            }
        }
        None
    }
}

struct WorkerState {
    root: Option<PathBuf>,
    conn: Option<Repository>,
    files: Vec<PathBuf>,
    targets: VaultTargets,
    pending: Option<(Instant, Vec<PathBuf>)>,
}

impl WorkerState {
    fn new(workspace: Option<PathBuf>) -> Self {
        Self {
            conn: workspace.as_deref().map(open_db),
            root: workspace,
            files: Vec::new(),
            targets: VaultTargets::default(),
            pending: None,
        }
    }

    fn handle(&mut self, job: Job, revision: &AtomicU64) {
        match job {
            Job::Reset { workspace, files } => {
                self.root = workspace;
                self.conn = self.root.as_deref().map(open_db);
                self.files.clear();
                self.targets.clear();
                self.pending = None;
                self.set_files(files);
                revision.fetch_add(1, Ordering::Relaxed);
            }
            Job::SetFiles(files) => {
                self.pending = Some((Instant::now(), files));
            }
            Job::Update { paths, force } => {
                let mut changed = false;
                for path in paths {
                    if self.index_file(&path, force) {
                        changed = true;
                    }
                }
                if changed {
                    revision.fetch_add(1, Ordering::Relaxed);
                }
            }
        }
    }

    fn flush_pending(&mut self, revision: &AtomicU64) {
        let due = self
            .pending
            .as_ref()
            .is_some_and(|(at, _)| at.elapsed() >= INDEX_DEBOUNCE);
        if due {
            let (_, files) = self.pending.take().unwrap();
            if self.set_files(files) {
                revision.fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    fn set_files(&mut self, files: Vec<PathBuf>) -> bool {
        let (Some(_), Some(root)) = (self.conn.as_ref(), self.root.clone()) else {
            return false;
        };
        let mut changed = false;
        let mut force_pages: HashSet<String> = HashSet::new();

        if files != self.files {
            let prev_live = std::mem::take(&mut self.targets.live);
            self.files = files;
            self.targets.clear();

            let mut any_added = false;
            for path in &self.files {
                if let Some(rel) = relative_path(path, &root) {
                    if !prev_live.contains(&rel) {
                        any_added = true;
                    }
                    self.targets.insert(rel);
                }
            }

            if let Some(conn) = self.conn.as_ref() {
                let known = conn.stored_paths().unwrap_or_default();
                let mut removed = Vec::new();
                for rel in known {
                    if !self.targets.live.contains(&rel) {
                        removed.push(rel);
                    }
                }
                if !removed.is_empty() {
                    for rem in &removed {
                        if let Ok(pages) = conn.pages_linking_to(rem) {
                            force_pages.extend(pages);
                        }
                        let _ = conn.remove_document(rem);
                    }
                    changed = true;
                }
                if any_added {
                    if let Ok(pages) = conn.pages_with_unresolved() {
                        force_pages.extend(pages);
                    }
                }
            }
        }

        for path in self.files.clone() {
            let force = relative_path(&path, &root)
                .is_some_and(|rel| force_pages.contains(&rel));
            if self.index_file(&path, force) {
                changed = true;
            }
        }
        changed
    }

    fn index_file(&mut self, path: &Path, force: bool) -> bool {
        let (Some(conn), Some(root)) = (self.conn.as_ref(), self.root.as_deref()) else {
            return false;
        };
        let Some(rel) = relative_path(path, root) else {
            return false;
        };
        let stamp = signature(path);
        if !force && conn.signature(&rel).as_deref() == Some(stamp.as_str()) {
            return false;
        }
        let Ok(file) = std::fs::File::open(path) else {
            return false;
        };
        let Ok(parsed_links) = extract_links_reader(std::io::BufReader::new(file)) else {
            return false;
        };
        let mut links = Vec::new();
        for parsed in parsed_links {
            let target_path = self.targets.resolve(&rel, &parsed.target).unwrap_or_default();
            if target_path == rel {
                continue;
            }
            links.push(IndexedLink {
                target_path,
                target_key: relative_key(&parsed.target),
                target_raw: parsed.target,
                kind: parsed.kind,
                byte_offset: parsed.byte_offset,
                offset_utf16: parsed.offset_utf16,
                anchor: parsed.anchor,
            });
        }
        conn.replace_document(&rel, &stamp, &links).is_ok()
    }
}

fn run_worker(jobs: Receiver<Job>, workspace: Option<PathBuf>, revision: Arc<AtomicU64>) {
    const IDLE_WAIT: Duration = Duration::from_millis(50);
    let mut state = WorkerState::new(workspace);
    loop {
        match jobs.recv_timeout(IDLE_WAIT) {
            Ok(job) => {
                state.handle(job, &revision);
                while let Ok(job) = jobs.try_recv() {
                    state.handle(job, &revision);
                }
            }
            // A debounced file set must also flush while no new jobs arrive.
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        state.flush_pending(&revision);
    }
}
