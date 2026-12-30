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

#[test]
fn editing_property_hides_editor_focus_and_blink_until_exit() {
    use gpui::px;

    let temp_root = std::env::temp_dir().join(format!(
        "aquilum_props_focus_test_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("time")
            .as_nanos()
    ));
    let _ = std::fs::remove_dir_all(&temp_root);
    std::fs::create_dir_all(&temp_root).expect("create temp vault");
    let note_path = temp_root.join("note.md");
    let mut content = String::from(
        "---\ntitle: Test Note\nauthor: User\ntags:\n  - alpha\n  - beta\nstatus: draft\n---\n\n# Heading\n\n",
    );
    for i in 1..=60 {
        content.push_str(&format!("Paragraph line {i} with scrollable content.\n"));
    }
    std::fs::write(&note_path, content).expect("write note");

    let vault_for_run = temp_root.clone();
    let note_for_run = note_path.clone();
    gpui::Application::new().run(move |cx: &mut gpui::App| {
        crate::fonts::register_embedded_fonts(cx);
        let opts = gpui::WindowOptions {
            show: false,
            focus: false,
            window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds::new(
                gpui::point(px(0.0), px(0.0)),
                gpui::size(px(1200.0), px(900.0)),
            ))),
            ..Default::default()
        };
        let handle = cx
            .open_window(opts, |_window, cx| {
                cx.new(|cx| AppView::new(cx, Some(vault_for_run.clone())))
            })
            .expect("open test window");

        let _ = cx.update_window(handle.into(), |root, window, cx| {
            let app = root.downcast::<AppView>().expect("root is AppView");
            app.update(cx, |view, cx| {
                view.state.open_note(note_for_run.clone());
                if let Some((v, doc)) = view.state.active_view_and_doc_mut() {
                    v.cursor_offset = v.offset_for_line_col(doc, 10, 4);
                }
                view.initial_scroll_done = false;
                view.initial_scroll_top = 0.0;
                view.editor_blink
                    .enable(crate::blink_manager::BlinkTarget::Editor, cx);
                window.focus(&view.focus_handle);
                cx.notify();
            });

            // Let initial layout/properties measurement settle.
            for _ in 0..4 {
                let _ = window.draw(cx);
            }

            // Verify editor holds focus initially and geometry is stable across frames.
            let initial = app.read_with(cx, |view, _| {
                let active_view = view.state.active_view().expect("active view");
                (
                    view.editor_is_focused,
                    view.editor_blink.is_enabled(),
                    view.current_scroll_top_f64(),
                    active_view.properties_scroll_prefix_h.get(),
                    active_view.above_h,
                    active_view.total_height(),
                )
            });
            assert!(initial.0, "editor should initially be focused");
            assert!(initial.1, "editor blink should initially be enabled");

            for frame in 0..6 {
                cx.notify(app.entity_id());
                let _ = window.draw(cx);
                let cur = app.read_with(cx, |view, _| {
                    let active_view = view.state.active_view().expect("active view");
                    (
                        view.current_scroll_top_f64(),
                        active_view.properties_scroll_prefix_h.get(),
                        active_view.above_h,
                        active_view.total_height(),
                    )
                });
                assert!(
                    (cur.0 - initial.2).abs() < 0.5
                        && (cur.1 - initial.3).abs() < 0.5
                        && (cur.2 - initial.4).abs() < 0.5
                        && (cur.3 - initial.5).abs() < 0.5,
                    "frame {frame} drifted vertically: initial={initial:?} cur={cur:?}"
                );
            }

            // Entering a property edit must disable editor focus and blinking so
            // only the property caret is shown.
            app.update(cx, |view, cx| {
                let doc_id = view.state.active_document().expect("doc").id;
                view.start_editing_property(
                    doc_id,
                    PropertyEditTarget::ScalarValue { prop_idx: 0 },
                    window,
                    cx,
                );
            });
            let _ = window.draw(cx);
            let _ = window.draw(cx);
            app.read_with(cx, |view, _| {
                assert!(
                    !view.editor_is_focused,
                    "editor must lose focus while editing a property"
                );
                assert!(
                    !view.editor_blink.is_enabled(),
                    "editor blink must stop while editing a property"
                );
                assert!(
                    view.properties_state.blink.is_enabled(),
                    "property caret blink must be enabled"
                );
            });

            // Exiting property edit restores editor focus and blinking.
            app.update(cx, |view, cx| {
                view.cancel_property_edit(window, cx);
            });
            let _ = window.draw(cx);
            app.read_with(cx, |view, _| {
                assert!(
                    view.editor_is_focused,
                    "editor must regain focus after exiting property edit"
                );
                assert!(
                    view.editor_blink.is_enabled(),
                    "editor blink must resume after exiting property edit"
                );
                assert!(
                    !view.properties_state.blink.is_enabled(),
                    "property caret blink must stop after exiting property edit"
                );
            });
        });
        cx.quit();
    });
    let _ = std::fs::remove_dir_all(&temp_root);
}

