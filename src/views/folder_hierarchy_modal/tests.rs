use std::collections::{HashMap, HashSet};

use crate::plugins::folder_hierarchy::{
    build_tree_from_paths, compute_links, BuilderMode, BuilderSelection, Category, EdgeState,
    FolderHierarchySettings, Journal, LinkFormat, Plan, PlannedWrite,
};

use super::{build_visible_tree, FolderCheckState, VisibleRowKind};

fn make_paths() -> Vec<String> {
    let mut paths = vec![
        "Vault.md".to_string(),
        "Soft/Soft.md".to_string(),
        "Soft/Docker/Docker.md".to_string(),
        "Soft/Docker/Guide.md".to_string(),
        "Soft/Vagrant/Intro.md".to_string(),
    ];
    for i in 0..55 {
        paths.push(format!("Big/Note_{i:02}.md"));
    }
    paths
}

#[test]
fn visible_tree_virtualizes_and_paginates_large_folders() {
    let all = make_paths();
    let existing: HashSet<String> = all.iter().cloned().collect();
    let tree = build_tree_from_paths(&all, "Vault", &[], "").expect("tree");
    let mut sel = BuilderSelection::new(tree, &Journal::default(), &existing, BuilderMode::Build);
    sel.set_all_expanded(true);

    let model = compute_links(&sel.all_note_paths(), &HashMap::new(), &[]);
    let visible = build_visible_tree(
        &sel,
        &model,
        &Journal::default(),
        &existing,
        &Plan::default(),
        &sel.graph_filter,
    );

    // Big has 55 files -> capped at DEFAULT_FILE_LIMIT (40) + 1 ShowMore row.
    let show_more = visible.rows.iter().find_map(|r| match &r.kind {
        VisibleRowKind::ShowMore {
            folder_path,
            hidden_count,
        } if folder_path == "Big" => Some(*hidden_count),
        _ => None,
    });
    assert_eq!(show_more, Some(15));

    // Virtualized slice only renders rows intersecting viewport height.
    let (start, end) = visible.visible_range(0.0, 220.0);
    assert_eq!(start, 0);
    assert!(end < visible.rows.len());
}

#[test]
fn visible_tree_resolves_graph_edges_and_search_keeps_ancestors() {
    let all = make_paths();
    let existing: HashSet<String> = all.iter().cloned().collect();
    let tree = build_tree_from_paths(&all, "Vault", &[], "").expect("tree");
    let mut sel = BuilderSelection::new(tree, &Journal::default(), &existing, BuilderMode::Build);
    sel.set_branch("Soft/Docker", true, true, &Journal::default(), &existing);

    let plan = Plan {
        writes: vec![PlannedWrite {
            path: "Soft/Docker/Guide.md".into(),
            before: String::new(),
            after: String::new(),
            targets: vec!["Soft/Docker/Docker.md".into()],
            removed_targets: Vec::new(),
            created_frontmatter: true,
            created_links_property: true,
            created: false,
            trash: false,
            manual: None,
            owned: vec!["Soft/Docker/Docker.md".into()],
            values: HashMap::new(),
        }],
        conflicts: Vec::new(),
        selected_count: 1,
    };

    sel.set_all_expanded(true);
    let model = compute_links(&sel.all_note_paths(), &HashMap::new(), &plan.writes);
    let visible = build_visible_tree(
        &sel,
        &model,
        &Journal::default(),
        &existing,
        &plan,
        &sel.graph_filter,
    );
    assert!(visible
        .edges
        .iter()
        .any(|e| e.state == EdgeState::New && e.source_y > e.target_y));

    // Search for "Guide" reveals ancestors Soft & Soft/Docker + Guide itself.
    sel.set_all_expanded(false);
    sel.search_query = "Guide".into();
    let filtered = build_visible_tree(
        &sel,
        &model,
        &Journal::default(),
        &existing,
        &plan,
        &sel.graph_filter,
    );
    let names: Vec<String> = filtered
        .rows
        .iter()
        .filter_map(|r| match &r.kind {
            VisibleRowKind::Folder { path, .. } => Some(path.clone()),
            VisibleRowKind::File { file_path, .. } => Some(file_path.clone()),
            VisibleRowKind::ShowMore { .. } => None,
        })
        .collect();
    assert!(names.contains(&"".to_string()));
    assert!(names.contains(&"Soft".to_string()));
    assert!(names.contains(&"Soft/Docker".to_string()));
    assert!(names.contains(&"Soft/Docker/Guide.md".to_string()));
    assert!(!names.iter().any(|n| n.starts_with("Big")));

    // Filter by Category::New keeps only newly linked branches.
    sel.search_query.clear();
    let mut filter = HashSet::new();
    filter.insert(Category::New);
    let _settings = FolderHierarchySettings {
        link_format: LinkFormat::Wikilink,
        ..Default::default()
    };
    let cat_visible = build_visible_tree(
        &sel,
        &model,
        &Journal::default(),
        &existing,
        &plan,
        &filter,
    );
    assert!(cat_visible.rows.iter().any(|r| {
        matches!(&r.kind, VisibleRowKind::Folder { path, check_state, .. } if path == "Soft/Docker" && *check_state == FolderCheckState::Checked)
    }));
}

#[test]
fn folders_appear_before_direct_files() {
    let all = vec![
        "Vault.md".to_string(),
        "RootNote.md".to_string(),
        "Sub/Inside.md".to_string(),
    ];
    let existing: HashSet<String> = all.iter().cloned().collect();
    let tree = build_tree_from_paths(&all, "Vault", &[], "").expect("tree");
    let sel = BuilderSelection::new(tree, &Journal::default(), &existing, BuilderMode::Build);
    let model = compute_links(&sel.all_note_paths(), &HashMap::new(), &[]);
    let visible = build_visible_tree(
        &sel,
        &model,
        &Journal::default(),
        &existing,
        &Plan::default(),
        &sel.graph_filter,
    );

    let sub_pos = visible
        .rows
        .iter()
        .position(|r| matches!(&r.kind, VisibleRowKind::Folder { path, .. } if path == "Sub"))
        .expect("Sub folder row");
    let file_pos = visible
        .rows
        .iter()
        .position(|r| matches!(&r.kind, VisibleRowKind::File { file_path, .. } if file_path == "RootNote.md"))
        .expect("RootNote.md file row");
    assert!(sub_pos < file_pos);
}

#[test]
fn expanded_paths_round_trip_preserves_root_and_selected_branches() {
    let all = vec![
        "Vault.md".to_string(),
        "Alpha/One.md".to_string(),
        "Beta/Two.md".to_string(),
    ];
    let existing: HashSet<String> = all.iter().cloned().collect();
    let tree = build_tree_from_paths(&all, "Vault", &[], "").expect("tree");
    let mut sel = BuilderSelection::new(tree, &Journal::default(), &existing, BuilderMode::Build);
    sel.set_all_expanded(false);
    sel.set_expanded("Alpha", true);
    let saved = sel.expanded_paths();

    let tree2 = build_tree_from_paths(&all, "Vault", &[], "").expect("tree2");
    let mut sel2 = BuilderSelection::new(tree2, &Journal::default(), &existing, BuilderMode::Build);
    sel2.restore_expanded_paths(&saved);
    assert_eq!(sel2.expanded_paths(), saved);
    assert!(sel2.root.expanded);
}
