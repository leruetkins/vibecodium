use super::parser::{extract_links, extract_links_reader, relative_key, LinkKind};
use super::repository::{IndexedLink, Repository};
use super::WikiIndex;
use std::path::PathBuf;

#[test]
fn parser_collects_wiki_and_markdown_links() {
    let text = "See [[Folder/Note#Head|Alias]] and [md](other.md) and [web](https://example.com).\n\
                ```\n[[fenced]]\n```\n`[[inline]]` ![[embed]] \\[[escaped]]\n";
    let links = extract_links(text);
    assert_eq!(links.len(), 2, "{links:?}");
    assert_eq!(links[0].target, "Folder/Note");
    assert_eq!(links[0].anchor, "Head");
    assert_eq!(links[0].kind, LinkKind::Wiki);
    assert_eq!(links[1].target, "other.md");
    assert_eq!(links[1].kind, LinkKind::Markdown);
}

#[test]
fn parser_reports_utf16_offsets() {
    let links = extract_links("👁 [[Note]]");
    assert_eq!(links.len(), 1);
    assert_eq!(links[0].byte_offset, "👁 [[".len());
    assert_eq!(links[0].offset_utf16, 5);
}

#[test]
fn parser_reader_matches_in_memory_parse() {
    let text = "👁 [[Note]]\r\n[md](a.md#H) and `[[inline]]`\n```\n[[fenced]]\n```\n[[Last|Alias]]";
    let from_text = extract_links(text);
    let from_reader = extract_links_reader(text.as_bytes()).unwrap();
    assert_eq!(from_text, from_reader);
    assert_eq!(from_text.len(), 3, "{from_text:?}");
}

#[test]
fn repository_groups_backlinks_by_source() {
    let dir = tempfile::tempdir().unwrap();
    let repo = Repository::open(&dir.path().join("wiki.sqlite3")).unwrap();
    let link = |target: &str, offset: usize| IndexedLink {
        target_path: target.to_string(),
        target_key: relative_key(target),
        target_raw: target.to_string(),
        kind: LinkKind::Wiki,
        byte_offset: offset,
        offset_utf16: offset,
        anchor: String::new(),
    };
    repo.replace_document("A.md", "s1", &[link("B.md", 1), link("C.md", 8)])
        .unwrap();
    repo.replace_document("D.md", "s2", &[link("B.md", 1)]).unwrap();

    let outgoing = repo.outgoing("A.md").unwrap();
    assert_eq!(outgoing.len(), 2);
    let backlinks = repo.backlinks("B.md", "b", "b", 10).unwrap();
    assert_eq!(backlinks.len(), 2);
    assert_eq!(backlinks[0].source_path, "A.md");
    assert_eq!(backlinks[0].count, 1);
}

#[test]
fn index_resolves_short_links_and_skips_self_links() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("A.md"), "[[B]] [to C](folder/C.md) [[A]]").unwrap();
    std::fs::write(root.join("B.md"), "B note").unwrap();
    std::fs::create_dir(root.join("folder")).unwrap();
    std::fs::write(root.join("folder/C.md"), "[[A]]\n[[A#Head|A]]").unwrap();

    let files: Vec<PathBuf> = vec![
        root.join("A.md"),
        root.join("B.md"),
        root.join("folder/C.md"),
    ];
    let mut index = WikiIndex::spawn(None);
    index.set_files(root, files);
    for _ in 0..200 {
        if index.revision() > 0 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }

    let outgoing = index.outgoing(&root.join("A.md"));
    assert_eq!(outgoing.len(), 2, "{outgoing:?}");
    assert_eq!(outgoing[0].target_path, "B.md");
    assert_eq!(outgoing[1].target_path, "folder/C.md");

    let backlinks = index.backlinks(&root.join("A.md"));
    assert_eq!(backlinks.len(), 1);
    assert_eq!(backlinks[0].source_path, "folder/C.md");
    assert_eq!(backlinks[0].count, 2);
}

#[test]
fn index_flushes_file_set_without_another_job() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("A.md"), "[[B]]").unwrap();
    std::fs::write(root.join("B.md"), "B note").unwrap();
    let files = vec![root.join("A.md"), root.join("B.md")];

    // Startup order: the worker is spawned without a vault, then reset and
    // fed the tree once. The debounced set must flush on an idle tick.
    let mut index = WikiIndex::spawn(None);
    index.reset(Some(root.to_path_buf()));
    index.set_files(root, files);

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(4);
    let mut outgoing = Vec::new();
    while std::time::Instant::now() < deadline {
        outgoing = index.outgoing(&root.join("A.md"));
        if !outgoing.is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    assert_eq!(outgoing.len(), 1, "{outgoing:?}");
    assert_eq!(outgoing[0].target_path, "B.md");
}

