use super::*;
use std::path::PathBuf;

#[test]
fn detect_markdown_link_from_label_or_target_with_cyrillic_and_spaces() {
    let line = "Привет [Директору](Директор Сергей.md) от Сяоми";
    let base = 100usize;
    let label_col = line.find("ректору").unwrap();
    let target_col = line.find("Сергей").unwrap();

    let span_from_label = detect_link_target_at(line, base, label_col).unwrap();
    let span_from_target = detect_link_target_at(line, base, target_col).unwrap();

    assert_eq!(span_from_label.kind, LinkKind::Markdown);
    assert!(!span_from_label.needs_closing);
    assert_eq!(span_from_label, span_from_target);

    let start = span_from_target.replace_range.start - base;
    let end = span_from_target.replace_range.end - base;
    assert_eq!(&line[start..end], "Директор Сергей.md");
}

#[test]
fn detect_ignores_images_and_picks_wikilink_preserving_alias() {
    let img_line = "![Фото](photo.png) и текст";
    assert!(detect_link_target_at(img_line, 0, 5).is_none());

    let wiki_line = "См. [[Люди/Директор|Шеф]] здесь";
    let col = wiki_line.find("Директор").unwrap();
    let span = detect_link_target_at(wiki_line, 20, col).unwrap();
    assert_eq!(span.kind, LinkKind::Wiki);
    assert!(!span.needs_closing);
    assert_eq!(
        &wiki_line[span.replace_range.start - 20..span.replace_range.end - 20],
        "Люди/Директор"
    );

    let alias_col = wiki_line.find("Шеф").unwrap();
    let span_from_alias = detect_link_target_at(wiki_line, 20, alias_col).unwrap();
    assert_eq!(span_from_alias, span);
}

#[test]
fn detect_unclosed_triggers_at_cursor() {
    let md_unclosed = "Привет [Директор](";
    let md_span = detect_link_target_at(md_unclosed, 0, md_unclosed.len()).unwrap();
    assert_eq!(md_span.kind, LinkKind::Markdown);
    assert!(md_span.needs_closing);
    assert_eq!(md_span.replace_range, md_unclosed.len()..md_unclosed.len());

    let wiki_unclosed = "Текст [[Люди/Дир";
    let wiki_span = detect_link_target_at(wiki_unclosed, 10, wiki_unclosed.len()).unwrap();
    assert_eq!(wiki_span.kind, LinkKind::Wiki);
    assert!(wiki_span.needs_closing);
    let rel_start = wiki_span.replace_range.start - 10;
    let rel_end = wiki_span.replace_range.end - 10;
    assert_eq!(&wiki_unclosed[rel_start..rel_end], "Люди/Дир");
}

#[test]
fn collect_entries_supports_folder_drilldown_and_parent_navigation() {
    let root = PathBuf::from("vault");
    let tree = vec![
        FileNode::Folder {
            name: "Люди".into(),
            path: root.join("Люди"),
            children: vec![
                FileNode::Folder {
                    name: "Руководство".into(),
                    path: root.join("Люди").join("Руководство"),
                    children: vec![FileNode::File {
                        name: "Директор Сергей.md".into(),
                        path: root
                            .join("Люди")
                            .join("Руководство")
                            .join("Директор Сергей.md"),
                    }],
                },
                FileNode::File {
                    name: "Менеджер.md".into(),
                    path: root.join("Люди").join("Менеджер.md"),
                },
            ],
        },
        FileNode::File {
            name: "Главная.md".into(),
            path: root.join("Главная.md"),
        },
    ];

    let (root_items, root_tabs) =
        collect_link_picker_entries(&tree, Some(&root), "", "All folders", "Folder");
    assert_eq!(root_items.len(), 5);
    assert_eq!(root_tabs[0].title.as_ref(), "Люди");
    assert_eq!(
        root_items[1],
        LinkPickerItem::FolderFilter {
            folder_rel: "Люди/Руководство".into()
        }
    );
    assert_eq!(
        root_items[2],
        LinkPickerItem::File {
            rel_path: "Люди/Руководство/Директор Сергей.md".into()
        }
    );
    assert_eq!(
        root_tabs[2].subtitle.as_ref().map(|s| s.as_ref()),
        Some("Люди/Руководство")
    );

    let (sub_items, sub_tabs) = collect_link_picker_entries(
        &tree,
        Some(&root),
        "Люди/Руководство",
        "All folders",
        "Folder",
    );
    assert_eq!(sub_tabs[0].title.as_ref(), "..");
    assert_eq!(
        sub_items[0],
        LinkPickerItem::FolderFilter {
            folder_rel: "Люди".into()
        }
    );
    assert_eq!(
        sub_items[1],
        LinkPickerItem::File {
            rel_path: "Люди/Руководство/Директор Сергей.md".into()
        }
    );
    assert_eq!(sub_tabs[1].title.as_ref(), "Директор Сергей");
}

