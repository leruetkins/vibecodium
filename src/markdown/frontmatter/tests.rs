use std::path::PathBuf;
use super::*;
use crate::document_buffer::{DocumentBuffer, DocumentId};

#[test]
fn parses_obsidian_properties_and_types() {
    let md = "\
---
Ссылки:
  - \"[[Люди]]\"
  - \"[[ДЕЛКОМ40]]\"
  - \"[[Минск]]\"
tags:
done: true
count: 42
due: 2026-11-27
when: 2026-11-27T12:30
author: Ivan
inline_list: [\"alpha\", beta]
---
Body line
";
    let block = parse_frontmatter(md).expect("frontmatter must parse");
    assert_eq!(block.start_line, 0);
    assert_eq!(block.end_line, 12);
    assert_eq!(block.properties.len(), 8);

    assert_eq!(block.properties[0].key, "Ссылки");
    assert_eq!(block.properties[0].prop_type, PropertyType::Multitext);
    assert_eq!(
        block.properties[0].value,
        PropertyValue::List(vec![
            "[[Люди]]".to_string(),
            "[[ДЕЛКОМ40]]".to_string(),
            "[[Минск]]".to_string()
        ])
    );

    assert_eq!(block.properties[1].key, "tags");
    assert_eq!(block.properties[1].prop_type, PropertyType::Tags);
    assert_eq!(block.properties[1].value, PropertyValue::List(Vec::new()));

    assert_eq!(block.properties[2].prop_type, PropertyType::Checkbox);
    assert_eq!(block.properties[2].value, PropertyValue::Bool(true));

    assert_eq!(block.properties[3].prop_type, PropertyType::Number);
    assert_eq!(block.properties[3].value, PropertyValue::Text("42".into()));

    assert_eq!(block.properties[4].prop_type, PropertyType::Date);
    assert_eq!(
        block.properties[4].value,
        PropertyValue::Text("2026-11-27".into())
    );

    assert_eq!(block.properties[5].prop_type, PropertyType::Datetime);
    assert_eq!(
        block.properties[5].value,
        PropertyValue::Text("2026-11-27T12:30".into())
    );

    assert_eq!(block.properties[6].prop_type, PropertyType::Text);
    assert_eq!(block.properties[6].value, PropertyValue::Text("Ivan".into()));

    assert_eq!(block.properties[7].prop_type, PropertyType::Multitext);
    assert_eq!(
        block.properties[7].value,
        PropertyValue::List(vec!["alpha".into(), "beta".into()])
    );
}

#[test]
fn round_trips_serialization_and_clears_when_empty() {
    let md = "---\ntags:\n  - work\n  - \"[[Project]]\"\n---\n\n# Title\n";
    let doc = DocumentBuffer::new(
        DocumentId::from_u64(1),
        PathBuf::from("test.md"),
        "test".into(),
        md.to_string(),
        1,
    );
    let block = parse_frontmatter_from_doc(&doc).expect("doc frontmatter");
    assert_eq!(block.end_line, 4);

    let (range, serialized) = build_frontmatter_edit(&doc, &block.properties);
    let mut updated = md.to_string();
    updated.replace_range(range, &serialized);
    let reparsed = parse_frontmatter(&updated).expect("reparsed");
    assert_eq!(reparsed.properties, block.properties);

    // Removing all properties removes the empty `---` block and leading separator line.
    let (clear_range, clear_text) = build_frontmatter_edit(&doc, &[]);
    assert_eq!(clear_text, "");
    let mut cleared = md.to_string();
    cleared.replace_range(clear_range, &clear_text);
    assert_eq!(cleared, "# Title\n");
}

#[test]
fn parses_wiki_pill_and_keeps_quoted_text_from_becoming_number() {
    assert_eq!(
        parse_property_link("[[Люди]]"),
        Some(("Люди", "Люди".to_string()))
    );
    assert_eq!(
        parse_property_link("[[Работа/АСТРАЛИНУКС/АСТРАЛИНУКС.md]]"),
        Some((
            "Работа/АСТРАЛИНУКС/АСТРАЛИНУКС.md",
            "АСТРАЛИНУКС".to_string()
        ))
    );
    assert_eq!(
        parse_property_link("[[folder/ДЕЛКОМ40|Д40]]"),
        Some(("folder/ДЕЛКОМ40", "Д40".to_string()))
    );
    assert_eq!(
        parse_property_link("[Дневник](../../Личное/Дневник.md)"),
        Some(("../../Личное/Дневник.md", "Дневник".to_string()))
    );
    assert_eq!(parse_property_link("plain"), None);

    let serialized = serialize_frontmatter(&[NoteProperty {
        key: "code".into(),
        prop_type: PropertyType::Text,
        value: PropertyValue::Text("007".into()),
    }]);
    assert!(serialized.contains("code: \"007\""));
    let parsed = parse_frontmatter(&serialized).unwrap();
    assert_eq!(parsed.properties[0].prop_type, PropertyType::Text);
    assert_eq!(
        parsed.properties[0].value,
        PropertyValue::Text("007".into())
    );
}

#[test]
fn empty_list_property_round_trips_as_multitext_not_text() {
    let serialized = serialize_frontmatter(&[
        NoteProperty {
            key: "Ссылки".into(),
            prop_type: PropertyType::Multitext,
            value: PropertyValue::List(Vec::new()),
        },
        NoteProperty {
            key: "tags".into(),
            prop_type: PropertyType::Tags,
            value: PropertyValue::List(Vec::new()),
        },
    ]);
    assert_eq!(serialized, "---\nСсылки: []\ntags:\n---");
    let reparsed = parse_frontmatter(&serialized).expect("reparsed");
    assert_eq!(reparsed.properties[0].prop_type, PropertyType::Multitext);
    assert_eq!(reparsed.properties[0].value, PropertyValue::List(Vec::new()));
    assert_eq!(reparsed.properties[1].prop_type, PropertyType::Tags);
    assert_eq!(reparsed.properties[1].value, PropertyValue::List(Vec::new()));
}

#[test]
fn datetime_detection_does_not_panic_on_multibyte_utf8_at_byte_10() {
    // Byte 10 lands mid-char inside 'с' (bytes 9..11) in `"тест с русским"`.
    let md = "---\ntitle: abcd тест с русским\n---\n";
    let parsed = parse_frontmatter(md).expect("frontmatter must parse without UTF-8 panic");
    assert_eq!(parsed.properties.len(), 1);
    assert_eq!(parsed.properties[0].prop_type, PropertyType::Text);
    assert_eq!(
        parsed.properties[0].value,
        PropertyValue::Text("abcd тест с русским".into())
    );
}