#[test]
fn parser_collects_local_txt_and_uppercase_md_links() {
    let text = "See [plain](notes.txt), [upper](Doc.MD), [pic](./img.png) and [web](example.com).";
    let links = extract_links(text);
    assert_eq!(links.len(), 2, "{links:?}");
    assert_eq!(links[0].target, "notes.txt");
    assert_eq!(links[1].target, "Doc.MD");
}

#[test]
fn index_resolves_short_link_to_subfolder_and_updates_when_added() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir(root.join("folder")).unwrap();
    std::fs::write(root.join("A.md"), "[[C]] and [[Future Note]]").unwrap();
    std::fs::write(root.join("folder/C.md"), "C note").unwrap();

    let mut index = WikiIndex::spawn(None);
    index.reset(Some(root.to_path_buf()));
    index.set_files(root, vec![root.join("A.md"), root.join("folder/C.md")]);

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(4);
    let mut backlinks = Vec::new();
    while std::time::Instant::now() < deadline {
        backlinks = index.backlinks(&root.join("folder/C.md"));
        if !backlinks.is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    assert_eq!(backlinks.len(), 1, "{backlinks:?}");
    assert_eq!(backlinks[0].source_path, "A.md");

    let outgoing = index.outgoing(&root.join("A.md"));
    assert_eq!(outgoing.len(), 2, "{outgoing:?}");
    assert_eq!(outgoing[0].target_path, "folder/C.md");
    assert_eq!(outgoing[1].target_path, "");
    assert_eq!(outgoing[1].target_raw, "Future Note");

    // Adding the missing target note resolves the previously unresolved link.
    std::fs::write(root.join("Future Note.md"), "now exists").unwrap();
    index.set_files(
        root,
        vec![
            root.join("A.md"),
            root.join("folder/C.md"),
            root.join("Future Note.md"),
        ],
    );

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(4);
    let mut resolved = Vec::new();
    while std::time::Instant::now() < deadline {
        resolved = index.backlinks(&root.join("Future Note.md"));
        if !resolved.is_empty() && !index.outgoing(&root.join("A.md"))[1].target_path.is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    assert_eq!(resolved.len(), 1, "{resolved:?}");
    assert_eq!(resolved[0].source_path, "A.md");
    assert_eq!(index.outgoing(&root.join("A.md"))[1].target_path, "Future Note.md");
}

#[test]
fn rewrite_updates_wiki_and_markdown_links_preserving_aliases_anchors_and_code() {
    use super::{apply_link_rewrite_edits, collect_link_rewrite_edits, VaultTargets};

    let targets = VaultTargets::from_rel_paths(vec![
        "folder/Old Name.md".to_string(),
        "other/Source.md".to_string(),
        "sub/Old Name.md".to_string(),
    ]);
    let text = "\
Link1: [[Old Name]] and [[old name|Alias]] and [[folder/Old Name#Sec|SecAlias]].\n\
Link2: [md](<../folder/Old%20Name.md#Top> \"Title\") and [plain](../folder/Old Name).\n\
Same stem in another folder: [[sub/Old Name]] should stay untouched.\n\
Code: `[[Old Name]]`\n\
```\n[[Old Name]]\n```\n";

    let edits = collect_link_rewrite_edits(
        text,
        "other/Source.md",
        "folder/Old Name.md",
        "folder/New Name.md",
        &targets,
    );
    let rewritten = apply_link_rewrite_edits(text, &edits);
    assert_eq!(
        rewritten,
        "\
Link1: [[New Name]] and [[New Name|Alias]] and [[folder/New Name#Sec|SecAlias]].\n\
Link2: [md](<../folder/New%20Name.md#Top> \"Title\") and [plain](../folder/New Name).\n\
Same stem in another folder: [[sub/Old Name]] should stay untouched.\n\
Code: `[[Old Name]]`\n\
```\n[[Old Name]]\n```\n"
    );
}

#[test]
fn rewrite_updates_links_when_moving_files_and_folders() {
    use super::{apply_link_rewrite_edits, collect_multi_link_rewrite_edits, VaultTargets};

    let pre_targets = VaultTargets::from_rel_paths(vec![
        "Projects/Alpha.md".to_string(),
        "Projects/Sub/Beta.md".to_string(),
        "Notes/Index.md".to_string(),
        "Projects/Sibling.md".to_string(),
    ]);
    let moved = vec![
        (
            "Projects/Alpha.md".to_string(),
            "Archive/Projects/Alpha.md".to_string(),
        ),
        (
            "Projects/Sub/Beta.md".to_string(),
            "Archive/Projects/Sub/Beta.md".to_string(),
        ),
    ];
    let post_targets = pre_targets.with_moved(&moved);

    // 1. External referencing note using vault-relative and ../ relative links, plus short unique wikilink.
    let index_text = "[[Projects/Alpha]] and [b](../Projects/Sub/Beta.md) and short [[Alpha]].\n";
    let index_edits = collect_multi_link_rewrite_edits(
        index_text,
        "Notes/Index.md",
        "Notes/Index.md",
        &moved,
        &pre_targets,
        &post_targets,
    );
    assert_eq!(
        apply_link_rewrite_edits(index_text, &index_edits),
        "[[Archive/Projects/Alpha]] and [b](../Archive/Projects/Sub/Beta.md) and short [[Alpha]].\n"
    );

    // 2. Sibling note left behind in Projects/ with a same-folder Markdown link [a](Alpha.md).
    let sibling_text = "Moved sibling: [a](Alpha.md) and [sub](Sub/Beta.md).\n";
    let sibling_edits = collect_multi_link_rewrite_edits(
        sibling_text,
        "Projects/Sibling.md",
        "Projects/Sibling.md",
        &moved,
        &pre_targets,
        &post_targets,
    );
    assert_eq!(
        apply_link_rewrite_edits(sibling_text, &sibling_edits),
        "Moved sibling: [a](../Archive/Projects/Alpha.md) and [sub](../Archive/Projects/Sub/Beta.md).\n"
    );

    // 3. Moved note referencing another note inside the same moved folder:
    //    vault-relative [[Projects/Sub/Beta]] updates, while intra-folder [b](./Sub/Beta.md) stays valid.
    let alpha_text = "Explicit [[Projects/Sub/Beta]] and rel [b](./Sub/Beta.md).\n";
    let alpha_edits = collect_multi_link_rewrite_edits(
        alpha_text,
        "Projects/Alpha.md",
        "Archive/Projects/Alpha.md",
        &moved,
        &pre_targets,
        &post_targets,
    );
    assert_eq!(
        apply_link_rewrite_edits(alpha_text, &alpha_edits),
        "Explicit [[Archive/Projects/Sub/Beta]] and rel [b](./Sub/Beta.md).\n"
    );
}

#[test]
fn outgoing_from_text_extracts_live_frontmatter_and_body_links_immediately() {
    let dir = std::env::temp_dir().join(format!("aquilum_wiki_live_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let note_a = dir.join("Note.md");
    let note_b = dir.join("Люди.md");
    std::fs::write(&note_a, "").unwrap();
    std::fs::write(&note_b, "").unwrap();

    let mut index = WikiIndex::spawn(Some(dir.clone()));
    index.set_files(&dir, vec![note_a.clone(), note_b.clone()]);
    std::thread::sleep(std::time::Duration::from_millis(80));

    let live_text = "---\nСсылки:\n  - \"[Люди](Люди.md)\"\n---\nBody [[Люди]]\n";
    let rows = index.outgoing_from_text(&note_a, live_text);
    let _ = std::fs::remove_dir_all(&dir);

    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].target_raw, "Люди.md");
    assert_eq!(rows[1].target_raw, "Люди");
}

#[test]
fn repository_link_counts_and_covering_index_migration() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("wiki.sqlite3");

    // Simulate a legacy DB that only has the old single-column target index.
    {
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE wiki_documents (
                 path TEXT PRIMARY KEY,
                 relative_key TEXT NOT NULL,
                 title_key TEXT NOT NULL,
                 signature TEXT NOT NULL
             );
             CREATE TABLE wiki_links (
                 page TEXT NOT NULL,
                 target_path TEXT NOT NULL,
                 target_key TEXT NOT NULL,
                 target_raw TEXT NOT NULL DEFAULT '',
                 target_kind TEXT NOT NULL,
                 byte_offset INTEGER NOT NULL,
                 offset_utf16 INTEGER NOT NULL,
                 anchor TEXT NOT NULL,
                 PRIMARY KEY (page, target_kind, byte_offset)
             );
             CREATE INDEX wiki_links_target ON wiki_links(target_path);",
        )
        .unwrap();
    }

    let repo = Repository::open(&db_path).unwrap();
    let link = |target: &str, offset: usize| IndexedLink {
        target_path: target.to_string(),
        target_key: relative_key(target),
        target_raw: target.to_string(),
        kind: LinkKind::Wiki,
        byte_offset: offset,
        offset_utf16: offset,
        anchor: String::new(),
    };
    repo.replace_document(
        "A.md",
        "s1",
        &[link("B.md", 1), link("C.md", 8), link("A.md", 16)],
    )
    .unwrap();
    repo.replace_document("B.md", "s2", &[link("A.md", 1), link("A.md", 8)])
        .unwrap();
    repo.replace_document("C.md", "s3", &[link("A.md", 1)]).unwrap();

    // Outgoing counts all rows from A.md; incoming excludes A.md -> A.md self-links.
    assert_eq!(repo.link_counts("A.md").unwrap(), (3, 3));
    assert_eq!(repo.link_counts("B.md").unwrap(), (2, 1));
    assert_eq!(repo.link_counts("Missing.md").unwrap(), (0, 0));

    let conn = rusqlite::Connection::open(&db_path).unwrap();
    let indexes: Vec<String> = conn
        .prepare("SELECT name FROM sqlite_master WHERE type = 'index' AND tbl_name = 'wiki_links'")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert!(indexes.contains(&"wiki_links_target_page".to_string()));
    assert!(!indexes.contains(&"wiki_links_target".to_string()));

    let plan = |sql: &str| -> Vec<String> {
        conn.prepare(&format!("EXPLAIN QUERY PLAN {sql}"))
            .unwrap()
            .query_map([], |row| row.get::<_, String>(3))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    };

    let out_plan = plan("SELECT COUNT(*) FROM wiki_links WHERE page = 'A.md'");
    assert!(
        out_plan.iter().any(|d| d.contains("COVERING INDEX")),
        "{out_plan:?}"
    );
    let in_plan = plan("SELECT COUNT(*) FROM wiki_links WHERE target_path = 'A.md' AND page != 'A.md'");
    assert!(
        in_plan
            .iter()
            .any(|d| d.contains("COVERING INDEX wiki_links_target_page")),
        "{in_plan:?}"
    );
    let pages_plan = plan("SELECT DISTINCT page FROM wiki_links WHERE target_path = 'A.md'");
    assert!(
        pages_plan
            .iter()
            .any(|d| d.contains("COVERING INDEX wiki_links_target_page"))
            && !pages_plan.iter().any(|d| d.contains("TEMP B-TREE")),
        "{pages_plan:?}"
    );
    let graph_plan = plan(
        "SELECT page, target_path, target_key, target_raw \
         FROM wiki_graph_edges ORDER BY page, target_path, target_key, target_raw",
    );
    assert!(
        graph_plan.iter().any(|d| d.contains("SCAN wiki_graph_edges"))
            && !graph_plan.iter().any(|d| d.contains("TEMP B-TREE")),
        "{graph_plan:?}"
    );
    // Verify deduplication and removal stay in sync with wiki_links.
    repo.replace_document(
        "A.md",
        "s1b",
        &[link("B.md", 1), link("B.md", 20), link("B.md", 40)],
    )
    .unwrap();
    let a_edges: Vec<_> = repo
        .graph_links()
        .unwrap()
        .into_iter()
        .filter(|r| r.page == "A.md")
        .collect();
    assert_eq!(a_edges.len(), 1, "{a_edges:?}");
    repo.remove_document("A.md").unwrap();
    assert!(repo
        .graph_links()
        .unwrap()
        .into_iter()
        .all(|r| r.page != "A.md"));
}

