//! Unit tests for graph snapshot, quadtree, physics simulation, camera, and property linking.

use std::collections::HashSet;
use std::path::Path;

use crate::search::wiki::{GraphData, GraphLinkRow, LinkKind, VaultTargets};

use super::camera::GraphCamera;
use super::camera3d::OrbitCamera3D;
use super::handshake::HandshakeRoute;
use super::links::{
    add_link_to_markdown_text, default_link_property_key, remove_links_from_markdown_text,
};
use super::model::{GraphSnapshot, NodeKind};
use super::quad::Quadtree;
use super::sim::{GraphDimension, GraphSim};
use super::{ALPHA_MIN, LINK_DISTANCE, ZOOM_MAX, ZOOM_MIN};

fn make_link(page: &str, target_path: &str, target_key: &str, target_raw: &str) -> GraphLinkRow {
    GraphLinkRow {
        page: page.to_string(),
        target_path: target_path.to_string(),
        target_key: target_key.to_string(),
        target_raw: target_raw.to_string(),
        kind: LinkKind::Wiki,
    }
}

#[test]
fn snapshot_merges_duplicate_links() {
    let data = GraphData {
        documents: vec!["A.md".into(), "B.md".into()],
        links: vec![
            make_link("A.md", "B.md", "b", "B"),
            make_link("A.md", "B.md", "b", "B#heading"),
            make_link("B.md", "A.md", "a", "A"),
        ],
    };
    let snap = GraphSnapshot::build(Path::new("/vault"), data);
    assert_eq!(snap.nodes.len(), 2);
    assert_eq!(snap.edges.len(), 1);
    assert_eq!(snap.nodes[0].degree, 1);
    assert_eq!(snap.nodes[1].degree, 1);
}

#[test]
fn snapshot_keeps_unresolved_targets() {
    let data = GraphData {
        documents: vec!["A.md".into()],
        links: vec![make_link("A.md", "", "missing", "Missing")],
    };
    let snap = GraphSnapshot::build(Path::new("/vault"), data);
    assert_eq!(snap.nodes.len(), 2);
    let unresolved = snap
        .nodes
        .iter()
        .find(|n| n.kind == NodeKind::Unresolved)
        .expect("unresolved node");
    assert_eq!(unresolved.id, "unresolved:missing");
    assert_eq!(unresolved.title, "Missing");
    assert!(unresolved.path.is_none());
    assert_eq!(snap.edges.len(), 1);
}

#[test]
fn snapshot_skips_attachments() {
    let data = GraphData {
        documents: vec!["A.md".into()],
        links: vec![make_link("A.md", "img.png", "img.png", "img.png")],
    };
    let snap = GraphSnapshot::build(Path::new("/vault"), data);
    assert_eq!(snap.nodes.len(), 1);
    assert_eq!(snap.edges.len(), 0);
}

#[test]
fn snapshot_skips_self_links() {
    let data = GraphData {
        documents: vec!["A.md".into()],
        links: vec![make_link("A.md", "A.md", "a", "A")],
    };
    let snap = GraphSnapshot::build(Path::new("/vault"), data);
    assert_eq!(snap.nodes.len(), 1);
    assert_eq!(snap.edges.len(), 0);
    assert_eq!(snap.nodes[0].degree, 0);
}

#[test]
fn snapshot_is_deterministic() {
    let data = GraphData {
        documents: vec!["C.md".into(), "A.md".into(), "B.md".into()],
        links: vec![
            make_link("C.md", "A.md", "a", "A"),
            make_link("B.md", "", "ghost", "Ghost"),
        ],
    };
    let s1 = GraphSnapshot::build(Path::new("/vault"), data.clone());
    let s2 = GraphSnapshot::build(Path::new("/vault"), data);
    assert_eq!(s1.nodes, s2.nodes);
    assert_eq!(s1.edges, s2.edges);
}

#[test]
fn snapshot_degrees_match_edges() {
    let data = GraphData {
        documents: vec!["A.md".into(), "B.md".into(), "C.md".into(), "D.md".into()],
        links: vec![
            make_link("A.md", "B.md", "b", "B"),
            make_link("A.md", "C.md", "c", "C"),
            make_link("B.md", "C.md", "c", "C"),
        ],
    };
    let snap = GraphSnapshot::build(Path::new("/vault"), data);
    let mut counts = vec![0_u32; snap.nodes.len()];
    for edge in &snap.edges {
        counts[edge.a as usize] += 1;
        counts[edge.b as usize] += 1;
    }
    for (i, node) in snap.nodes.iter().enumerate() {
        assert_eq!(node.degree, counts[i]);
    }
}

#[test]
fn quadtree_pushes_crowded_nodes_apart_and_clamps_distance_min() {
    let coords = vec![(0.0, 0.0), (1.0, 0.0), (0.0, 0.0)];
    let tree = Quadtree::build(&coords);
    let mut stack = Vec::new();
    let (vx0, vy0) = tree.apply_charge(0, coords[0], 1.0, &mut stack);
    let (vx1, vy1) = tree.apply_charge(1, coords[1], 1.0, &mut stack);
    assert!(vx0.is_finite() && vy0.is_finite());
    assert!(vx1.is_finite() && vy1.is_finite());
    // Node 1 is to the right of node 0/2, so repulsion pushes it further right (+x).
    assert!(vx1 > 0.0, "expected positive x repulsion for node 1, got {vx1}");
    // Distance min clamp keeps forces bounded even at identical coordinates.
    assert!(vx0.abs() < 10.0 && vy0.abs() < 10.0);
}

#[test]
fn linked_nodes_converge_near_link_distance_and_settle() {
    let data = GraphData {
        documents: vec!["A.md".into(), "B.md".into()],
        links: vec![make_link("A.md", "B.md", "b", "B")],
    };
    let snap = GraphSnapshot::build(Path::new("/vault"), data);
    let mut sim = GraphSim::from_snapshot(&snap);
    for _ in 0..400 {
        sim.tick();
    }
    assert!(!sim.is_active());
    assert!(sim.alpha() <= ALPHA_MIN);

    let pos = sim.positions();
    let dist_ab = (pos[0].x - pos[1].x).hypot(pos[0].y - pos[1].y);
    assert!(
        (dist_ab - LINK_DISTANCE).abs() < 40.0,
        "linked distance {dist_ab} should settle near {LINK_DISTANCE}"
    );
    assert!(pos.iter().all(|n| n.x.is_finite() && n.y.is_finite()));
}

