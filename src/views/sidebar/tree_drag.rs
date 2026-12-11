//! Edge auto-scroll and pointer tracking for sidebar tree drag-and-drop.

use std::path::PathBuf;
use std::time::Duration;

use gpui::Context;

use crate::views::app_view::AppView;

use super::tree::{
    SidebarRow, SidebarTreeDragState, SIDEBAR_DRAG_THRESHOLD, SIDEBAR_ROOT_DROP_ZONE_H,
    SIDEBAR_ROW_H,
};

const SIDEBAR_DRAG_AUTOSCROLL_EDGE_PX: f32 = 36.0;
const SIDEBAR_DRAG_AUTOSCROLL_MAX_OVERSHOOT_PX: f32 = 48.0;
const SIDEBAR_DRAG_AUTOSCROLL_H_MARGIN_PX: f32 = 24.0;
const SIDEBAR_DRAG_AUTOSCROLL_INTERVAL: Duration = Duration::from_millis(16);

/// Initial edge-scroll arming from the pointer press Y: grabbing an item that
/// already sits inside the top or bottom edge zone must not immediately scroll
/// away when the user drags toward the middle of the tree.
pub(super) fn initial_edge_arming(
    start_y: f32,
    viewport_y: f32,
    viewport_h: f32,
) -> (bool, bool) {
    if viewport_h <= 20.0 {
        return (true, true);
    }
    let edge = SIDEBAR_DRAG_AUTOSCROLL_EDGE_PX.min(viewport_h / 3.0);
    let top_armed = start_y >= viewport_y + edge;
    let bottom_armed = start_y <= viewport_y + viewport_h - edge;
    (top_armed, bottom_armed)
}

/// Arms an edge zone once the pointer either moves deeper toward that edge or
/// leaves that edge zone (so re-entering later will auto-scroll as expected).
pub(super) fn update_edge_arming(
    drag: &mut SidebarTreeDragState,
    pointer_y: f32,
    viewport_y: f32,
    viewport_h: f32,
) {
    if viewport_h <= 20.0 {
        return;
    }
    let edge = SIDEBAR_DRAG_AUTOSCROLL_EDGE_PX.min(viewport_h / 3.0);
    if !drag.top_edge_armed
        && (pointer_y < drag.start_y - SIDEBAR_DRAG_THRESHOLD || pointer_y >= viewport_y + edge)
    {
        drag.top_edge_armed = true;
    }
    if !drag.bottom_edge_armed
        && (pointer_y > drag.start_y + SIDEBAR_DRAG_THRESHOLD
            || pointer_y <= viewport_y + viewport_h - edge)
    {
        drag.bottom_edge_armed = true;
    }
}

/// Computes the next `scroll_top` during a sidebar tree drag when the pointer
/// enters an armed top or bottom edge zone of the tree viewport.
#[allow(clippy::too_many_arguments)]
pub(super) fn compute_sidebar_drag_autoscroll_next_y(
    pointer_x: f32,
    pointer_y: f32,
    viewport_x: f32,
    viewport_y: f32,
    viewport_w: f32,
    viewport_h: f32,
    scroll_top: f32,
    max_offset: f32,
    allow_up: bool,
    allow_down: bool,
) -> Option<f32> {
    if viewport_w <= 20.0 || viewport_h <= 20.0 || max_offset <= 0.0 {
        return None;
    }
    if pointer_x < viewport_x - SIDEBAR_DRAG_AUTOSCROLL_H_MARGIN_PX
        || pointer_x > viewport_x + viewport_w + SIDEBAR_DRAG_AUTOSCROLL_H_MARGIN_PX
    {
        return None;
    }
    if pointer_y < viewport_y - SIDEBAR_DRAG_AUTOSCROLL_MAX_OVERSHOOT_PX
        || pointer_y > viewport_y + viewport_h + SIDEBAR_DRAG_AUTOSCROLL_MAX_OVERSHOOT_PX
    {
        return None;
    }

    let sy = scroll_top.clamp(0.0, max_offset);
    let effective_edge = SIDEBAR_DRAG_AUTOSCROLL_EDGE_PX.min(viewport_h / 3.0);
    let next_sy = if allow_up && pointer_y < viewport_y + effective_edge && sy > 0.0 {
        let depth = (viewport_y + effective_edge - pointer_y).clamp(1.0, 96.0);
        let step = (3.5 + depth * 0.22).min(20.0);
        (sy - step).max(0.0)
    } else if allow_down && pointer_y > viewport_y + viewport_h - effective_edge && sy < max_offset {
        let depth = (pointer_y - (viewport_y + viewport_h - effective_edge)).clamp(1.0, 96.0);
        let step = (3.5 + depth * 0.22).min(20.0);
        (sy + step).min(max_offset)
    } else {
        return None;
    };

    ((next_sy - sy).abs() >= 0.1).then_some(next_sy)
}

