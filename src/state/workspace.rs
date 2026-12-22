use super::*;

impl AppState {
    pub fn open_workspace(&mut self, path: PathBuf) {
        self.open_workspace_internal(path, true);
    }

    pub fn open_workspace_without_saving(&mut self, path: PathBuf) {
        self.open_workspace_internal(path, false);
    }

    pub(super) fn open_workspace_internal(&mut self, path: PathBuf, save: bool) {
        // Flush the outgoing vault's dirty notes while its root is still the
        // active workspace (attachment reconciliation depends on it).
        if save {
            self.save_dirty_documents();
        }
        let vault = crate::vault::VaultCore::open(path.clone());
        let name = vault.name.clone();

        self.workspace_name = name;
        self.workspace_path = Some(path.clone());
        self.session.workspace_path = Some(path.clone());
        self.vault = Some(vault);
        self.sidebar_preview_doc_id = None;
        self.sidebar_preview_edits.clear();
        crate::images::set_vault_root(Some(path.clone()));
        crate::images::set_folder(&self.settings.get_config().files.folder);
        self.attach_fs_watcher();
        // Search worker follows the vault: relative-path base and body cache.
        self.search_worker.reset(Some(path.clone()));
        self.wiki_index.reset(Some(path.clone()));
        // Remember the vault for the switcher dialog (most recent first).
        self.known_vaults.retain(|p| p != &path);
        self.known_vaults.insert(0, path.clone());
        while self.known_vaults.len() > 20 {
            self.known_vaults.pop();
        }
        self.session.known_vaults = self.known_vaults.clone();
        self.expanded_folders.insert(path.clone());
        // Tabs from the previous vault (or from no vault at all) do not belong
        // to the new workspace: drop them from every panel before saving. On
        // startup (`save == false`) the layout is restored from the session
        // instead, so leave the restored tab list alone.
        if save {
            self.retain_workspace_tabs(&path);
        }
        self.reload_file_tree();
        // Start/retarget Dropbox sync only after the watcher and the initial
        // tree are in place, so a first pull is observed like any other
        // external change.
        self.bind_sync();
        let vault_bm = path.join(".vault").join("bookmarks.json");
        let obs_bm = path.join(".obsidian").join("bookmarks.json");
        let bm_path = if vault_bm.exists() {
            Some(vault_bm)
        } else if obs_bm.exists() {
            Some(obs_bm)
        } else {
            None
        };
        if let Some(p) = bm_path {
            if let Ok(content) = std::fs::read_to_string(&p) {
                if let Ok(data) = serde_json::from_str::<crate::views::sidebar::bookmarks::BookmarksData>(&content) {
                    self.bookmarks = data;
                }
            }
        }

        let plugin_rf = path.join(".vault").join("plugins").join("recent-files-obsidian").join("data.json");
        let vault_rf = path.join(".vault").join("recent-files.json");
        let rf_path = if plugin_rf.exists() {
            Some(plugin_rf)
        } else if vault_rf.exists() {
            Some(vault_rf)
        } else {
            None
        };
        if let Some(p) = rf_path {
            if let Ok(content) = std::fs::read_to_string(&p) {
                if let Ok(data) = serde_json::from_str::<crate::views::sidebar::recent_files::RecentFilesData>(&content) {
                    self.recent_files = data;
                }
            }
        }

        // The left toolbar (ribbon) is configured per vault. A vault without
        // its own file starts from defaults on an explicit switch; on startup
        // the session values are adopted and written, so existing users keep
        // their current rail when this setting moved out of the session.
        let ribbon_path = crate::ribbon::settings_path(&path);
        let ribbon = if ribbon_path.exists() {
            crate::ribbon::load_settings(Some(&path))
        } else if save {
            crate::ribbon::RibbonSettings::default()
        } else {
            let current = crate::ribbon::RibbonSettings {
                hidden: self.session.ribbon_hidden.clone(),
                order: self.session.ribbon_order.clone(),
                visible: self.session.ribbon_visible,
            };
            crate::ribbon::save_settings(&path, &current);
            current
        };
        self.session.ribbon_hidden = ribbon.hidden;
        self.session.ribbon_order = ribbon.order;
        self.session.ribbon_visible = ribbon.visible;

        self.status_text = format!("Workspace: {}", self.workspace_name);

        self.events.emit_workspace(&crate::events::WorkspaceEvent::VaultOpen {
            path: path.to_string_lossy().to_string(),
        });
        if save {
            self.save_session_state();
        }
        self.publish_snapshot();
    }

