//! Plan computation (`build_plan`, `build_undo_plan`) and frontmatter mutation
//! for the built-in `folder-hierarchy` plugin.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use crate::i18n::{t, t_args};
use crate::markdown::{
    build_frontmatter_edit_for_text, parse_frontmatter, NoteProperty, PropertyType, PropertyValue,
};
use crate::search::wiki::{extract_links, GraphData, VaultTargets, WikiIndex};

use super::apply_writes_to_journal;
use super::config::{load_plugin_data, save_plugin_data, FolderHierarchySettings, Journal};
use super::index::{
    has_incoming_links, is_link_property_key, is_vc_generated_props, path_is_excluded,
    property_link_items, LINKS_PROPERTY_KEY,
};
use super::model::{
    folder_note_path, is_ancestor_note, is_unsafe_obsidian_path, make_link, normalize_path,
    parent_dir, BuilderSelection, FolderNode, Plan, PlanConflict, PlannedWrite,
};

pub(crate) struct PlanContext<'a> {
    pub vault_root: &'a Path,
    pub vault_name: &'a str,
    pub existing_files: &'a HashSet<String>,
    pub all_rel_paths: &'a [String],
    pub open_texts: &'a HashMap<String, String>,
    pub graph: &'a GraphData,
    pub wiki_index: Option<&'a WikiIndex>,
    pub lang: &'a str,
}

fn read_text(ctx: &PlanContext<'_>, rel: &str) -> Option<String> {
    if let Some(open) = ctx.open_texts.get(rel) {
        return Some(open.clone());
    }
    std::fs::read_to_string(ctx.vault_root.join(rel)).ok()
}

fn is_stray_note(ctx: &PlanContext<'_>, journal: &Journal, rel: &str) -> bool {
    if journal.generated_notes.iter().any(|p| p == rel) {
        return true;
    }
    read_text(ctx, rel)
        .and_then(|text| parse_frontmatter(&text))
        .is_some_and(|fm| is_vc_generated_props(&fm.properties))
}

fn manual_target(
    vault_name: &str,
    journal: &Journal,
    source: &str,
    usual: Option<&str>,
    is_folder_note: bool,
    overrides: &HashMap<String, String>,
) -> Option<String> {
    let chosen = overrides.get(source).or_else(|| journal.manual.get(source))?;
    if usual == Some(chosen.as_str()) {
        return None;
    }
    is_ancestor_note(source, chosen, vault_name, is_folder_note).then(|| chosen.clone())
}

fn add_unique(map: &mut HashMap<String, Vec<String>>, source: &str, target: &str) {
    let norm = normalize_path(target);
    let list = map.entry(source.to_string()).or_default();
    if !list.iter().any(|item| item == &norm) {
        list.push(norm);
    }
}

fn resolve_item_target(
    raw: &str,
    source_rel: &str,
    targets: &VaultTargets,
    existing_files: &HashSet<String>,
) -> Option<String> {
    for parsed in extract_links(raw) {
        if let Some(resolved) = targets.resolve(source_rel, &parsed.target) {
            return Some(resolved);
        }
        let candidate = normalize_path(&parsed.target);
        let with_md = if candidate.to_ascii_lowercase().ends_with(".md") {
            candidate
        } else {
            format!("{candidate}.md")
        };
        if existing_files.contains(&with_md) {
            return Some(with_md);
        }
    }
    None
}

fn owned_target_path(
    items: &[String],
    source_rel: &str,
    target_rel: &str,
    written: Option<&str>,
    targets: &VaultTargets,
    existing_files: &HashSet<String>,
) -> Option<String> {
    let wanted = normalize_path(target_rel);
    for item in items {
        if resolve_item_target(item, source_rel, targets, existing_files).as_deref()
            == Some(wanted.as_str())
        {
            return Some(wanted);
        }
    }
    if let Some(prev) = written {
        if items.iter().any(|item| item == prev) {
            return resolve_item_target(prev, source_rel, targets, existing_files).or_else(|| {
                let norm = normalize_path(prev);
                (!norm.is_empty()).then_some(norm)
            });
        }
    }
    None
}

fn apply_frontmatter_props(text: &str, props: &[NoteProperty]) -> String {
    let (range, replacement) = build_frontmatter_edit_for_text(text, props);
    let mut out = String::with_capacity(text.len() + replacement.len());
    out.push_str(&text[..range.start]);
    out.push_str(&replacement);
    out.push_str(&text[range.end..]);
    out
}

