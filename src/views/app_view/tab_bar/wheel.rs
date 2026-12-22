//! Wheel cycling of tabs while the pointer is over a leaf's tab strip.
//!
//! Kept in a submodule because `tab_bar.rs` is already past the size limit.

use gpui::{Context, Div, InteractiveElement};

use crate::views::app_view::AppView;

/// Wheel motion that moves one tab. Mouse wheels deliver one large delta;
/// trackpads deliver many small ones that have to be accumulated.
const STEP_PX: f32 = 24.0;

/// Turns a wheel delta into at most one tab step. `remainder` carries the
/// unused motion of a trackpad gesture; reversing direction discards it.
pub(super) fn wheel_step(remainder: &mut f32, delta_y: f32) -> Option<isize> {
    if delta_y.abs() < 0.01 {
        return None;
    }
    let dir = if delta_y > 0.0 { 1 } else { -1 };
    if *remainder != 0.0 && remainder.signum() != dir as f32 {
        *remainder = 0.0;
    }
    *remainder += delta_y;
    if remainder.abs() >= STEP_PX {
        *remainder = 0.0;
        Some(dir)
    } else {
        None
    }
}

/// Wrapped index of the next tab, or `None` when there is nothing to cycle.
pub(crate) fn next_tab_index(current: usize, count: usize, dir: isize) -> Option<usize> {
    if count < 2 {
        return None;
    }
    Some((current as isize + dir).rem_euclid(count as isize) as usize)
}

/// Attaches the wheel handler to the strip of one leaf. The handler lives on
/// the strip itself, so only the pane under the pointer is cycled.
pub(super) fn attach(
    strip: gpui::Stateful<Div>,
    leaf_id: crate::workspace::LeafId,
    cx: &Context<AppView>,
) -> gpui::Stateful<Div> {
    strip.on_scroll_wheel(cx.listener(
        move |this, event: &gpui::ScrollWheelEvent, window, cx| {
            cx.stop_propagation();
            if this.tab_drag.as_ref().is_some_and(|d| d.is_dragging) {
                return;
            }
            let delta = match event.delta {
                gpui::ScrollDelta::Lines(lines) => lines.y * STEP_PX,
                gpui::ScrollDelta::Pixels(pixels) => f32::from(pixels.y),
            };
            let mut remainder = this.tab_wheel_remainder.get();
            // Scrolling over the strip is inverted on purpose: wheel-down
            // moves to the previous tab, wheel-up to the next one.
            if let Some(dir) = wheel_step(&mut remainder, -delta) {
                this.tab_wheel_remainder.set(0.0);
                this.cycle_leaf_tab_by_wheel(leaf_id, dir, window, cx);
            } else {
                this.tab_wheel_remainder.set(remainder);
            }
        },
    ))
}

#[cfg(test)]
mod tests;
