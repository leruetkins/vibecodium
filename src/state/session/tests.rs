use crate::state::SessionState;

#[test]
fn old_session_without_always_on_top_defaults_to_false() {
    // Sessions written before the flag existed must not pin the window.
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("session-state.json"),
        r#"{"sidebar_width":260.0}"#,
    )
    .unwrap();

    assert!(!SessionState::load(dir.path()).always_on_top);
    // Same for the right-sidebar selection written by newer builds.
    let loaded = SessionState::load(dir.path());
    assert!(!loaded.right_sidebar_outline_open);
    assert!(loaded.right_sidebar_leaf.is_none());
    assert_eq!(loaded.right_sidebar_width, 0.0);
    assert!(loaded.right_sidebar_collapsed);
}

#[test]
fn explorer_preview_header_actions_round_trip_through_session_file() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("session-state.json"),
        r#"{"sidebar_width":260.0}"#,
    )
    .unwrap();
    let legacy = crate::state::SessionState::load(dir.path());
    assert!(!legacy.explorer_preview_header_actions.rename);
    assert!(!legacy.explorer_preview_header_actions.delete);

    let state = SessionState {
        explorer_preview_header_actions: crate::views::app_view::note_preview::HeaderActions {
            rename: true,
            delete: true,
        },
        ..SessionState::default()
    };
    state.save(dir.path());

    let loaded = SessionState::load(dir.path());
    assert!(loaded.explorer_preview_header_actions.rename);
    assert!(loaded.explorer_preview_header_actions.delete);
}

#[test]
fn explorer_preview_open_round_trips_through_session_file() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("session-state.json"),
        r#"{"sidebar_width":260.0}"#,
    )
    .unwrap();
    assert!(SessionState::load(dir.path()).explorer_preview_open);

    let state = SessionState {
        explorer_preview_open: false,
        ..SessionState::default()
    };
    state.save(dir.path());
    assert!(!SessionState::load(dir.path()).explorer_preview_open);
}

#[test]
fn always_on_top_round_trips_through_session_file() {
    let dir = tempfile::tempdir().unwrap();
    let state = SessionState {
        always_on_top: true,
        ..SessionState::default()
    };
    state.save(dir.path());

    assert!(SessionState::load(dir.path()).always_on_top);
}

#[test]
fn right_sidebar_selection_round_trips_through_session_file() {
    let dir = tempfile::tempdir().unwrap();
    let state = SessionState {
        right_sidebar_outline_open: true,
        right_sidebar_panel: Some("backlinks".to_string()),
        right_sidebar_leaf: Some("plugin-leaf".to_string()),
        right_sidebar_width: 320.0,
        right_sidebar_collapsed: false,
        ..SessionState::default()
    };
    state.save(dir.path());

    let loaded = SessionState::load(dir.path());
    assert!(loaded.right_sidebar_outline_open);
    assert_eq!(loaded.right_sidebar_panel.as_deref(), Some("backlinks"));
    assert_eq!(loaded.right_sidebar_leaf.as_deref(), Some("plugin-leaf"));
    assert_eq!(loaded.right_sidebar_width, 320.0);
    assert!(!loaded.right_sidebar_collapsed);
    assert_eq!(loaded.graph_scale, 1.0);
}

#[test]
fn graph_scale_defaults_and_round_trips_through_session_file() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("session-state.json"),
        r#"{"sidebar_width":260.0}"#,
    )
    .unwrap();
    assert!((SessionState::load(dir.path()).graph_scale - 1.0).abs() < 1e-6);

    let state = SessionState {
        graph_scale: 0.22,
        ..SessionState::default()
    };
    state.save(dir.path());
    assert!((SessionState::load(dir.path()).graph_scale - 0.22).abs() < 1e-6);

    let out_of_range = SessionState {
        graph_scale: 999.0,
        ..SessionState::default()
    };
    out_of_range.save(dir.path());
    assert_eq!(SessionState::load(dir.path()).graph_scale, crate::graph::ZOOM_MAX);
}

#[test]
fn expanded_bookmark_groups_round_trip_through_session_file() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("session-state.json"),
        r#"{"sidebar_width":260.0}"#,
    )
    .unwrap();
    assert!(SessionState::load(dir.path()).expanded_bookmark_groups.is_empty());

    let mut state = SessionState::default();
    state.expanded_bookmark_groups.insert("Work".to_string());
    state.expanded_bookmark_groups.insert("Personal".to_string());
    state.save(dir.path());

    let loaded = SessionState::load(dir.path());
    assert!(loaded.expanded_bookmark_groups.contains("Work"));
    assert!(loaded.expanded_bookmark_groups.contains("Personal"));
    assert_eq!(loaded.expanded_bookmark_groups.len(), 2);
}