fn remove_link_from_props(
    props: &mut Vec<NoteProperty>,
    source_rel: &str,
    target_rel: &str,
    targets: &VaultTargets,
    existing_files: &HashSet<String>,
) -> Result<bool, &'static str> {
    let Some(idx) = props.iter().position(|p| is_link_property_key(&p.key)) else {
        return Err("links_not_found");
    };
    let mut items = match &props[idx].value {
        PropertyValue::List(list) => list.clone(),
        PropertyValue::Text(text) if !text.trim().is_empty() => vec![text.clone()],
        PropertyValue::Empty => Vec::new(),
        _ => return Err("links_not_list"),
    };
    let wanted = normalize_path(target_rel);
    let matching_indices: Vec<usize> = items
        .iter()
        .enumerate()
        .filter_map(|(i, raw)| {
            (resolve_item_target(raw, source_rel, targets, existing_files).as_deref()
                == Some(wanted.as_str()))
            .then_some(i)
        })
        .collect();
    if matching_indices.len() != 1 {
        return Err(if matching_indices.len() > 1 {
            "multiple_matches"
        } else {
            "entry_not_found"
        });
    }
    items.remove(matching_indices[0]);
    props[idx].prop_type = PropertyType::Multitext;
    props[idx].value = PropertyValue::List(items);
    Ok(true)
}

fn add_or_replace_link_in_props(
    props: &mut Vec<NoteProperty>,
    source_rel: &str,
    replace_target: Option<&str>,
    new_target: &str,
    new_link: &str,
    targets: &VaultTargets,
    existing_files: &HashSet<String>,
) -> Result<bool, &'static str> {
    if let Some(idx) = props.iter().position(|p| is_link_property_key(&p.key)) {
        let mut items = match &props[idx].value {
            PropertyValue::List(list) => list.clone(),
            PropertyValue::Text(text) if !text.trim().is_empty() => vec![text.clone()],
            PropertyValue::Empty => Vec::new(),
            _ => return Err("links_not_list"),
        };

        if let Some(actual) = replace_target {
            let wanted = normalize_path(actual);
            let matching_indices: Vec<usize> = items
                .iter()
                .enumerate()
                .filter_map(|(i, raw)| {
                    (resolve_item_target(raw, source_rel, targets, existing_files).as_deref()
                        == Some(wanted.as_str()))
                    .then_some(i)
                })
                .collect();
            if matching_indices.len() != 1 {
                return Err(if matching_indices.len() > 1 {
                    "multiple_matches"
                } else {
                    "entry_not_found"
                });
            }
            let pos = matching_indices[0];
            if items[pos] == new_link {
                return Ok(false);
            }
            items[pos] = new_link.to_string();
            props[idx].prop_type = PropertyType::Multitext;
            props[idx].value = PropertyValue::List(items);
            return Ok(true);
        }

        let norm_new = normalize_path(new_target);
        if items.iter().any(|raw| {
            resolve_item_target(raw, source_rel, targets, existing_files).as_deref()
                == Some(norm_new.as_str())
        }) {
            return Ok(false);
        }
        items.push(new_link.to_string());
        props[idx].prop_type = PropertyType::Multitext;
        props[idx].value = PropertyValue::List(items);
        Ok(true)
    } else {
        if replace_target.is_some() {
            return Err("links_not_found");
        }
        props.push(NoteProperty {
            key: LINKS_PROPERTY_KEY.to_string(),
            prop_type: PropertyType::Multitext,
            value: PropertyValue::List(vec![new_link.to_string()]),
        });
        Ok(true)
    }
}

fn cleanup_empty_links(
    props: &mut Vec<NoteProperty>,
    property_was_created: bool,
    frontmatter_was_created: bool,
) {
    if !property_was_created && !frontmatter_was_created {
        return;
    }
    let is_empty_links = props
        .iter()
        .find(|p| is_link_property_key(&p.key))
        .is_some_and(|p| match &p.value {
            PropertyValue::List(list) => list.is_empty(),
            PropertyValue::Empty => true,
            _ => false,
        });
    if !is_empty_links {
        return;
    }
    if property_was_created {
        props.retain(|p| !is_link_property_key(&p.key));
    }
    if frontmatter_was_created && props.is_empty() {
        props.clear();
    }
}

fn reason_message(code: &str, target: &str, lang: &str) -> String {
    match code {
        "links_not_found" => t("folder_hierarchy.error.links_not_found", lang),
        "links_not_list" => t("folder_hierarchy.error.links_not_list", lang),
        "multiple_matches" => t("folder_hierarchy.error.multiple_matches", lang),
        "entry_not_found" => t("folder_hierarchy.error.entry_not_found", lang),
        _ => t_args(
            "folder_hierarchy.conflict.remove_failed",
            lang,
            &[("target", target)],
        ),
    }
}