#[test]
fn linked_nodes_stay_closer_than_unlinked_cloud() {
    let mut documents: Vec<String> = (0..16).map(|i| format!("N{i:02}.md")).collect();
    documents.sort();
    let links = vec![make_link("N00.md", "N01.md", "n01", "N01")];
    let snap = GraphSnapshot::build(Path::new("/vault"), GraphData { documents, links });
    let mut sim = GraphSim::from_snapshot(&snap);
    for _ in 0..350 {
        sim.tick();
    }
    let pos = sim.positions();
    let dist_linked = (pos[0].x - pos[1].x).hypot(pos[0].y - pos[1].y);
    let avg_unlinked: f32 = (2..16)
        .map(|i| (pos[0].x - pos[i].x).hypot(pos[0].y - pos[i].y))
        .sum::<f32>()
        / 14.0;
    assert!(
        dist_linked < avg_unlinked,
        "linked pair ({dist_linked}) should be closer than average unlinked ({avg_unlinked})"
    );
}

#[test]
fn drag_pin_holds_position_and_tick_is_deterministic() {
    let data = GraphData {
        documents: vec!["A.md".into(), "B.md".into()],
        links: vec![make_link("A.md", "B.md", "b", "B")],
    };
    let snap = GraphSnapshot::build(Path::new("/vault"), data);
    let mut sim1 = GraphSim::from_snapshot(&snap);
    let mut sim2 = GraphSim::from_snapshot(&snap);

    sim1.set_pinned(0, Some((150.0, -40.0)));
    sim2.set_pinned(0, Some((150.0, -40.0)));
    for _ in 0..60 {
        sim1.tick();
        sim2.tick();
    }

    assert_eq!(sim1.positions()[0].x, 150.0);
    assert_eq!(sim1.positions()[0].y, -40.0);
    assert_eq!(sim1.positions()[1].x, sim2.positions()[1].x);
    assert_eq!(sim1.positions()[1].y, sim2.positions()[1].y);
}

#[test]
fn new_node_spawns_near_neighbor_and_preserves_existing_positions() {
    let d1 = GraphData {
        documents: vec!["A.md".into(), "B.md".into()],
        links: vec![make_link("A.md", "B.md", "b", "B")],
    };
    let snap1 = GraphSnapshot::build(Path::new("/vault"), d1);
    let mut sim = GraphSim::from_snapshot(&snap1);
    for _ in 0..100 {
        sim.tick();
    }
    let old_a = (sim.positions()[0].x, sim.positions()[0].y);

    let d2 = GraphData {
        documents: vec!["A.md".into(), "B.md".into(), "C.md".into()],
        links: vec![
            make_link("A.md", "B.md", "b", "B"),
            make_link("A.md", "C.md", "c", "C"),
        ],
    };
    let snap2 = GraphSnapshot::build(Path::new("/vault"), d2);
    sim.replace(&snap1, &snap2);
    assert_eq!(sim.positions()[0].x, old_a.0);
    assert_eq!(sim.positions()[0].y, old_a.1);
    let c_pos = (sim.positions()[2].x, sim.positions()[2].y);
    assert!((c_pos.0 - old_a.0).abs() <= 35.0);
    assert!((c_pos.1 - old_a.1).abs() <= 35.0);
}

#[test]
fn camera_zoom_keeps_cursor_point_and_clamps() {
    let mut cam = GraphCamera::default();
    cam.reset((800.0, 600.0));
    let cursor = (250.0, 180.0);
    let before = cam.screen_to_graph(cursor);
    cam.zoom_at(cursor, 2.0);
    // Every intermediate easing step keeps the anchored graph point stationary under cursor
    // and progresses across multiple frames for smooth zooming.
    let mut frames = 0usize;
    for _ in 0..80 {
        frames += 1;
        let cont = cam.ease_dt(1.0 / 60.0);
        let mid = cam.screen_to_graph(cursor);
        assert!((before.0 - mid.0).abs() < 1e-3);
        assert!((before.1 - mid.1).abs() < 1e-3);
        if !cont {
            break;
        }
    }
    assert!(frames > 5, "zoom should ease smoothly across multiple frames, took {frames}");
    assert!((cam.scale - 2.0).abs() < 1e-4);
    let after = cam.screen_to_graph(cursor);
    assert!((before.0 - after.0).abs() < 1e-3);
    assert!((before.1 - after.1).abs() < 1e-3);

    let mut preset = GraphCamera::with_scale(0.22);
    preset.ensure_initialized((800.0, 600.0));
    assert!((preset.scale - 0.22).abs() < 1e-6);
    assert!((preset.target_scale - 0.22).abs() < 1e-6);
    assert_eq!(preset.pan, (400.0, 300.0));
    assert!((GraphCamera::with_scale(f32::NAN).scale - 1.0).abs() < 1e-6);

    cam.zoom_at(cursor, 1000.0);
    assert_eq!(cam.target_scale, ZOOM_MAX);
    cam.zoom_at(cursor, 0.0001);
    assert_eq!(cam.target_scale, ZOOM_MIN);

    cam.reset((800.0, 600.0));
    cam.zoom_by_notches(cursor, 1.0);
    assert!((cam.target_scale - 1.12).abs() < 1e-4);
}

#[test]
fn node_size_grows_distinctly_from_zero_links() {
    use super::sim::node_size_for_degree;
    let s0 = node_size_for_degree(0);
    let s1 = node_size_for_degree(1);
    let s2 = node_size_for_degree(2);
    let s4 = node_size_for_degree(4);
    let s9 = node_size_for_degree(9);
    let s100 = node_size_for_degree(100);
    assert!(s0 < s1 && s1 < s2 && s2 < s4 && s4 < s9 && s9 < s100);
    assert!(s4 >= s0 * 2.0, "4 links ({s4}) should be clearly larger than 0 links ({s0})");
    assert_eq!(s100, 36.0);
}