#[test]
fn inline_properties_do_not_oscillate_on_caret_blink() {
    use gpui::px;

    let temp_root = std::env::temp_dir().join(format!(
        "aquilum_props_osc_test_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("time")
            .as_nanos()
    ));
    let _ = std::fs::remove_dir_all(&temp_root);
    std::fs::create_dir_all(&temp_root).expect("create temp vault");
    let note_path = temp_root.join("note.md");
    let mut content = String::from("---\n");
    for i in 1..=23 {
        content.push_str(&format!("prop_{i}: \"value_{i}\"\n"));
    }
    content.push_str("tags: [car, byd, f3, sedan, asia, china]\n---\n\n# Heading\n\n");
    content.push_str("A paragraph with **bold** text and a [[Link]] that wraps across lines.\n\n");
    content.push_str("| Field | Value |\n| --- | --- |\n");
    for i in 1..=14 {
        content.push_str(&format!("| Field {i} | Value {i} |\n"));
    }
    std::fs::write(&note_path, content).expect("write note");

    let vault_for_run = temp_root.clone();
    let note_for_run = note_path.clone();
    gpui::Application::new().run(move |cx: &mut gpui::App| {
        crate::fonts::register_embedded_fonts(cx);
        let opts = gpui::WindowOptions {
            show: false,
            focus: false,
            window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds::new(
                gpui::point(px(0.0), px(0.0)),
                gpui::size(px(2194.0), px(1194.0)),
            ))),
            ..Default::default()
        };
        let handle = cx
            .open_window(opts, |_window, cx| {
                cx.new(|cx| AppView::new(cx, Some(vault_for_run.clone())))
            })
            .expect("open test window");

        let _ = cx.update_window(handle.into(), |root, window, cx| {
            let app = root.downcast::<AppView>().expect("root is AppView");
            app.update(cx, |view, cx| {
                view.config.editor.editor_width_pct = 30;
                view.config.editor.font.font_size_base = 16;
                view.config.editor.font.font_family = "Segoe UI".into();
                view.config.editor.title_font_size = 28;
                view.config.editor.properties_position = crate::settings::PropertiesPosition::Inline;
                view.state.open_note(note_for_run.clone());
                if let Some((v, doc)) = view.state.active_view_and_doc_mut() {
                    v.cursor_offset = v.offset_for_line_col(doc, 29, 4);
                    v.scroll_top = 568.571442;
                }
                view.initial_scroll_done = true;
                view.set_editor_scroll_top_f64(568.571442);
                window.focus(&view.focus_handle);
                cx.notify();
            });

            // Sweep across scroll positions including the fractional rounding
            // phase that previously flipped `panel_heights` every frame.
            for target_scroll in [430.5714416503906_f64, 568.571442_f64, 495.615435_f64] {
                app.update(cx, |view, cx| {
                    view.set_editor_scroll_top_f64(target_scroll);
                    cx.notify();
                });
                for _ in 0..2 {
                    let _ = window.draw(cx);
                }
                let baseline = app.read_with(cx, |view, _| {
                    let v = view.state.active_view().expect("view");
                    let lid_tag =
                        (view.state.workspace.active_leaf.0.as_u128() & 0xFFFF_FFFF_FFFF_FFFF) as u64;
                    let ph = view
                        .properties_state
                        .panel_heights
                        .borrow()
                        .get(&lid_tag)
                        .copied()
                        .unwrap_or(0.0);
                    (
                        view.current_scroll_top_f64(),
                        v.properties_scroll_prefix_h.get(),
                        ph,
                        v.total_height(),
                    )
                });
                for frame in 0..6 {
                    cx.notify(app.entity_id());
                    let _ = window.draw(cx);
                    let cur = app.read_with(cx, |view, _| {
                        let v = view.state.active_view().expect("view");
                        let lid_tag = (view.state.workspace.active_leaf.0.as_u128()
                            & 0xFFFF_FFFF_FFFF_FFFF) as u64;
                        let ph = view
                            .properties_state
                            .panel_heights
                            .borrow()
                            .get(&lid_tag)
                            .copied()
                            .unwrap_or(0.0);
                        (
                            view.current_scroll_top_f64(),
                            v.properties_scroll_prefix_h.get(),
                            ph,
                            v.total_height(),
                        )
                    });
                    assert!(
                        (cur.0 - baseline.0).abs() < 0.01
                            && (cur.1 - baseline.1).abs() < 0.01
                            && (cur.2 - baseline.2).abs() < 0.01
                            && (cur.3 - baseline.3).abs() < 0.01,
                        "scroll={target_scroll} frame={frame} oscillated: base={baseline:?} cur={cur:?}"
                    );
                }
            }
        });
        cx.quit();
    });
    let _ = std::fs::remove_dir_all(&temp_root);
}

