use super::*;

fn rect(x: f32, y: f32, w: f32, h: f32) -> Bounds<Pixels> {
    Bounds {
        origin: point(px(x), px(y)),
        size: size(px(w), px(h)),
    }
}

#[test]
fn resolve_target_in_same_strip_skips_noops_and_picks_boundaries() {
    let leaf = LeafId::new();
    let mut layout = TabDropLayout::default();
    layout.record_strip_bounds(leaf, rect(100.0, 0.0, 500.0, 38.0));
    layout.record_tab_bounds(leaf, 0, rect(140.0, 0.0, 100.0, 38.0));
    layout.record_tab_bounds(leaf, 1, rect(246.0, 0.0, 100.0, 38.0));
    layout.record_tab_bounds(leaf, 2, rect(352.0, 0.0, 100.0, 38.0));

    // Dragging tab 1 onto its own left or right half is a no-op (insert_idx 1 or 2).
    assert_eq!(layout.resolve_target(leaf, 1, 3, 270.0, 15.0), None);
    assert_eq!(layout.resolve_target(leaf, 1, 3, 320.0, 15.0), None);

    // Dragging tab 1 onto left half of tab 0 -> insert at 0.
    assert_eq!(
        layout.resolve_target(leaf, 1, 3, 160.0, 15.0),
        Some(TabDropTarget::Strip {
            leaf_id: leaf,
            insert_idx: 0,
        })
    );

    // Dragging tab 1 onto right half of tab 2 or empty strip space -> insert at 3.
    assert_eq!(
        layout.resolve_target(leaf, 1, 3, 430.0, 15.0),
        Some(TabDropTarget::Strip {
            leaf_id: leaf,
            insert_idx: 3,
        })
    );
    assert_eq!(
        layout.resolve_target(leaf, 1, 3, 550.0, 15.0),
        Some(TabDropTarget::Strip {
            leaf_id: leaf,
            insert_idx: 3,
        })
    );
}

#[test]
fn resolve_target_across_panels_covers_strip_and_body_edges() {
    let left_leaf = LeafId::new();
    let right_leaf = LeafId::new();
    let mut layout = TabDropLayout::default();

    layout.record_strip_bounds(left_leaf, rect(100.0, 0.0, 400.0, 38.0));
    layout.record_tab_bounds(left_leaf, 0, rect(140.0, 0.0, 160.0, 38.0));
    layout.record_leaf_body_bounds(left_leaf, rect(100.0, 38.0, 400.0, 600.0));

    layout.record_strip_bounds(right_leaf, rect(501.0, 0.0, 400.0, 38.0));
    layout.record_tab_bounds(right_leaf, 0, rect(540.0, 0.0, 160.0, 38.0));
    layout.record_leaf_body_bounds(right_leaf, rect(501.0, 38.0, 400.0, 600.0));

    // Drag from left_leaf to right_leaf's empty strip area -> Strip { right_leaf, 1 }.
    assert_eq!(
        layout.resolve_target(left_leaf, 0, 2, 780.0, 20.0),
        Some(TabDropTarget::Strip {
            leaf_id: right_leaf,
            insert_idx: 1,
        })
    );

    // Drag from left_leaf to right_leaf center body -> LeafBody { right_leaf }.
    assert_eq!(
        layout.resolve_target(left_leaf, 0, 2, 700.0, 300.0),
        Some(TabDropTarget::LeafBody {
            leaf_id: right_leaf,
        })
    );

    // Drag from left_leaf (2 tabs) to right_leaf left/right edges -> SplitLeaf.
    assert_eq!(
        layout.resolve_target(left_leaf, 0, 2, 520.0, 300.0),
        Some(TabDropTarget::SplitLeaf {
            leaf_id: right_leaf,
            side: SplitDropSide::Left,
        })
    );
    assert_eq!(
        layout.resolve_target(left_leaf, 0, 2, 890.0, 300.0),
        Some(TabDropTarget::SplitLeaf {
            leaf_id: right_leaf,
            side: SplitDropSide::Right,
        })
    );

    // Dragging the only tab of left_leaf onto left_leaf's own body edges must NOT self-split.
    assert_eq!(layout.resolve_target(left_leaf, 0, 1, 110.0, 300.0), None);
    assert_eq!(layout.resolve_target(left_leaf, 0, 1, 300.0, 300.0), None);
    assert_eq!(layout.resolve_target(left_leaf, 0, 1, 490.0, 300.0), None);

    // Dragging from a 2-tab leaf onto its own right edge DOES allow splitting.
    assert_eq!(
        layout.resolve_target(left_leaf, 0, 2, 490.0, 300.0),
        Some(TabDropTarget::SplitLeaf {
            leaf_id: left_leaf,
            side: SplitDropSide::Right,
        })
    );

    // Dragging from a 2-tab leaf onto its own bottom edge splits downward.
    assert_eq!(
        layout.resolve_target(left_leaf, 0, 2, 300.0, 610.0),
        Some(TabDropTarget::SplitLeaf {
            leaf_id: left_leaf,
            side: SplitDropSide::Bottom,
        })
    );
}