#[test]
fn property_linking_creates_appends_and_deduplicates_frontmatter() {
    let targets = VaultTargets::from_rel_paths(vec!["A.md".into(), "folder/B.md".into()]);

    // 1. Note without frontmatter gets a new property block.
    let raw = "# Heading\n\nBody text.\n";
    let updated = add_link_to_markdown_text(
        raw,
        default_link_property_key("ru"),
        "A.md",
        "folder/B.md",
        Some(&targets),
    )
    .expect("should add frontmatter");
    assert!(updated.starts_with("---\nСсылки:\n  - \"[[folder/B]]\"\n---\n\n# Heading"));

    // 2. Adding the same link again (even via another syntax) is deduplicated.
    assert!(add_link_to_markdown_text(
        &updated,
        default_link_property_key("ru"),
        "A.md",
        "folder/B.md",
        Some(&targets),
    )
    .is_none());

    // 3. Existing frontmatter with `links` property appends cleanly while keeping other keys.
    let existing = "---\ntags:\n  - work\nlinks:\n  - \"[[Other]]\"\n---\n\nBody\n";
    let targets2 = VaultTargets::from_rel_paths(vec![
        "A.md".into(),
        "Other.md".into(),
        "folder/B.md".into(),
    ]);
    let appended = add_link_to_markdown_text(
        existing,
        default_link_property_key("en"),
        "A.md",
        "folder/B.md",
        Some(&targets2),
    )
    .expect("should append");
    assert!(appended.contains("tags:\n  - work\n"));
    assert!(appended.contains("  - \"[[Other]]\"\n  - \"[[folder/B]]\"\n"));
}

#[test]
fn link_removal_drops_property_items_and_inline_links() {
    let targets = VaultTargets::from_rel_paths(vec![
        "A.md".into(),
        "B.md".into(),
        "C.md".into(),
    ]);
    let text = "---\nСсылки:\n  - \"[[B]]\"\n  - \"[[C]]\"\n---\nSee [[B]] and [C](C.md).\n";

    // Only links to B.md go away; the property list item disappears whole.
    let updated = remove_links_from_markdown_text(text, "A.md", Some("B.md"), &targets)
        .expect("links removed");
    assert_eq!(
        updated,
        "---\nСсылки:\n  - \"[[C]]\"\n---\nSee  and [C](C.md).\n"
    );

    // Nothing points to Missing.md, so there is nothing to rewrite.
    assert!(remove_links_from_markdown_text(text, "A.md", Some("Missing.md"), &targets).is_none());
}

#[test]
fn link_removal_without_target_drops_all_note_links_only() {
    let targets = VaultTargets::from_rel_paths(vec![
        "A.md".into(),
        "B.md".into(),
        "notes/C.md".into(),
    ]);
    let text = "[[B]] ![[img.png]] `[[Code]]` [C](notes/C.md)\n";
    let updated = remove_links_from_markdown_text(text, "A.md", None, &targets)
        .expect("links removed");
    assert_eq!(updated, " ![[img.png]] `[[Code]]` \n");
}

#[test]
fn snapshot_records_link_direction_on_edges() {
    let data = GraphData {
        documents: vec!["A.md".into(), "B.md".into(), "C.md".into()],
        links: vec![
            make_link("A.md", "B.md", "b", "B"),
            make_link("C.md", "A.md", "a", "A"),
        ],
    };
    let snap = GraphSnapshot::build(Path::new("/vault"), data);

    // Nodes are sorted by id: A.md = 0, B.md = 1, C.md = 2.
    let ab = snap
        .edges
        .iter()
        .find(|e| e.a == 0 && e.b == 1)
        .expect("A-B edge");
    assert!(ab.a_to_b && !ab.b_to_a, "A links to B");
    let ac = snap
        .edges
        .iter()
        .find(|e| e.a == 0 && e.b == 2)
        .expect("A-C edge");
    assert!(!ac.a_to_b && ac.b_to_a, "C links to A");
}

#[test]
fn snapshot_merges_both_directions_into_one_edge() {
    let data = GraphData {
        documents: vec!["A.md".into(), "B.md".into()],
        links: vec![
            make_link("A.md", "B.md", "b", "B"),
            make_link("B.md", "A.md", "a", "A"),
        ],
    };
    let snap = GraphSnapshot::build(Path::new("/vault"), data);
    assert_eq!(snap.edges.len(), 1);
    assert!(snap.edges[0].a_to_b && snap.edges[0].b_to_a);
    assert_eq!(snap.nodes[0].degree, 1);
}

#[test]
fn optimistic_edge_records_direction_and_fills_reverse_flag() {
    let data = GraphData {
        documents: vec!["A.md".into(), "B.md".into()],
        links: Vec::new(),
    };
    let mut snap = GraphSnapshot::build(Path::new("/vault"), data);

    assert!(snap.add_edge_if_missing(0, 1));
    assert!(snap.edges[0].a_to_b && !snap.edges[0].b_to_a);

    // The reverse direction fills the other arrow without a duplicate edge.
    assert!(!snap.add_edge_if_missing(1, 0));
    assert_eq!(snap.edges.len(), 1);
    assert!(snap.edges[0].a_to_b && snap.edges[0].b_to_a);
    assert_eq!(snap.nodes[0].degree, 1);
}

#[test]
fn octree_pushes_crowded_3d_nodes_apart_and_clamps_distance_min() {
    use super::octree::Octree;
    let coords = vec![(0.0, 0.0, 0.0), (0.0, 0.0, 0.0), (10.0, 5.0, -5.0)];
    let tree = Octree::build(&coords);
    let mut stack = Vec::new();
    let f0 = tree.apply_charge(0, coords[0], 1.0, &mut stack);
    let f1 = tree.apply_charge(1, coords[1], 1.0, &mut stack);
    assert!(f0.0.is_finite() && f0.1.is_finite() && f0.2.is_finite());
    assert!(
        (f0.0 * f0.0 + f0.1 * f0.1 + f0.2 * f0.2).sqrt() > 0.01,
        "coincident 3D nodes must repel"
    );
    assert!((f0.0 - f1.0).abs() < 10.0 && (f0.1 - f1.1).abs() < 10.0 && (f0.2 - f1.2).abs() < 10.0);
}