    /// Closes the current workspace and resets all vault-bound tabs, documents,
    /// file lists, bookmarks, and recent files to a single empty tab.
    pub fn clear_workspace(&mut self) {
        self.save_dirty_documents();
        self.detach_fs_watcher();
        self.search_worker.reset(None);
        self.wiki_index.reset(None);
        crate::images::set_vault_root(None);

        self.workspace_path = None;
        self.workspace_name = "No Workspace".to_owned();
        self.vault = None;
        self.file_tree.clear();
        self.file_tree_version = self.file_tree_version.wrapping_add(1);
        self.expanded_folders.clear();
        self.open_tabs.clear();
        self.nav_history.clear();
        self.nav_history_index = 0;
        self.active_empty_tab = None;
        self.bookmarks = crate::views::sidebar::bookmarks::BookmarksData::default();
        self.recent_files = crate::views::sidebar::recent_files::RecentFilesData::default();

        self.session.workspace_path = None;
        self.session.open_tabs.clear();
        self.session.active_note = None;
        self.session.expanded_folders.clear();
        self.session.bookmarks = self.bookmarks.clone();
        self.session.recent_files = self.recent_files.clone();

        let leaf_id = LeafId::new();
        self.workspace = WorkspaceTree::new_single_leaf(leaf_id);
        self.leaves.clear();
        let mut leaf = LeafState::new(leaf_id);
        leaf.tabs.push(crate::workspace::Tab::new_empty());
        leaf.active_tab_index = 0;
        self.leaves.insert(leaf_id, leaf);
        self.cleanup_orphaned_documents_and_views();
        self.invalidate_layout_caches();

        self.bind_sync();
        self.save_session_state();
        self.publish_snapshot();
    }

    /// Drops note tabs that belong to another vault (or to no vault at all)
    /// after a workspace switch, keeping note tabs inside `root` plus graph
    /// tabs. Panels that lose every tab keep a fresh empty tab. The open-tab
    /// list is rebuilt from the surviving documents.
    pub(super) fn retain_workspace_tabs(&mut self, root: &Path) {
        let leaf_ids: Vec<LeafId> = self.leaves.keys().copied().collect();
        for leaf_id in leaf_ids {
            let Some(mut leaf) = self.leaves.remove(&leaf_id) else {
                continue;
            };
            let previous_active = leaf.active_tab_index;
            let mut kept = Vec::with_capacity(leaf.tabs.len());
            let mut new_active: Option<usize> = None;
            for (index, tab) in leaf.tabs.drain(..).enumerate() {
                let keep = match &tab.content {
                    crate::workspace::TabContent::Document { id } => {
                        let path = self
                            .documents
                            .get(id)
                            .map(|doc| doc.path.clone())
                            .or_else(|| self.doc_meta.get(id).map(|meta| meta.path.clone()));
                        path.is_some_and(|path| path.starts_with(root))
                    }
                    crate::workspace::TabContent::Graph => true,
                    // Empty tabs belong to no vault; plugin tabs are unloaded
                    // on vault switch and cannot render after it.
                    crate::workspace::TabContent::Empty
                    | crate::workspace::TabContent::Plugin { .. }
                    | crate::workspace::TabContent::FolderHierarchy => false,
                };
                if !keep {
                    continue;
                }
                if index == previous_active {
                    new_active = Some(kept.len());
                }
                kept.push(tab);
            }
            leaf.tabs = kept;
            if leaf.tabs.is_empty() {
                leaf.tabs.push(crate::workspace::Tab::new_empty());
                leaf.active_tab_index = 0;
            } else {
                leaf.active_tab_index =
                    new_active.unwrap_or_else(|| previous_active.min(leaf.tabs.len() - 1));
            }
            self.leaves.insert(leaf_id, leaf);
        }

        // Rebuild the open-tab list in its old order; append any survivors that
        // were not listed (e.g. restored from the workspace layout).
        let mut open_now: Vec<PathBuf> = Vec::new();
        for leaf in self.leaves.values() {
            for tab in &leaf.tabs {
                if let crate::workspace::TabContent::Document { id } = &tab.content {
                    let path = self
                        .documents
                        .get(id)
                        .map(|doc| doc.path.clone())
                        .or_else(|| self.doc_meta.get(id).map(|meta| meta.path.clone()));
                    if let Some(path) = path {
                        if !open_now.contains(&path) {
                            open_now.push(path);
                        }
                    }
                }
            }
        }
        let mut ordered: Vec<PathBuf> = self
            .open_tabs
            .iter()
            .filter(|path| open_now.contains(path))
            .cloned()
            .collect();
        for path in open_now {
            if !ordered.contains(&path) {
                ordered.push(path);
            }
        }
        self.open_tabs = ordered;
        self.active_empty_tab = None;
        self.session.active_note = None;
        self.cleanup_orphaned_documents_and_views();
    }