pub(crate) fn build_plan(
    ctx: &PlanContext<'_>,
    selection: &BuilderSelection,
    settings: &FolderHierarchySettings,
    journal: &Journal,
) -> Plan {
    let lang = ctx.lang;
    let mut all_nodes: Vec<(&FolderNode, Option<&FolderNode>)> = Vec::new();
    collect_nodes(&selection.root, None, &mut all_nodes);

    let selected: Vec<(&FolderNode, Option<&FolderNode>)> = all_nodes
        .iter()
        .copied()
        .filter(|(node, _)| selection.selected.contains(&node.path))
        .collect();
    let selected_paths: HashSet<&str> = selected.iter().map(|(n, _)| n.path.as_str()).collect();
    let selected_notes: HashSet<&str> = selected.iter().map(|(n, _)| n.note_path.as_str()).collect();

    let mut targets_by_source: HashMap<String, Vec<String>> = HashMap::new();
    let mut removals_by_source: HashMap<String, Vec<String>> = HashMap::new();
    let mut creates: HashMap<String, String> = HashMap::new();
    let mut conflicts: Vec<PlanConflict> = Vec::new();
    let mut manual_by_source: HashMap<String, String> = HashMap::new();

    let available = |target: &str| -> bool {
        selected_notes.contains(target) || ctx.existing_files.contains(target)
    };
    let push_unavailable = |conflicts: &mut Vec<PlanConflict>, source: &str, target: &str| {
        if conflicts.iter().any(|c| c.path == source) {
            return;
        }
        conflicts.push(PlanConflict {
            path: source.to_string(),
            reason: t_args(
                "folder_hierarchy.conflict.manual_missing",
                lang,
                &[("target", target)],
            ),
        });
    };

    let should_have_parent_link =
        |node: &FolderNode, parent: Option<&FolderNode>, conflicts: &[PlanConflict]| -> bool {
            let Some(parent) = parent else {
                return false;
            };
            if conflicts.iter().any(|c| c.path == parent.note_path) {
                return false;
            }
            let parent_implicit = selection.auto_folders.contains(&parent.path)
                || selection.open_targets.contains(&parent.path);
            if selected_paths.contains(parent.path.as_str()) && !parent_implicit {
                return true;
            }
            if selection.overrides.get(&node.note_path).map(String::as_str)
                == Some(parent.note_path.as_str())
            {
                return true;
            }
            journal
                .links
                .get(&node.note_path)
                .is_some_and(|targets| {
                    targets
                        .iter()
                        .any(|t| normalize_path(t) == normalize_path(&parent.note_path))
                })
        };

    // 1. Create folder notes for selected folders if they do not exist yet.
    for &(node, parent) in &selected {
        if is_unsafe_obsidian_path(&node.note_path) {
            conflicts.push(PlanConflict {
                path: node.note_path.clone(),
                reason: t("folder_hierarchy.conflict.unsafe_folder_name", lang),
            });
            continue;
        }
        if !ctx.existing_files.contains(&node.note_path) {
            let abs = ctx.vault_root.join(&node.note_path);
            if abs.exists() && !abs.is_file() {
                conflicts.push(PlanConflict {
                    path: node.note_path.clone(),
                    reason: t("folder_hierarchy.conflict.non_markdown_folder_note", lang),
                });
                continue;
            }
            let mut content = String::from("---\nvc-generated: true\n");
            let mut target = manual_target(
                ctx.vault_name,
                journal,
                &node.note_path,
                parent.map(|p| p.note_path.as_str()),
                true,
                &selection.overrides,
            );
            if let Some(ref tgt) = target {
                if !available(tgt) {
                    push_unavailable(&mut conflicts, &node.note_path, tgt);
                    target = None;
                } else {
                    manual_by_source.insert(node.note_path.clone(), tgt.clone());
                }
            } else if parent.is_some() && should_have_parent_link(node, parent, &conflicts) {
                target = parent.map(|p| p.note_path.clone());
            }

            if let Some(tgt) = target {
                let label = crate::markdown::short_note_name(&tgt);
                let link = make_link(&tgt, label, settings.link_format);
                let quoted = serde_json::to_string(&link).unwrap_or_else(|_| format!("\"{link}\""));
                content.push_str(&format!("{LINKS_PROPERTY_KEY}:\n  - {quoted}\n"));
                add_unique(&mut targets_by_source, &node.note_path, &tgt);
            } else {
                content.push_str(&format!("{LINKS_PROPERTY_KEY}: []\n"));
            }
            content.push_str("---\n");
            creates.insert(node.note_path.clone(), content);
        }
    }

    // 2. Link picked files inside selected folders to their folder note (or manual target).
    for &(node, _) in &selected {
        if conflicts.iter().any(|c| c.path == node.note_path) {
            continue;
        }
        for file in &node.files {
            if *file == node.note_path || !selection.picked_files.contains(file) {
                continue;
            }
            if is_stray_note(ctx, journal, file) {
                conflicts.push(PlanConflict {
                    path: file.clone(),
                    reason: t_args(
                        "folder_hierarchy.conflict.stray_note",
                        lang,
                        &[("folder", &node.name)],
                    ),
                });
                continue;
            }
            let manual = manual_target(
                ctx.vault_name,
                journal,
                file,
                Some(&node.note_path),
                false,
                &selection.overrides,
            );
            let target = manual.clone().unwrap_or_else(|| node.note_path.clone());
            if let Some(ref man) = manual {
                if !available(man) {
                    push_unavailable(&mut conflicts, file, man);
                    continue;
                }
            }
            if is_unsafe_obsidian_path(file) || is_unsafe_obsidian_path(&target) {
                conflicts.push(PlanConflict {
                    path: file.clone(),
                    reason: t("folder_hierarchy.conflict.unsafe_path", lang),
                });
                continue;
            }
            if let Some(man) = manual {
                manual_by_source.insert(file.clone(), man);
            }
            add_unique(&mut targets_by_source, file, &target);
            if let Some(old_targets) = journal.links.get(file) {
                for old_target in old_targets {
                    if normalize_path(old_target) != normalize_path(&target) {
                        add_unique(&mut removals_by_source, file, old_target);
                    }
                }
            }
        }
    }

    // 3. Connect selected folder notes upward to parent (or manual ancestor target).
    for &(node, parent) in &all_nodes {
        let Some(parent) = parent else {
            continue;
        };
        let note_exists = ctx.existing_files.contains(&node.note_path);
        let implicit = selection.auto_folders.contains(&node.path)
            || selection.open_targets.contains(&node.path);
        let child_selected = selected_paths.contains(node.path.as_str()) && !(implicit && note_exists);
        let manual = manual_target(
            ctx.vault_name,
            journal,
            &node.note_path,
            Some(&parent.note_path),
            true,
            &selection.overrides,
        );
        if !child_selected
            && !manual
                .as_deref()
                .is_some_and(|m| selected_notes.contains(m))
        {
            continue;
        }
        if !creates.contains_key(&node.note_path) && !note_exists {
            continue;
        }
        if let Some(ref man) = manual {
            if !available(man) {
                push_unavailable(&mut conflicts, &node.note_path, man);
                continue;
            }
            manual_by_source.insert(node.note_path.clone(), man.clone());
            if !creates.contains_key(&node.note_path) {
                add_unique(&mut targets_by_source, &node.note_path, man);
            }
            if let Some(old_targets) = journal.links.get(&node.note_path) {
                for old_target in old_targets {
                    if normalize_path(old_target) != normalize_path(man) {
                        add_unique(&mut removals_by_source, &node.note_path, old_target);
                    }
                }
            }
            continue;
        }

        let has_parent = should_have_parent_link(node, Some(parent), &conflicts);
        let old_owned = journal
            .links
            .get(&node.note_path)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        if has_parent && !is_unsafe_obsidian_path(&parent.note_path) {
            if creates.contains_key(&node.note_path)
                || (!child_selected && old_owned.iter().any(|t| t == &parent.note_path))
            {
                // Already handled or untouched.
            } else {
                add_unique(&mut targets_by_source, &node.note_path, &parent.note_path);
            }
        } else if has_parent && is_unsafe_obsidian_path(&parent.note_path) {
            conflicts.push(PlanConflict {
                path: node.note_path.clone(),
                reason: t("folder_hierarchy.conflict.unsafe_parent_path", lang),
            });
        }
        for old_target in old_owned {
            if !has_parent || normalize_path(old_target) != normalize_path(&parent.note_path) {
                add_unique(&mut removals_by_source, &node.note_path, old_target);
            }
        }
    }

    // 4. Sources unchecked by checkbox or unlink button: add nothing, remove owned links.
    for source in &selection.unlink {
        if creates.contains_key(source) {
            continue;
        }
        targets_by_source.remove(source);
        manual_by_source.remove(source);
        if let Some(old_targets) = journal.links.get(source) {
            for target in old_targets {
                add_unique(&mut removals_by_source, source, target);
            }
        }
    }

    // 5. Materialize creates and file edits.
    let mut writes = Vec::new();
    let mut create_paths: Vec<String> = creates.keys().cloned().collect();
    create_paths.sort();
    for path in create_paths {
        let content = creates.remove(&path).unwrap_or_default();
        let targets = targets_by_source.get(&path).cloned().unwrap_or_default();
        let mut values = HashMap::new();
        if let Some(fm) = parse_frontmatter(&content) {
            let vault_targets = VaultTargets::from_rel_paths(ctx.all_rel_paths.to_vec());
            for raw in property_link_items(&fm.properties) {
                if let Some(t) = resolve_item_target(&raw, &path, &vault_targets, ctx.existing_files)
                {
                    values.insert(t, raw);
                }
            }
        }
        writes.push(PlannedWrite {
            path: path.clone(),
            before: String::new(),
            after: content,
            targets: targets.clone(),
            removed_targets: Vec::new(),
            created_frontmatter: false,
            created_links_property: false,
            created: true,
            trash: false,
            manual: manual_by_source.get(&path).cloned(),
            owned: targets,
            values,
        });
    }

    let mut source_paths: Vec<String> = targets_by_source
        .keys()
        .chain(removals_by_source.keys())
        .filter(|p| !writes.iter().any(|w| &w.path == *p))
        .cloned()
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    source_paths.sort();

    let vault_targets = VaultTargets::from_rel_paths(ctx.all_rel_paths.to_vec());

    for path in source_paths {
        let Some(before) = read_text(ctx, &path) else {
            conflicts.push(PlanConflict {
                path,
                reason: t("folder_hierarchy.conflict.read_failed", lang),
            });
            continue;
        };
        let fm_opt = parse_frontmatter(&before);
        let had_frontmatter = fm_opt.is_some();
        let had_links_property = fm_opt
            .as_ref()
            .is_some_and(|fm| fm.properties.iter().any(|p| is_link_property_key(&p.key)));
        let mut props = fm_opt.map(|fm| fm.properties).unwrap_or_default();
        let mut removed = Vec::new();
        let mut added = Vec::new();
        let mut failed = false;

        let mut owned = journal.links.get(&path).cloned().unwrap_or_default();
        let mut values = journal.values.get(&path).cloned().unwrap_or_default();

        if let Some(rem_targets) = removals_by_source.get(&path) {
            for target in rem_targets {
                let items = property_link_items(&props);
                let written = values.get(target).map(String::as_str);
                let actual = owned_target_path(
                    &items,
                    &path,
                    target,
                    written,
                    &vault_targets,
                    ctx.existing_files,
                );
                let Some(actual_target) = actual else {
                    conflicts.push(PlanConflict {
                        path: path.clone(),
                        reason: t_args(
                            "folder_hierarchy.conflict.link_missing",
                            lang,
                            &[("target", target)],
                        ),
                    });
                    owned.retain(|item| item != target);
                    values.remove(target);
                    continue;
                };
                match remove_link_from_props(
                    &mut props,
                    &path,
                    &actual_target,
                    &vault_targets,
                    ctx.existing_files,
                ) {
                    Ok(true) => {
                        removed.push(target.clone());
                        owned.retain(|item| item != target);
                        values.remove(target);
                    }
                    Ok(false) => {}
                    Err(code) => {
                        conflicts.push(PlanConflict {
                            path: path.clone(),
                            reason: reason_message(code, target, lang),
                        });
                        failed = true;
                        break;
                    }
                }
            }
        }
        if failed {
            continue;
        }

        if let Some(add_targets) = targets_by_source.get(&path) {
            for target in add_targets {
                let label = crate::markdown::short_note_name(target);
                let link = make_link(target, label, settings.link_format);
                let items = property_link_items(&props);
                let actual = if owned.contains(target) {
                    owned_target_path(
                        &items,
                        &path,
                        target,
                        values.get(target).map(String::as_str),
                        &vault_targets,
                        ctx.existing_files,
                    )
                } else {
                    None
                };
                match add_or_replace_link_in_props(
                    &mut props,
                    &path,
                    actual.as_deref(),
                    target,
                    &link,
                    &vault_targets,
                    ctx.existing_files,
                ) {
                    Ok(changed) => {
                        if changed {
                            added.push(target.clone());
                        }
                        if !owned.contains(target) {
                            owned.push(target.clone());
                        }
                        values.insert(target.clone(), link);
                    }
                    Err(code) => {
                        conflicts.push(PlanConflict {
                            path: path.clone(),
                            reason: reason_message(code, target, lang),
                        });
                        failed = true;
                        break;
                    }
                }
            }
        }
        if failed {
            continue;
        }

        if owned.is_empty() && !removed.is_empty() {
            let prop_created = journal.created_links_property.iter().any(|p| p == &path);
            let fm_created = journal.created_frontmatter.iter().any(|p| p == &path);
            cleanup_empty_links(&mut props, prop_created, fm_created);
        }

        let after = apply_frontmatter_props(&before, &props);
        if after != before {
            writes.push(PlannedWrite {
                path: path.clone(),
                before,
                after,
                targets: added.clone(),
                removed_targets: removed,
                created_frontmatter: !had_frontmatter && !added.is_empty(),
                created_links_property: !had_links_property && !added.is_empty(),
                created: false,
                trash: false,
                manual: manual_by_source.get(&path).cloned(),
                owned,
                values,
            });
        }
    }

    Plan {
        writes,
        conflicts,
        selected_count: selected.len(),
    }
}