#[test]
fn sim_3d_linked_nodes_stay_closer_and_spread_in_z() {
    let mut documents = Vec::new();
    for i in 0..16 {
        documents.push(format!("N{i:02}.md"));
    }
    let links = vec![make_link("N00.md", "N01.md", "n01", "N01")];
    let snap = GraphSnapshot::build(Path::new("/vault"), GraphData { documents, links });
    let mut sim = GraphSim::from_snapshot_with_dimension(&snap, GraphDimension::ThreeD);
    for _ in 0..160 {
        sim.tick();
    }
    let pos = sim.positions();
    let dist_linked = ((pos[0].x - pos[1].x).powi(2)
        + (pos[0].y - pos[1].y).powi(2)
        + (pos[0].z - pos[1].z).powi(2))
    .sqrt();
    let avg_unlinked: f32 = (2..16)
        .map(|i| {
            ((pos[0].x - pos[i].x).powi(2)
                + (pos[0].y - pos[i].y).powi(2)
                + (pos[0].z - pos[i].z).powi(2))
            .sqrt()
        })
        .sum::<f32>()
        / 14.0;
    let z_span = pos
        .iter()
        .map(|p| p.z.abs())
        .fold(0.0_f32, f32::max);
    assert!(z_span > 20.0, "3D layout should spread along Z, got max |z|={z_span}");
    assert!(
        dist_linked < avg_unlinked,
        "3D linked pair ({dist_linked}) should be closer than average unlinked ({avg_unlinked})"
    );
}

#[test]
fn sim_dimension_switch_preserves_xy_and_collapses_z_back_to_2d() {
    let data = GraphData {
        documents: vec!["A.md".into(), "B.md".into(), "C.md".into()],
        links: vec![
            make_link("A.md", "B.md", "b", "B"),
            make_link("B.md", "C.md", "c", "C"),
        ],
    };
    let snap = GraphSnapshot::build(Path::new("/vault"), data);
    let mut sim = GraphSim::from_snapshot(&snap);
    for _ in 0..40 {
        sim.tick();
    }
    let xy_2d: Vec<(f32, f32)> = sim.positions().iter().map(|p| (p.x, p.y)).collect();

    sim.set_dimension(GraphDimension::ThreeD);
    assert_eq!(sim.dimension(), GraphDimension::ThreeD);
    for (i, p) in sim.positions().iter().enumerate() {
        assert_eq!((p.x, p.y), xy_2d[i], "2D->3D should preserve initial x/y");
    }
    assert!(sim.positions().iter().any(|p| p.z.abs() > 0.1));

    for _ in 0..30 {
        sim.tick();
    }
    let xy_3d: Vec<(f32, f32)> = sim.positions().iter().map(|p| (p.x, p.y)).collect();
    sim.set_dimension(GraphDimension::TwoD);
    assert_eq!(sim.dimension(), GraphDimension::TwoD);
    for (i, p) in sim.positions().iter().enumerate() {
        assert_eq!((p.x, p.y), xy_3d[i], "3D->2D should preserve x/y");
        assert_eq!(p.z, 0.0);
        assert_eq!(p.vz, 0.0);
    }
}

#[test]
fn orbit_camera_3d_projects_depth_rotates_freely_and_eases() {
    let mut cam = OrbitCamera3D::default();
    cam.snap_to_reset(20);
    let vp = (800.0, 600.0);
    let basis = cam.basis(vp);

    // Points along the camera forward ray from target must order by depth and scale.
    let near_world = (
        cam.target[0] - basis.forward[0] * 120.0,
        cam.target[1] - basis.forward[1] * 120.0,
        cam.target[2] - basis.forward[2] * 120.0,
    );
    let far_world = (
        cam.target[0] + basis.forward[0] * 120.0,
        cam.target[1] + basis.forward[1] * 120.0,
        cam.target[2] + basis.forward[2] * 120.0,
    );
    let p_near = basis.project(near_world).expect("near point in front");
    let p_far = basis.project(far_world).expect("far point in front");
    assert!(p_near.depth < p_far.depth);
    assert!(p_near.scale > p_far.scale);

    // Unprojection at projected depth recovers original 3D coordinates.
    let p_origin = basis.project((12.0, -24.0, 36.0)).expect("visible");
    let recovered = cam.screen_to_world_at_depth((p_origin.sx, p_origin.sy), p_origin.depth, vp);
    assert!((recovered.0 - 12.0).abs() < 1e-2);
    assert!((recovered.1 + 24.0).abs() < 1e-2);
    assert!((recovered.2 - 36.0).abs() < 1e-2);

    // Vertical rotation passes smoothly over the top pole without locking or flipping.
    let start_up = cam.basis(vp).up;
    let mut saw_negative_up_y = false;
    for _ in 0..80 {
        cam.orbit_by(0.0, 12.0);
        let b = cam.basis(vp);
        if b.up[1] < -0.5 {
            saw_negative_up_y = true;
        }
        // Orthonormal basis invariant.
        let dot_ru = b.right[0] * b.up[0] + b.right[1] * b.up[1] + b.right[2] * b.up[2];
        assert!(dot_ru.abs() < 1e-4);
    }
    assert!(
        saw_negative_up_y,
        "vertical orbit must cross the pole upside-down instead of clamping (start_up={start_up:?})"
    );

    // Zoom and reset orientation easing converge smoothly.
    cam.reset(20);
    cam.zoom_by_notches((400.0, 300.0), 2.0);
    for _ in 0..120 {
        if !cam.ease_dt(1.0 / 60.0, vp) {
            break;
        }
    }
    assert!((cam.distance - cam.target_distance).abs() < 0.5);
    assert!(cam.basis(vp).up[1] > 0.8);
}

