use super::*;

fn title_of(line: &str) -> Option<(usize, String, usize)> {
    parse_outline_line(line, 7).map(|item| (item.level, item.title, item.line))
}

#[test]
fn outline_parses_levels_and_titles() {
    assert_eq!(title_of("# Title"), Some((1, "Title".to_string(), 7)));
    assert_eq!(title_of("  ###   Sub  heading  "), Some((3, "Sub  heading".to_string(), 7)));
    assert_eq!(title_of("###### Deep"), Some((6, "Deep".to_string(), 7)));
}

#[test]
fn outline_strips_closing_hashes_but_keeps_text_sharps() {
    assert_eq!(title_of("## Notes ##").map(|t| t.1), Some("Notes".to_string()));
    assert_eq!(title_of("# C#").map(|t| t.1), Some("C#".to_string()));
}

#[test]
fn outline_ignores_non_headings() {
    assert_eq!(title_of("text #"), None);
    assert_eq!(title_of("#nospace"), None);
    assert_eq!(title_of("# "), None);
}

#[test]
fn outline_skips_fenced_code_blocks() {
    let doc = DocumentBuffer::new(
        DocumentId::new(),
        std::path::PathBuf::from("note.md"),
        "note".to_string(),
        "```\n# not a heading\n```\n# Real heading\n".to_string(),
        0,
    );
    let items = collect_outline(&doc);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].title, "Real heading");
    assert_eq!(items[0].line, 3);
}

#[test]
fn outgoing_entries_group_duplicates_preserve_anchors_and_unresolved_case() {
    use crate::search::wiki::{LinkKind, LinkRow};
    use std::path::Path;

    let root = Path::new("/vault");
    let rows = vec![
        LinkRow {
            target_path: "folder/Alpha.md".into(),
            target_key: "folder/alpha".into(),
            target_raw: "Alpha".into(),
            kind: LinkKind::Wiki,
            anchor: String::new(),
            byte_offset: 10,
        },
        LinkRow {
            target_path: "folder/Alpha.md".into(),
            target_key: "folder/alpha".into(),
            target_raw: "Alpha".into(),
            kind: LinkKind::Wiki,
            anchor: String::new(),
            byte_offset: 25,
        },
        LinkRow {
            target_path: "folder/Alpha.md".into(),
            target_key: "folder/alpha".into(),
            target_raw: "Alpha".into(),
            kind: LinkKind::Wiki,
            anchor: "Details".into(),
            byte_offset: 40,
        },
        LinkRow {
            target_path: String::new(),
            target_key: "missing note".into(),
            target_raw: "Missing Note".into(),
            kind: LinkKind::Wiki,
            anchor: String::new(),
            byte_offset: 60,
        },
        LinkRow {
            target_path: String::new(),
            target_key: "notes".into(),
            target_raw: "notes.txt".into(),
            kind: LinkKind::Markdown,
            anchor: String::new(),
            byte_offset: 80,
        },
    ];

    let entries = build_outgoing_entries(rows, root);
    assert_eq!(entries.len(), 4);

    assert_eq!(entries[0].title, "Alpha");
    assert_eq!(entries[0].rel_path, "folder/Alpha.md");
    assert_eq!(entries[0].count, 2);
    assert!(entries[0].exists);
    assert_eq!(entries[0].anchor, None);

    assert_eq!(entries[1].title, "Alpha");
    assert_eq!(entries[1].count, 1);
    assert_eq!(entries[1].anchor.as_deref(), Some("Details"));

    assert_eq!(entries[2].title, "Missing Note");
    assert_eq!(entries[2].rel_path, "Missing Note.md");
    assert!(!entries[2].exists);

    assert_eq!(entries[3].title, "notes");
    assert_eq!(entries[3].rel_path, "notes.txt");
    assert!(!entries[3].exists);
}

#[test]
fn backlink_entries_use_relative_path_and_title() {
    use crate::search::wiki::BacklinkRow;
    use std::path::Path;

    let root = Path::new("/vault");
    let entries = build_backlink_entries(
        vec![BacklinkRow {
            source_path: "sub/Source Note.md".into(),
            count: 3,
        }],
        root,
    );
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].title, "Source Note");
    assert_eq!(entries[0].rel_path, "sub/Source Note.md");
    assert_eq!(entries[0].path, root.join("sub/Source Note.md"));
    assert!(entries[0].exists);
    assert_eq!(entries[0].count, 3);
}

#[test]
fn right_sidebar_panel_round_trips_str() {
    assert_eq!(RightSidebarPanel::from_str(Some("outgoing")), RightSidebarPanel::Outgoing);
    assert_eq!(RightSidebarPanel::from_str(Some("backlinks")), RightSidebarPanel::Backlinks);
    assert_eq!(RightSidebarPanel::from_str(Some("images")), RightSidebarPanel::Images);
    assert_eq!(RightSidebarPanel::from_str(Some("properties")), RightSidebarPanel::Properties);
    assert_eq!(RightSidebarPanel::from_str(Some("outline")), RightSidebarPanel::Outline);
    assert_eq!(RightSidebarPanel::from_str(None), RightSidebarPanel::Outline);
}

#[test]
fn image_link_entries_collects_wiki_markdown_and_resolves_attachments() {
    let dir = tempfile::tempdir().expect("temp vault");
    let root = dir.path();
    let note_path = root.join("notes/Doc.md");
    std::fs::create_dir_all(root.join("notes/attachments")).unwrap();
    std::fs::create_dir_all(root.join("media")).unwrap();
    std::fs::write(root.join("notes/attachments/shot.png"), b"png").unwrap();
    std::fs::write(root.join("media/pic.jpg"), b"jpg").unwrap();

    let text = "\
First: ![[shot.png|300]]\n\
Second: ![alt](../media/pic.jpg)\n\
Duplicate: ![[shot.png]]\n\
Direct: [[media/pic.jpg]] and [missing](missing.webp)\n\
Remote: ![ext](https://example.com/a.png)\n\
Inline code: `![[ignored.png]]`\n\
```\n![[fenced.png]]\n```\n";

    let doc = DocumentBuffer::new(
        DocumentId::new(),
        note_path,
        "Doc".to_string(),
        text.to_string(),
        1,
    );
    let entries = collect_image_link_entries(&doc, Some(root), "attachments");
    assert_eq!(entries.len(), 3);

    assert_eq!(entries[0].title, "shot.png");
    assert_eq!(entries[0].rel_path, "notes/attachments/shot.png");
    assert!(entries[0].exists);
    assert_eq!(entries[0].line, Some(0));
    assert_eq!(entries[0].count, 2);

    assert_eq!(entries[1].title, "pic.jpg");
    assert_eq!(entries[1].rel_path, "media/pic.jpg");
    assert!(entries[1].exists);
    assert_eq!(entries[1].line, Some(1));
    assert_eq!(entries[1].count, 2);

    assert_eq!(entries[2].title, "missing.webp");
    assert_eq!(entries[2].rel_path, "missing.webp");
    assert!(!entries[2].exists);
    assert_eq!(entries[2].line, Some(3));
    assert_eq!(entries[2].count, 1);
}