#[test]
fn first_frame_inline_properties_prefix_matches_measured_height() {
    let temp_root = std::env::temp_dir().join(format!(
        "aquilum-props-first-frame-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&temp_root);
    std::fs::create_dir_all(&temp_root).expect("create temp dir");
    let note_path = temp_root.join("byd.md");
    let body = "---
title: BYD
type: index
level: brand
parent: \"[[BYD Company]]\"
tags: [index, byd]
---

# BYD

*16 car notes below this folder.*

Brand hub for **BYD**, part of BYD Company, based in China.

## Contents

- [[BYD Electric Cars]]
";
    std::fs::write(&note_path, body).expect("write note");

    let vault_for_run = temp_root.clone();
    let note_for_run = note_path.clone();
    gpui::Application::new().run(move |cx: &mut gpui::App| {
        crate::fonts::register_embedded_fonts(cx);
        let opts = gpui::WindowOptions {
            show: false,
            focus: false,
            window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds::new(
                gpui::point(gpui::px(0.0), gpui::px(0.0)),
                gpui::size(gpui::px(1200.0), gpui::px(900.0)),
            ))),
            ..Default::default()
        };
        let handle = cx
            .open_window(opts, |_window, cx| {
                cx.new(|cx| AppView::new(cx, Some(vault_for_run.clone())))
            })
            .expect("open test window");
        let _ = cx.update_window(handle.into(), |root, window, cx| {
            let app = root.downcast::<AppView>().expect("root view is AppView");
            let estimated = app.update(cx, |view, cx| {
                view.properties_state.properties_pinned = false;
                view.config.editor.properties_position =
                    crate::settings::PropertiesPosition::Inline;
                view.state.open_note(note_for_run.clone());
                let leaf = Some(view.state.workspace.active_leaf);
                view.clear_properties_heights_for_leaf(leaf);
                view.properties_state.doc_expanded_panel_heights.borrow_mut().clear();
                assert!(!view.properties_inline_prefix_pending(leaf));
                let est = view.properties_scroll_prefix_for_leaf(leaf);
                cx.notify();
                est
            });
            assert!(estimated > 150.0, "expected estimated prefix before prepaint, got {estimated}");
            for _ in 0..4 {
                let _ = window.draw(cx);
            }
            let measured = app.read_with(cx, |view, _| {
                let leaf = Some(view.state.workspace.active_leaf);
                assert!(!view.properties_inline_prefix_pending(leaf));
                view.properties_scroll_prefix_for_leaf(leaf)
            });
            eprintln!("[props_prefix] estimated={estimated:.2} measured={measured:.2}");
            assert!(
                (estimated - measured).abs() <= 4.0,
                "first-frame estimate ({estimated}) should match measured height ({measured})"
            );
        });
        cx.quit();
    });
    let _ = std::fs::remove_dir_all(&temp_root);
}
