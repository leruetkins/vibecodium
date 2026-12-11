//! Built-in `folder-hierarchy` Core Plugin.
//!
//! Creates and maintains bottom-up frontmatter links from notes and subfolders
//! to their ancestor folder notes, using Aquilum's SQLite `WikiIndex` to avoid
//! redundant full-vault disk scans.

pub mod config;
pub mod index;
pub mod model;
pub mod plan;

#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};

pub use config::{
    data_file_path, default_exclude_folders, load_plugin_data, save_plugin_data,
    FolderHierarchySettings, Journal, LinkFormat, PluginDataFile, FOLDER_HIERARCHY_PLUGIN_ID,
};
pub use index::{
    build_tree_from_paths, is_link_property_key, is_vc_generated_props, path_is_excluded,
    property_link_items, read_frontmatter_header, LINKS_PROPERTY_KEY,
};
pub(crate) use index::{collect_markdown_rel_paths, sync_journal_from_index};
pub use model::{
    compute_links, count_categories, filter_paths, folder_note_path, is_ancestor_note,
    is_unsafe_obsidian_path, make_link, normalize_path, parent_dir, BuilderMode, BuilderSelection,
    Category, EdgeState, FolderNode, LinkEdge, LinkModel, NodeInfo, NodeState, Plan,
    PlanConflict, PlannedWrite, COLOR_COUNT,
};
pub(crate) use plan::{auto_link_created_note, build_plan, build_undo_plan, PlanContext};

/// Applies planned write records to the persisted `Journal`, skipping any
/// paths in `failed_paths` (for instance, files that failed to write/trash).
pub fn apply_writes_to_journal(
    journal: &mut Journal,
    writes: &[PlannedWrite],
    failed_paths: &HashSet<String>,
) {
    let mut created_notes: HashSet<String> = journal.generated_notes.iter().cloned().collect();
    let mut created_fm: HashSet<String> = journal.created_frontmatter.iter().cloned().collect();
    let mut created_props: HashSet<String> =
        journal.created_links_property.iter().cloned().collect();

    for write in writes {
        if failed_paths.contains(&write.path) {
            continue;
        }
        if write.trash {
            journal.links.remove(&write.path);
            journal.values.remove(&write.path);
            journal.manual.remove(&write.path);
            created_notes.remove(&write.path);
            created_fm.remove(&write.path);
            created_props.remove(&write.path);
            continue;
        }

        if write.created {
            created_notes.insert(write.path.clone());
        }
        if write.created_frontmatter {
            created_fm.insert(write.path.clone());
        }
        if write.created_links_property {
            created_props.insert(write.path.clone());
        }

        if let Some(manual_target) = &write.manual {
            journal
                .manual
                .insert(write.path.clone(), manual_target.clone());
        } else {
            journal.manual.remove(&write.path);
        }

        if !write.values.is_empty() {
            let entry = journal.values.entry(write.path.clone()).or_default();
            for (target, raw) in &write.values {
                entry.insert(target.clone(), raw.clone());
            }
        }

        if !write.removed_targets.is_empty() {
            if let Some(existing) = journal.links.get_mut(&write.path) {
                existing.retain(|item| !write.removed_targets.iter().any(|r| r == item));
                if existing.is_empty() {
                    journal.links.remove(&write.path);
                }
            }
            if let Some(val_map) = journal.values.get_mut(&write.path) {
                for rem in &write.removed_targets {
                    val_map.remove(rem);
                }
                if val_map.is_empty() {
                    journal.values.remove(&write.path);
                }
            }
        }

        if !write.targets.is_empty() {
            let entry = journal.links.entry(write.path.clone()).or_default();
            for target in &write.targets {
                if !entry.iter().any(|existing| existing == target) {
                    entry.push(target.clone());
                }
            }
        }

        if !journal.links.contains_key(&write.path) && !created_notes.contains(&write.path) {
            created_fm.remove(&write.path);
            created_props.remove(&write.path);
        }
    }

    journal.generated_notes = created_notes.into_iter().collect();
    journal.created_frontmatter = created_fm.into_iter().collect();
    journal.created_links_property = created_props.into_iter().collect();
    journal.generated_notes.sort();
    journal.created_frontmatter.sort();
    journal.created_links_property.sort();
}

/// Remaps tracked relative paths inside `Journal` after a file or folder rename.
pub fn remap_journal_path(journal: &mut Journal, old_rel: &str, new_rel: &str) {
    let old_norm = normalize_path(old_rel);
    let new_norm = normalize_path(new_rel);
    if old_norm.is_empty() || new_norm.is_empty() || old_norm == new_norm {
        return;
    }

    let remap = |path: &str| -> String {
        let p = normalize_path(path);
        if p == old_norm {
            new_norm.clone()
        } else if let Some(rest) = p.strip_prefix(&format!("{old_norm}/")) {
            format!("{new_norm}/{rest}")
        } else {
            p
        }
    };

    journal.generated_notes = journal
        .generated_notes
        .iter()
        .map(|p| remap(p))
        .collect();
    journal.created_frontmatter = journal
        .created_frontmatter
        .iter()
        .map(|p| remap(p))
        .collect();
    journal.created_links_property = journal
        .created_links_property
        .iter()
        .map(|p| remap(p))
        .collect();

    let mut next_links: HashMap<String, Vec<String>> = HashMap::new();
    for (src, targets) in std::mem::take(&mut journal.links) {
        let next_src = remap(&src);
        let entry = next_links.entry(next_src).or_default();
        for target in targets {
            let next_target = remap(&target);
            if !entry.iter().any(|t| t == &next_target) {
                entry.push(next_target);
            }
        }
    }
    journal.links = next_links;

    let mut next_values: HashMap<String, HashMap<String, String>> = HashMap::new();
    for (src, map) in std::mem::take(&mut journal.values) {
        let next_src = remap(&src);
        let entry = next_values.entry(next_src).or_default();
        for (target, raw) in map {
            entry.insert(remap(&target), raw);
        }
    }
    journal.values = next_values;

    let mut next_manual: HashMap<String, String> = HashMap::new();
    for (src, target) in std::mem::take(&mut journal.manual) {
        next_manual.insert(remap(&src), remap(&target));
    }
    journal.manual = next_manual;
}
