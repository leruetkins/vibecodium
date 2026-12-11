use super::*;
use crate::document_buffer::{DocumentBuffer, DocumentId};
use crate::workspace::{EditorViewState, TabId};

fn doc_with(text: &str) -> DocumentBuffer {
    DocumentBuffer::new(
        DocumentId::new(),
        std::path::PathBuf::new(),
        String::new(),
        text.to_string(),
        0,
    )
}

#[test]
fn code_block_count_covers_pairs_and_an_unterminated_tail() {
    let mut doc = doc_with("a\n```\nx\n```\nb\n```\ny\n");
    assert_eq!(code_block_count(&mut doc), 2, "one closed pair plus a tail block");

    // A partly warmed checkpoint scan must not change the answer.
    let mut doc = doc_with("a\n```\nx\n```\nb\n```\ny\n");
    assert_eq!(doc.scan_code_ahead(2), 2);
    assert_eq!(code_block_count(&mut doc), 2);

    let mut doc = doc_with("plain\ntext\n");
    assert_eq!(code_block_count(&mut doc), 0);
}

#[test]
fn collapsing_all_blocks_parks_the_caret_on_a_visible_header() {
    let mut doc = doc_with("intro\n```rust\na\n```\nmid\n```\nb\n```\n");
    let mut view = EditorViewState::new(TabId::new(), doc.id);
    view.ensure_visual_cache_with_headings(&mut doc, true, 80, None, 0, false);

    // Caret in the body of the second block.
    view.cursor_offset = view.offset_for_line_col(&doc, 6, 0);
    view.selection_anchor = None;
    assert_eq!(view.line_col(&doc).0, 6);

    let park = view
        .caret_park_offset_for_fold(&doc, 5)
        .expect("a caret in a body must be parked");
    view.cursor_offset = park;
    view.collapse_code_blocks(0..code_block_count(&mut doc));

    view.ensure_visual_cache_with_headings(&mut doc, true, 80, None, 0, false);
    assert!(view.is_code_block_collapsed(0));
    assert!(view.is_code_block_collapsed(1));
    assert_eq!(view.line_col(&doc).0, 5, "the caret stays on the clicked header");
    assert!(!view.window.line_hidden(5));
    assert!(view.window.line_hidden(6));
}

#[test]
fn a_caret_outside_any_block_is_not_moved_by_folding() {
    let doc = doc_with("intro\n```rust\na\n```\noutro\n");
    let view = EditorViewState::new(TabId::new(), doc.id);
    assert_eq!(view.caret_park_offset_for_fold(&doc, 1), None);
}

#[test]
fn expanding_all_blocks_restores_every_row() {
    let mut doc = doc_with("intro\n```rust\na\n```\nmid\n```\nb\n```\n");
    let mut view = EditorViewState::new(TabId::new(), doc.id);
    view.ensure_visual_cache_with_headings(&mut doc, true, 80, None, 0, false);
    view.collapse_code_blocks(0..2);
    view.ensure_visual_cache_with_headings(&mut doc, true, 80, None, 0, false);
    assert!(view.window.line_hidden(2));
    assert!(view.window.line_hidden(6));

    view.expand_all_code_blocks();
    view.ensure_visual_cache_with_headings(&mut doc, true, 80, None, 0, false);
    assert!(view.collapsed_code_blocks.is_empty(), "the set must be empty");
    assert!(!view.window.line_hidden(2));
    assert!(!view.window.line_hidden(6));
}
