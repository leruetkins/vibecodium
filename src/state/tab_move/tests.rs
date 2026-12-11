use super::*;
use crate::workspace::{EditorViewState, SplitDirection, Tab, TabContent};

fn test_state_with_two_docs() -> (AppState, LeafId, DocumentId, DocumentId) {
    let mut state = AppState::new_with_vault(None);
    let leaf1 = state.workspace.active_leaf;
    let doc1 = state.get_or_open_document(Path::new("/tmp/a.md"), "a".to_string(), "aaa".to_string());
    let doc2 = state.get_or_open_document(Path::new("/tmp/b.md"), "b".to_string(), "bbb".to_string());

    let t1 = Tab::new_document(doc1);
    let t2 = Tab::new_document(doc2);
    state.views.insert(t1.id, EditorViewState::new(t1.id, doc1));
    state.views.insert(t2.id, EditorViewState::new(t2.id, doc2));

    let leaf = state.leaves.get_mut(&leaf1).unwrap();
    leaf.tabs = vec![t1, t2];
    leaf.active_tab_index = 0;

    (state, leaf1, doc1, doc2)
}

#[test]
fn move_tab_in_leaf_reorders_and_preserves_active_tab_id() {
    let (mut state, leaf1, doc1, doc2) = test_state_with_two_docs();
    let doc3 = state.get_or_open_document(Path::new("/tmp/c.md"), "c".to_string(), "ccc".to_string());
    let t3 = Tab::new_document(doc3);
    state.leaves.get_mut(&leaf1).unwrap().tabs.push(t3);

    // Active tab is doc1 (index 0). Move doc1 past doc2 (insert_idx = 2 -> final_idx = 1).
    let moved_idx = state.move_tab_in_leaf(leaf1, 0, 2);
    assert_eq!(moved_idx, Some(1));
    let leaf = &state.leaves[&leaf1];
    assert_eq!(leaf.active_tab_index, 1);
    assert!(matches!(leaf.tabs[0].content, TabContent::Document { id } if id == doc2));
    assert!(matches!(leaf.tabs[1].content, TabContent::Document { id } if id == doc1));
    assert!(matches!(leaf.tabs[2].content, TabContent::Document { id } if id == doc3));

    // Move inactive doc3 (index 2) to front (insert_idx = 0). Active tab doc1 shifts to 2.
    let moved_idx = state.move_tab_in_leaf(leaf1, 2, 0);
    assert_eq!(moved_idx, Some(0));
    let leaf = &state.leaves[&leaf1];
    assert_eq!(leaf.active_tab_index, 2);
    assert!(matches!(leaf.tabs[0].content, TabContent::Document { id } if id == doc3));
    assert!(matches!(leaf.tabs[2].content, TabContent::Document { id } if id == doc1));

    // Moving to same boundary (insert_idx = 0 or 1 for index 0) is a no-op.
    assert_eq!(state.move_tab_in_leaf(leaf1, 0, 0), None);
    assert_eq!(state.move_tab_in_leaf(leaf1, 0, 1), None);
}

#[test]
fn move_tab_between_leaves_preserves_view_and_collapses_empty_source() {
    let (mut state, leaf1, doc1, doc2) = test_state_with_two_docs();
    let doc3 = state.get_or_open_document(Path::new("/tmp/c.md"), "c".to_string(), "ccc".to_string());
    let leaf2 = LeafId::new();
    let t3 = Tab::new_document(doc3);
    state.views.insert(t3.id, EditorViewState::new(t3.id, doc3));
    state.workspace.split_leaf(leaf1, SplitDirection::Row, leaf2);
    state.leaves.insert(leaf2, LeafState::with_initial_tab(leaf2, t3));

    let moved_tab_id = state.leaves[&leaf1].tabs[1].id;
    let res = state.move_tab_between_leaves(leaf1, 1, leaf2, 0);
    assert_eq!(res, Some((leaf2, 0)));
    assert_eq!(state.workspace.active_leaf, leaf2);
    assert_eq!(state.leaves[&leaf1].tabs.len(), 1);
    assert_eq!(state.leaves[&leaf2].tabs.len(), 2);
    assert_eq!(state.leaves[&leaf2].tabs[0].id, moved_tab_id);
    assert_eq!(state.leaves[&leaf2].active_tab_index, 0);
    assert!(state.views.contains_key(&moved_tab_id));

    // Now move the last remaining tab (doc1) from leaf1 into leaf2: leaf1 must collapse!
    let res = state.move_tab_between_leaves(leaf1, 0, leaf2, 2);
    assert_eq!(res, Some((leaf2, 2)));
    assert!(!state.leaves.contains_key(&leaf1));
    assert_eq!(state.workspace.leaves(), vec![leaf2]);
    assert_eq!(state.leaves[&leaf2].tabs.len(), 3);
    assert!(matches!(state.leaves[&leaf2].tabs[2].content, TabContent::Document { id } if id == doc1));
    assert!(matches!(state.leaves[&leaf2].tabs[0].content, TabContent::Document { id } if id == doc2));
}

#[test]
fn split_and_move_tab_handles_left_right_and_rejects_single_tab_self_split() {
    let (mut state, leaf1, doc1, doc2) = test_state_with_two_docs();

    // Drag doc2 from leaf1 to the left edge of leaf1 -> new leaf created to the left of leaf1.
    let (left_leaf, idx) = state
        .split_and_move_tab(leaf1, 1, leaf1, SplitDirection::Row, true)
        .expect("split left should succeed");
    assert_eq!(idx, 0);
    assert_eq!(state.workspace.leaves(), vec![left_leaf, leaf1]);
    assert!(matches!(state.leaves[&left_leaf].tabs[0].content, TabContent::Document { id } if id == doc2));
    assert!(matches!(state.leaves[&leaf1].tabs[0].content, TabContent::Document { id } if id == doc1));

    // Single-tab panel cannot split with itself.
    assert_eq!(
        state.split_and_move_tab(left_leaf, 0, left_leaf, SplitDirection::Row, false),
        None
    );

    // Dragging the only tab of left_leaf to the right edge of leaf1 swaps them and collapses left_leaf.
    let (right_leaf, idx) = state
        .split_and_move_tab(left_leaf, 0, leaf1, SplitDirection::Row, false)
        .expect("move last tab to split right should succeed");
    assert_eq!(idx, 0);
    assert!(!state.leaves.contains_key(&left_leaf));
    assert_eq!(state.workspace.leaves(), vec![leaf1, right_leaf]);
}
