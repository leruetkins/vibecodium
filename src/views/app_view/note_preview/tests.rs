use super::*;

fn document(markdown: &str) -> DocumentBuffer {
    DocumentBuffer::new(
        DocumentId::from_u64(1),
        PathBuf::from("note.md"),
        "note".to_string(),
        markdown.to_string(),
        1,
    )
}

#[test]
fn section_stops_at_same_or_higher_heading() {
    let doc = document("# One\nintro\n## Two\na\n### Three\nb\n## Four\nc\n");
    let section = find_heading_section(&doc, "Two").expect("section");
    assert_eq!(section.start_line, 2);
    assert_eq!(section.end_line, 6);
    assert_eq!(section.heading, "Two");
}

#[test]
fn section_ignores_headings_inside_fenced_code() {
    let doc = document("# One\n```\n# Not a heading\n```\n## Two\nbody\n");
    let section = find_heading_section(&doc, "Two").expect("section");
    assert_eq!((section.start_line, section.end_line), (4, 7));
}

#[test]
fn fragment_matches_case_and_github_slug() {
    let doc = document("## My Heading\ntext\n");
    assert!(find_heading_section(&doc, "my heading").is_some());
    assert!(find_heading_section(&doc, "My-Heading").is_some());
    assert!(find_heading_section(&doc, "missing").is_none());
}

#[test]
fn target_split_keeps_decoded_fragment() {
    assert_eq!(
        split_link_target("Люди/Сергей%20Кот.md#Заметки"),
        (
            "Люди/Сергей%20Кот.md".to_string(),
            Some("Заметки".to_string())
        )
    );
    assert_eq!(
        split_link_target("#Раздел"),
        (String::new(), Some("Раздел".to_string()))
    );
    assert_eq!(
        split_link_target("Note.md"),
        ("Note.md".to_string(), None)
    );
}

#[test]
fn heading_line_for_fragment_returns_heading_start() {
    let doc = document("intro\n## Two\ntext\n");
    assert_eq!(AppView::heading_line_for_fragment(&doc, "Two"), Some(1));
    assert_eq!(AppView::heading_line_for_fragment(&doc, "Missing"), None);
}

#[test]
fn fragment_accepts_extra_heading_hashes() {
    let doc = document("## Привет:\ntext\n");
    assert!(find_heading_section(&doc, "Привет:").is_some());
    assert!(find_heading_section(&doc, "#Привет:").is_some());
    assert!(find_heading_section(&doc, "##Привет:").is_some());
}

#[test]
fn preview_view_applies_external_edits_without_rebuilding_window() {
    let total_lines = 2 * crate::editor_window::MARGIN_LINES + 50;
    let body: String = (0..total_lines)
        .map(|i| format!("line {i}\n"))
        .collect();
    let mut doc = document(&body);
    let mut preview_view = EditorViewState::new(TabId::new(), doc.id);
    preview_view.ensure_visual_cache_with_headings(&mut doc, true, 80, None, 0, true);
    let initial_end = preview_view.window.end_line;
    assert!(initial_end < total_lines);

    // Edit strictly below the preview window: window stays clean and untouched.
    let tail_offset = doc.line_start_byte(total_lines - 1);
    let (_, note_edit, _) = doc.record_change(
        tail_offset,
        String::new(),
        "tail edit".to_string(),
        tail_offset,
        tail_offset + 9,
        None,
    );
    preview_view.apply_external_edit_detailed(&doc, &note_edit);
    assert!(!preview_view.visual_cache_dirty);
    assert_eq!(preview_view.window.end_line, initial_end);

    // Same-line edit inside the window: updates in place without dirtying the window.
    let mid_offset = doc.line_start_byte(20);
    let (_, mid_edit, _) = doc.record_change(
        mid_offset,
        String::new(),
        "X".to_string(),
        mid_offset,
        mid_offset + 1,
        None,
    );
    preview_view.apply_external_edit_detailed(&doc, &mid_edit);
    assert!(!preview_view.visual_cache_dirty);
    assert_eq!(preview_view.window.line(20), Some("Xline 20"));
}

#[test]
fn dragging_the_card_top_edge_up_grows_it_by_the_pointer_delta() {
    let h = sync::explorer_preview_height_after_drag(320.0, 500.0, 400.0, 1000.0);
    assert_eq!(h, 420.0);
}

#[test]
fn dragging_the_card_top_edge_respects_min_and_max_height() {
    // Down past the minimum.
    let min = sync::explorer_preview_height_after_drag(120.0, 500.0, 900.0, 1000.0);
    assert_eq!(min, sync::EXPLORER_PREVIEW_MIN_H);
    // Up past the window budget.
    let max = sync::explorer_preview_height_after_drag(320.0, 900.0, 0.0, 1000.0);
    assert_eq!(max, 1000.0 - 220.0);
    // A window shorter than the budget still leaves a usable card.
    assert_eq!(sync::explorer_preview_max_h(150.0), sync::EXPLORER_PREVIEW_MIN_H);
}