#[test]
fn orbit_camera_3d_zoom_keeps_cursor_ray_fixed_at_any_depth() {
    let mut cam = OrbitCamera3D::default();
    let vp = (800.0, 600.0);
    cam.snap_to_reset(40);

    // Pick a cursor ray away from screen center and place two world points on it:
    // one on the target plane (`depth = cam.distance`) and one noticeably closer.
    let cursor = (610.0, 175.0);
    let basis0 = cam.basis(vp);
    let world_target_plane = cam.screen_to_world_at_depth(cursor, cam.distance, vp);
    let world_near = cam.screen_to_world_at_depth(cursor, cam.distance * 0.6, vp);

    let p0_tp = basis0.project(world_target_plane).expect("target plane visible");
    let p0_near = basis0.project(world_near).expect("near point visible");
    assert!((p0_tp.sx - cursor.0).abs() < 1e-2 && (p0_tp.sy - cursor.1).abs() < 1e-2);
    assert!((p0_near.sx - cursor.0).abs() < 1e-2 && (p0_near.sy - cursor.1).abs() < 1e-2);

    // Zoom in toward the cursor and check intermediate frames and completion.
    cam.zoom_by_notches(cursor, 3.0);
    for _ in 0..120 {
        let moving = cam.ease_dt(1.0 / 60.0, vp);
        let b = cam.basis(vp);
        let pt_tp = b.project(world_target_plane).expect("still visible");
        let pt_near = b.project(world_near).expect("near still visible");
        assert!(
            (pt_tp.sx - cursor.0).abs() < 0.05 && (pt_tp.sy - cursor.1).abs() < 0.05,
            "target-plane cursor point drifted: ({}, {}) vs cursor {cursor:?}",
            pt_tp.sx,
            pt_tp.sy
        );
        assert!(
            (pt_near.sx - cursor.0).abs() < 0.05 && (pt_near.sy - cursor.1).abs() < 0.05,
            "near cursor point drifted: ({}, {}) vs cursor {cursor:?}",
            pt_near.sx,
            pt_near.sy
        );
        if !moving {
            break;
        }
    }

    // Zooming back out from the same cursor keeps the points pinned and returns near start.
    cam.zoom_by_notches(cursor, -3.0);
    for _ in 0..120 {
        if !cam.ease_dt(1.0 / 60.0, vp) {
            break;
        }
    }
    let final_b = cam.basis(vp);
    let final_tp = final_b.project(world_target_plane).expect("visible");
    assert!((final_tp.sx - cursor.0).abs() < 0.05 && (final_tp.sy - cursor.1).abs() < 0.05);
}

#[test]
fn orbit_camera_3d_focus_brings_far_node_to_front_center() {
    let mut cam = OrbitCamera3D::default();
    let vp = (800.0, 600.0);
    cam.snap_to_reset(40);

    // Place a node directly on the back hemisphere opposite the camera eye.
    let basis0 = cam.basis(vp);
    let center = [0.0, 0.0, 0.0];
    let radius = 320.0;
    let far_back = [
        basis0.forward[0] * radius,
        basis0.forward[1] * radius,
        basis0.forward[2] * radius,
    ];
    cam.focus_point(far_back, center);

    let mut focus_frames = 0usize;
    for _ in 0..200 {
        focus_frames += 1;
        if !cam.ease_dt(1.0 / 60.0, vp) {
            break;
        }
    }
    assert!(
        focus_frames > 25,
        "sphere focus spin should ease slowly and smoothly (took {focus_frames} frames)"
    );

    let b = cam.basis(vp);
    let proj = b
        .project((far_back[0], far_back[1], far_back[2]))
        .expect("focused node visible in front");
    assert!(
        (proj.sx - vp.0 * 0.5).abs() < 0.5 && (proj.sy - vp.1 * 0.5).abs() < 0.5,
        "focused node should settle at screen center: ({}, {})",
        proj.sx,
        proj.sy
    );
    assert!(
        proj.depth < cam.distance - radius * 0.9,
        "focused node should be in the foreground in front of sphere center"
    );

    // Focusing an off-axis node on a shifted sphere centroid also centers it cleanly.
    let shifted_center = [40.0, -25.0, 15.0];
    let side_node = [shifted_center[0] + 240.0, shifted_center[1] + 120.0, shifted_center[2] - 80.0];
    cam.focus_point(side_node, shifted_center);
    let mut focus_frames = 0usize;
    for _ in 0..200 {
        focus_frames += 1;
        if !cam.ease_dt(1.0 / 60.0, vp) {
            break;
        }
    }
    assert!(
        focus_frames > 25,
        "sphere focus spin should ease slowly and smoothly (took {focus_frames} frames)"
    );
    let b2 = cam.basis(vp);
    let proj2 = b2
        .project((side_node[0], side_node[1], side_node[2]))
        .expect("side node visible");
    assert!((proj2.sx - vp.0 * 0.5).abs() < 0.5 && (proj2.sy - vp.1 * 0.5).abs() < 0.5);
    assert!(proj2.depth < cam.distance);
}

#[test]
fn display_params_clamped_handles_out_of_range_and_nan() {
    use super::GraphDisplayParams;

    let dirty = GraphDisplayParams {
        node_scale: 99.0,
        label_scale: -3.0,
        depth_contrast: f32::NAN,
        fade_overlapping_labels: true,
        repulsion_scale: 0.01,
        link_distance_scale: f32::INFINITY,
        center_scale: 10.0,
    };
    let clean = dirty.clamped();
    assert!((clean.node_scale - 2.5).abs() < 1e-6);
    assert!((clean.label_scale - 0.5).abs() < 1e-6);
    assert!((clean.depth_contrast - 0.65).abs() < 1e-6);
    assert!(clean.fade_overlapping_labels);
    assert!((clean.repulsion_scale - 0.25).abs() < 1e-6);
    assert!((clean.link_distance_scale - 1.0).abs() < 1e-6);
    assert!((clean.center_scale - 3.0).abs() < 1e-6);
}