pub(crate) fn build_undo_plan(
    ctx: &PlanContext<'_>,
    selection: &BuilderSelection,
    journal: &Journal,
) -> Plan {
    let lang = ctx.lang;
    let mut nodes: Vec<&FolderNode> = Vec::new();
    collect_nodes_flat(&selection.root, &mut nodes);
    let selected: Vec<&FolderNode> = nodes
        .iter()
        .copied()
        .filter(|n| selection.selected.contains(&n.path))
        .collect();
    let all_files = nodes.iter().all(|node| {
        node.files
            .iter()
            .all(|f| *f == node.note_path || selection.picked_files.contains(f))
    });
    let full = selection.root.path.is_empty() && selected.len() == nodes.len() && all_files;

    let mut removals: HashMap<String, Vec<String>> = HashMap::new();
    let mut generated_candidates: HashSet<String> = HashSet::new();
    let mut conflicts: Vec<PlanConflict> = Vec::new();

    let remove_all = |removals: &mut HashMap<String, Vec<String>>, source: &str| {
        if let Some(targets) = journal.links.get(source) {
            for target in targets {
                add_unique(removals, source, target);
            }
        }
    };

    for node in &nodes {
        for file in &node.files {
            if *file != node.note_path && selection.picked_files.contains(file) {
                remove_all(&mut removals, file);
            }
        }
    }

    for node in &selected {
        remove_all(&mut removals, &node.note_path);
        if node.files.iter().any(|f| f == &node.note_path)
            && journal.generated_notes.iter().any(|p| p == &node.note_path)
        {
            generated_candidates.insert(node.note_path.clone());
        }
        detach_children(node, &selection.selected, journal, &mut removals);
    }

    if full {
        for source in journal.links.keys() {
            remove_all(&mut removals, source);
        }
        for path in &journal.generated_notes {
            generated_candidates.insert(path.clone());
        }
    }

    let vault_targets = VaultTargets::from_rel_paths(ctx.all_rel_paths.to_vec());
    let mut changes: HashMap<String, PlannedWrite> = HashMap::new();
    let mut removal_sources: Vec<String> = removals.keys().cloned().collect();
    removal_sources.sort();

    for source in removal_sources {
        let Some(before) = read_text(ctx, &source) else {
            conflicts.push(PlanConflict {
                path: source,
                reason: t("folder_hierarchy.conflict.undo_read_failed", lang),
            });
            continue;
        };
        let mut props = parse_frontmatter(&before)
            .map(|fm| fm.properties)
            .unwrap_or_default();
        let mut owned = journal.links.get(&source).cloned().unwrap_or_default();
        let mut values = journal.values.get(&source).cloned().unwrap_or_default();
        let mut removed = Vec::new();

        for target in removals.get(&source).cloned().unwrap_or_default() {
            let items = property_link_items(&props);
            let actual = owned_target_path(
                &items,
                &source,
                &target,
                values.get(&target).map(String::as_str),
                &vault_targets,
                ctx.existing_files,
            );
            let Some(actual_target) = actual else {
                conflicts.push(PlanConflict {
                    path: source.clone(),
                    reason: t_args(
                        "folder_hierarchy.conflict.link_missing",
                        lang,
                        &[("target", &target)],
                    ),
                });
                continue;
            };
            match remove_link_from_props(
                &mut props,
                &source,
                &actual_target,
                &vault_targets,
                ctx.existing_files,
            ) {
                Ok(true) => {
                    removed.push(target.clone());
                    owned.retain(|item| item != &target);
                    values.remove(&target);
                }
                Ok(false) => {}
                Err(code) => {
                    conflicts.push(PlanConflict {
                        path: source.clone(),
                        reason: reason_message(code, &target, lang),
                    });
                }
            }
        }
        if removed.is_empty() {
            continue;
        }
        if owned.is_empty() {
            let prop_created = journal.created_links_property.iter().any(|p| p == &source);
            let fm_created = journal.created_frontmatter.iter().any(|p| p == &source);
            cleanup_empty_links(&mut props, prop_created, fm_created);
        }
        let after = apply_frontmatter_props(&before, &props);
        changes.insert(
            source.clone(),
            PlannedWrite {
                path: source,
                before,
                after,
                targets: Vec::new(),
                removed_targets: removed,
                created_frontmatter: false,
                created_links_property: false,
                created: false,
                trash: false,
                manual: None,
                owned,
                values,
            },
        );
    }

    // Use SQLite backlinks index + rewritten/open buffers instead of reading all vault files.
    let rewritten_texts: HashMap<String, String> = changes
        .iter()
        .map(|(k, v)| (k.clone(), v.after.clone()))
        .collect();
    let mut trashed = Vec::new();
    let mut gone: HashSet<String> = HashSet::new();
    let mut candidates: Vec<String> = generated_candidates.into_iter().collect();
    candidates.sort_by(|a, b| {
        b.split('/')
            .count()
            .cmp(&a.split('/').count())
            .then_with(|| a.cmp(b))
    });

    for path in candidates {
        let Some(content) = rewritten_texts
            .get(&path)
            .cloned()
            .or_else(|| read_text(ctx, &path))
        else {
            continue;
        };
        let remaining_owned = changes
            .get(&path)
            .map(|c| c.owned.len())
            .unwrap_or_else(|| journal.links.get(&path).map(Vec::len).unwrap_or(0));
        if remaining_owned > 0 {
            continue;
        }
        if !is_only_plugin_data(&content) {
            continue;
        }
        if has_incoming_links(
            &path,
            ctx.vault_root,
            ctx.wiki_index,
            ctx.graph,
            ctx.open_texts,
            &rewritten_texts,
            &gone,
        ) {
            continue;
        }
        gone.insert(path.clone());
        let change = changes.remove(&path);
        trashed.push(PlannedWrite {
            path,
            before: change.as_ref().map(|c| c.before.clone()).unwrap_or(content.clone()),
            after: content,
            targets: Vec::new(),
            removed_targets: change.map(|c| c.removed_targets).unwrap_or_default(),
            created_frontmatter: false,
            created_links_property: false,
            created: false,
            trash: true,
            manual: None,
            owned: Vec::new(),
            values: HashMap::new(),
        });
    }

    let mut writes: Vec<PlannedWrite> = changes.into_values().collect();
    writes.sort_by(|a, b| a.path.cmp(&b.path));
    writes.extend(trashed);

    Plan {
        writes,
        conflicts,
        selected_count: selected.len(),
    }
}