#[test]
fn graph_filter_needs_tags_respects_block_toggles() {
    let mut cfg = crate::graph::GraphFilterConfig::default();
    cfg.queries = vec!["tag:work".to_string()];
    assert!(cfg.needs_tags());
    cfg.filters_enabled = false;
    assert!(!cfg.needs_tags());
    cfg.exclude_queries = vec!["#archive".to_string()];
    assert!(cfg.needs_tags());
    cfg.exclude_filters_enabled = false;
    assert!(!cfg.needs_tags());
    cfg.show_tags = true;
    assert!(cfg.needs_tags());
    cfg.enabled = false;
    assert!(!cfg.needs_tags());
}

#[test]
fn index_node_link_counts_and_pages_linking_to() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("A.md"), "[[B]] [[C]]").unwrap();
    std::fs::write(root.join("B.md"), "[[A]] [[A#H]]").unwrap();
    std::fs::write(root.join("C.md"), "[[A]]").unwrap();
    let files = vec![root.join("A.md"), root.join("B.md"), root.join("C.md")];

    let mut index = WikiIndex::spawn(None);
    index.set_files(root, files);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(4);
    while std::time::Instant::now() < deadline && index.revision() == 0 {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }

    assert_eq!(index.node_link_counts("A.md"), (2, 3));
    let mut pages = index.pages_linking_to("A.md");
    pages.sort();
    assert_eq!(pages, vec!["B.md".to_string(), "C.md".to_string()]);
}