impl AppView {
    /// Creates a new drag state with edge auto-scroll arming derived from the press point.
    pub(crate) fn new_sidebar_tree_drag_state(
        &self,
        source_path: PathBuf,
        is_folder: bool,
        pointer_x: f32,
        pointer_y: f32,
    ) -> SidebarTreeDragState {
        let bounds = self.sidebar_smart_bounds.get();
        let (top_edge_armed, bottom_edge_armed) = initial_edge_arming(
            pointer_y,
            f32::from(bounds.origin.y),
            f32::from(bounds.size.height),
        );
        SidebarTreeDragState {
            source_path,
            is_folder,
            start_y: pointer_y,
            pointer_x,
            pointer_y,
            is_dragging: false,
            target: None,
            autoscroll_spawned: false,
            top_edge_armed,
            bottom_edge_armed,
        }
    }

    /// Updates the dragged entry's pointer coordinates, promotes past the drag
    /// threshold, and ensures edge auto-scrolling is running.
    pub(crate) fn update_sidebar_tree_drag_pointer(
        &mut self,
        pointer_x: f32,
        pointer_y: f32,
        cx: &mut Context<Self>,
    ) {
        let bounds = self.sidebar_smart_bounds.get();
        let vp_y = f32::from(bounds.origin.y);
        let vp_h = f32::from(bounds.size.height);

        let Some(ref mut drag) = self.sidebar_tree_drag else {
            return;
        };
        let pos_changed = (drag.pointer_x - pointer_x).abs() > 0.01
            || (drag.pointer_y - pointer_y).abs() > 0.01;
        drag.pointer_x = pointer_x;
        drag.pointer_y = pointer_y;
        update_edge_arming(drag, pointer_y, vp_y, vp_h);

        let mut became_dragging = false;
        if !drag.is_dragging && (pointer_y - drag.start_y).abs() > SIDEBAR_DRAG_THRESHOLD {
            drag.is_dragging = true;
            became_dragging = true;
        }
        let is_dragging = drag.is_dragging;
        if is_dragging {
            self.start_sidebar_drag_autoscroll(cx);
        }
        if is_dragging && (pos_changed || became_dragging) {
            cx.notify();
        }
    }