fn is_only_plugin_data(content: &str) -> bool {
    let Some(fm) = parse_frontmatter(content) else {
        return false;
    };
    let body = content
        .get(fm.clear_end_byte..)
        .unwrap_or("")
        .trim();
    if !body.is_empty() {
        return false;
    }
    if !is_vc_generated_props(&fm.properties) {
        return false;
    }
    fm.properties.iter().all(|prop| {
        if prop.key.trim() == "vc-generated" {
            return true;
        }
        is_link_property_key(&prop.key)
            && match &prop.value {
                PropertyValue::List(items) => items.is_empty(),
                PropertyValue::Empty => true,
                _ => false,
            }
    })
}

fn detach_children(
    folder: &FolderNode,
    selected: &HashSet<String>,
    journal: &Journal,
    removals: &mut HashMap<String, Vec<String>>,
) {
    for child in &folder.children {
        if !selected.contains(&child.path)
            && journal
                .links
                .get(&child.note_path)
                .is_some_and(|targets| targets.iter().any(|t| t == &folder.note_path))
        {
            add_unique(removals, &child.note_path, &folder.note_path);
        }
        detach_children(child, selected, journal, removals);
    }
}

fn collect_nodes<'a>(
    node: &'a FolderNode,
    parent: Option<&'a FolderNode>,
    out: &mut Vec<(&'a FolderNode, Option<&'a FolderNode>)>,
) {
    out.push((node, parent));
    for child in &node.children {
        collect_nodes(child, Some(node), out);
    }
}