#[test]
fn sim_respects_link_distance_and_repulsion_scales() {
    let linked = GraphSnapshot::build(
        Path::new("/vault"),
        GraphData {
            documents: vec!["A.md".into(), "B.md".into()],
            links: vec![make_link("A.md", "B.md", "b", "B")],
        },
    );

    let mut short_sim = GraphSim::from_snapshot(&linked);
    short_sim.link_distance_scale = 0.4;
    let mut long_sim = GraphSim::from_snapshot(&linked);
    long_sim.link_distance_scale = 2.0;

    for _ in 0..80 {
        short_sim.tick();
        long_sim.tick();
    }

    let dist = |sim: &GraphSim| {
        let p = sim.positions();
        (p[0].x - p[1].x).hypot(p[0].y - p[1].y)
    };
    assert!(
        dist(&long_sim) > dist(&short_sim) * 1.4,
        "larger link_distance_scale should produce wider spacing: short={}, long={}",
        dist(&short_sim),
        dist(&long_sim)
    );

    let unlinked = GraphSnapshot::build(
        Path::new("/vault"),
        GraphData {
            documents: vec!["A.md".into(), "B.md".into()],
            links: vec![],
        },
    );
    let mut weak_rep = GraphSim::from_snapshot(&unlinked);
    weak_rep.repulsion_scale = 0.25;
    let mut strong_rep = GraphSim::from_snapshot(&unlinked);
    strong_rep.repulsion_scale = 2.5;
    for _ in 0..60 {
        weak_rep.tick();
        strong_rep.tick();
    }
    assert!(
        dist(&strong_rep) > dist(&weak_rep),
        "stronger repulsion should push unlinked nodes farther apart: weak={}, strong={}",
        dist(&weak_rep),
        dist(&strong_rep)
    );
}

#[test]
fn obsidian_filter_query_supports_operators_prefixes_and_nested_tags() {
    use super::filter::compile_filter_query;

    let tags_work = vec!["work/alpha".to_string(), "urgent".to_string()];
    let tags_home = vec!["personal".to_string()];

    let q1 = compile_filter_query("path:\"proj/sub\" #work -tag:#archived").unwrap();
    assert!(q1.matches("proj/sub/Plan.md", "Plan", &tags_work));
    assert!(!q1.matches("other/Plan.md", "Plan", &tags_work));
    assert!(!q1.matches(
        "proj/sub/Old.md",
        "Old",
        &["work".to_string(), "archived".to_string()]
    ));

    let q2 = compile_filter_query("(file:Journal OR #urgent) -path:Archive").unwrap();
    assert!(q2.matches("Daily/Journal 1.md", "Journal 1", &tags_home));
    assert!(q2.matches("Inbox/Task.md", "Task", &tags_work));
    assert!(!q2.matches("Archive/Journal 2.md", "Journal 2", &tags_work));
    assert!(compile_filter_query("   ").is_none());
}

#[test]
fn filtered_snapshot_controls_orphans_existing_attachments_and_tags() {
    use super::GraphFilterConfig;

    let data = GraphData {
        documents: vec![
            "projects/A.md".into(),
            "projects/B.md".into(),
            "Orphan.md".into(),
            "archive/Old.md".into(),
        ],
        links: vec![
            make_link("projects/A.md", "projects/B.md", "b", "B"),
            make_link("projects/A.md", "", "ghost", "Ghost"),
            make_link("projects/A.md", "assets/pic.png", "pic", "pic.png"),
        ],
    };

    let mut note_tags = std::collections::HashMap::new();
    note_tags.insert(
        "projects/A.md".to_string(),
        vec!["work/rust".to_string()],
    );

    // Default: Ghost unresolved is present, Orphan is present, Attachment is hidden, Tags hidden.
    let base = GraphSnapshot::build_filtered(
        Path::new("/vault"),
        data.clone(),
        &GraphFilterConfig::default(),
        &note_tags,
    );
    assert!(base.nodes.iter().any(|n| n.kind == NodeKind::Unresolved));
    assert!(base.nodes.iter().any(|n| n.id == "Orphan.md"));
    assert!(!base.nodes.iter().any(|n| n.kind == NodeKind::Attachment));
    assert!(!base.nodes.iter().any(|n| n.kind == NodeKind::Tag));

    // Existing only + no orphans + attachments + tags + -path:archive
    let cfg = GraphFilterConfig {
        queries: vec!["-path:archive".into()],
        show_tags: true,
        show_attachments: true,
        existing_files_only: true,
        show_orphans: false,
        ..GraphFilterConfig::default()
    };
    let filtered =
        GraphSnapshot::build_filtered(Path::new("/vault"), data, &cfg, &note_tags);
    let ids: Vec<&str> = filtered.nodes.iter().map(|n| n.id.as_str()).collect();
    assert!(ids.contains(&"projects/A.md"));
    assert!(ids.contains(&"projects/B.md"));
    assert!(ids.contains(&"assets/pic.png"));
    assert!(ids.contains(&"tag:work/rust"));
    assert!(!ids.contains(&"archive/Old.md"));
    assert!(!ids.contains(&"Orphan.md"));
    assert!(!filtered.nodes.iter().any(|n| n.kind == NodeKind::Unresolved));
    assert_eq!(filtered.edges.len(), 3);
}

#[test]
fn filtered_snapshot_applies_query_to_unresolved_and_attachment_nodes() {
    use super::GraphFilterConfig;

    let data = GraphData {
        documents: vec!["Все персоны.md".into(), "Иван 1.md".into()],
        links: vec![
            make_link("Все персоны.md", "Иван 1.md", "иван 1", "Иван 1"),
            make_link("Все персоны.md", "", "беатриса в", "Беатриса В"),
            make_link("Все персоны.md", "assets/portrait.png", "portrait", "portrait.png"),
        ],
    };

    let cfg = GraphFilterConfig {
        queries: vec!["Все персоны".into()],
        show_attachments: true,
        ..GraphFilterConfig::default()
    };
    let filtered = GraphSnapshot::build_filtered(
        Path::new("/vault"),
        data.clone(),
        &cfg,
        &std::collections::HashMap::new(),
    );
    let ids: Vec<&str> = filtered.nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(ids, vec!["Все персоны.md"]);

    // With `include_neighbors`, both linked real notes and unresolved/attachment
    // neighbors are kept around the matched note, while second-hop nodes are excluded.
    let mut data_with_hops = data.clone();
    data_with_hops.documents.push("Симон 1.md".into());
    data_with_hops.documents.push("Внешний.md".into());
    data_with_hops
        .links
        .push(make_link("Иван 1.md", "Симон 1.md", "симон 1", "Симон 1"));
    data_with_hops
        .links
        .push(make_link("Симон 1.md", "Все персоны.md", "все персоны", "Все персоны"));
    data_with_hops.links.push(make_link(
        "Иван 1.md",
        "Внешний.md",
        "внешний",
        "Внешний",
    ));
    let neighbor_cfg = GraphFilterConfig {
        queries: vec!["Все персоны".into()],
        show_attachments: true,
        show_orphans: false,
        include_neighbors: true,
        ..GraphFilterConfig::default()
    };
    let with_neighbors = GraphSnapshot::build_filtered(
        Path::new("/vault"),
        data_with_hops,
        &neighbor_cfg,
        &std::collections::HashMap::new(),
    );
    let n_ids: Vec<&str> = with_neighbors.nodes.iter().map(|n| n.id.as_str()).collect();
    assert!(n_ids.contains(&"Все персоны.md"));
    assert!(n_ids.contains(&"Иван 1.md"));
    assert!(n_ids.contains(&"Симон 1.md"));
    assert!(n_ids.contains(&"unresolved:беатриса в"));
    assert!(n_ids.contains(&"assets/portrait.png"));
    assert!(
        !n_ids.contains(&"Внешний.md"),
        "second-hop neighbors should not be pulled into a depth-1 neighbor filter"
    );

    // Query matching both source and unresolved keeps the unresolved target;
    // querying only the surviving source drops unrelated unresolved links.
    let unresolved_cfg = GraphFilterConfig {
        queries: vec!["Беатриса OR \"Все персоны\"".into()],
        show_orphans: true,
        ..GraphFilterConfig::default()
    };
    let with_unresolved = GraphSnapshot::build_filtered(
        Path::new("/vault"),
        data,
        &unresolved_cfg,
        &std::collections::HashMap::new(),
    );
    let u_ids: Vec<&str> = with_unresolved.nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(u_ids, vec!["unresolved:беатриса в", "Все персоны.md"]);
}