    /// Starts or retargets the filesystem watcher for the current workspace
    /// root. Called on workspace open/switch; when the open fails or the
    /// workspace is absent, the watcher is simply left pointing at the old
    /// root until the next successful open.
    pub(super) fn attach_fs_watcher(&mut self) {
        let Some(root) = self.workspace_path.clone() else {
            return;
        };
        if self.fs_watcher.watched_root().as_deref() == Some(root.as_path()) {
            if self.fs_events_rx.is_some() {
                return;
            }
            // The watcher is still alive but its receiver was replaced by a
            // later open of the same root; restart it on the fresh channel.
            self.fs_watcher.stop();
        }
        let (tx, rx) = std::sync::mpsc::channel();
        match self.fs_watcher.watch(&root, tx) {
            Ok(()) => self.fs_events_rx = Some(rx),
            Err(error) => {
                // Without a watcher the app still works; deletion tracking
                // falls back to nothing instead of the old 150 ms poll.
                self.fs_events_rx = None;
                self.status_text = format!("File watching unavailable: {error}");
            }
        }
    }

    /// Stops the filesystem watcher (workspace closed).
    pub fn detach_fs_watcher(&mut self) {
        self.fs_watcher.stop();
        self.fs_events_rx = None;
    }

    /// Applies a tree walked off the UI thread (see `AppView::reload_file_tree_async`).
    /// The only mutation is the assignment plus the status text.
    pub fn apply_file_tree(&mut self, tree: Vec<FileNode>) {
        self.file_tree = tree;
        self.file_tree_version = self.file_tree_version.wrapping_add(1);
        crate::images::invalidate_resolution();
        self.hide_attachment_folder_in_tree();
        self.status_text = format!("Vault: {}", self.workspace_name);
        self.sync_search_worker_files();
    }

    /// The attachments folder holds storage, not notes; by default it is not
    /// part of the file explorer.
    pub(super) fn hide_attachment_folder_in_tree(&mut self) {
        let config = self.settings.get_config();
        if config.files.show_attachments_folder {
            return;
        }
        let folder = config.files.folder;
        Self::retain_without_folder(&mut self.file_tree, &folder);
    }

    pub(super) fn retain_without_folder(nodes: &mut Vec<FileNode>, folder: &str) {
        for node in nodes.iter_mut() {
            if let FileNode::Folder { children, .. } = node {
                Self::retain_without_folder(children, folder);
            }
        }
        nodes.retain(|node| {
            !matches!(node, FileNode::Folder { name, .. } if name.eq_ignore_ascii_case(folder))
        });
    }

    /// Pushes the current scan list to the search worker (up to
    /// [`MAX_SCAN_FILES`] paths, sidebar-tree order). Cheap enough to send
    /// on every tree application; the worker swaps its list wholesale.
    pub(super) fn sync_search_worker_files(&mut self) {
        let files = crate::views::goto_search::collect_goto_files(
            &self.file_tree,
            crate::views::goto_search::MAX_SCAN_FILES,
        );
        self.search_worker.set_files(files.clone());
        if let Some(root) = self.workspace_path.clone() {
            let all_notes = crate::views::goto_search::collect_goto_files(
                &self.file_tree,
                usize::MAX,
            );
            self.wiki_index.set_files(&root, all_notes);
        }
    }

    /// Rescan reaction: forget the cached vault file list so the next
    /// snapshot rebuilds it. The tree itself is refreshed by
    /// `AppView::reload_file_tree_async`, which walks the vault on a
    /// background thread — a synchronous `reload_file_tree` on the UI thread
    /// stalled a frame on large vaults.
    pub fn invalidate_markdown_cache_and_tree(&mut self) {
        if let Some(vault) = &self.vault {
            vault.invalidate_markdown_cache();
        }
    }

