use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use crate::search::wiki::{GraphData, GraphLinkRow, LinkKind};

use super::config::{FolderHierarchySettings, Journal, LinkFormat};
use super::index::{
    build_tree_from_paths, has_incoming_links, sync_journal_from_index, LINKS_PROPERTY_KEY,
};
use super::model::{BuilderMode, BuilderSelection};
use super::plan::{build_plan, build_undo_plan, PlanContext};
use super::{
    apply_writes_to_journal, auto_link_created_note, load_plugin_data, remap_journal_path,
    save_plugin_data, PluginDataFile,
};

struct TempVault {
    root: PathBuf,
}

impl TempVault {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "aquilum-folder-hierarchy-test-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&root).expect("create temp vault");
        Self { root }
    }

    fn write(&self, rel: &str, content: &str) {
        let path = self.root.join(rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("create parent dirs");
        }
        std::fs::write(path, content).expect("write test note");
    }
}

impl Drop for TempVault {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

#[test]
fn sync_journal_reads_frontmatter_links_and_ignores_body_links() {
    let vault = TempVault::new();
    vault.write(
        "Soft/Note.md",
        &format!(
            "---\n{LINKS_PROPERTY_KEY}:\n  - \"[[Soft/Soft|Soft]]\"\n---\nBody link [[Vault|Vault]]\n"
        ),
    );
    vault.write(
        "Soft/Soft.md",
        "---\nvc-generated: true\n---\nBody link [[Other/Other]]\n",
    );
    vault.write("Vault.md", "# Vault\n");

    let graph = GraphData {
        documents: vec![
            "Vault.md".into(),
            "Soft/Soft.md".into(),
            "Soft/Note.md".into(),
        ],
        links: vec![
            GraphLinkRow {
                page: "Soft/Note.md".into(),
                target_path: "Soft/Soft.md".into(),
                target_key: "soft/soft".into(),
                target_raw: "[[Soft/Soft|Soft]]".into(),
                kind: LinkKind::Wiki,
            },
            GraphLinkRow {
                page: "Soft/Note.md".into(),
                target_path: "Vault.md".into(),
                target_key: "vault".into(),
                target_raw: "[[Vault|Vault]]".into(),
                kind: LinkKind::Wiki,
            },
            GraphLinkRow {
                page: "Soft/Soft.md".into(),
                target_path: "Other/Other.md".into(),
                target_key: "other/other".into(),
                target_raw: "[[Other/Other]]".into(),
                kind: LinkKind::Wiki,
            },
        ],
    };

    let open_texts = HashMap::new();
    let all_rel = graph.documents.clone();
    let mut settings = FolderHierarchySettings {
        link_format: LinkFormat::MarkdownEncoded,
        ..Default::default()
    };
    let mut has_saved = true;

    let synced = sync_journal_from_index(
        &vault.root,
        "Vault",
        &graph,
        &all_rel,
        &open_texts,
        &Journal::default(),
        &mut settings,
        &mut has_saved,
    );

    assert_eq!(
        synced.links.get("Soft/Note.md").map(Vec::as_slice),
        Some(&["Soft/Soft.md".to_string()][..])
    );
    assert!(!synced.links.contains_key("Soft/Soft.md"));
    assert!(synced.generated_notes.contains(&"Soft/Soft.md".to_string()));
}

#[test]
fn selection_prechecks_linked_root_target_and_unchecking_removes_links() {
    let vault = TempVault::new();
    vault.write("Vault.md", "---\nvc-generated: true\n---\n");
    vault.write(
        "Soft/Note.md",
        &format!("---\n{LINKS_PROPERTY_KEY}:\n  - \"[[Soft/Soft|Soft]]\"\n---\n"),
    );

    let all_paths = vec![
        "Vault.md".to_string(),
        "Soft/Soft.md".to_string(),
        "Soft/Note.md".to_string(),
    ];
    let existing: HashSet<String> = all_paths.iter().cloned().collect();
    let mut journal = Journal::default();
    journal
        .links
        .insert("Soft/Note.md".into(), vec!["Soft/Soft.md".into()]);
    journal
        .links
        .insert("Soft/Soft.md".into(), vec!["Vault.md".into()]);

    let tree = build_tree_from_paths(&all_paths, "Vault", &[], "").expect("tree");
    let mut sel = BuilderSelection::new(tree, &journal, &existing, BuilderMode::Build);

    // Root folder is a target of Soft/Soft.md -> preselected & tracked in open_targets.
    assert!(sel.selected.contains(""));
    assert!(sel.open_targets.contains(""));
    assert!(sel.selected.contains("Soft"));
    assert!(sel.picked_files.contains("Soft/Note.md"));
    assert!(!sel.has_pending_changes());

    // Unchecking Soft removes Soft/Note.md and Soft/Soft.md links.
    sel.set_branch("Soft", false, true, &journal, &existing);
    assert!(sel.unlink.contains("Soft/Note.md"));
    assert!(sel.unlink.contains("Soft/Soft.md"));
    assert!(sel.has_pending_changes());

    // Resetting restores exact initial state.
    sel.reset_changes();
    assert!(!sel.has_pending_changes());
    assert!(sel.unlink.is_empty());
    assert!(sel.selected.contains("Soft"));
    assert!(sel.picked_files.contains("Soft/Note.md"));
}

#[test]
fn selecting_subfolder_does_not_link_already_linked_parent_upward() {
    let vault = TempVault::new();
    vault.write("Soft/Soft.md", "---\nvc-generated: true\n---\n");
    vault.write("Soft/Vagrant/Guide.md", "# Guide\n");

    let all_paths = vec![
        "Soft/Soft.md".to_string(),
        "Soft/Vagrant/Guide.md".to_string(),
    ];
    let existing: HashSet<String> = all_paths.iter().cloned().collect();
    let mut journal = Journal::default();
    journal.generated_notes.push("Soft/Soft.md".into());

    let tree = build_tree_from_paths(&all_paths, "Vault", &[], "").expect("tree");
    let mut sel = BuilderSelection::new(tree, &journal, &existing, BuilderMode::Build);
    assert!(!sel.selected.contains("Soft"));

    // User selects only Soft/Vagrant (e.g. expanding Soft and checking Soft/Vagrant).
    sel.set_branch("Soft/Vagrant", true, true, &journal, &existing);

    let graph = GraphData {
        documents: all_paths.clone(),
        links: Vec::new(),
    };
    let open_texts = HashMap::new();
    let ctx = PlanContext {
        vault_root: &vault.root,
        vault_name: "Vault",
        existing_files: &existing,
        all_rel_paths: &all_paths,
        open_texts: &open_texts,
        graph: &graph,
        wiki_index: None,
        lang: "en",
    };
    let settings = FolderHierarchySettings::default();
    let plan = build_plan(&ctx, &sel, &settings, &journal);

    let paths: Vec<&str> = plan.writes.iter().map(|w| w.path.as_str()).collect();
    assert!(paths.contains(&"Soft/Vagrant/Vagrant.md"));
    assert!(paths.contains(&"Soft/Vagrant/Guide.md"));
    assert!(
        !paths.contains(&"Soft/Soft.md"),
        "parent Soft/Soft.md should not be linked upward when only Soft/Vagrant was selected: {paths:?}"
    );

    // Soft/Vagrant/Vagrant.md must NOT link upward to unselected Soft/Soft.md,
    // while Soft/Vagrant/Guide.md connects inside Vagrant to Soft/Vagrant/Vagrant.md.
    let vagrant_note = plan
        .writes
        .iter()
        .find(|w| w.path == "Soft/Vagrant/Vagrant.md")
        .expect("vagrant folder note planned");
    assert!(vagrant_note.targets.is_empty());

    let guide_note = plan
        .writes
        .iter()
        .find(|w| w.path == "Soft/Vagrant/Guide.md")
        .expect("guide note planned");
    assert_eq!(guide_note.targets, vec!["Soft/Vagrant/Vagrant.md".to_string()]);
}

#[test]
fn build_and_undo_with_backlinks_and_per_item_revert() {
    let vault = TempVault::new();
    vault.write("Vault.md", "# Existing root\n");
    vault.write("Docs/Guide.md", "# Guide\n");
    vault.write("Docs/Extra.md", "References [[Docs/Docs]] in body\n");

    let all_paths = vec![
        "Vault.md".into(),
        "Docs/Guide.md".into(),
        "Docs/Extra.md".into(),
    ];
    let existing: HashSet<String> = all_paths.iter().cloned().collect();
    let graph = GraphData {
        documents: all_paths.clone(),
        links: Vec::new(),
    };
    let open_texts = HashMap::new();
    let ctx = PlanContext {
        vault_root: &vault.root,
        vault_name: "Vault",
        existing_files: &existing,
        all_rel_paths: &all_paths,
        open_texts: &open_texts,
        graph: &graph,
        wiki_index: None,
        lang: "en",
    };

    let tree = build_tree_from_paths(&all_paths, "Vault", &[], "").expect("tree");
    let mut sel = BuilderSelection::new(tree, &Journal::default(), &existing, BuilderMode::Build);
    sel.set_branch("", true, false, &Journal::default(), &existing);
    sel.set_branch("Docs", true, false, &Journal::default(), &existing);

    let settings = FolderHierarchySettings {
        link_format: LinkFormat::Wikilink,
        ..Default::default()
    };
    let plan = build_plan(&ctx, &sel, &settings, &Journal::default());
    assert!(plan.conflicts.is_empty());

    // Per-item revert of Docs/Extra.md removes only that file from the plan.
    let extra_write = plan
        .writes
        .iter()
        .find(|w| w.path == "Docs/Extra.md")
        .cloned()
        .expect("Docs/Extra.md write");
    assert!(sel.can_revert_write(&extra_write.path));
    sel.revert_write(&extra_write.path, &Journal::default(), &existing);
    let plan_after_revert = build_plan(&ctx, &sel, &settings, &Journal::default());
    assert!(!plan_after_revert
        .writes
        .iter()
        .any(|w| w.path == "Docs/Extra.md"));
    assert!(plan_after_revert
        .writes
        .iter()
        .any(|w| w.path == "Docs/Guide.md"));

    // Persist simulated apply to disk and journal.
    let mut journal = Journal::default();
    for write in &plan_after_revert.writes {
        vault.write(&write.path, &write.after);
    }
    apply_writes_to_journal(&mut journal, &plan_after_revert.writes, &HashSet::new());

    // Suppose Docs/Extra.md contains an unowned [[Docs/Docs]] backlink in SQLite GraphData.
    let mut next_all = all_paths.clone();
    next_all.push("Docs/Docs.md".into());
    let next_existing: HashSet<String> = next_all.iter().cloned().collect();
    let graph_with_backlink = GraphData {
        documents: next_all.clone(),
        links: vec![GraphLinkRow {
            page: "Docs/Extra.md".into(),
            target_path: "Docs/Docs.md".into(),
            target_key: "docs/docs".into(),
            target_raw: "[[Docs/Docs]]".into(),
            kind: LinkKind::Wiki,
        }],
    };
    assert!(has_incoming_links(
        "Docs/Docs.md",
        &vault.root,
        None,
        &graph_with_backlink,
        &open_texts,
        &HashMap::new(),
        &HashSet::new(),
    ));

    let undo_ctx = PlanContext {
        vault_root: &vault.root,
        vault_name: "Vault",
        existing_files: &next_existing,
        all_rel_paths: &next_all,
        open_texts: &open_texts,
        graph: &graph_with_backlink,
        wiki_index: None,
        lang: "en",
    };
    let undo_tree = build_tree_from_paths(&next_all, "Vault", &[], "").expect("undo tree");
    let mut undo_sel =
        BuilderSelection::new(undo_tree, &journal, &next_existing, BuilderMode::Remove);
    undo_sel.set_branch("", true, true, &journal, &next_existing);
    let undo_plan = build_undo_plan(&undo_ctx, &undo_sel, &journal);
    let docs_write = undo_plan
        .writes
        .iter()
        .find(|w| w.path == "Docs/Docs.md")
        .expect("Docs/Docs.md write in undo");
    // Must NOT trash because Docs/Extra.md links to Docs/Docs.md in SQLite GraphData.
    assert!(!docs_write.trash);
}

#[test]
fn remap_journal_updates_renamed_folders() {
    let mut journal = Journal::default();
    journal.generated_notes.push("Old/Sub/Sub.md".into());
    journal
        .links
        .insert("Old/Sub/A.md".into(), vec!["Old/Sub/Sub.md".into()]);

    remap_journal_path(&mut journal, "Old/Sub", "New/Renamed");
    assert_eq!(journal.generated_notes, vec!["New/Renamed/Sub.md"]);
    assert_eq!(
        journal.links.get("New/Renamed/A.md").map(Vec::as_slice),
        Some(&["New/Renamed/Sub.md".to_string()][..])
    );
}

#[test]
fn auto_link_created_note_respects_toggle_and_creates_folder_note_when_missing() {
    let vault = TempVault::new();
    vault.write("Projects/Alpha/Task.md", "# Task\n");

    // Disabled by default -> does nothing.
    let task_abs = vault.root.join("Projects/Alpha/Task.md");
    assert!(auto_link_created_note(&vault.root, "Vault", &task_abs, &[]).is_empty());
    assert!(!vault.root.join("Projects/Alpha/Alpha.md").exists());

    // Enable auto-link rule.
    let mut data = PluginDataFile::default();
    data.settings.auto_link_new_files = true;
    data.settings.link_format = LinkFormat::Wikilink;
    save_plugin_data(&vault.root, &data).expect("save plugin data");

    // Empty folder (no Alpha.md yet) -> creates Alpha.md and links Task.md to it.
    let touched = auto_link_created_note(&vault.root, "Vault", &task_abs, &[]);
    assert_eq!(touched.len(), 2);

    let alpha_note = std::fs::read_to_string(vault.root.join("Projects/Alpha/Alpha.md"))
        .expect("Alpha.md created");
    assert!(alpha_note.contains("vc-generated: true"));
    assert!(!vault.root.join("Projects/Projects.md").exists());

    let task_text = std::fs::read_to_string(&task_abs).expect("Task.md updated");
    assert!(task_text.contains("[[Projects/Alpha/Alpha|Alpha]]"));
    assert!(task_text.contains("# Task"));

    let persisted = load_plugin_data(Some(&vault.root));
    assert!(persisted
        .journal
        .generated_notes
        .contains(&"Projects/Alpha/Alpha.md".to_string()));
    assert_eq!(
        persisted
            .journal
            .links
            .get("Projects/Alpha/Task.md")
            .map(Vec::as_slice),
        Some(&["Projects/Alpha/Alpha.md".to_string()][..])
    );

    // Creating a second note inside the same folder reuses existing Alpha.md.
    vault.write("Projects/Alpha/Second.md", "");
    let second_abs = vault.root.join("Projects/Alpha/Second.md");
    let touched2 = auto_link_created_note(&vault.root, "Vault", &second_abs, &[]);
    assert_eq!(touched2, vec![second_abs.clone()]);
    let second_text = std::fs::read_to_string(&second_abs).expect("Second.md updated");
    assert!(second_text.contains("[[Projects/Alpha/Alpha|Alpha]]"));

    // Excluded folder is ignored.
    vault.write("attachments/New.md", "");
    let ignored_abs = vault.root.join("attachments/New.md");
    assert!(auto_link_created_note(&vault.root, "Vault", &ignored_abs, &["attachments"]).is_empty());
    assert!(!vault.root.join("attachments/attachments.md").exists());
}