#[test]
fn filtered_snapshot_exclude_query_removes_star_hub_and_preserves_other_links() {
    use super::GraphFilterConfig;

    let data = GraphData {
        documents: vec![
            "Списки/Все персоны.md".into(),
            "Персоны/Агата.md".into(),
            "Персоны/Симон.md".into(),
            "Списки/Индекс.md".into(),
        ],
        links: vec![
            make_link("Списки/Все персоны.md", "Персоны/Агата.md", "агата", "Агата"),
            make_link("Списки/Все персоны.md", "Персоны/Симон.md", "симон", "Симон"),
            make_link("Списки/Все персоны.md", "", "беатриса", "Беатриса"),
            make_link("Персоны/Агата.md", "Персоны/Симон.md", "симон", "Симон"),
        ],
    };

    // Excluding `Все персоны` drops the list hub, its star edges, and any
    // unresolved nodes only linked from it, while keeping real person links intact.
    let cfg = GraphFilterConfig {
        exclude_queries: vec!["Все персоны, Индекс".into()],
        ..GraphFilterConfig::default()
    };
    let filtered = GraphSnapshot::build_filtered(
        Path::new("/vault"),
        data.clone(),
        &cfg,
        &std::collections::HashMap::new(),
    );
    let ids: Vec<&str> = filtered.nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(ids, vec!["Персоны/Агата.md", "Персоны/Симон.md"]);
    assert_eq!(filtered.edges.len(), 1);

    // Exclude also wins over `include_neighbors`.
    let neighbor_cfg = GraphFilterConfig {
        queries: vec!["Персоны/Агата.md".into()],
        exclude_queries: vec!["Все персоны".into()],
        include_neighbors: true,
        ..GraphFilterConfig::default()
    };
    let with_neighbors = GraphSnapshot::build_filtered(
        Path::new("/vault"),
        data,
        &neighbor_cfg,
        &std::collections::HashMap::new(),
    );
    let n_ids: Vec<&str> = with_neighbors.nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(n_ids, vec!["Персоны/Агата.md", "Персоны/Симон.md"]);
}

#[test]
fn filtered_snapshot_unions_separate_filter_and_inverse_filter_fields() {
    use super::GraphFilterConfig;

    let data = GraphData {
        documents: vec![
            "Альфа.md".into(),
            "Бета.md".into(),
            "Гамма.md".into(),
            "Дельта.md".into(),
        ],
        links: Vec::new(),
    };

    // Separate filter fields act as OR: a note is kept when any field matches.
    let cfg = GraphFilterConfig {
        queries: vec!["Альфа".into(), "Бета".into()],
        ..GraphFilterConfig::default()
    };
    let filtered = GraphSnapshot::build_filtered(
        Path::new("/vault"),
        data.clone(),
        &cfg,
        &std::collections::HashMap::new(),
    );
    let ids: Vec<&str> = filtered.nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(ids, vec!["Альфа.md", "Бета.md"]);

    // Separate inverse-filter fields remove the union of their matches.
    let cfg = GraphFilterConfig {
        exclude_queries: vec!["Альфа".into(), "Гамма".into()],
        ..GraphFilterConfig::default()
    };
    let filtered = GraphSnapshot::build_filtered(
        Path::new("/vault"),
        data.clone(),
        &cfg,
        &std::collections::HashMap::new(),
    );
    let ids: Vec<&str> = filtered.nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(ids, vec!["Бета.md", "Дельта.md"]);

    // An inverse-filter field wins over a filter field matching the same note.
    let cfg = GraphFilterConfig {
        queries: vec!["Альфа".into(), "Бета".into()],
        exclude_queries: vec!["Бета".into()],
        ..GraphFilterConfig::default()
    };
    let filtered = GraphSnapshot::build_filtered(
        Path::new("/vault"),
        data,
        &cfg,
        &std::collections::HashMap::new(),
    );
    let ids: Vec<&str> = filtered.nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(ids, vec!["Альфа.md"]);
}