    /// After a rescan, feeds every open document path into the deletion
    /// debounce: paths that truly disappeared will confirm as `Deleted` on a
    /// later tick (after the debounce window), present ones cancel out.
    pub fn recheck_open_paths_after_rescan(&mut self) {
        for path in self.documents.values().map(|d| d.path.clone()).collect::<Vec<_>>() {
            if !path.exists() {
                self.pending_file_deletions.entry(path).or_insert_with(Instant::now);
            }
        }
        for path in self.doc_meta.values().map(|m| m.path.clone()).collect::<Vec<_>>() {
            if !self.documents.values().any(|d| d.path == path) && !path.exists() {
                self.pending_file_deletions.entry(path).or_insert_with(Instant::now);
            }
        }
    }

    /// Publishes the current immutable snapshot of the vault and active file state
    pub fn publish_snapshot(&self) {
        let active_doc = self.active_document();
        let active = active_doc.as_ref().and_then(|doc| {
            self.vault.as_ref().and_then(|v| {
                crate::vault::FileInfo::from_path(&v.root, &doc.path)
            })
        });
        let files: Arc<[crate::vault::FileInfo]> = self.vault
            .as_ref()
            .map(|v| v.list_markdown_files())
            .unwrap_or_default();

        let version = active_doc.as_ref().map(|d| d.version).unwrap_or(0);
        let language = crate::i18n::LocaleInfo::normalize(&self.settings.get_config().ui.language).to_string();
        let commands: std::sync::Arc<[CommandInfo]> = self
            .commands
            .all()
            .into_iter()
            .map(|c| CommandInfo { id: c.id, name: c.name, hotkey: c.hotkey, owner: c.owner })
            .collect();
        let active_doc_snapshot = active_doc.zip(self.active_view()).map(|(doc, view)| {
            let head = view.line_col(doc);
            let anchor = view.selection_anchor.map(|a| {
                let a = doc.clamp_offset(a);
                let anchor_line = doc.line_of_byte(a);
                let anchor_start = doc.line_start_byte(anchor_line).min(a);
                let anchor_ch = doc.slice_to_string(anchor_start..a).chars().count();
                (anchor_line, anchor_ch)
            });
            ActiveDocSnapshot { rope: doc.rope().clone(), cursor: head, anchor }
        });
        self.snapshot.store(Arc::new(Snapshot {
            version,
            language,
            active_file: active,
            files,
            active_doc: active_doc_snapshot,
            commands,
            plugins: std::sync::Arc::from(self.snapshot_plugins.load().as_ref().to_vec()),
        }));
    }

    pub fn build_tree(dir: &Path) -> Vec<FileNode> {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return Vec::new();
        };

        let mut folders = Vec::new();
        let mut files = Vec::new();

        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();

            if name.starts_with('.') || name == "node_modules" || name == "target" || name == ".git" {
                continue;
            }

