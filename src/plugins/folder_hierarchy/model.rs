//! Pure tree, selection, and Git-Graph link-model types for folder hierarchies.

use std::collections::{HashMap, HashSet};

use super::config::{Journal, LinkFormat};

pub const COLOR_COUNT: usize = 7;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuilderMode {
    Build,
    Remove,
}

#[derive(Debug, Clone)]
pub struct FolderNode {
    pub path: String,
    pub name: String,
    pub note_path: String,
    /// Relative paths of `.md` files directly inside this folder (including `note_path` if present).
    pub files: Vec<String>,
    pub children: Vec<FolderNode>,
    pub expanded: bool,
    pub total_notes: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedWrite {
    pub path: String,
    pub before: String,
    pub after: String,
    pub targets: Vec<String>,
    pub removed_targets: Vec<String>,
    pub created_frontmatter: bool,
    pub created_links_property: bool,
    pub created: bool,
    pub trash: bool,
    pub manual: Option<String>,
    pub owned: Vec<String>,
    pub values: HashMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanConflict {
    pub path: String,
    pub reason: String,
}

#[derive(Debug, Clone, Default)]
pub struct Plan {
    pub writes: Vec<PlannedWrite>,
    pub conflicts: Vec<PlanConflict>,
    pub selected_count: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EdgeState {
    New,
    Kept,
    Removed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Category {
    New,
    Changed,
    Removed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeState {
    Create,
    Trash,
    Change,
    Same,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkEdge {
    pub source: String,
    pub target: String,
    pub state: EdgeState,
    pub category: Option<Category>,
}

#[derive(Debug, Clone, Default)]
pub struct NodeInfo {
    pub state: Option<NodeState>,
    pub categories: HashSet<Category>,
}

#[derive(Debug, Clone, Default)]
pub struct LinkModel {
    pub edges: Vec<LinkEdge>,
    pub nodes: HashMap<String, NodeInfo>,
}

pub fn normalize_path(path: &str) -> String {
    let replaced = path.replace('\\', "/");
    let stripped = replaced.strip_prefix("./").unwrap_or(&replaced);
    let mut out = String::with_capacity(stripped.len());
    let mut prev_slash = false;
    for ch in stripped.chars() {
        if ch == '/' {
            if !out.is_empty() && !prev_slash {
                out.push('/');
            }
            prev_slash = true;
        } else {
            out.push(ch);
            prev_slash = false;
        }
    }
    out
}

pub fn parent_dir(path: &str) -> &str {
    match path.rfind('/') {
        Some(idx) => &path[..idx],
        None => "",
    }
}

pub fn folder_note_path(folder_path: &str, vault_name: &str) -> String {
    if folder_path.is_empty() {
        format!("{vault_name}.md")
    } else {
        let name = folder_path.rsplit('/').next().unwrap_or(folder_path);
        format!("{folder_path}/{name}.md")
    }
}

pub fn is_unsafe_obsidian_path(path: &str) -> bool {
    path.contains('#')
        || path.contains('|')
        || path.contains('^')
        || path.contains(':')
        || path.contains("%%")
        || path.contains("[[")
        || path.contains("]]")
}

pub fn encode_markdown_path(path: &str) -> String {
    normalize_path(path)
        .split('/')
        .map(encode_uri_component)
        .collect::<Vec<_>>()
        .join("/")
}

fn encode_uri_component(segment: &str) -> String {
    let mut out = String::with_capacity(segment.len());
    for byte in segment.as_bytes() {
        let ch = *byte;
        let unreserved = ch.is_ascii_alphanumeric()
            || matches!(
                ch,
                b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')'
            );
        if unreserved {
            out.push(ch as char);
        } else {
            use std::fmt::Write;
            let _ = write!(&mut out, "%{ch:02X}");
        }
    }
    out
}

pub fn make_link(target_path: &str, label: &str, format: LinkFormat) -> String {
    let normalized = normalize_path(target_path);
    let safe_label: String = label
        .chars()
        .filter(|c| !matches!(c, '[' | ']' | '\\' | '|'))
        .collect();
    match format {
        LinkFormat::Wikilink => {
            let no_ext = normalized
                .strip_suffix(".md")
                .or_else(|| normalized.strip_suffix(".MD"))
                .unwrap_or(&normalized);
            format!("[[{no_ext}|{safe_label}]]")
        }
        LinkFormat::MarkdownPlain => format!("[{safe_label}]({normalized})"),
        LinkFormat::MarkdownEncoded => {
            format!("[{safe_label}]({})", encode_markdown_path(&normalized))
        }
    }
}

/// Checks whether `target` is the folder note of `source`'s folder or any ancestor folder.
pub fn is_ancestor_note(
    source: &str,
    target: &str,
    vault_name: &str,
    is_folder_note: bool,
) -> bool {
    let src = normalize_path(source);
    let dst = normalize_path(target);
    let mut dir = parent_dir(&src).to_string();
    if is_folder_note {
        if dir.is_empty() {
            return false;
        }
        dir = parent_dir(&dir).to_string();
    }
    loop {
        if folder_note_path(&dir, vault_name) == dst {
            return true;
        }
        if dir.is_empty() {
            return false;
        }
        dir = parent_dir(&dir).to_string();
    }
}

/// Computes the Git-Graph link model from current journal links and planned writes.
pub fn compute_links(
    in_scope: &HashSet<String>,
    links: &HashMap<String, Vec<String>>,
    writes: &[PlannedWrite],
) -> LinkModel {
    let by_path: HashMap<&str, &PlannedWrite> =
        writes.iter().map(|w| (w.path.as_str(), w)).collect();
    let mut edges = Vec::new();
    let mut nodes: HashMap<String, NodeInfo> = HashMap::new();

    for write in writes {
        if !in_scope.contains(&write.path) {
            continue;
        }
        let info = nodes.entry(write.path.clone()).or_default();
        if write.trash {
            info.state = Some(NodeState::Trash);
            info.categories.insert(Category::Removed);
        } else if write.created {
            info.state = Some(NodeState::Create);
            info.categories.insert(Category::New);
        } else {
            info.state = Some(NodeState::Change);
        }
    }

    let mut all_sources: HashSet<&str> = links.keys().map(String::as_str).collect();
    all_sources.extend(by_path.keys().copied());

    for source in all_sources {
        if !in_scope.contains(source) {
            continue;
        }
        let write = by_path.get(source).copied();
        let before: &[String] = links.get(source).map(Vec::as_slice).unwrap_or(&[]);
        let after: &[String] = match write {
            Some(w) if w.trash => &[],
            Some(w) => &w.owned,
            None => before,
        };
        let replaced = after.iter().any(|t| !before.contains(t))
            && before.iter().any(|t| !after.contains(t));

        let mut targets: Vec<&str> = Vec::new();
        for t in before.iter().chain(after.iter()) {
            if !targets.contains(&t.as_str()) {
                targets.push(t.as_str());
            }
        }
        for target in targets {
            let state = if !after.iter().any(|t| t == target) {
                EdgeState::Removed
            } else if before.iter().any(|t| t == target) {
                EdgeState::Kept
            } else {
                EdgeState::New
            };
            let category = match state {
                EdgeState::Kept => {
                    if write.is_some_and(|w| w.targets.iter().any(|t| t == target)) {
                        Some(Category::Changed)
                    } else {
                        None
                    }
                }
                EdgeState::New => Some(if replaced {
                    Category::Changed
                } else {
                    Category::New
                }),
                EdgeState::Removed => Some(if replaced {
                    Category::Changed
                } else {
                    Category::Removed
                }),
            };
            edges.push(LinkEdge {
                source: source.to_string(),
                target: target.to_string(),
                state,
                category,
            });
            if let Some(cat) = category {
                nodes
                    .entry(source.to_string())
                    .or_default()
                    .categories
                    .insert(cat);
            }
        }
    }

    edges.sort_by_key(|edge| match edge.state {
        EdgeState::Removed => 0,
        EdgeState::Kept => 1,
        EdgeState::New => 2,
    });
    LinkModel { edges, nodes }
}

pub fn count_categories<'a>(
    paths: impl IntoIterator<Item = &'a str>,
    model: &LinkModel,
) -> (usize, usize, usize) {
    let (mut new_count, mut changed_count, mut removed_count) = (0, 0, 0);
    for path in paths {
        if let Some(info) = model.nodes.get(path) {
            if info.categories.contains(&Category::New) {
                new_count += 1;
            }
            if info.categories.contains(&Category::Changed) {
                changed_count += 1;
            }
            if info.categories.contains(&Category::Removed) {
                removed_count += 1;
            }
        }
    }
    (new_count, changed_count, removed_count)
}

pub fn filter_paths(
    model: &LinkModel,
    filter: &HashSet<Category>,
) -> (HashSet<String>, HashSet<String>) {
    let mut matched = HashSet::new();
    for (path, info) in &model.nodes {
        if info.categories.iter().any(|cat| filter.contains(cat)) {
            matched.insert(path.clone());
        }
    }
    let mut shown = matched.clone();
    for edge in &model.edges {
        if edge.category.is_some_and(|cat| filter.contains(&cat)) {
            shown.insert(edge.source.clone());
            shown.insert(edge.target.clone());
        }
    }
    (matched, shown)
}

/// Interactive selection and change-tracking state for the builder modal.
#[derive(Debug, Clone)]
pub struct BuilderSelection {
    pub mode: BuilderMode,
    pub root: FolderNode,
    pub selected: HashSet<String>,
    pub picked_files: HashSet<String>,
    pub overrides: HashMap<String, String>,
    pub auto_folders: HashSet<String>,
    pub open_targets: HashSet<String>,
    pub unlink: HashSet<String>,
    pub initial_selected: HashSet<String>,
    pub initial_picked_files: HashSet<String>,
    pub initial_auto_folders: HashSet<String>,
    pub initial_open_targets: HashSet<String>,
    pub graph_filter: HashSet<Category>,
    pub sticky_rows: HashSet<String>,
    pub file_limits: HashMap<String, usize>,
    pub search_query: String,
}

impl BuilderSelection {
    pub fn new(
        mut root: FolderNode,
        journal: &Journal,
        existing_files: &HashSet<String>,
        mode: BuilderMode,
    ) -> Self {
        let mut selected = HashSet::new();
        let mut picked_files = HashSet::new();
        let mut open_targets = HashSet::new();

        if mode == BuilderMode::Build {
            let targets: HashSet<&str> = journal
                .links
                .values()
                .flat_map(|v| v.iter().map(String::as_str))
                .collect();
            init_selection(
                &root,
                journal,
                existing_files,
                &targets,
                &mut selected,
                &mut picked_files,
                &mut open_targets,
            );
        }

        collapse_all_except_root(&mut root, true);
        reveal_linked(&mut root, journal);

        let initial_selected = selected.clone();
        let initial_picked_files = picked_files.clone();
        let initial_open_targets = open_targets.clone();

        Self {
            mode,
            root,
            selected,
            picked_files,
            overrides: HashMap::new(),
            auto_folders: HashSet::new(),
            open_targets,
            unlink: HashSet::new(),
            initial_selected,
            initial_picked_files,
            initial_auto_folders: HashSet::new(),
            initial_open_targets,
            graph_filter: HashSet::new(),
            sticky_rows: HashSet::new(),
            file_limits: HashMap::new(),
            search_query: String::new(),
        }
    }

    pub fn files_of(node: &FolderNode) -> Vec<String> {
        let mut files: Vec<String> = node
            .files
            .iter()
            .filter(|f| *f != &node.note_path)
            .cloned()
            .collect();
        files.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| a.cmp(b)));
        files
    }

    pub fn find_node(&self, folder_path: &str) -> Option<&FolderNode> {
        find_node_ref(&self.root, folder_path)
    }

    pub fn find_node_mut(&mut self, folder_path: &str) -> Option<&mut FolderNode> {
        find_node_mut_ref(&mut self.root, folder_path)
    }

    pub fn all_note_paths(&self) -> HashSet<String> {
        fn collect(node: &FolderNode, out: &mut HashSet<String>) {
            out.insert(node.note_path.clone());
            for f in &node.files {
                out.insert(f.clone());
            }
            for child in &node.children {
                collect(child, out);
            }
        }
        let mut out = HashSet::new();
        collect(&self.root, &mut out);
        out
    }

    pub fn set_expanded(&mut self, folder_path: &str, value: bool) {
        if let Some(node) = self.find_node_mut(folder_path) {
            node.expanded = value;
        }
    }

    pub fn expanded_paths(&self) -> HashSet<String> {
        fn collect(node: &FolderNode, out: &mut HashSet<String>) {
            if node.expanded {
                out.insert(node.path.clone());
            }
            for child in &node.children {
                collect(child, out);
            }
        }
        let mut out = HashSet::new();
        collect(&self.root, &mut out);
        out
    }

    pub fn restore_expanded_paths(&mut self, expanded: &HashSet<String>) {
        fn apply(node: &mut FolderNode, expanded: &HashSet<String>) {
            node.expanded = expanded.contains(&node.path);
            for child in &mut node.children {
                apply(child, expanded);
            }
        }
        apply(&mut self.root, expanded);
        self.root.expanded = true;
    }

    pub fn set_all_expanded(&mut self, value: bool) {
        set_expanded_recursive(&mut self.root, value);
        if !value {
            self.root.expanded = true;
        }
    }

    pub fn set_all(&mut self, value: bool, journal: &Journal, existing_files: &HashSet<String>) {
        let root_path = self.root.path.clone();
        self.set_branch(&root_path, value, true, journal, existing_files);
        if !value {
            self.overrides.clear();
        }
    }

    pub fn set_folder(
        &mut self,
        folder_path: &str,
        value: bool,
        journal: &Journal,
        existing_files: &HashSet<String>,
    ) {
        let Some(note_path) = self.find_node(folder_path).map(|n| n.note_path.clone()) else {
            return;
        };
        self.auto_folders.remove(folder_path);
        self.open_targets.remove(folder_path);
        if value {
            self.selected.insert(folder_path.to_string());
            return;
        }
        self.selected.remove(folder_path);
        self.overrides.remove(&note_path);
        self.mark_unlinked(&note_path, journal);
        if !existing_files.contains(&note_path) {
            self.overrides.retain(|_, target| target != &note_path);
        }
    }

    pub fn set_branch(
        &mut self,
        folder_path: &str,
        value: bool,
        deep: bool,
        journal: &Journal,
        existing_files: &HashSet<String>,
    ) {
        let Some((note_path, files, children)) = self.find_node(folder_path).map(|n| {
            (
                n.note_path.clone(),
                Self::files_of(n),
                n.children.iter().map(|c| c.path.clone()).collect::<Vec<_>>(),
            )
        }) else {
            return;
        };
        self.set_folder(folder_path, value, journal, existing_files);
        for file in files {
            if value {
                self.picked_files.insert(file.clone());
                self.unlink.remove(&file);
            } else {
                self.picked_files.remove(&file);
                self.overrides.remove(&file);
                self.mark_unlinked(&file, journal);
            }
        }
        if value {
            self.unlink.remove(&note_path);
        }
        if deep {
            for child in children {
                self.set_branch(&child, value, true, journal, existing_files);
            }
        }
        if !value {
            let parent = parent_path_in_tree(&self.root, folder_path);
            if let Some(p) = parent {
                self.prune_open_targets(&p, journal, existing_files);
            }
        }
    }

    pub fn set_file(
        &mut self,
        folder_path: &str,
        file_path: &str,
        value: bool,
        journal: &Journal,
        existing_files: &HashSet<String>,
    ) {
        if !value {
            self.picked_files.remove(file_path);
            self.overrides.remove(file_path);
            self.mark_unlinked(file_path, journal);
            if self.auto_folders.contains(folder_path) {
                let any_left = self
                    .find_node(folder_path)
                    .is_some_and(|n| Self::files_of(n).iter().any(|f| self.picked_files.contains(f)));
                if !any_left {
                    self.set_folder(folder_path, false, journal, existing_files);
                }
            }
            self.prune_open_targets(folder_path, journal, existing_files);
            return;
        }
        self.picked_files.insert(file_path.to_string());
        self.unlink.remove(file_path);
        if self.mode == BuilderMode::Build && !self.selected.contains(folder_path) {
            self.set_folder(folder_path, true, journal, existing_files);
            self.auto_folders.insert(folder_path.to_string());
        }
    }

    pub fn link_to(
        &mut self,
        source_folder: &str,
        source: &str,
        is_folder: bool,
        target_folder: &str,
        journal: &Journal,
        existing_files: &HashSet<String>,
    ) {
        let Some((source_note, parent_note)) = self.find_node(source_folder).map(|n| {
            let parent_path = parent_path_in_tree(&self.root, source_folder);
            let parent_note = parent_path
                .and_then(|p| self.find_node(&p))
                .map(|p| p.note_path.clone());
            (n.note_path.clone(), parent_note)
        }) else {
            return;
        };
        let Some(target_note) = self.find_node(target_folder).map(|n| n.note_path.clone()) else {
            return;
        };
        if is_folder {
            self.set_folder(source_folder, true, journal, existing_files);
        } else {
            self.set_file(source_folder, source, true, journal, existing_files);
        }
        let target_exists = existing_files.contains(&target_note);
        if !target_exists {
            self.set_folder(target_folder, true, journal, existing_files);
        }
        let usual = if is_folder {
            parent_note.unwrap_or(source_note)
        } else {
            source_note
        };
        self.choose_target(source, &usual, &target_note, journal);
        if is_folder
            && parent_path_in_tree(&self.root, source_folder).as_deref() == Some(target_folder)
            && target_exists
        {
            self.overrides.insert(source.to_string(), target_note);
        }
    }

    pub fn choose_target(&mut self, source: &str, usual: &str, target: &str, journal: &Journal) {
        self.unlink.remove(source);
        if target != usual || journal.manual.contains_key(source) {
            self.overrides.insert(source.to_string(), target.to_string());
        } else {
            self.overrides.remove(source);
        }
    }

    pub fn count_branch(&self, node: &FolderNode) -> (usize, usize, usize, usize) {
        let files = Self::files_of(node);
        let mut folders = 1;
        let mut picked_folders = usize::from(self.selected.contains(&node.path));
        let mut total_files = files.len();
        let mut picked_file_count = files.iter().filter(|f| self.picked_files.contains(*f)).count();
        for child in &node.children {
            let (cf, cpf, ctf, cpfc) = self.count_branch(child);
            folders += cf;
            picked_folders += cpf;
            total_files += ctf;
            picked_file_count += cpfc;
        }
        (folders, picked_folders, total_files, picked_file_count)
    }

    pub fn branch_paths(node: &FolderNode) -> Vec<String> {
        let mut out = vec![node.note_path.clone()];
        out.extend(Self::files_of(node));
        for child in &node.children {
            out.extend(Self::branch_paths(child));
        }
        out
    }

    pub fn link_model(&self, journal: &Journal, plan: &Plan) -> (LinkModel, Vec<String>, HashMap<String, usize>) {
        let order = Self::branch_paths(&self.root);
        let scope: HashSet<String> = order.iter().cloned().collect();
        let model = compute_links(&scope, &journal.links, &plan.writes);
        let mut colors = HashMap::new();
        let mut next = 0usize;
        assign_colors(&self.root, &mut next, &mut colors);
        let targets: HashSet<&str> = model.edges.iter().map(|e| e.target.as_str()).collect();
        colors.retain(|path, _| targets.contains(path.as_str()));
        (model, order, colors)
    }

    pub fn has_pending_changes(&self) -> bool {
        !self.overrides.is_empty()
            || !self.unlink.is_empty()
            || self.selected != self.initial_selected
            || self.picked_files != self.initial_picked_files
            || self.open_targets != self.initial_open_targets
    }

    pub fn reset_changes(&mut self) {
        self.selected = self.initial_selected.clone();
        self.picked_files = self.initial_picked_files.clone();
        self.auto_folders = self.initial_auto_folders.clone();
        self.open_targets = self.initial_open_targets.clone();
        self.overrides.clear();
        self.unlink.clear();
    }

    pub fn can_revert_write(&self, path: &str) -> bool {
        let Some((folder_path, is_folder)) = find_write_target(&self.root, path) else {
            return false;
        };
        if !is_folder {
            return self.overrides.contains_key(path)
                || self.unlink.contains(path)
                || self.picked_files.contains(path) != self.initial_picked_files.contains(path);
        }
        self.overrides.contains_key(path)
            || self.unlink.contains(path)
            || self.selected.contains(&folder_path) != self.initial_selected.contains(&folder_path)
            || self.open_targets.contains(&folder_path)
                != self.initial_open_targets.contains(&folder_path)
    }

    pub fn revert_write(
        &mut self,
        path: &str,
        journal: &Journal,
        existing_files: &HashSet<String>,
    ) {
        let Some((folder_path, is_folder)) = find_write_target(&self.root, path) else {
            return;
        };
        if !is_folder {
            self.overrides.remove(path);
            self.unlink.remove(path);
            if self.initial_picked_files.contains(path) {
                let was_open_target = self.initial_open_targets.contains(&folder_path)
                    && !self.selected.contains(&folder_path);
                self.set_file(&folder_path, path, true, journal, existing_files);
                if was_open_target {
                    self.auto_folders.remove(&folder_path);
                    self.open_targets.insert(folder_path);
                }
            } else {
                self.set_file(&folder_path, path, false, journal, existing_files);
            }
            return;
        }

        if self.mode == BuilderMode::Remove {
            self.set_folder(&folder_path, false, journal, existing_files);
            return;
        }

        self.overrides.remove(path);
        self.unlink.remove(path);
        if self.initial_selected.contains(&folder_path) {
            self.set_folder(&folder_path, true, journal, existing_files);
            if self.initial_open_targets.contains(&folder_path) {
                self.open_targets.insert(folder_path.clone());
            }
            if self.initial_auto_folders.contains(&folder_path) {
                self.auto_folders.insert(folder_path);
            }
        } else {
            let note_exists = existing_files.contains(path);
            let files = self
                .find_node(&folder_path)
                .map(Self::files_of)
                .unwrap_or_default();
            let has_new_files = files
                .iter()
                .any(|f| self.picked_files.contains(f) && !self.initial_picked_files.contains(f));
            if note_exists && has_new_files {
                self.set_folder(&folder_path, true, journal, existing_files);
                self.auto_folders.insert(folder_path);
            } else {
                if !note_exists {
                    for file in files {
                        if !self.initial_picked_files.contains(&file) {
                            self.set_file(&folder_path, &file, false, journal, existing_files);
                        }
                    }
                }
                self.set_folder(&folder_path, false, journal, existing_files);
                if let Some(parent) = parent_path_in_tree(&self.root, &folder_path) {
                    self.prune_open_targets(&parent, journal, existing_files);
                }
            }
        }
    }

    pub fn has_match(&self, node: &FolderNode) -> bool {
        let q = self.search_query.trim().to_lowercase();
        if q.is_empty() {
            return true;
        }
        let path_label = if node.path.is_empty() {
            &node.name
        } else {
            &node.path
        };
        if path_label.to_lowercase().contains(&q) {
            return true;
        }
        if node
            .files
            .iter()
            .any(|f| *f != node.note_path && f.to_lowercase().contains(&q))
        {
            return true;
        }
        node.children.iter().any(|c| self.has_match(c))
    }

    fn mark_unlinked(&mut self, source: &str, journal: &Journal) {
        if self.mode == BuilderMode::Build
            && journal.links.get(source).is_some_and(|v| !v.is_empty())
        {
            self.unlink.insert(source.to_string());
        }
    }

    fn has_picked_inside(&self, node: &FolderNode) -> bool {
        Self::files_of(node)
            .iter()
            .any(|f| self.picked_files.contains(f))
            || node
                .children
                .iter()
                .any(|c| self.selected.contains(&c.path) || self.has_picked_inside(c))
    }

    fn prune_open_targets(
        &mut self,
        start_folder: &str,
        journal: &Journal,
        existing_files: &HashSet<String>,
    ) {
        let mut current = Some(start_folder.to_string());
        while let Some(folder) = current {
            let should_clear = self.open_targets.contains(&folder)
                && self
                    .find_node(&folder)
                    .is_some_and(|n| !self.has_picked_inside(n));
            if should_clear {
                self.set_folder(&folder, false, journal, existing_files);
            }
            current = parent_path_in_tree(&self.root, &folder);
        }
    }
}

fn init_selection(
    node: &FolderNode,
    journal: &Journal,
    existing_files: &HashSet<String>,
    targets: &HashSet<&str>,
    selected: &mut HashSet<String>,
    picked_files: &mut HashSet<String>,
    open_targets: &mut HashSet<String>,
) {
    let has_outgoing = journal
        .links
        .get(&node.note_path)
        .is_some_and(|v| !v.is_empty());
    let has_incoming =
        targets.contains(node.note_path.as_str()) && existing_files.contains(&node.note_path);
    if has_outgoing || has_incoming {
        selected.insert(node.path.clone());
        if !has_outgoing {
            open_targets.insert(node.path.clone());
        }
    }
    for file in BuilderSelection::files_of(node) {
        if journal.links.get(&file).is_some_and(|v| !v.is_empty()) {
            picked_files.insert(file);
        }
    }
    for child in &node.children {
        init_selection(
            child,
            journal,
            existing_files,
            targets,
            selected,
            picked_files,
            open_targets,
        );
    }
}

fn collapse_all_except_root(node: &mut FolderNode, is_root: bool) {
    node.expanded = is_root;
    for child in &mut node.children {
        collapse_all_except_root(child, false);
    }
}

fn reveal_linked(node: &mut FolderNode, journal: &Journal) -> bool {
    let linked = |path: &str| journal.links.get(path).is_some_and(|v| !v.is_empty());
    let in_files = node
        .files
        .iter()
        .any(|f| *f != node.note_path && linked(f));
    let mut in_children = false;
    for child in &mut node.children {
        let child_has = reveal_linked(child, journal) || linked(&child.note_path);
        if child_has {
            in_children = true;
        }
    }
    if in_files || in_children {
        node.expanded = true;
    }
    in_files || in_children
}

fn find_node_ref<'a>(node: &'a FolderNode, path: &str) -> Option<&'a FolderNode> {
    if node.path == path {
        return Some(node);
    }
    for child in &node.children {
        if let Some(found) = find_node_ref(child, path) {
            return Some(found);
        }
    }
    None
}

fn find_node_mut_ref<'a>(node: &'a mut FolderNode, path: &str) -> Option<&'a mut FolderNode> {
    if node.path == path {
        return Some(node);
    }
    for child in &mut node.children {
        if let Some(found) = find_node_mut_ref(child, path) {
            return Some(found);
        }
    }
    None
}

fn set_expanded_recursive(node: &mut FolderNode, value: bool) {
    node.expanded = value;
    for child in &mut node.children {
        set_expanded_recursive(child, value);
    }
}

fn parent_path_in_tree(root: &FolderNode, target: &str) -> Option<String> {
    for child in &root.children {
        if child.path == target {
            return Some(root.path.clone());
        }
        if let Some(found) = parent_path_in_tree(child, target) {
            return Some(found);
        }
    }
    None
}

fn find_write_target(node: &FolderNode, path: &str) -> Option<(String, bool)> {
    if node.note_path == path {
        return Some((node.path.clone(), true));
    }
    if BuilderSelection::files_of(node).iter().any(|f| f == path) {
        return Some((node.path.clone(), false));
    }
    for child in &node.children {
        if let Some(found) = find_write_target(child, path) {
            return Some(found);
        }
    }
    None
}

fn assign_colors(node: &FolderNode, next: &mut usize, colors: &mut HashMap<String, usize>) {
    colors.insert(node.note_path.clone(), *next % COLOR_COUNT);
    *next += 1;
    for child in &node.children {
        assign_colors(child, next, colors);
    }
}