#[test]
fn filtered_snapshot_exact_title_field_matches_whole_title_only() {
    use super::GraphFilterConfig;

    let data = GraphData {
        documents: vec![
            "Роберт.md".into(),
            "Роберт Неаполь.md".into(),
            "Хродоберт-Роберт 1 Робертин.md".into(),
        ],
        links: Vec::new(),
    };

    // Substring matching (default) keeps every title containing `Роберт`.
    let substring = GraphFilterConfig {
        queries: vec!["Роберт".into()],
        ..GraphFilterConfig::default()
    };
    let filtered = GraphSnapshot::build_filtered(
        Path::new("/vault"),
        data.clone(),
        &substring,
        &std::collections::HashMap::new(),
    );
    let ids: Vec<&str> = filtered.nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(
        ids,
        vec!["Роберт Неаполь.md", "Роберт.md", "Хродоберт-Роберт 1 Робертин.md"]
    );

    // The exact-title flag narrows the field to a whole-title match, so only
    // the note titled exactly `Роберт` survives.
    let exact = GraphFilterConfig {
        queries: vec!["Роберт".into()],
        query_exact: vec![true],
        ..GraphFilterConfig::default()
    };
    let filtered = GraphSnapshot::build_filtered(
        Path::new("/vault"),
        data.clone(),
        &exact,
        &std::collections::HashMap::new(),
    );
    let ids: Vec<&str> = filtered.nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(ids, vec!["Роберт.md"]);

    // The exact-title flag applies to inverse-filter fields too.
    let exclude = GraphFilterConfig {
        exclude_queries: vec!["Роберт".into()],
        exclude_exact: vec![true],
        ..GraphFilterConfig::default()
    };
    let filtered = GraphSnapshot::build_filtered(
        Path::new("/vault"),
        data,
        &exclude,
        &std::collections::HashMap::new(),
    );
    let ids: Vec<&str> = filtered.nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(ids, vec!["Роберт Неаполь.md", "Хродоберт-Роберт 1 Робертин.md"]);
}

fn snapshot_with_links(links: &[(&str, &str)]) -> GraphSnapshot {
    let mut documents: Vec<String> = Vec::new();
    for (from, to) in links {
        for name in [from, to] {
            let rel = format!("{name}.md");
            if !documents.contains(&rel) {
                documents.push(rel);
            }
        }
    }
    let data = GraphData {
        documents,
        links: links
            .iter()
            .map(|(from, to)| {
                make_link(
                    &format!("{from}.md"),
                    &format!("{to}.md"),
                    &to.to_lowercase(),
                    to,
                )
            })
            .collect(),
    };
    GraphSnapshot::build(Path::new("/vault"), data)
}

fn node_index(snapshot: &GraphSnapshot, title: &str) -> u32 {
    snapshot
        .nodes
        .iter()
        .position(|node| node.title == title)
        .unwrap_or_else(|| panic!("missing node {title}")) as u32
}

fn route_titles(snapshot: &GraphSnapshot, route: &HandshakeRoute) -> Vec<String> {
    route
        .nodes
        .iter()
        .map(|&idx| snapshot.nodes[idx as usize].title.clone())
        .collect()
}

#[test]
fn handshake_finds_indirect_route_and_skips_direct_link() {
    let snapshot = snapshot_with_links(&[("A", "B"), ("B", "C"), ("C", "D")]);
    let a = node_index(&snapshot, "A");
    let b = node_index(&snapshot, "B");
    let c = node_index(&snapshot, "C");
    let d = node_index(&snapshot, "D");

    let routes = snapshot.handshake_routes(&[a], &[c], &HashSet::new(), 5, 10);
    assert_eq!(routes.len(), 1);
    assert_eq!(route_titles(&snapshot, &routes[0]), vec!["A", "B", "C"]);
    assert_eq!(routes[0].handshakes(), 2, "two links = two handshakes");

    // A direct link is never listed as a handshake route.
    assert!(snapshot
        .handshake_routes(&[a], &[b], &HashSet::new(), 5, 10)
        .is_empty());

    // Links are undirected: the same chain is found from the other end.
    let reverse = snapshot.handshake_routes(&[d], &[a], &HashSet::new(), 5, 10);
    assert_eq!(reverse.len(), 1);
    assert_eq!(route_titles(&snapshot, &reverse[0]), vec!["D", "C", "B", "A"]);
}

#[test]
fn handshake_respects_depth_limit() {
    let snapshot = snapshot_with_links(&[("A", "B"), ("B", "C"), ("C", "D")]);
    let a = node_index(&snapshot, "A");
    let d = node_index(&snapshot, "D");

    assert!(snapshot
        .handshake_routes(&[a], &[d], &HashSet::new(), 2, 10)
        .is_empty());
    let routes = snapshot.handshake_routes(&[a], &[d], &HashSet::new(), 3, 10);
    assert_eq!(routes.len(), 1);
    assert_eq!(routes[0].handshakes(), 3);
}

#[test]
fn handshake_lists_shortest_routes_first_and_caps_the_list() {
    let snapshot = snapshot_with_links(&[("A", "B"), ("A", "C"), ("A", "D"), ("B", "Z"), ("C", "Z"), ("D", "Z")]);
    let a = node_index(&snapshot, "A");
    let z = node_index(&snapshot, "Z");

    let all = snapshot.handshake_routes(&[a], &[z], &HashSet::new(), 5, 10);
    assert_eq!(all.len(), 3);
    assert!(all.iter().all(|route| route.handshakes() == 2));

    let capped = snapshot.handshake_routes(&[a], &[z], &HashSet::new(), 5, 2);
    assert_eq!(capped.len(), 2);
}

#[test]
fn handshake_still_lists_a_longer_route_when_a_direct_link_exists() {
    let snapshot = snapshot_with_links(&[("A", "B"), ("A", "C"), ("C", "B")]);
    let a = node_index(&snapshot, "A");
    let b = node_index(&snapshot, "B");

    let routes = snapshot.handshake_routes(&[a], &[b], &HashSet::new(), 5, 10);
    assert_eq!(routes.len(), 1, "the direct link itself is not a route");
    assert_eq!(route_titles(&snapshot, &routes[0]), vec!["A", "C", "B"]);
}

#[test]
fn handshake_bars_excluded_nodes_from_every_route() {
    let snapshot = snapshot_with_links(&[("A", "B"), ("B", "C"), ("C", "D")]);
    let a = node_index(&snapshot, "A");
    let b = node_index(&snapshot, "B");
    let d = node_index(&snapshot, "D");

    // B is the only bridge between A and D; barring it disconnects them.
    let excluded: HashSet<u32> = [b].into_iter().collect();
    assert!(snapshot
        .handshake_routes(&[a], &[d], &excluded, 5, 10)
        .is_empty());

    // A barred node is dropped from the endpoints as well.
    assert!(snapshot
        .handshake_routes(&[a], &[b], &excluded, 5, 10)
        .is_empty());
}
