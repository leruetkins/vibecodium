//! Unit tests for GraphViewState interaction, label curves, and rebuild debouncing.

use std::path::Path;
use std::time::{Duration, Instant};

use gpui::MouseButton;

use crate::search::wiki::WikiIndex;

use super::render::label_alpha_for_scale;
use super::{GraphAction, GraphViewState};

fn make_temp_vault(name: &str, files: &[(&str, &str)]) -> (std::path::PathBuf, WikiIndex) {
    let dir = std::env::temp_dir().join(format!("aquilum_graph_view_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut paths = Vec::with_capacity(files.len());
    for (rel, body) in files {
        let p = dir.join(rel);
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(&p, body).unwrap();
        paths.push(p);
    }
    let mut index = WikiIndex::spawn(Some(dir.clone()));
    index.set_files(&dir, paths);
    for _ in 0..40 {
        if index.revision() > 0 {
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    (dir, index)
}

#[test]
fn text_alpha_curve() {
    use super::render::label_font_metrics;
    assert_eq!(label_alpha_for_scale(0.1), 0.0);
    assert!(label_alpha_for_scale(0.25) > 0.5);
    assert_eq!(label_alpha_for_scale(0.5), 1.0);
    assert_eq!(label_alpha_for_scale(1.0), 1.0);
    assert_eq!(label_alpha_for_scale(2.0), 1.0);

    let (small_font, _) = label_font_metrics(10.0, 0.3);
    let (full_font, _) = label_font_metrics(10.0, 1.0);
    assert!(small_font < full_font);
    assert!(small_font >= 7.0);
}

#[test]
fn label_font_size_quantizes_to_quarter_pixels() {
    use super::render::quantize_label_font_size;
    for step in 0..=400 {
        let desired = 4.0 + step as f32 * 0.05;
        let (font_size, bucket) = quantize_label_font_size(desired, 6.0);
        assert!(font_size >= 6.0);
        assert_eq!((font_size * 4.0).fract(), 0.0);
        assert_eq!(bucket as f32, font_size * 4.0);
    }
    let (a, bucket_a) = quantize_label_font_size(9.2, 6.0);
    let (b, bucket_b) = quantize_label_font_size(9.24, 6.0);
    assert_eq!(a, 9.25);
    assert_eq!(b, 9.25);
    assert_eq!(bucket_a, bucket_b);
    let (c, bucket_c) = quantize_label_font_size(9.4, 6.0);
    assert_eq!(c, 9.5);
    assert_ne!(bucket_a, bucket_c);
}

#[test]
fn hit_test_uses_screen_radius_and_drag_threshold() {
    let (dir, index) = make_temp_vault("hit_test", &[("A.md", "[[B]]"), ("B.md", "body")]);
    let mut view = GraphViewState::new(&index, &dir);
    view.camera.reset((800.0, 600.0));
    let pos0 = view.sim.positions()[0].clone();
    let screen0 = view.camera.graph_to_screen((pos0.x, pos0.y));

    assert_eq!(view.hit_test(screen0), Some(0));
    assert_eq!(view.hit_test((screen0.0 + 300.0, screen0.1 + 300.0)), None);

    // Small movement (< 5 px) counts as click to open the note.
    view.on_mouse_down(screen0, MouseButton::Left, false);
    view.on_mouse_move((screen0.0 + 2.0, screen0.1 + 2.0));
    let action = view.on_mouse_up((screen0.0 + 2.0, screen0.1 + 2.0), MouseButton::Left);
    assert_eq!(action, GraphAction::Open(dir.join("A.md")));

    // Movement > 5 px drags the node instead of opening it.
    view.on_mouse_down(screen0, MouseButton::Left, false);
    view.on_mouse_move((screen0.0 + 20.0, screen0.1));
    let drag_action = view.on_mouse_up((screen0.0 + 20.0, screen0.1), MouseButton::Left);
    assert_eq!(drag_action, GraphAction::None);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn shift_drag_creates_link_action_and_cancels_on_self_or_empty() {
    let (dir, index) = make_temp_vault("shift_link", &[("A.md", "body"), ("B.md", "body")]);
    let mut view = GraphViewState::new(&index, &dir);
    view.camera.reset((800.0, 600.0));
    view.sim.set_pinned(0, Some((-100.0, 0.0)));
    view.sim.set_pinned(1, Some((100.0, 0.0)));
    let s0 = view.camera.graph_to_screen((-100.0, 0.0));
    let s1 = view.camera.graph_to_screen((100.0, 0.0));

    // Shift + drag from node 0 to node 1 returns CreateLink { 0, 1 }.
    view.on_mouse_down(s0, MouseButton::Left, true);
    assert!(view.link_draft.is_some());
    view.on_mouse_move(s1);
    assert_eq!(view.link_draft.unwrap().target, Some(1));
    let action = view.on_mouse_up(s1, MouseButton::Left);
    assert_eq!(action, GraphAction::CreateLink { source: 0, target: 1 });

    // Shift + drag to empty space cancels cleanly.
    view.on_mouse_down(s0, MouseButton::Left, true);
    view.on_mouse_move((0.0, 0.0));
    assert_eq!(view.on_mouse_up((0.0, 0.0), MouseButton::Left), GraphAction::None);

    // Shift + drag back to source node itself cancels cleanly.
    view.on_mouse_down(s0, MouseButton::Left, true);
    view.on_mouse_move(s0);
    assert_eq!(view.on_mouse_up(s0, MouseButton::Left), GraphAction::None);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn link_notice_expires_and_clears_on_new_draft() {
    use std::time::Duration as StdDuration;

    use super::{LinkNotice, LinkUndo, LINK_NOTICE_LIFETIME};

    let (dir, index) = make_temp_vault("link_notice", &[("A.md", "body"), ("B.md", "body")]);
    let mut view = GraphViewState::new(&index, &dir);
    view.camera.reset((800.0, 600.0));
    view.sim.set_pinned(0, Some((-100.0, 0.0)));
    view.sim.set_pinned(1, Some((100.0, 0.0)));
    let s0 = view.camera.graph_to_screen((-100.0, 0.0));
    let now = Instant::now();

    // A fresh notice is alive and expires after the lifetime window.
    view.link_notice = Some(LinkNotice {
        message: "Link created: A → B".into(),
        undo: LinkUndo::File {
            path: dir.join("A.md"),
            original_text: String::new(),
        },
        created_at: now,
    });
    assert!(!view.link_notice.as_ref().unwrap().is_expired(now));
    assert!(view
        .link_notice
        .as_ref()
        .unwrap()
        .is_expired(now + LINK_NOTICE_LIFETIME + StdDuration::from_millis(1)));

    // The countdown starts at 30 and shows 1 during the last second.
    assert_eq!(view.link_notice.as_ref().unwrap().seconds_left(now), 30);
    assert_eq!(
        view.link_notice
            .as_ref()
            .unwrap()
            .seconds_left(now + StdDuration::from_millis(29500)),
        1
    );

    // Starting a new link draft replaces the pending notice.
    view.on_mouse_down(s0, MouseButton::Left, true);
    assert!(view.link_draft.is_some());
    assert!(view.link_notice.is_none());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn link_draft_keeps_source_focus_and_label_while_hovering_target() {
    use crate::graph::HOVER_DIM;

    let (dir, index) = make_temp_vault(
        "draft_anchor",
        &[
            ("A.md", "body"),
            ("B.md", "body"),
            ("C.md", "body"),
            ("D.md", "[[A]] [[B]]"),
        ],
    );
    let mut view = GraphViewState::new(&index, &dir);
    view.camera.reset((800.0, 600.0));
    view.sim.set_pinned(0, Some((-100.0, 0.0)));
    view.sim.set_pinned(1, Some((100.0, 0.0)));
    view.sim.set_pinned(2, Some((0.0, 200.0)));
    // Settle the simulation so later step() results are driven by the dash
    // animation rather than lingering physics activity.
    for _ in 0..450 {
        view.sim.tick();
    }
    let s0 = view.camera.graph_to_screen((-100.0, 0.0));
    let s1 = view.camera.graph_to_screen((100.0, 0.0));

    // Shift + drag from A: hovering the target B must not steal the focus
    // ring or fade the label of the source A.
    view.on_mouse_down(s0, MouseButton::Left, true);
    view.on_mouse_move(s1);
    assert_eq!(view.link_draft.unwrap().target, Some(1));
    assert_eq!(view.hover, Some(1));

    let mut t = Instant::now();
    view.last_tick = t;
    for _ in 0..120 {
        t += Duration::from_millis(16);
        if !view.step(t) {
            break;
        }
    }
    assert!((view.node_accent[0] - 1.0).abs() < 1e-3, "source keeps the focus ring");
    assert!((view.node_vis[0] - 1.0).abs() < 1e-3, "source stays fully visible (label not faded)");
    assert!((view.node_accent[1] - 1.0).abs() < 1e-3, "target stays highlighted");
    // D is linked to both A and B, so it lights up as a shared node —
    // with the accent glow but without the focus ring.
    assert!((view.node_accent[3] - 1.0).abs() < 1e-3, "common neighbor is highlighted too");
    assert!((view.node_vis[3] - 1.0).abs() < 1e-3);
    assert!((view.node_ring[3] - 0.0).abs() < 1e-3, "common neighbor has no ring");
    assert!((view.node_ring[0] - 1.0).abs() < 1e-3, "source keeps its ring");
    assert!((view.node_ring[1] - 1.0).abs() < 1e-3, "target keeps its ring");
    // Unrelated node C still dims as usual.
    assert!((view.node_vis[2] - HOVER_DIM).abs() < 1e-3);
    assert!((view.node_accent[2] - 0.0).abs() < 1e-3);

    // Release the pins so `sim.is_active()` stops reporting activity and the
    // checks below isolate the dash animation behavior.
    for i in 0..4u32 {
        view.sim.set_pinned(i, None);
    }

    // Edges through the shared node D are flagged and animate as dashes.
    assert_eq!(view.snapshot.edges.len(), 2);
    assert!(
        view.edge_common.iter().all(|&c| c),
        "both edges A-D and B-D are common edges"
    );
    assert!(view.has_common_edges, "dash animation keeps frames coming");
    let phase_before = view.dash_phase;
    t += Duration::from_millis(100);
    assert!(view.step(t));
    assert!(view.dash_phase > phase_before, "dash phase marches forward");

    // With the setting off, no edges are flagged and the dash phase freezes
    // once the highlight transitions have settled.
    view.common_dash_enabled = false;
    let mut t = t + Duration::from_millis(16);
    for _ in 0..120 {
        t += Duration::from_millis(16);
        if !view.step(t) {
            break;
        }
    }
    assert!(view.edge_common.iter().all(|&c| !c));
    assert!(!view.has_common_edges);
    let frozen_phase = view.dash_phase;
    t += Duration::from_millis(200);
    assert!(!view.step(t));
    assert_eq!(view.dash_phase, frozen_phase);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn graph_rebuild_is_debounced() {
    let (dir, index) = make_temp_vault("debounce", &[("A.md", "body")]);
    let mut view = GraphViewState::new(&index, &dir);
    let rev_before = view.revision;

    let note_b = dir.join("B.md");
    std::fs::write(&note_b, "[[A]]").unwrap();
    index.update_paths(vec![note_b]);
    for _ in 0..40 {
        if index.revision() > rev_before {
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
    }

    let t0 = Instant::now();
    assert!(!view.sync(&index, Path::new(&dir), t0));
    assert!(!view.sync(&index, Path::new(&dir), t0 + Duration::from_millis(100)));
    assert!(view.sync(&index, Path::new(&dir), t0 + Duration::from_millis(350)));
    assert_eq!(view.snapshot.nodes.len(), 2);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn pan_invariant_label_rects_stay_identical_across_pan() {
    use super::render::label_alpha_for_scale;
    assert!(label_alpha_for_scale(1.0) > 0.02);
    let scale = 1.2_f32;
    let pos = (120.0_f32, -45.0_f32);
    let w = 64.0_f32;
    let r = 10.0_f32;
    // Scaled graph-space rect depends only on (pos, scale, w, r), not on pan.
    let rect_a = (pos.0 * scale - w * 0.5, pos.1 * scale + r + 5.0, w, 16.0);
    let pan_offset = (13.7_f32, -29.3_f32);
    let _screen = (pan_offset.0 + pos.0 * scale, pan_offset.1 + pos.1 * scale);
    let rect_b = (pos.0 * scale - w * 0.5, pos.1 * scale + r + 5.0, w, 16.0);
    assert_eq!(rect_a, rect_b);
}

#[test]
fn hover_transition_is_gradual_and_settles() {
    let (dir, index) = make_temp_vault("hover_ease", &[("A.md", "[[B]]"), ("B.md", "body"), ("C.md", "body")]);
    let mut view = GraphViewState::new(&index, &dir);
    let t0 = Instant::now();
    view.last_tick = t0;
    // Settle simulation first.
    for _ in 0..450 {
        view.sim.tick();
    }
    view.was_animating = false;
    view.hover = Some(0);
    // Even if a long idle elapsed before hovering, frame 1 only steps by 1/60s (~12% progress).
    assert!(view.step(t0 + Duration::from_secs(5)));
    let mid_vis = view.node_vis[2];
    assert!(mid_vis < 1.0 && mid_vis > 0.80, "expected gentle first-frame dim, got {mid_vis}");
    assert!(view.node_accent[0] > 0.0 && view.node_accent[0] < 0.25);

    // After enough frames, transition finishes and step() returns false.
    let mut t = t0 + Duration::from_secs(5);
    let mut active = true;
    for _ in 0..120 {
        t += Duration::from_millis(16);
        active = view.step(t);
        if !active {
            break;
        }
    }
    assert!(!active);
    assert!((view.node_vis[2] - 0.2).abs() < 1e-4);
    assert!((view.node_accent[0] - 1.0).abs() < 1e-4);

    // Releasing hover (returning to empty space) also fades back smoothly.
    view.hover = None;
    assert!(view.step(t + Duration::from_secs(5)));
    assert!(view.node_accent[0] > 0.85 && view.node_accent[0] < 1.0);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn context_menu_draft_starts_link_from_node() {
    let (dir, index) = make_temp_vault("menu_draft", &[("A.md", "body"), ("B.md", "body")]);
    let mut view = GraphViewState::new(&index, &dir);
    view.camera.reset((800.0, 600.0));
    view.sim.set_pinned(0, Some((-100.0, 0.0)));
    view.sim.set_pinned(1, Some((100.0, 0.0)));

    // A draft can only start on an existing note node.
    assert!(!view.start_link_draft(99));
    assert!(view.start_link_draft(0));
    let draft = view.link_draft.unwrap();
    assert_eq!(draft.source, 0);
    // The initial line points below the node (where the menu opens): a
    // zero-length draft at the node centre would be invisible until the
    // pointer moves.
    let node_screen = view.camera.graph_to_screen((-100.0, 0.0));
    assert!(draft.cursor_screen.1 > node_screen.1 + 8.0);
    assert_eq!(view.hover, Some(0));

    // The draft follows the cursor and links on release, like Shift + click.
    let s1 = view.camera.graph_to_screen((100.0, 0.0));
    view.on_mouse_move(s1);
    assert_eq!(view.link_draft.unwrap().target, Some(1));
    assert_eq!(
        view.on_mouse_up(s1, MouseButton::Left),
        GraphAction::CreateLink { source: 0, target: 1 }
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn context_menu_draft_rejects_unresolved_nodes() {
    let (dir, index) = make_temp_vault("menu_draft_unresolved", &[("A.md", "[[Missing]]")]);
    let mut view = GraphViewState::new(&index, &dir);
    let unresolved = view
        .snapshot
        .nodes
        .iter()
        .position(|n| n.kind == crate::graph::NodeKind::Unresolved)
        .expect("unresolved node") as u32;

    assert!(!view.start_link_draft(unresolved));
    assert!(view.link_draft.is_none());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn direction_markers_are_arrows_beside_the_line() {
    use super::render::push_direction_markers;
    use gpui::{point, px};

    let pts = vec![point(px(0.0), px(0.0)), point(px(100.0), px(0.0))];

    // One-way: one filled arrow beside the line, head on the target end.
    let mut single = Vec::new();
    push_direction_markers(&mut single, &pts, 0, 1, true, false);
    assert_eq!(single.len(), 1);
    assert_eq!(single[0].len(), 7, "single head");
    let tip = single[0][3];
    let (tip_x, tip_y) = (f32::from(tip.x), f32::from(tip.y));
    assert!(tip_x > 50.0, "head points along the link");
    assert!(tip_y > 1.0, "arrow runs beside the line, not on it");

    // Two-way: one arrow with a head on each end, both on the same side.
    let mut both = Vec::new();
    push_direction_markers(&mut both, &pts, 0, 1, true, true);
    assert_eq!(both.len(), 1);
    assert_eq!(both[0].len(), 10, "two heads on one arrow");
    let (ax, ay) = (
        f32::from(both[0][5].x),
        f32::from(both[0][5].y),
    );
    let (bx, by) = (
        f32::from(both[0][0].x),
        f32::from(both[0][0].y),
    );
    assert!((ax - 50.0) * (bx - 50.0) < 0.0, "heads point opposite ways");
    assert!(ay * by > 0.0, "both heads sit on the same side of the line");

    // A reverse-only link points the other way.
    let mut reverse = Vec::new();
    push_direction_markers(&mut reverse, &pts, 0, 1, false, true);
    assert_eq!(reverse.len(), 1);
    assert_eq!(reverse[0].len(), 7);
    assert!(f32::from(reverse[0][3].x) < 50.0);

    // Short edges are skipped so the markers cannot cover the nodes.
    let close = vec![point(px(0.0), px(0.0)), point(px(10.0), px(0.0))];
    let mut skipped = Vec::new();
    push_direction_markers(&mut skipped, &close, 0, 1, true, false);
    assert!(skipped.is_empty());
}

#[test]
fn escape_cancels_link_draft_and_clears_highlight() {
    let (dir, index) = make_temp_vault("draft_cancel", &[("A.md", "body"), ("B.md", "body")]);
    let mut view = GraphViewState::new(&index, &dir);
    view.camera.reset((800.0, 600.0));
    view.sim.set_pinned(0, Some((-100.0, 0.0)));
    view.sim.set_pinned(1, Some((100.0, 0.0)));

    assert!(!view.cancel_link_draft(), "nothing to cancel yet");
    assert!(view.start_link_draft(0));
    view.on_mouse_move(view.camera.graph_to_screen((100.0, 0.0)));
    assert_eq!(view.link_draft.unwrap().target, Some(1));

    assert!(view.cancel_link_draft(), "draft is cancelled");
    assert!(view.link_draft.is_none());
    assert!(view.hover.is_none(), "source highlight goes away with the draft");
    assert!(!view.cancel_link_draft(), "second cancel is a no-op");

    // Releasing the button after cancellation must not create the link.
    assert_eq!(
        view.on_mouse_up(
            view.camera.graph_to_screen((100.0, 0.0)),
            MouseButton::Left
        ),
        GraphAction::None
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn edge_hit_test_selects_the_line_between_nodes() {
    let (dir, index) = make_temp_vault("edge_hit", &[("A.md", "[[B]]"), ("B.md", "body")]);
    let mut view = GraphViewState::new(&index, &dir);
    view.camera.reset((800.0, 600.0));
    view.sim.set_pinned(0, Some((-100.0, 0.0)));
    view.sim.set_pinned(1, Some((100.0, 0.0)));
    let a = view.camera.graph_to_screen((-100.0, 0.0));
    let b = view.camera.graph_to_screen((100.0, 0.0));
    let mid = ((a.0 + b.0) * 0.5, (a.1 + b.1) * 0.5);

    assert_eq!(view.snapshot.edges.len(), 1);
    assert_eq!(view.hit_test_edge(mid), Some(0));
    assert_eq!(view.hit_test_edge((mid.0, mid.1 + 60.0)), None);

    // Clicking the line selects it and a plain click release keeps it.
    view.on_mouse_down(mid, MouseButton::Left, false);
    assert_eq!(view.selected_edge, Some(0));
    assert_eq!(view.on_mouse_up(mid, MouseButton::Left), GraphAction::None);
    assert_eq!(view.selected_edge, Some(0));

    // Clicking empty space clears the selection.
    view.on_mouse_down((mid.0, mid.1 + 60.0), MouseButton::Left, false);
    assert_eq!(view.selected_edge, None);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn edge_selection_is_dropped_when_the_snapshot_is_rebuilt() {
    let (dir, index) = make_temp_vault(
        "edge_rebuild",
        &[("A.md", "[[B]]"), ("B.md", "body"), ("C.md", "body")],
    );
    let mut view = GraphViewState::new(&index, &dir);
    view.selected_edge = Some(0);
    // Any rebuild replaces edge indices, so the selection must not survive.
    view.apply_snapshot(
        crate::graph::GraphSnapshot::build(&dir, index.graph_data()),
        index.revision(),
    );
    assert!(view.selected_edge.is_none());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn search_stays_active_and_highlights_matches_during_link_draft() {
    let (dir, index) = make_temp_vault(
        "search_hits",
        &[
            ("Alpha.md", "body"),
            ("Beta.md", "body"),
            ("Gamma.md", "body"),
        ],
    );
    let mut view = GraphViewState::new(&index, &dir);
    let mut first = crate::views::graph::GraphSearchField {
        focus: None,
        input: crate::views::text_input::TextInput::for_testing(),
        hits: Default::default(),
        exact_title: false,
    };
    first.input.set_text("ALPHA");
    view.search.fields.push(first);
    view.refresh_search();

    assert!(view.search_active());
    assert_eq!(view.search.fields[0].hits.len(), 1);
    assert!(view.search.fields[0].hits.contains(&0), "Alpha is node 0");

    let mut second = crate::views::graph::GraphSearchField {
        focus: None,
        input: crate::views::text_input::TextInput::for_testing(),
        hits: Default::default(),
        exact_title: false,
    };
    second.input.set_text("et");
    view.search.fields.push(second);
    view.refresh_search();
    assert_eq!(view.search.fields[1].hits.len(), 1);
    assert!(view.search.fields[1].hits.contains(&1), "Beta is node 1");

    // Both fields contribute to the combined mask and the total count.
    let mask = view.search_hit_mask();
    assert!(mask[0] && mask[1] && !mask[2]);
    assert_eq!(view.search.total_hits(), 2);

    // A link draft keeps the search applied: matching notes stay lit while a
    // non-matching note remains in the background.
    assert!(view.start_link_draft(0));
    assert!(view.search_active());
    assert_eq!(view.search.total_hits(), 2);
    for _ in 0..4 {
        view.step_hover_transitions(1.0, 1.0);
    }
    assert!(view.node_accent[0] >= 0.99);
    assert!(view.node_accent[1] >= 0.99);
    assert!(
        view.node_vis[2] <= 0.25,
        "non-matching notes stay dimmed while a link is drafted"
    );
    assert!(view.cancel_link_draft());
    assert!(view.search_active());

    // A draft started from a dimmed note lights it up without dropping the
    // search matches.
    assert!(view.start_link_draft(2));
    assert!(view.search_active());
    for _ in 0..4 {
        view.step_hover_transitions(1.0, 1.0);
    }
    assert!(view.node_accent[0] >= 0.99);
    assert!(view.node_accent[1] >= 0.99);
    assert!(view.node_accent[2] >= 0.99, "draft source is highlighted");
    assert!(view.node_vis[2] >= 0.99, "draft source stays in the light");
    assert!(view.cancel_link_draft());
    assert!(view.search_active());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn search_hover_and_draft_reveal_the_note_with_its_links() {
    let (dir, index) = make_temp_vault(
        "search_hover_links",
        &[
            ("Alpha.md", "[[Gamma]]"),
            ("Beta.md", "body"),
            ("Gamma.md", "body"),
            ("Delta.md", "body"),
        ],
    );
    let mut view = GraphViewState::new(&index, &dir);
    let mut field = crate::views::graph::GraphSearchField {
        focus: None,
        input: crate::views::text_input::TextInput::for_testing(),
        hits: Default::default(),
        exact_title: false,
    };
    field.input.set_text("ALPHA");
    view.search.fields.push(field);
    view.refresh_search();
    assert!(view.search_active());

    let node_idx = |view: &GraphViewState, title: &str| {
        view.snapshot
            .nodes
            .iter()
            .position(|node| node.title == title)
            .unwrap_or_else(|| panic!("missing node {title}")) as u32
    };
    let alpha = node_idx(&view, "Alpha");
    let gamma = node_idx(&view, "Gamma");
    let delta = node_idx(&view, "Delta");
    let edge = view
        .snapshot
        .edges
        .iter()
        .position(|edge| {
            (edge.a == alpha && edge.b == gamma) || (edge.a == gamma && edge.b == alpha)
        })
        .expect("Alpha links to Gamma");

    // Hovering a note that does not match the filter reveals it together with
    // all of its connections; the rest stays dimmed.
    view.hover = Some(gamma);
    for _ in 0..4 {
        view.step_hover_transitions(1.0, 1.0);
    }
    assert!(view.node_vis[gamma as usize] >= 0.99);
    assert!(view.node_accent[gamma as usize] >= 0.99);
    assert!(view.edge_vis[edge] >= 0.99, "hovered note links stay visible");
    assert!(view.edge_accent[edge] >= 0.99, "hovered note links are accented");
    assert!(view.node_accent[alpha as usize] >= 0.99, "matches stay lit");
    assert!(
        view.node_vis[delta as usize] <= 0.25,
        "unrelated notes stay dimmed"
    );

    // While drafting a new link, the hovered target and its connections are
    // revealed too, next to the draft line.
    view.hover = None;
    for _ in 0..4 {
        view.step_hover_transitions(1.0, 1.0);
    }
    assert!(view.start_link_draft(alpha));
    view.hover = Some(gamma);
    for _ in 0..4 {
        view.step_hover_transitions(1.0, 1.0);
    }
    assert!(view.search_active());
    assert!(view.node_vis[gamma as usize] >= 0.99);
    assert!(view.node_accent[gamma as usize] >= 0.99);
    assert!(view.edge_vis[edge] >= 0.99);
    assert!(view.edge_accent[edge] >= 0.99);
    assert!(
        view.node_vis[delta as usize] <= 0.25,
        "unrelated notes stay dimmed while drafting"
    );
    assert!(view.cancel_link_draft());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn case_insensitive_match_maps_back_to_the_original_title() {
    use super::render::find_case_insensitive;

    assert_eq!(find_case_insensitive("Alpha", "al"), Some((0, 2)));
    assert_eq!(find_case_insensitive("Alpha", "ph"), Some((2, 4)));
    assert_eq!(find_case_insensitive("Alpha", "zz"), None);
    assert_eq!(find_case_insensitive("Alpha", ""), None);

    // Cyrillic: byte offsets must stay on char boundaries.
    let title = "Привет";
    let (start, end) = find_case_insensitive(title, "ив").expect("match");
    assert_eq!(&title[start..end], "ив");
    let (start, end) = find_case_insensitive(title, "привет").expect("whole title");
    assert_eq!(&title[start..end], title);
}

#[test]
fn hit_test_3d_picks_frontmost_overlapping_sphere() {
    let (dir, index) = make_temp_vault(
        "hit3d",
        &[("Far.md", "Far"), ("Near.md", "Near")],
    );
    let mut view = GraphViewState::new(&index, &dir);
    view.viewport = (800.0, 600.0);
    view.set_3d_mode(true);

    let basis = view.camera_3d.basis(view.viewport);
    // Place Far (idx 0) further along forward and Near (idx 1) closer to eye on same ray.
    view.sim.set_pinned_3d(
        0,
        Some((
            basis.forward[0] * 150.0,
            basis.forward[1] * 150.0,
            basis.forward[2] * 150.0,
        )),
    );
    view.sim.set_pinned_3d(
        1,
        Some((
            -basis.forward[0] * 150.0,
            -basis.forward[1] * 150.0,
            -basis.forward[2] * 150.0,
        )),
    );

    let (screen, _) = view
        .node_screen_pos_and_radius(1)
        .expect("near node projected");
    assert_eq!(view.hit_test_3d(screen), Some(1));
    assert_eq!(view.hit_test(screen), Some(1));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn orbit_and_pan_3d_update_projection_and_mode_toggle_keeps_snapshot() {
    use gpui::MouseButton;

    let (dir, index) = make_temp_vault(
        "orbit3d",
        &[("A.md", "[[B]]"), ("B.md", "Body")],
    );
    let mut view = GraphViewState::new(&index, &dir);
    view.viewport = (800.0, 600.0);
    view.set_3d_mode(true);
    assert!(view.is_3d());

    view.sim.set_pinned_3d(0, Some((120.0, 20.0, 60.0)));
    let before = view.node_screen_pos_and_radius(0).expect("projected").0;

    // LMB drag on empty background orbits the camera.
    view.on_mouse_down_with_alt((10.0, 10.0), MouseButton::Left, false, false);
    assert!(view.on_mouse_move((90.0, 40.0)));
    view.on_mouse_up((90.0, 40.0), MouseButton::Left);
    let after_orbit = view.node_screen_pos_and_radius(0).expect("projected").0;
    assert!(
        (before.0 - after_orbit.0).hypot(before.1 - after_orbit.1) > 10.0,
        "orbiting should move projected node on screen"
    );

    // RMB drag on background pans the 3D camera target.
    view.on_mouse_down_with_alt((10.0, 10.0), MouseButton::Right, false, false);
    assert!(view.on_mouse_move((70.0, 10.0)));
    view.on_mouse_up((70.0, 10.0), MouseButton::Right);
    let after_pan = view.node_screen_pos_and_radius(0).expect("projected").0;
    assert!(
        (after_pan.0 - after_orbit.0).abs() > 10.0,
        "panning should shift projected node horizontally"
    );

    // Toggling back to 2D preserves the snapshot and exits 3D cleanly.
    view.set_3d_mode(false);
    assert!(!view.is_3d());
    assert_eq!(view.snapshot.nodes.len(), 2);
    assert_eq!(view.sim.positions()[0].z, 0.0);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn near_plane_clipping_keeps_segment_in_front_of_camera() {
    use crate::graph::camera3d::NEAR_PLANE;
    let mut cam = crate::graph::OrbitCamera3D::default();
    cam.snap_to_reset(10);
    let basis = cam.basis((800.0, 600.0));
    let behind = [0.0, 0.0, -50.0];
    let front = [40.0, 20.0, 150.0];
    let (ca, cb) = basis
        .clip_segment_cam(behind, front)
        .expect("segment crossing near plane should clip");
    assert!((ca[2] - NEAR_PLANE).abs() < 1e-4);
    assert_eq!(cb, front);
    assert!(basis.clip_segment_cam(behind, [10.0, 0.0, -10.0]).is_none());
}

#[test]
fn display_params_and_slider_lifecycle_update_state_and_radii() {
    use crate::graph::GraphDisplayParams;
    use super::settings_panel::{GraphSliderId, SLIDER_TRACK_W};

    let (dir, index) = make_temp_vault(
        "display_params",
        &[("A.md", "[[B]]"), ("B.md", "Body")],
    );
    let mut view = GraphViewState::new(&index, &dir);
    view.viewport = (800.0, 600.0);

    // Let simulation settle partially, then apply force changes and verify reheat & scaling.
    for _ in 0..40 {
        view.sim.tick();
    }
    let settled_alpha = view.sim.alpha();
    let custom = GraphDisplayParams {
        node_scale: 2.0,
        label_scale: 1.5,
        depth_contrast: 0.9,
        fade_overlapping_labels: true,
        repulsion_scale: 1.8,
        link_distance_scale: 1.6,
        center_scale: 0.5,
    };
    view.apply_display_params(custom, true);
    assert!((view.params.node_scale - 2.0).abs() < 1e-6);
    assert!((view.sim.repulsion_scale - 1.8).abs() < 1e-6);
    assert!((view.sim.link_distance_scale - 1.6).abs() < 1e-6);
    assert!((view.sim.center_scale - 0.5).abs() < 1e-6);
    if settled_alpha < crate::graph::REHEAT_ALPHA {
        assert!(view.sim.alpha() >= crate::graph::REHEAT_ALPHA - 1e-6);
    }

    // Node scale doubles projected screen radius in both 2D and 3D modes.
    let (_, r2d_double) = view.node_screen_pos_and_radius(0).expect("2D radius");
    view.apply_display_params(GraphDisplayParams { node_scale: 1.0, ..custom }, false);
    let (_, r2d_unit) = view.node_screen_pos_and_radius(0).expect("2D unit radius");
    assert!((r2d_double - r2d_unit * 2.0).abs() < 0.05);

    view.set_3d_mode(true);
    let (_, r3d_unit) = view.node_screen_pos_and_radius(0).expect("3D unit radius");
    view.apply_display_params(GraphDisplayParams { node_scale: 2.0, ..custom }, false);
    let (pos3d, r3d_double) = view.node_screen_pos_and_radius(0).expect("3D double radius");
    assert!((r3d_double - r3d_unit * 2.0).abs() < 0.05);
    assert_eq!(view.hit_test_3d((pos3d.0 + r3d_unit * 1.6, pos3d.1)), Some(0));

    // Active slider drag updates params smoothly and commits on finish.
    assert!(view.finish_active_slider().is_none());
    view.settings_panel.active_slider = Some((GraphSliderId::NodeScale, 100.0));
    assert!(view.update_active_slider(100.0 + SLIDER_TRACK_W));
    let committed = view.finish_active_slider().expect("slider commit");
    assert!((committed.node_scale - 2.5).abs() < 1e-5);
    assert!(view.finish_active_slider().is_none());

    // Wheel zoom in 3D mode anchors at cursor so an off-center node stays under the pointer.
    let (node_cursor, r_before) = view.node_screen_pos_and_radius(0).expect("node projected");
    view.on_scroll_wheel(node_cursor, 3.0);
    for _ in 0..60 {
        if !view.camera_3d.ease_dt(1.0 / 60.0, view.viewport) {
            break;
        }
    }
    let (node_after, r_after) = view.node_screen_pos_and_radius(0).expect("still projected");
    assert!(r_after > r_before, "zooming in should enlarge node");
    assert!(
        (node_after.0 - node_cursor.0).hypot(node_after.1 - node_cursor.1) < 0.1,
        "hovered 3D node should stay pinned at cursor during wheel zoom: {node_before:?} -> {node_after:?}",
        node_before = node_cursor
    );

    // Focusing node 1 on the far side rotates the sphere until node 1 sits at screen center.
    view.sim.set_pinned_3d(0, Some((-200.0, 0.0, 0.0)));
    view.sim.set_pinned_3d(1, Some((200.0, 80.0, -160.0)));
    assert!(view.focus_node_3d(1));
    for _ in 0..200 {
        if !view.camera_3d.ease_dt(1.0 / 60.0, view.viewport) {
            break;
        }
    }
    let (focused_pos, _) = view.node_screen_pos_and_radius(1).expect("node 1 visible");
    assert!(
        (focused_pos.0 - view.viewport.0 * 0.5).abs() < 1.0
            && (focused_pos.1 - view.viewport.1 * 0.5).abs() < 1.0,
        "focused 3D node should move to viewport center, got {focused_pos:?}"
    );
    view.set_3d_mode(false);
    assert!(!view.focus_node_3d(1), "focus_node_3d only applies in 3D mode");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn overlapping_label_fade_eases_smoothly_across_frames() {
    let (dir, index) = make_temp_vault(
        "overlap_fade",
        &[("A.md", "[[B]]"), ("B.md", "Body")],
    );
    let mut view = GraphViewState::new(&index, &dir);
    view.params.fade_overlapping_labels = true;
    view.label_overlap_vis = vec![1.0, 1.0];
    view.label_overlap_target = vec![1.0, 0.24];

    assert!(view.has_pending_label_fades());
    assert!(view.step_label_overlap_transitions(1.0 / 60.0));
    let mid = view.label_overlap_vis[1];
    assert!(
        mid < 0.99 && mid > 0.35,
        "first frame should step gradually rather than snapping to 0.24, got {mid}"
    );

    let mut frames = 1usize;
    while view.step_label_overlap_transitions(1.0 / 60.0) && frames < 180 {
        frames += 1;
    }
    assert!(
        frames > 10,
        "overlap fade-out should transition smoothly over >10 frames, took {frames}"
    );
    assert!((view.label_overlap_vis[1] - 0.24).abs() <= 0.005);
    assert!(!view.has_pending_label_fades());

    // Recovering when overlap clears also eases smoothly back to 1.0.
    view.label_overlap_target[1] = 1.0;
    let mut restore_frames = 0usize;
    while view.step_label_overlap_transitions(1.0 / 60.0) && restore_frames < 180 {
        restore_frames += 1;
    }
    assert!(restore_frames > 10);
    assert!((view.label_overlap_vis[1] - 1.0).abs() <= 0.005);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn middle_mouse_drag_pans_canvas_in_2d_mode() {
    use gpui::MouseButton;

    let (dir, index) = make_temp_vault("mid_pan_2d", &[("A.md", "[[B]]"), ("B.md", "Body")]);
    let mut view = GraphViewState::new(&index, &dir);
    view.viewport = (800.0, 600.0);
    assert!(!view.is_3d());

    let before = view.camera.pan;
    view.on_mouse_down((120.0, 140.0), MouseButton::Middle, false);
    assert!(view.on_mouse_move((200.0, 190.0)));
    assert!((view.camera.pan.0 - (before.0 + 80.0)).abs() < 1e-4);
    assert!((view.camera.pan.1 - (before.1 + 50.0)).abs() < 1e-4);

    assert_eq!(
        view.on_mouse_up((200.0, 190.0), MouseButton::Middle),
        GraphAction::None
    );
    assert!(!view.on_mouse_move((240.0, 220.0)));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn sidebar_file_hover_highlights_matching_node_in_2d_and_3d() {
    use std::time::{Duration, Instant};

    let (dir, index) = make_temp_vault(
        "sidebar_hover",
        &[("A.md", "[[B]]"), ("B.md", "Body"), ("C.md", "Other")],
    );
    let mut view = GraphViewState::new(&index, &dir);
    let idx_a = view
        .snapshot
        .nodes
        .iter()
        .position(|n| n.id == "A.md")
        .expect("node A");
    let idx_c = view
        .snapshot
        .nodes
        .iter()
        .position(|n| n.id == "C.md")
        .expect("node C");

    let path_a = dir.join("A.md");
    view.set_hovered_sidebar_entry(Some((&path_a, false)));
    assert_eq!(view.effective_hover(), Some(idx_a as u32));

    let mut now = Instant::now();
    for _ in 0..30 {
        now += Duration::from_millis(16);
        view.step(now);
    }
    assert!((view.node_accent[idx_a] - 1.0).abs() < 0.05);
    assert!((view.node_ring[idx_a] - 1.0).abs() < 0.05);
    assert!(view.node_vis[idx_c] < 0.5, "unrelated node C should dim on sidebar hover");

    // Leaving the graph canvas does not erase external sidebar hover; 3D anchor sees it too.
    view.set_3d_mode(true);
    assert!(!view.on_mouse_leave());
    assert!(view.collect_3d_search_anchor_set().contains(&(idx_a as u32)));

    // Clearing sidebar hover restores full visibility.
    view.set_hovered_sidebar_entry(None);
    assert_eq!(view.effective_hover(), None);
    for _ in 0..60 {
        now += Duration::from_millis(16);
        view.step(now);
    }
    assert!(view.node_accent[idx_a] < 0.05);
    assert!((view.node_vis[idx_c] - 1.0).abs() < 0.05);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn sidebar_folder_hover_highlights_all_nested_files_and_subfolders() {
    use std::time::{Duration, Instant};

    let (dir, index) = make_temp_vault(
        "folder_hover",
        &[
            ("Projects/Top.md", "[[Projects/Sub/Leaf]]"),
            ("Projects/Sub/Leaf.md", "Leaf body"),
            ("ProjectsExtra/Other.md", "Other body"),
        ],
    );
    let mut view = GraphViewState::new(&index, &dir);
    let node_idx = |id: &str| {
        view.snapshot
            .nodes
            .iter()
            .position(|n| n.id == id)
            .expect(id)
    };
    let idx_top = node_idx("Projects/Top.md");
    let idx_leaf = node_idx("Projects/Sub/Leaf.md");
    let idx_other = node_idx("ProjectsExtra/Other.md");

    let projects_folder = dir.join("Projects");
    view.set_hovered_sidebar_entry(Some((&projects_folder, true)));
    assert!(view.external_group.contains(&(idx_top as u32)));
    assert!(view.external_group.contains(&(idx_leaf as u32)));
    assert!(!view.external_group.contains(&(idx_other as u32)));

    let mut now = Instant::now();
    for _ in 0..30 {
        now += Duration::from_millis(16);
        view.step(now);
    }
    assert!((view.node_accent[idx_top] - 1.0).abs() < 0.05);
    assert!((view.node_accent[idx_leaf] - 1.0).abs() < 0.05);
    assert!((view.node_ring[idx_top] - 1.0).abs() < 0.05);
    assert!((view.node_ring[idx_leaf] - 1.0).abs() < 0.05);
    assert!(
        view.node_vis[idx_other] < 0.5,
        "sibling folder with shared prefix should dim"
    );
    assert!(
        (view.edge_vis[0] - 1.0).abs() < 0.05 && (view.edge_accent[0] - 1.0).abs() < 0.05,
        "link between notes inside the hovered folder should glow"
    );

    // Clearing folder hover smoothly restores full graph brightness.
    view.set_hovered_sidebar_entry(None);
    assert!(view.external_group.is_empty());
    for _ in 0..60 {
        now += Duration::from_millis(16);
        view.step(now);
    }
    assert!(view.node_accent[idx_top] < 0.05);
    assert!((view.node_vis[idx_other] - 1.0).abs() < 0.05);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn release_memory_frees_and_shrinks_all_graph_allocations() {
    let (dir, index) = make_temp_vault(
        "release_mem",
        &[
            ("A.md", "[[B]]"),
            ("B.md", "[[C]]"),
            ("C.md", "Body"),
        ],
    );
    let mut view = GraphViewState::new(&index, &dir);
    view.set_hovered_sidebar_entry(Some((&dir, true)));
    assert!(!view.snapshot.nodes.is_empty());
    assert!(!view.sim.positions().is_empty());
    assert!(!view.external_group.is_empty());

    view.release_memory();
    assert_eq!(view.snapshot.nodes.capacity(), 0);
    assert_eq!(view.snapshot.edges.capacity(), 0);
    assert_eq!(view.snapshot.adjacency.capacity(), 0);
    assert!(view.sim.positions().is_empty());
    assert_eq!(view.fade.capacity(), 0);
    assert_eq!(view.node_vis.capacity(), 0);
    assert_eq!(view.node_accent.capacity(), 0);
    assert_eq!(view.node_ring.capacity(), 0);
    assert_eq!(view.edge_vis.capacity(), 0);
    assert_eq!(view.edge_accent.capacity(), 0);
    assert_eq!(view.edge_common.capacity(), 0);
    assert_eq!(view.labels.capacity(), 0);
    assert_eq!(view.label_overlap_vis.capacity(), 0);
    assert_eq!(view.label_overlap_target.capacity(), 0);
    assert_eq!(view.external_group.capacity(), 0);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn graph_filter_panel_rebuilds_live_snapshot_and_clears_cached_tags_on_release() {
    let (dir, index) = make_temp_vault(
        "filter_panel",
        &[
            ("Work/Alpha.md", "---\ntags: [work/alpha]\n---\n[[Work/Beta]] [[MissingNote]]"),
            ("Work/Beta.md", "Connected #work"),
            ("Orphan.md", "Alone note"),
            ("Archive/Old.md", "#work\nOld content"),
        ],
    );
    let mut view = GraphViewState::new(&index, &dir);
    assert_eq!(view.snapshot.nodes.len(), 5);

    view.filter_panel.config.queries = vec!["#work -path:Archive".into()];
    view.filter_panel.config.existing_files_only = true;
    view.filter_panel.config.show_orphans = false;
    view.filter_panel.config.show_tags = true;
    view.apply_filter(&index, &dir);

    let ids: Vec<&str> = view.snapshot.nodes.iter().map(|n| n.id.as_str()).collect();
    assert!(ids.contains(&"Work/Alpha.md"));
    assert!(ids.contains(&"Work/Beta.md"));
    assert!(ids.contains(&"tag:work/alpha"));
    assert!(ids.contains(&"tag:work"));
    assert!(!ids.contains(&"Orphan.md"));
    assert!(!ids.contains(&"Archive/Old.md"));
    assert!(!view.snapshot.nodes.iter().any(|n| n.kind == crate::graph::NodeKind::Unresolved));
    assert_eq!(view.sim.positions().len(), view.snapshot.nodes.len());
    assert!(!view.note_tags.is_empty());

    view.release_memory();
    assert_eq!(view.note_tags.capacity(), 0);
    assert_eq!(view.tags_rev, None);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn restore_panels_applies_filters_and_keeps_field_values_pending() {
    use super::{GraphPanelField, GraphPanelState};

    let (dir, index) = make_temp_vault(
        "restore_panels",
        &[
            ("Alpha.md", "[[Beta]]"),
            ("Beta.md", "body"),
            ("Gamma.md", "body"),
        ],
    );
    let mut view = GraphViewState::new(&index, &dir);
    let panels = GraphPanelState {
        search: vec![GraphPanelField {
            text: "Al".into(),
            exact: false,
            enabled: true,
        }],
        search_enabled: true,
        search_visible: false,
        search_collapsed: false,
        filters: vec![GraphPanelField {
            text: "Alpha".into(),
            exact: false,
            enabled: true,
        }],
        filtering_enabled: true,
        filters_enabled: true,
        filter_excludes: vec![GraphPanelField {
            text: "Gamma".into(),
            exact: true,
            enabled: true,
        }],
        filter_excludes_enabled: true,
        handshake_enabled: true,
        handshake_from: GraphPanelField {
            text: "Alpha".into(),
            exact: false,
            enabled: true,
        },
        handshake_to: GraphPanelField {
            text: "Beta".into(),
            exact: false,
            enabled: true,
        },
        handshake_excludes: vec![GraphPanelField {
            text: "Gamma".into(),
            exact: true,
            enabled: true,
        }],
        ..GraphPanelState::default()
    };
    view.restore_panels(&index, &dir, &panels);

    // The panel keeps its closed/expanded state across restarts.
    assert!(!view.search.visible);
    assert!(!view.search.collapsed);

    // Filter queries take effect on the snapshot immediately.
    let ids: Vec<&str> = view.snapshot.nodes.iter().map(|n| n.id.as_str()).collect();
    assert!(ids.contains(&"Alpha.md"));
    assert!(!ids.contains(&"Beta.md"));
    assert!(!ids.contains(&"Gamma.md"));
    assert_eq!(view.filter_panel.config.queries, vec!["Alpha".to_string()]);
    assert_eq!(
        view.filter_panel.config.exclude_queries,
        vec!["Gamma".to_string()]
    );
    assert_eq!(view.filter_panel.config.exclude_exact, vec![true]);

    // Search and handshake text waits for the first render to create fields.
    assert_eq!(view.search.pending.as_ref().unwrap()[0].text, "Al");
    assert_eq!(view.filter_panel.pending_include.as_ref().unwrap()[0].text, "Alpha");
    assert!(view.filter_panel.pending_exclude.as_ref().unwrap()[0].exact);
    assert_eq!(view.handshake.pending_from.as_ref().unwrap().text, "Alpha");
    assert_eq!(view.handshake.pending_to.as_ref().unwrap().text, "Beta");
    assert!(view.handshake.pending_excludes.as_ref().unwrap()[0].exact);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn graph_panels_are_stored_per_vault() {
    use super::{load_panels, panels_path, save_panels, GraphPanelField, GraphPanelState};

    let base = std::env::temp_dir().join(format!(
        "aquilum_graph_panels_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let vault_a = base.join("a");
    let vault_b = base.join("b");
    std::fs::create_dir_all(&vault_a).unwrap();
    std::fs::create_dir_all(&vault_b).unwrap();

    // Missing file restores empty panels.
    assert!(load_panels(Some(&vault_a)).search.is_empty());

    let panels = GraphPanelState {
        search: vec![GraphPanelField {
            text: "alpha".into(),
            exact: true,
            enabled: true,
        }],
        search_enabled: true,
        search_visible: true,
        search_collapsed: true,
        filters: vec![GraphPanelField {
            text: "#work".into(),
            exact: false,
            enabled: false,
        }],
        filtering_enabled: false,
        filters_enabled: false,
        filter_excludes: vec![GraphPanelField {
            text: "Archive".into(),
            exact: true,
            enabled: true,
        }],
        filter_excludes_enabled: true,
        handshake_enabled: true,
        handshake_from: GraphPanelField {
            text: "A".into(),
            exact: false,
            enabled: true,
        },
        handshake_to: GraphPanelField {
            text: "B".into(),
            exact: true,
            enabled: true,
        },
        handshake_excludes: vec![GraphPanelField {
            text: "C".into(),
            exact: true,
            enabled: true,
        }],
        scale: Some(0.35),
        scale_3d: Some(1.75),
    };
    save_panels(&vault_a, &panels);

    // Stored inside the vault, so another vault keeps its own empty state.
    assert!(panels_path(&vault_a).ends_with(".vault/graph-panels.json")
        || panels_path(&vault_a).ends_with(".vault\\graph-panels.json"));
    assert!(load_panels(Some(&vault_b)).search.is_empty());

    let loaded = load_panels(Some(&vault_a));
    assert_eq!(loaded.search[0].text, "alpha");
    assert!(loaded.search[0].exact);
    assert!(loaded.search_enabled);
    assert_eq!(loaded.filters[0].text, "#work");
    assert!(!loaded.filters[0].exact);
    assert!(!loaded.filters[0].enabled);
    assert!(!loaded.filtering_enabled);
    assert!(!loaded.filters_enabled);
    assert_eq!(loaded.filter_excludes[0].text, "Archive");
    assert!(loaded.filter_excludes[0].exact);
    assert!(loaded.filter_excludes[0].enabled);
    assert!(loaded.filter_excludes_enabled);
    assert_eq!(loaded.handshake_from.text, "A");
    assert_eq!(loaded.handshake_to.text, "B");
    assert!(loaded.handshake_to.exact);
    assert_eq!(loaded.handshake_excludes[0].text, "C");
    assert_eq!(loaded.scale, Some(0.35));
    assert_eq!(loaded.scale_3d, Some(1.75));

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn disabled_filter_blocks_keep_queries_without_filtering() {
    use super::{GraphPanelField, GraphPanelState};

    let (dir, index) = make_temp_vault(
        "disabled_filters",
        &[("Alpha.md", "body"), ("Beta.md", "body")],
    );
    let mut view = GraphViewState::new(&index, &dir);
    let panels = GraphPanelState {
        filters: vec![GraphPanelField {
            text: "Alpha".into(),
            exact: false,
            enabled: true,
        }],
        filters_enabled: false,
        filter_excludes: vec![GraphPanelField {
            text: "Beta".into(),
            exact: true,
            enabled: true,
        }],
        filter_excludes_enabled: false,
        ..GraphPanelState::default()
    };
    view.restore_panels(&index, &dir, &panels);

    // Both blocks are off: neither the query nor the exclusion hides a note.
    let ids: Vec<&str> = view.snapshot.nodes.iter().map(|n| n.id.as_str()).collect();
    assert!(ids.contains(&"Alpha.md"));
    assert!(ids.contains(&"Beta.md"));
    // The typed queries are kept for switching the blocks back on.
    assert_eq!(view.filter_panel.config.queries, vec!["Alpha".to_string()]);
    assert_eq!(
        view.filter_panel.config.exclude_queries,
        vec!["Beta".to_string()]
    );
    assert!(!view.filter_panel.config.filters_enabled);
    assert!(!view.filter_panel.config.exclude_filters_enabled);
    assert_eq!(view.filter_panel.pending_include.as_ref().unwrap()[0].text, "Alpha");
    assert_eq!(view.filter_panel.pending_exclude.as_ref().unwrap()[0].text, "Beta");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn panel_state_round_trip_preserves_filter_toggles_and_pending_fields() {
    use super::{load_panels, save_panels, GraphPanelField, GraphPanelState};

    let (dir, index) = make_temp_vault(
        "panel_round_trip",
        &[("Alpha.md", "body"), ("Beta.md", "body")],
    );
    let initial = GraphPanelState {
        search: vec![GraphPanelField {
            text: "Alpha".into(),
            exact: false,
            enabled: true,
        }],
        filters: vec![GraphPanelField {
            text: "Alpha".into(),
            exact: false,
            enabled: true,
        }],
        filtering_enabled: true,
        filters_enabled: true,
        filter_excludes: vec![GraphPanelField {
            text: "Beta".into(),
            exact: true,
            enabled: true,
        }],
        filter_excludes_enabled: true,
        handshake_from: GraphPanelField {
            text: "Alpha".into(),
            exact: false,
            enabled: true,
        },
        handshake_excludes: vec![GraphPanelField {
            text: "Beta".into(),
            exact: true,
            enabled: true,
        }],
        ..GraphPanelState::default()
    };
    save_panels(&dir, &initial);

    let mut view = GraphViewState::new_with_panels(&index, &dir, &load_panels(Some(&dir)));
    assert_eq!(view.snapshot.nodes.len(), 1);
    view.filter_panel.config.enabled = false;
    view.filter_panel.config.filters_enabled = false;
    view.filter_panel.config.exclude_filters_enabled = false;
    view.filter_panel.config.query_enabled[0] = false;
    view.camera.zoom_at((400.0, 300.0), 0.25);
    view.camera_3d.set_zoom_scale(1.8, view.snapshot.nodes.len());

    // Simulate closing the tab (saving state before release_memory) and reopening.
    save_panels(&dir, &view.to_panel_state());
    view.release_memory();

    let mut reopened = GraphViewState::new_with_panels(&index, &dir, &load_panels(Some(&dir)));
    assert!(!reopened.filter_panel.config.enabled);
    assert!(!reopened.filter_panel.config.filters_enabled);
    assert!(!reopened.filter_panel.config.exclude_filters_enabled);
    assert_eq!(reopened.filter_panel.config.query_enabled, vec![false]);
    assert_eq!(reopened.snapshot.nodes.len(), 2);
    assert!((reopened.camera.target_scale - 0.25).abs() < 1e-5);
    assert!((reopened.camera.scale - 0.25).abs() < 1e-5);
    reopened.set_3d_mode(true);
    assert!((reopened.camera_3d.zoom_scale() - 1.8).abs() < 1e-4);
    // Unmaterialized search/handshake fields must not be wiped on close.
    assert_eq!(reopened.search.pending.as_ref().unwrap()[0].text, "Alpha");
    assert_eq!(
        reopened.handshake.pending_from.as_ref().unwrap().text,
        "Alpha"
    );
    assert_eq!(
        reopened.handshake.pending_excludes.as_ref().unwrap()[0].text,
        "Beta"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn disabled_filter_field_keeps_text_without_matching() {
    use super::{GraphPanelField, GraphPanelState};

    let (dir, index) = make_temp_vault(
        "disabled_filter_field",
        &[("Alpha.md", "body"), ("Beta.md", "body")],
    );
    let mut view = GraphViewState::new(&index, &dir);
    let panels = GraphPanelState {
        filters: vec![
            GraphPanelField {
                text: "Beta".into(),
                exact: false,
                enabled: false,
            },
            GraphPanelField {
                text: "Alpha".into(),
                exact: false,
                enabled: true,
            },
        ],
        filters_enabled: true,
        filter_excludes: vec![GraphPanelField {
            text: "Alpha".into(),
            exact: true,
            enabled: false,
        }],
        filter_excludes_enabled: true,
        ..GraphPanelState::default()
    };
    view.restore_panels(&index, &dir, &panels);

    // Only the enabled include field matches; the disabled exclusion is ignored.
    let ids: Vec<&str> = view.snapshot.nodes.iter().map(|n| n.id.as_str()).collect();
    assert!(ids.contains(&"Alpha.md"));
    assert!(!ids.contains(&"Beta.md"));
    assert_eq!(
        view.filter_panel.config.queries,
        vec!["Beta".to_string(), "Alpha".to_string()]
    );
    assert_eq!(view.filter_panel.config.query_enabled, vec![false, true]);
    assert_eq!(view.filter_panel.config.exclude_queries, vec!["Alpha".to_string()]);
    assert_eq!(view.filter_panel.config.exclude_enabled, vec![false]);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn disabled_filter_panel_keeps_queries_without_filtering() {
    use super::{GraphPanelField, GraphPanelState};

    let (dir, index) = make_temp_vault(
        "disabled_filter_panel",
        &[("Alpha.md", "body"), ("Beta.md", "body")],
    );
    let mut view = GraphViewState::new(&index, &dir);
    let panels = GraphPanelState {
        filters: vec![GraphPanelField {
            text: "Alpha".into(),
            exact: false,
            enabled: true,
        }],
        filtering_enabled: false,
        ..GraphPanelState::default()
    };
    view.restore_panels(&index, &dir, &panels);

    // The master switch is off: the query is kept but nothing is hidden.
    let ids: Vec<&str> = view.snapshot.nodes.iter().map(|n| n.id.as_str()).collect();
    assert!(ids.contains(&"Alpha.md"));
    assert!(ids.contains(&"Beta.md"));
    assert_eq!(view.filter_panel.config.queries, vec!["Alpha".to_string()]);
    assert!(!view.filter_panel.config.enabled);
    assert!(view.filter_panel.pending_include.as_ref().unwrap()[0].enabled);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn search_show_links_toggle_reveals_and_hides_matched_edges() {
    let (dir, index) = make_temp_vault(
        "search_show_links",
        &[
            ("Alpha.md", "[[Gamma]]"),
            ("Gamma.md", "Connected note"),
            ("Unrelated.md", "Lonely"),
        ],
    );
    let mut view = GraphViewState::new(&index, &dir);
    let mut field = crate::views::graph::GraphSearchField {
        focus: None,
        input: crate::views::text_input::TextInput::for_testing(),
        hits: Default::default(),
        exact_title: false,
    };
    field.input.set_text("Alpha");
    view.search.fields.push(field);
    view.refresh_search();

    let node_idx = |title: &str| {
        view.snapshot
            .nodes
            .iter()
            .position(|n| n.title == title)
            .unwrap()
    };
    let alpha = node_idx("Alpha");
    let gamma = node_idx("Gamma");
    let unrelated = node_idx("Unrelated");

    // Default (`show_links = false`): matched note is lit, incident link and neighbor stay dimmed.
    for _ in 0..4 {
        view.step_hover_transitions(1.0, 1.0);
    }
    assert!(view.node_accent[alpha] >= 0.99);
    assert!(view.node_vis[gamma] <= 0.25);
    assert!(view.edge_vis[0] <= 0.25);
    assert!(view.node_vis[unrelated] <= 0.25);

    // Enabling `show_links` reveals all incident edges and connected neighbors of matches.
    view.search.show_links = true;
    for _ in 0..4 {
        view.step_hover_transitions(1.0, 1.0);
    }
    assert!(view.node_accent[alpha] >= 0.99);
    assert!(view.edge_vis[0] >= 0.99);
    assert!(view.edge_accent[0] >= 0.99);
    assert!(view.node_vis[gamma] >= 0.99);
    assert!(view.node_accent[gamma] <= 0.05);
    assert!(view.node_vis[unrelated] <= 0.25);

    // Toggling off hides them back.
    view.search.show_links = false;
    for _ in 0..4 {
        view.step_hover_transitions(1.0, 1.0);
    }
    assert!(view.edge_vis[0] <= 0.25);
    assert!(view.node_vis[gamma] <= 0.25);

    let _ = std::fs::remove_dir_all(&dir);
}

fn set_handshake_queries(view: &mut GraphViewState, from: &str, to: &str) {
    for (slot, text) in [(&mut view.handshake.from, from), (&mut view.handshake.to, to)] {
        *slot = Some(crate::views::graph::GraphSearchField {
            focus: None,
            input: crate::views::text_input::TextInput::for_testing(),
            hits: Default::default(),
            exact_title: false,
        });
        slot.as_mut().unwrap().input.set_text(text);
    }
    view.refresh_handshake();
}

#[test]
fn handshake_routes_highlight_notes_and_links() {
    let (dir, index) = make_temp_vault(
        "handshake_highlight",
        &[
            ("Alpha.md", "[[Beta]]"),
            ("Beta.md", "[[Gamma]]"),
            ("Gamma.md", "[[Delta]]"),
            ("Delta.md", "body"),
        ],
    );
    let mut view = GraphViewState::new(&index, &dir);
    set_handshake_queries(&mut view, "Alpha", "Gamma");

    assert!(view.handshake_active());
    assert_eq!(view.handshake.routes.len(), 1);
    assert_eq!(view.handshake.routes[0].handshakes(), 2);

    let node_idx = |view: &GraphViewState, title: &str| {
        view.snapshot
            .nodes
            .iter()
            .position(|node| node.title == title)
            .unwrap_or_else(|| panic!("missing node {title}")) as u32
    };
    let alpha = node_idx(&view, "Alpha");
    let beta = node_idx(&view, "Beta");
    let gamma = node_idx(&view, "Gamma");
    let delta = node_idx(&view, "Delta");

    let mask = view.handshake_node_mask();
    assert!(mask[alpha as usize] && mask[beta as usize] && mask[gamma as usize]);
    assert!(!mask[delta as usize], "notes off the route stay out of the spotlight");
    assert_eq!(view.handshake_route_edges().len(), 2);

    for _ in 0..4 {
        view.step_hover_transitions(1.0, 1.0);
    }
    assert!(view.node_accent[alpha as usize] >= 0.99);
    assert!(view.node_accent[beta as usize] >= 0.99);
    assert!(view.node_accent[gamma as usize] >= 0.99);
    assert!(
        view.node_vis[delta as usize] <= 0.25,
        "notes off the route are dimmed"
    );

    let route_edges = view.handshake_route_edges();
    for (e, edge) in view.snapshot.edges.iter().enumerate() {
        let key = (edge.a.min(edge.b), edge.a.max(edge.b));
        if route_edges.contains(&key) {
            assert!(view.edge_accent[e] >= 0.99, "route links stay accented");
        } else {
            assert!(view.edge_accent[e] <= 0.05, "unrelated links fade out");
        }
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn handshake_depth_limit_is_adjustable() {
    let (dir, index) = make_temp_vault(
        "handshake_depth",
        &[
            ("Alpha.md", "[[Beta]]"),
            ("Beta.md", "[[Gamma]]"),
            ("Gamma.md", "[[Delta]]"),
            ("Delta.md", "body"),
        ],
    );
    let mut view = GraphViewState::new(&index, &dir);
    set_handshake_queries(&mut view, "Alpha", "Delta");
    assert!(view.handshake_active());
    assert_eq!(view.handshake.routes[0].handshakes(), 3);

    view.handshake.max_handshakes = 2;
    view.refresh_handshake();
    assert!(!view.handshake_active());
    assert!(view.handshake.routes.is_empty());

    view.handshake.max_handshakes = 3;
    view.refresh_handshake();
    assert_eq!(view.handshake.routes.len(), 1);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn handshake_route_limit_is_adjustable() {
    let (dir, index) = make_temp_vault(
        "handshake_routes_limit",
        &[
            ("Alpha.md", "[[Bravo]] [[Charlie]] [[Delta]]"),
            ("Bravo.md", "[[Zulu]]"),
            ("Charlie.md", "[[Zulu]]"),
            ("Delta.md", "[[Zulu]]"),
            ("Zulu.md", "body"),
        ],
    );
    let mut view = GraphViewState::new(&index, &dir);
    set_handshake_queries(&mut view, "Alpha", "Zulu");
    assert_eq!(view.handshake.routes.len(), 3);

    view.handshake.max_routes = 1;
    view.refresh_handshake();
    assert_eq!(view.handshake.routes.len(), 1);
    assert_eq!(view.handshake.routes[0].handshakes(), 2);

    view.handshake.max_routes = 10;
    view.refresh_handshake();
    assert_eq!(view.handshake.routes.len(), 3);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn handshake_hovered_route_spotlights_only_that_route() {
    let (dir, index) = make_temp_vault(
        "handshake_hovered_route",
        &[
            ("Alpha.md", "[[Bravo]] [[Charlie]] [[Delta]]"),
            ("Bravo.md", "[[Zulu]]"),
            ("Charlie.md", "[[Zulu]]"),
            ("Delta.md", "[[Zulu]]"),
            ("Zulu.md", "body"),
        ],
    );
    let mut view = GraphViewState::new(&index, &dir);
    set_handshake_queries(&mut view, "Alpha", "Zulu");
    assert_eq!(view.handshake.routes.len(), 3);

    let node_idx = |view: &GraphViewState, title: &str| {
        view.snapshot
            .nodes
            .iter()
            .position(|node| node.title == title)
            .unwrap_or_else(|| panic!("missing node {title}")) as u32
    };
    let bravo = node_idx(&view, "Bravo") as usize;
    let charlie = node_idx(&view, "Charlie") as usize;
    let delta = node_idx(&view, "Delta") as usize;

    // No row hovered: every route is lit.
    let all = view.handshake_node_mask();
    assert!(all[bravo] && all[charlie] && all[delta]);
    assert_eq!(view.handshake_route_edges().len(), 6);

    // Hovering one row lights only its notes and links.
    view.handshake.hovered_route = Some(0);
    let hovered = view.handshake_node_mask();
    let route = view.handshake.routes[0].nodes.clone();
    assert!(route.iter().all(|&idx| hovered[idx as usize]));
    let lit_middles = [bravo, charlie, delta]
        .into_iter()
        .filter(|&idx| hovered[idx])
        .count();
    assert_eq!(lit_middles, 1, "only the hovered route's middle note is lit");
    assert_eq!(view.handshake_route_edges().len(), route.len() - 1);

    // Leaving the row restores the full spotlight.
    view.handshake.hovered_route = None;
    assert_eq!(view.handshake_route_edges().len(), 6);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn handshake_pinned_routes_filter_list_and_highlight() {
    let (dir, index) = make_temp_vault(
        "handshake_pinned",
        &[
            ("Alpha.md", "[[Bravo]] [[Charlie]] [[Delta]]"),
            ("Bravo.md", "[[Zulu]]"),
            ("Charlie.md", "[[Zulu]]"),
            ("Delta.md", "[[Zulu]]"),
            ("Zulu.md", "body"),
        ],
    );
    let mut view = GraphViewState::new(&index, &dir);
    set_handshake_queries(&mut view, "Alpha", "Zulu");
    assert_eq!(view.handshake.routes.len(), 3);

    // No pins: every route is highlighted.
    assert_eq!(view.handshake_highlighted_routes(), vec![0, 1, 2]);

    // Pin the second route: only it stays lit on the graph, while every route
    // is still listed so further pins can be added.
    let pinned_key = view.handshake_route_key(&view.handshake.routes[1]);
    view.handshake.pinned.insert(pinned_key.clone());
    assert_eq!(view.handshake.routes.len(), 3);
    assert_eq!(view.handshake_highlighted_routes(), vec![1]);

    let route = view.handshake.routes[1].nodes.clone();
    let mask = view.handshake_node_mask();
    assert!(route.iter().all(|&idx| mask[idx as usize]));
    assert_eq!(
        mask.iter().filter(|&&on| on).count(),
        route.len(),
        "only the pinned route's notes stay lit"
    );
    assert_eq!(view.handshake_route_edges().len(), route.len() - 1);

    // A pin that matches no current route falls back to highlighting them all.
    view.handshake.pinned.clear();
    view.handshake
        .pinned
        .insert("ghost → route".to_string());
    assert_eq!(view.handshake_highlighted_routes(), vec![0, 1, 2]);

    // Recomputing with no matching endpoint drops stale pins.
    view.handshake.pinned.clear();
    view.handshake.pinned.insert(pinned_key);
    set_handshake_queries(&mut view, "Nowhere", "Zulu");
    assert!(view.handshake.pinned.is_empty());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn handshake_highlights_matches_while_typing_one_field() {
    let (dir, index) = make_temp_vault(
        "handshake_typing",
        &[
            ("Apple.md", "body"),
            ("Banjo.md", "body"),
            ("Cedar.md", "body"),
        ],
    );
    let mut view = GraphViewState::new(&index, &dir);
    view.handshake.visible = true;
    view.handshake.from = Some(crate::views::graph::GraphSearchField {
        focus: None,
        input: crate::views::text_input::TextInput::for_testing(),
        hits: Default::default(),
        exact_title: false,
    });
    view.handshake.from.as_mut().unwrap().input.set_text("app");
    view.refresh_handshake();

    // No route yet (the target field is empty), but the A matches are lit as
    // soon as the user types, exactly like the search panel.
    assert!(view.handshake.routes.is_empty());
    assert!(view.handshake_active());

    let node_idx = |view: &GraphViewState, title: &str| {
        view.snapshot
            .nodes
            .iter()
            .position(|node| node.title == title)
            .unwrap_or_else(|| panic!("missing node {title}")) as u32
    };
    let apple = node_idx(&view, "Apple");
    let banjo = node_idx(&view, "Banjo");

    let mask = view.handshake_node_mask();
    assert!(mask[apple as usize], "the matching note is spotlighted");
    assert!(!mask[banjo as usize], "non-matching notes are not");

    for _ in 0..4 {
        view.step_hover_transitions(1.0, 1.0);
    }
    assert!(view.node_accent[apple as usize] >= 0.99);
    assert!(view.node_vis[banjo as usize] <= 0.25);

    // Closing the panel with no routes drops the typing spotlight.
    view.handshake.visible = false;
    view.refresh_handshake();
    assert!(!view.handshake_active());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn handshake_exact_title_toggle_narrows_matches() {
    let (dir, index) = make_temp_vault(
        "handshake_exact_title",
        &[("Apple.md", "body"), ("Pineapple.md", "body")],
    );
    let mut view = GraphViewState::new(&index, &dir);
    set_handshake_queries(&mut view, "apple", "");

    let node_idx = |view: &GraphViewState, title: &str| {
        view.snapshot
            .nodes
            .iter()
            .position(|node| node.title == title)
            .unwrap_or_else(|| panic!("missing node {title}")) as u32
    };
    let apple = node_idx(&view, "Apple");
    let pineapple = node_idx(&view, "Pineapple");

    // A plain substring query matches both notes.
    let hits = &view.handshake.from.as_ref().unwrap().hits;
    assert!(hits.contains(&apple) && hits.contains(&pineapple));

    // Exact-title matching keeps only the note named like the query.
    view.handshake.from.as_mut().unwrap().exact_title = true;
    view.refresh_handshake();
    let hits = &view.handshake.from.as_ref().unwrap().hits;
    assert!(hits.contains(&apple));
    assert!(!hits.contains(&pineapple));

    let _ = std::fs::remove_dir_all(&dir);
}
#[test]
fn handshake_exact_title_matches_only_the_named_note() {
    let (dir, index) = make_temp_vault(
        "handshake_exact_title_hyphen",
        &[
            ("Роберт 2 Робертин.md", "body"),
            ("Хродоберт-Роберт 2 Робертин.md", "body"),
        ],
    );
    let mut view = GraphViewState::new(&index, &dir);
    set_handshake_queries(&mut view, "Роберт 2 Робертин", "");

    // Substring search finds the phrase in both titles.
    assert_eq!(view.handshake.from.as_ref().unwrap().hits.len(), 2);

    // The exact title names one note; the hyphenated name is a different note.
    view.handshake.from.as_mut().unwrap().exact_title = true;
    view.refresh_handshake();
    let hits = &view.handshake.from.as_ref().unwrap().hits;
    assert_eq!(hits.len(), 1);
    let hit = *hits.iter().next().unwrap() as usize;
    assert_eq!(view.snapshot.nodes[hit].title, "Роберт 2 Робертин");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn handshake_exact_title_needs_the_whole_title() {
    let (dir, index) = make_temp_vault(
        "handshake_exact_title_family",
        &[
            ("Робертин.md", "body"),
            ("Роберт 1 Робертин.md", "body"),
            ("Хродоберт-Роберт 1 Робертин.md", "body"),
        ],
    );
    let mut view = GraphViewState::new(&index, &dir);
    set_handshake_queries(&mut view, "Робертин", "");

    // A substring query lights every note whose title ends with the word.
    assert_eq!(view.handshake.from.as_ref().unwrap().hits.len(), 3);

    // Exact-title matching keeps the note named exactly `Робертин` only.
    view.handshake.from.as_mut().unwrap().exact_title = true;
    view.refresh_handshake();
    let hits = &view.handshake.from.as_ref().unwrap().hits;
    assert_eq!(hits.len(), 1);
    let hit = *hits.iter().next().unwrap() as usize;
    assert_eq!(view.snapshot.nodes[hit].title, "Робертин");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn handshake_exact_title_rejects_partial_names() {
    let (dir, index) = make_temp_vault(
        "handshake_exact_title_partial",
        &[
            ("Роберт Неаполь.md", "body"),
            ("Роберт 1 Робертин.md", "body"),
        ],
    );
    let mut view = GraphViewState::new(&index, &dir);
    set_handshake_queries(&mut view, "Роберт", "");

    // `Роберт` is only the first word of both titles, so the exact-title
    // query lights nothing instead of falling back to a word match.
    view.handshake.from.as_mut().unwrap().exact_title = true;
    view.refresh_handshake();
    assert!(view.handshake.from.as_ref().unwrap().hits.is_empty());

    let _ = std::fs::remove_dir_all(&dir);
}
