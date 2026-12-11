use super::*;

#[test]
fn property_link_tooltip_resolves_the_full_vault_path() {
    use crate::search::wiki::VaultTargets;

    let targets = VaultTargets::from_rel_paths(vec![
        "Linux.md".to_string(),
        "Soft/Linux/Linux.md".to_string(),
        "Soft/Linux/Linux One.md".to_string(),
    ]);
    let resolve = |source: &str, target: &str| {
        resolve_property_link_display(Some(&targets), source, target)
    };

    // Two links labelled "Linux" are disambiguated by their full paths.
    assert_eq!(resolve("Note.md", "Linux.md"), "Linux.md");
    assert_eq!(
        resolve("Note.md", "Soft/Linux/Linux.md"),
        "Soft/Linux/Linux.md"
    );
    // Relative paths resolve from the note's folder.
    assert_eq!(resolve("Notes/Note.md", "../Linux.md"), "Linux.md");
    // Percent-encoded names and `#heading` fragments still resolve to a path.
    assert_eq!(
        resolve("Note.md", "Soft/Linux/Linux%20One.md"),
        "Soft/Linux/Linux One.md"
    );
    assert_eq!(resolve("Note.md", "Linux.md#Install"), "Linux.md");
    // Unknown targets fall back to the link text itself.
    assert_eq!(resolve("Note.md", "Missing.md"), "Missing.md");
    assert_eq!(resolve("Note.md", "Soft/Missing.md"), "Soft/Missing.md");
}

#[test]
fn deduplicates_property_keys_case_insensitively() {
    let existing = vec![
        NoteProperty {
            key: "Tags".into(),
            prop_type: PropertyType::Tags,
            value: PropertyValue::List(Vec::new()),
        },
        NoteProperty {
            key: "tags 2".into(),
            prop_type: PropertyType::Text,
            value: PropertyValue::Empty,
        },
    ];
    assert_eq!(unique_property_key(&existing, "author"), "author");
    assert_eq!(unique_property_key(&existing, "tags"), "tags 3");
}

#[test]
fn list_item_insertion_handles_tags_and_wikilinks() {
    let mut tags_prop = NoteProperty {
        key: "tags".into(),
        prop_type: PropertyType::Tags,
        value: PropertyValue::List(Vec::new()),
    };
    assert!(apply_add_list_item(&mut tags_prop, "#obsidian"));
    assert!(!apply_add_list_item(&mut tags_prop, "obsidian"));
    assert_eq!(
        tags_prop.value,
        PropertyValue::List(vec!["obsidian".to_string()])
    );

    let mut links_prop = NoteProperty {
        key: "Ссылки".into(),
        prop_type: PropertyType::Multitext,
        value: PropertyValue::List(Vec::new()),
    };
    assert!(apply_add_list_item(&mut links_prop, "[[Люди]]"));
    assert!(apply_add_list_item(&mut links_prop, "[[ДЕЛКОМ40]]"));
    assert_eq!(
        links_prop.value,
        PropertyValue::List(vec!["[[Люди]]".to_string(), "[[ДЕЛКОМ40]]".to_string()])
    );
}

#[test]
fn collects_frontmatter_and_inline_tags_sorted_unique() {
    let mut map = std::collections::BTreeMap::new();
    let note1 = "---\ntags:\n  - вложенный/тег\n  - Без\n---\nText with #Аналогично and #вложенный and `#ignored`\n";
    let note2 = "Another note with #аналогично and #делком40 and heading\n# NotATag\n";
    tags::collect_tags_from_text(note1, &mut map);
    tags::collect_tags_from_text(note2, &mut map);
    let collected: Vec<String> = map.into_values().collect();
    assert_eq!(
        collected,
        vec![
            "Аналогично".to_string(),
            "Без".to_string(),
            "вложенный".to_string(),
            "вложенный/тег".to_string(),
            "делком40".to_string(),
        ]
    );
}

#[test]
fn infer_type_respects_explicit_choice_and_infers_links_from_scratch() {
    assert_eq!(
        infer_type_for_new_key("Ссылки", PropertyType::Text, false),
        PropertyType::Multitext
    );
    assert_eq!(
        infer_type_for_new_key("links", PropertyType::Text, false),
        PropertyType::Multitext
    );
    assert_eq!(
        infer_type_for_new_key("Ссылки", PropertyType::Text, true),
        PropertyType::Text
    );
    assert_eq!(
        infer_type_for_new_key("custom", PropertyType::Multitext, true),
        PropertyType::Multitext
    );
    assert_eq!(
        infer_type_for_new_key("tags", PropertyType::Text, false),
        PropertyType::Tags
    );
}

#[test]
fn collects_vault_and_obsidian_property_types_excluding_existing() {
    let dir = std::env::temp_dir().join(format!("aquilum_props_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(".obsidian")).unwrap();
    std::fs::write(
        dir.join(".obsidian").join("types.json"),
        r#"{"types":{"excalidraw-plugin":"text","due":"date"}}"#,
    )
    .unwrap();
    let note_path = dir.join("note.md");
    std::fs::write(&note_path, "---\nСсылки:\n  - \"[Люди](Люди.md)\"\ncount: 5\n---\nBody\n")
        .unwrap();

    let tree = vec![crate::state::FileNode::File {
        path: note_path,
        name: "note.md".into(),
    }];
    let docs = HashMap::new();
    let exclude = HashSet::from(["count".to_string()]);
    let props = tags::collect_vault_properties(&tree, &docs, Some(&dir), &exclude);
    let _ = std::fs::remove_dir_all(&dir);

    assert!(props.contains(&("aliases".to_string(), PropertyType::Aliases)));
    assert!(props.contains(&("cssclasses".to_string(), PropertyType::Multitext)));
    assert!(props.contains(&("tags".to_string(), PropertyType::Tags)));
    assert!(props.contains(&("excalidraw-plugin".to_string(), PropertyType::Text)));
    assert!(props.contains(&("due".to_string(), PropertyType::Date)));
    assert!(props.contains(&("Ссылки".to_string(), PropertyType::Multitext)));
    assert!(!props.iter().any(|(k, _)| k == "count"));
}