fn collect_nodes_flat<'a>(node: &'a FolderNode, out: &mut Vec<&'a FolderNode>) {
    out.push(node);
    for child in &node.children {
        collect_nodes_flat(child, out);
    }
}

/// Applies the auto-link rule when a new markdown file is created inside a folder.
///
/// If `settings.auto_link_new_files` is enabled:
/// - Ensures the parent folder has a folder note (`Folder/Folder.md`); if the folder was empty or
///   lacked one, creates it (`vc-generated: true`) without linking it upward.
/// - Links the new note to its folder note in frontmatter and persists the updated journal.
///
/// Returns the absolute paths touched on disk (created folder note + updated note).
pub(crate) fn auto_link_created_note(
    vault_root: &Path,
    vault_name: &str,
    new_note_abs: &Path,
    extra_exclusions: &[&str],
) -> Vec<PathBuf> {
    let mut data = load_plugin_data(Some(vault_root));
    if !data.settings.auto_link_new_files {
        return Vec::new();
    }

    let Ok(rel_raw) = new_note_abs.strip_prefix(vault_root) else {
        return Vec::new();
    };
    let new_rel = normalize_path(&rel_raw.to_string_lossy());
    if new_rel.is_empty()
        || !new_rel.to_ascii_lowercase().ends_with(".md")
        || is_unsafe_obsidian_path(&new_rel)
    {
        return Vec::new();
    }

    let mut exclusions = data.settings.exclude_folders.clone();
    for extra in [".vault", ".trash"].into_iter().chain(extra_exclusions.iter().copied()) {
        let trimmed = extra.trim();
        if !trimmed.is_empty() && !exclusions.iter().any(|e| e.eq_ignore_ascii_case(trimmed)) {
            exclusions.push(trimmed.to_string());
        }
    }
    if path_is_excluded(&new_rel, &exclusions) {
        return Vec::new();
    }

    let dir_rel = parent_dir(&new_rel);
    let target_rel = folder_note_path(dir_rel, vault_name);
    if new_rel == target_rel || is_unsafe_obsidian_path(&target_rel) {
        return Vec::new();
    }

    let target_abs = vault_root.join(&target_rel);
    let mut writes: Vec<PlannedWrite> = Vec::new();
    let mut touched: Vec<PathBuf> = Vec::new();

    if !target_abs.exists() {
        // Root folder notes are only linked automatically if already present.
        if dir_rel.is_empty() {
            return Vec::new();
        }
        if let Some(parent) = target_abs.parent() {
            if std::fs::create_dir_all(parent).is_err() {
                return Vec::new();
            }
        }
        let folder_note_content = format!("---\nvc-generated: true\n{LINKS_PROPERTY_KEY}: []\n---\n");
        if crate::save_manager::safe_write(&target_abs, &folder_note_content).is_err() {
            return Vec::new();
        }
        writes.push(PlannedWrite {
            path: target_rel.clone(),
            before: String::new(),
            after: folder_note_content,
            targets: Vec::new(),
            removed_targets: Vec::new(),
            created_frontmatter: true,
            created_links_property: true,
            created: true,
            trash: false,
            manual: None,
            owned: Vec::new(),
            values: HashMap::new(),
        });
        touched.push(target_abs);
    }

    let Ok(before) = std::fs::read_to_string(new_note_abs) else {
        if !writes.is_empty() {
            apply_writes_to_journal(&mut data.journal, &writes, &HashSet::new());
            let _ = save_plugin_data(vault_root, &data);
        }
        return touched;
    };

    let parsed = parse_frontmatter(&before);
    let had_frontmatter = parsed.is_some();
    let mut props = parsed.map(|fm| fm.properties).unwrap_or_default();
    let had_links_property = props.iter().any(|p| is_link_property_key(&p.key));

    let label = crate::markdown::short_note_name(&target_rel);
    let link = make_link(&target_rel, label, data.settings.link_format);
    let targets = VaultTargets::from_rel_paths([new_rel.clone(), target_rel.clone()]);
    let existing = HashSet::from([new_rel.clone(), target_rel.clone()]);

    if let Ok(true) = add_or_replace_link_in_props(
        &mut props,
        &new_rel,
        None,
        &target_rel,
        &link,
        &targets,
        &existing,
    ) {
        let after = apply_frontmatter_props(&before, &props);
        if after != before && crate::save_manager::safe_write(new_note_abs, &after).is_ok() {
            let mut values = HashMap::new();
            values.insert(target_rel.clone(), link);
            writes.push(PlannedWrite {
                path: new_rel,
                before,
                after,
                targets: vec![target_rel.clone()],
                removed_targets: Vec::new(),
                created_frontmatter: !had_frontmatter,
                created_links_property: !had_links_property,
                created: false,
                trash: false,
                manual: None,
                owned: vec![target_rel],
                values,
            });
            touched.push(new_note_abs.to_path_buf());
        }
    }

    if !writes.is_empty() {
        apply_writes_to_journal(&mut data.journal, &writes, &HashSet::new());
        let _ = save_plugin_data(vault_root, &data);
    }

    touched
}