#[test]
fn format_link_target_and_match_existing() {
    assert_eq!(
        format_link_target(LinkKind::Markdown, "Люди/Директор.md", false),
        "Люди/Директор.md"
    );
    assert_eq!(
        format_link_target(LinkKind::Markdown, "Люди/Директор.md", true),
        "Люди/Директор.md)"
    );
    assert_eq!(
        format_link_target(LinkKind::Wiki, "Люди/Директор.md", false),
        "Люди/Директор"
    );
    assert_eq!(
        format_link_target(LinkKind::Wiki, "Люди/Директор.md", true),
        "Люди/Директор]]"
    );

    let items = vec![
        LinkPickerItem::FolderFilter {
            folder_rel: "Люди".into(),
        },
        LinkPickerItem::File {
            rel_path: "Люди/Директор.md".into(),
        },
    ];
    assert_eq!(find_matching_file_index(&items, "Люди/Директор"), Some(1));
    assert_eq!(find_matching_file_index(&items, "Люди/Директор.md"), Some(1));
    assert_eq!(find_matching_file_index(&items, "url"), None);
}

#[test]
fn slash_auto_open_triggers_inside_link_target_and_resolves_folder() {
    assert!(should_auto_open_trigger("Привет [Директор](", 0, "Привет [Директор](".len()));
    assert!(should_auto_open_trigger("Текст [[", 0, "Текст [[".len()));

    let inside_unclosed = "Привет [Директор](Люди/";
    assert!(should_auto_open_trigger(inside_unclosed, 0, inside_unclosed.len()));

    let inside_closed = "Привет [Директор](Люди/)";
    let slash_end = inside_closed.find(')').unwrap();
    assert!(should_auto_open_trigger(inside_closed, 0, slash_end));

    // Typing `/` inside label text, URLs, or plain prose must not trigger the picker.
    let in_label = "[UI/UX](ui.md)";
    assert!(!should_auto_open_trigger(in_label, 0, in_label.find('/').unwrap() + 1));
    let url = "[Сайт](https://";
    assert!(!should_auto_open_trigger(url, 0, url.len()));
    assert!(!should_auto_open_trigger("или/", 0, "или/".len()));

    let root = PathBuf::from("vault");
    let tree = vec![FileNode::Folder {
        name: "Люди".into(),
        path: root.join("Люди"),
        children: vec![FileNode::Folder {
            name: "Руководство".into(),
            path: root.join("Люди").join("Руководство"),
            children: vec![],
        }],
    }];
    assert_eq!(
        initial_folder_for_target(&tree, Some(&root), "Люди/"),
        "Люди"
    );
    assert_eq!(
        initial_folder_for_target(&tree, Some(&root), "Люди/Руководство/"),
        "Люди/Руководство"
    );
    assert_eq!(initial_folder_for_target(&tree, Some(&root), "/"), "");
    assert_eq!(initial_folder_for_target(&tree, Some(&root), "НетТакой/"), "");
}