            if path.is_dir() {
                let children = Self::build_tree(&path);
                folders.push(FileNode::Folder {
                    name,
                    path,
                    children,
                });
            } else if path.is_file() {
                if let Some(ext) = path.extension().and_then(|s| s.to_str()) {
                    if ext.eq_ignore_ascii_case("md")
                        || ext.eq_ignore_ascii_case("markdown")
                        || ext.eq_ignore_ascii_case("txt")
                    {
                        files.push(FileNode::File { name, path });
                    }
                }
            }
        }

        folders.sort_by(|a, b| a.name().to_lowercase().cmp(&b.name().to_lowercase()));
        files.sort_by(|a, b| a.name().to_lowercase().cmp(&b.name().to_lowercase()));

        let mut all = folders;
        all.extend(files);
        all
    }

    pub fn first_file_in_tree(nodes: &[FileNode]) -> Option<PathBuf> {
        for node in nodes {
            match node {
                FileNode::File { path, .. } => return Some(path.clone()),
                FileNode::Folder { children, .. } => {
                    if let Some(p) = Self::first_file_in_tree(children) {
                        return Some(p);
                    }
                }
            }
        }
        None
    }

    pub fn reload_file_tree(&mut self) {
        let Some(ws) = &self.workspace_path else {
            self.file_tree.clear();
            self.file_tree_version = self.file_tree_version.wrapping_add(1);
            self.sync_search_worker_files();
            return;
        };
        self.file_tree = Self::build_tree(ws);
        self.file_tree_version = self.file_tree_version.wrapping_add(1);
        crate::images::invalidate_resolution();
        self.hide_attachment_folder_in_tree();
        // Every UI path that mutates the vault (create/rename/delete from the
        // sidebar, plugin operations) converges here; the plugin file list must
        // follow or plugins keep seeing the pre-mutation set.
        if let Some(vault) = &self.vault {
            vault.invalidate_markdown_cache();
        }
        self.reload_files();
        self.sync_search_worker_files();
        self.status_text = format!("Vault: {}", self.workspace_name);
        self.publish_snapshot();
    }

    pub fn toggle_folder(&mut self, path: PathBuf) {
        if self.expanded_folders.contains(&path) {
            self.expanded_folders.remove(&path);
        } else {
            self.expanded_folders.insert(path);
        }
        self.save_session_state();
    }

    /// Sets a folder's expansion explicitly, persisting the change when it moved.
    pub fn set_folder_expanded(&mut self, path: PathBuf, expanded: bool) {
        let changed = if expanded {
            self.expanded_folders.insert(path)
        } else {
            self.expanded_folders.remove(&path)
        };
        if changed {
            self.save_session_state();
        }
    }

    /// Toggles a folder collapsed by hand while the quick filter auto-expanded it.
    ///
    /// During an active filter every folder with a matching descendant is shown
    /// expanded, so [`Self::toggle_folder`] alone could not hide it. The manual
    /// collapses are kept per query: a toggle under a different search text drops
    /// them, and the next search expands its hits again.
    pub fn toggle_search_collapsed_folder(&mut self, path: PathBuf) {
        let query = self.search_query.trim().to_lowercase();
        if self.search_collapsed_query != query {
            self.search_collapsed_query = query;
            self.search_collapsed_folders.clear();
        }
        let collapse = !self.search_collapsed_folders.remove(&path);
        if collapse {
            self.search_collapsed_folders.insert(path.clone());
        }
        // Carry the visible state into the persistent expansion, so clearing the
        // filter keeps the folder the way it was left in the filtered list.
        self.set_folder_expanded(path, !collapse);
    }

    pub fn reveal_path_in_tree(&mut self, target: &Path) {
        let Some(ref ws) = self.workspace_path else { return; };
        let mut current = target.parent();
        while let Some(parent) = current {
            if parent.starts_with(ws) {
                self.expanded_folders.insert(parent.to_path_buf());
                if parent == ws {
                    break;
                }
                current = parent.parent();
            } else {
                break;
            }
        }
    }

    /// Creates an empty markdown note at `target` (and any missing parent
    /// directories inside the vault) if it does not exist yet, then refreshes
    /// `file_tree` and expands parent folders so the sidebar shows it at once.
    pub fn ensure_linked_note_in_tree(&mut self, target: &Path) -> bool {
        let is_markdown = target
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("md") || e.eq_ignore_ascii_case("markdown"));
        if !is_markdown || target.exists() {
            return false;
        }
        if let Some(ref ws) = self.workspace_path {
            if !target.starts_with(ws) {
                return false;
            }
        }
        if let Some(parent) = target.parent() {
            if std::fs::create_dir_all(parent).is_err() {
                return false;
            }
        }
        let created = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(target)
            .is_ok();
        if created {
            self.apply_folder_hierarchy_on_note_created(target);
            self.reload_file_tree();
            self.reveal_path_in_tree(target);
        }
        created
    }

    /// Runs the optional `folder-hierarchy` auto-link rule for a newly created note.
    pub fn apply_folder_hierarchy_on_note_created(&mut self, note_path: &Path) {
        let Some(ref vault) = self.vault else {
            return;
        };
        if !vault.is_core_plugin_enabled("folder-hierarchy") {
            return;
        }
        let vault_root = vault.root.clone();
        let vault_name = vault_root
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("Vault")
            .to_string();
        let cfg = self.settings.get_config();
        let extra = [cfg.files.folder.as_str(), cfg.templates.folder.as_str()];
        let touched = crate::plugins::folder_hierarchy::auto_link_created_note(
            &vault_root,
            &vault_name,
            note_path,
            &extra,
        );
        if !touched.is_empty() {
            self.wiki_index.update_paths(touched);
        }
    }
}