    /// Starts the 60fps edge auto-scroll loop while a sidebar tree entry is being dragged.
    pub(crate) fn start_sidebar_drag_autoscroll(&mut self, cx: &mut Context<Self>) {
        let Some(ref mut drag) = self.sidebar_tree_drag else {
            return;
        };
        if !drag.is_dragging || drag.autoscroll_spawned {
            return;
        }
        drag.autoscroll_spawned = true;
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(SIDEBAR_DRAG_AUTOSCROLL_INTERVAL)
                    .await;
                let keep_going = this.update(cx, |app, cx| {
                    let is_active = app
                        .sidebar_tree_drag
                        .as_ref()
                        .is_some_and(|drag| drag.is_dragging);
                    if !is_active {
                        return false;
                    }
                    if app.step_sidebar_drag_autoscroll() {
                        cx.notify();
                    }
                    true
                });
                if !matches!(keep_going, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
    }

    /// Advances the sidebar scroll offset by one frame if the dragged pointer is in
    /// an armed top/bottom edge zone, and refreshes the hovered drop target underneath it.
    fn step_sidebar_drag_autoscroll(&mut self) -> bool {
        let Some((pointer_x, pointer_y, allow_up, allow_down)) = self
            .sidebar_tree_drag
            .as_ref()
            .filter(|drag| drag.is_dragging)
            .map(|drag| {
                (
                    drag.pointer_x,
                    drag.pointer_y,
                    drag.top_edge_armed,
                    drag.bottom_edge_armed,
                )
            })
        else {
            return false;
        };

        let bounds = self.sidebar_smart_bounds.get();
        let max_offset = f32::from(self.sidebar_scroll_handle.max_offset().height);
        let scroll_top = -f32::from(self.sidebar_scroll_handle.offset().y);
        let Some(next_sy) = compute_sidebar_drag_autoscroll_next_y(
            pointer_x,
            pointer_y,
            f32::from(bounds.origin.x),
            f32::from(bounds.origin.y),
            f32::from(bounds.size.width),
            f32::from(bounds.size.height),
            scroll_top,
            max_offset,
            allow_up,
            allow_down,
        ) else {
            return false;
        };

        self.set_sidebar_scroll_top(next_sy);
        let resolved_target = self.resolve_sidebar_drag_target_at(pointer_x, pointer_y);
        if let Some(ref mut drag) = self.sidebar_tree_drag {
            drag.target = resolved_target;
        }
        true
    }

    /// Resolves the drop folder under `(pointer_x, pointer_y)` in window coordinates
    /// using the current sidebar scroll offset.
    fn resolve_sidebar_drag_target_at(
        &self,
        pointer_x: f32,
        pointer_y: f32,
    ) -> Option<PathBuf> {
        let bounds = self.sidebar_smart_bounds.get();
        let origin_x = f32::from(bounds.origin.x);
        let origin_y = f32::from(bounds.origin.y);
        let vp_w = f32::from(bounds.size.width);
        let vp_h = f32::from(bounds.size.height);
        if vp_w <= 0.0 || vp_h <= 0.0 {
            return None;
        }
        if pointer_x < origin_x
            || pointer_x > origin_x + vp_w
            || pointer_y < origin_y
            || pointer_y > origin_y + vp_h
        {
            return None;
        }

        let mut sidebar_rows: Vec<SidebarRow> = Vec::new();
        let mut selected = None;
        self.flatten_sidebar_tree(
            &self.state.file_tree,
            0,
            None,
            false,
            &mut sidebar_rows,
            &mut selected,
        );

        let scroll_top = (-f32::from(self.sidebar_scroll_handle.offset().y)).max(0.0);
        let content_y = (pointer_y - origin_y) + scroll_top;
        if content_y < 0.0 {
            return None;
        }
        let row_ix = (content_y / SIDEBAR_ROW_H).floor() as usize;
        if let Some(row) = sidebar_rows.get(row_ix) {
            if row.is_folder {
                Some(row.path.clone())
            } else {
                row.path.parent().map(|p| p.to_path_buf()).filter(|parent| {
                    self.state.workspace_path.as_deref() != Some(parent.as_path())
                })
            }
        } else {
            let total_rows_h = sidebar_rows.len() as f32 * SIDEBAR_ROW_H;
            if content_y <= total_rows_h + SIDEBAR_ROOT_DROP_ZONE_H {
                self.state.workspace_path.clone()
            } else {
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_drag(start_y: f32, vp_y: f32, vp_h: f32) -> SidebarTreeDragState {
        let (top_edge_armed, bottom_edge_armed) = initial_edge_arming(start_y, vp_y, vp_h);
        SidebarTreeDragState {
            source_path: PathBuf::from("note.md"),
            is_folder: false,
            start_y,
            pointer_x: 120.0,
            pointer_y: start_y,
            is_dragging: true,
            target: None,
            autoscroll_spawned: false,
            top_edge_armed,
            bottom_edge_armed,
        }
    }

    #[test]
    fn autoscroll_scrolls_up_in_top_edge_and_clamps_at_zero() {
        let next = compute_sidebar_drag_autoscroll_next_y(
            120.0, 110.0, 0.0, 100.0, 260.0, 400.0, 150.0, 500.0, true, true,
        )
        .expect("should scroll up near top edge");
        assert!(next < 150.0);

        let clamped = compute_sidebar_drag_autoscroll_next_y(
            120.0, 102.0, 0.0, 100.0, 260.0, 400.0, 2.0, 500.0, true, true,
        )
        .expect("should clamp to 0");
        assert_eq!(clamped, 0.0);

        // Already at top: no movement.
        assert_eq!(
            compute_sidebar_drag_autoscroll_next_y(
                120.0, 110.0, 0.0, 100.0, 260.0, 400.0, 0.0, 500.0, true, true
            ),
            None
        );
    }

    #[test]
    fn autoscroll_scrolls_down_in_bottom_edge_and_clamps_at_max() {
        let next = compute_sidebar_drag_autoscroll_next_y(
            120.0, 490.0, 0.0, 100.0, 260.0, 400.0, 150.0, 500.0, true, true,
        )
        .expect("should scroll down near bottom edge");
        assert!(next > 150.0);

        let clamped = compute_sidebar_drag_autoscroll_next_y(
            120.0, 498.0, 0.0, 100.0, 260.0, 400.0, 498.0, 500.0, true, true,
        )
        .expect("should clamp to max_offset");
        assert_eq!(clamped, 500.0);

        // Already at bottom: no movement.
        assert_eq!(
            compute_sidebar_drag_autoscroll_next_y(
                120.0, 490.0, 0.0, 100.0, 260.0, 400.0, 500.0, 500.0, true, true
            ),
            None
        );
    }

    #[test]
    fn grabbing_at_bottom_and_dragging_up_never_scrolls_down() {
        // Viewport y=[100, 500), bottom edge zone starts at 464.
        let mut drag = test_drag(490.0, 100.0, 400.0);
        assert!(drag.top_edge_armed);
        assert!(!drag.bottom_edge_armed);

        // Drag upward within the bottom edge zone (e.g. 490 -> 480 -> 470): must NOT scroll down.
        for y in [485.0, 480.0, 470.0] {
            update_edge_arming(&mut drag, y, 100.0, 400.0);
            assert!(!drag.bottom_edge_armed);
            assert_eq!(
                compute_sidebar_drag_autoscroll_next_y(
                    120.0,
                    y,
                    0.0,
                    100.0,
                    260.0,
                    400.0,
                    400.0,
                    440.0,
                    drag.top_edge_armed,
                    drag.bottom_edge_armed,
                ),
                None
            );
        }

        // Once the pointer leaves the bottom zone upward (<= 464), bottom edge arms for future downward drags.
        update_edge_arming(&mut drag, 450.0, 100.0, 400.0);
        assert!(drag.bottom_edge_armed);
    }

    #[test]
    fn grabbing_at_bottom_and_dragging_down_arms_bottom_scroll() {
        let mut drag = test_drag(490.0, 100.0, 400.0);
        assert!(!drag.bottom_edge_armed);

        update_edge_arming(&mut drag, 496.0, 100.0, 400.0);
        assert!(drag.bottom_edge_armed);
        assert!(compute_sidebar_drag_autoscroll_next_y(
            120.0,
            496.0,
            0.0,
            100.0,
            260.0,
            400.0,
            400.0,
            440.0,
            drag.top_edge_armed,
            drag.bottom_edge_armed,
        )
        .is_some());
    }

    #[test]
    fn grabbing_at_top_and_dragging_down_never_scrolls_up() {
        // Viewport y=[100, 500), top edge zone ends at 136.
        let mut drag = test_drag(110.0, 100.0, 400.0);
        assert!(!drag.top_edge_armed);
        assert!(drag.bottom_edge_armed);

        for y in [116.0, 125.0, 134.0] {
            update_edge_arming(&mut drag, y, 100.0, 400.0);
            assert!(!drag.top_edge_armed);
            assert_eq!(
                compute_sidebar_drag_autoscroll_next_y(
                    120.0,
                    y,
                    0.0,
                    100.0,
                    260.0,
                    400.0,
                    200.0,
                    500.0,
                    drag.top_edge_armed,
                    drag.bottom_edge_armed,
                ),
                None
            );
        }
    }

    #[test]
    fn autoscroll_ignores_middle_band_and_far_outside_pointer() {
        // Middle of viewport.
        assert_eq!(
            compute_sidebar_drag_autoscroll_next_y(
                120.0, 300.0, 0.0, 100.0, 260.0, 400.0, 150.0, 500.0, true, true
            ),
            None
        );
        // Horizontally far outside the sidebar.
        assert_eq!(
            compute_sidebar_drag_autoscroll_next_y(
                400.0, 490.0, 0.0, 100.0, 260.0, 400.0, 150.0, 500.0, true, true
            ),
            None
        );
        // Overshoot within margin scrolls; beyond margin stops.
        assert!(compute_sidebar_drag_autoscroll_next_y(
            120.0, 520.0, 0.0, 100.0, 260.0, 400.0, 150.0, 500.0, true, true
        )
        .is_some());
        assert_eq!(
            compute_sidebar_drag_autoscroll_next_y(
                120.0, 570.0, 0.0, 100.0, 260.0, 400.0, 150.0, 500.0, true, true
            ),
            None
        );
        // Non-scrollable list.
        assert_eq!(
            compute_sidebar_drag_autoscroll_next_y(
                120.0, 490.0, 0.0, 100.0, 260.0, 400.0, 0.0, 0.0, true, true
            ),
            None
        );
    }
}
