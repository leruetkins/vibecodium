use std::collections::HashMap;

use gpui::{
    div, point, prelude::*, px, size, AnyElement, Bounds, Context, MouseDownEvent, Pixels, Window,
};

use crate::icons;
use crate::theme::Theme;
use crate::views::app_view::{AppView, SCROLL_SETTLE_FRAMES};
use crate::workspace::{LeafId, SplitDirection, TabId};

pub(crate) const TAB_DRAG_THRESHOLD: f32 = 5.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SplitDropSide {
    Left,
    Right,
    Bottom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TabDropTarget {
    Strip { leaf_id: LeafId, insert_idx: usize },
    LeafBody { leaf_id: LeafId },
    SplitLeaf { leaf_id: LeafId, side: SplitDropSide },
}

#[derive(Clone, Debug)]
pub(crate) struct TabDragState {
    pub source_leaf: LeafId,
    pub source_tab_id: TabId,
    pub source_idx: usize,
    pub title: String,
    pub icon: &'static str,
    pub start_x: f32,
    pub start_y: f32,
    pub pointer_x: f32,
    pub pointer_y: f32,
    pub is_dragging: bool,
    pub target: Option<TabDropTarget>,
}

/// Measured window-coordinate bounds of tab strips, tabs, and leaf bodies for the
/// current frame. Populated during prepaint so drag hit-testing matches flex layout.
#[derive(Default, Debug)]
pub(crate) struct TabDropLayout {
    pub strip_bounds: HashMap<LeafId, Bounds<Pixels>>,
    pub tab_bounds: HashMap<LeafId, Vec<(usize, Bounds<Pixels>)>>,
    pub leaf_body_bounds: HashMap<LeafId, Bounds<Pixels>>,
    /// Measured bounds of each pane's vertical scrollbar track (window coords),
    /// so a click maps to the right scroll offset before the pane is active —
    /// the active pane uses its own tracked scroll handle, inactive panes need
    /// this recorded geometry.
    pub scrollbar_track_bounds: HashMap<LeafId, Bounds<Pixels>>,
    /// Measured bounds of each pane's text rows viewport (window coords), so
    /// clicking inside an inactive editor can resolve the clicked document Y
    /// against the geometry that was actually painted.
    pub editor_rows_bounds: HashMap<LeafId, Bounds<Pixels>>,
}

impl TabDropLayout {
    pub fn clear(&mut self) {
        self.strip_bounds.clear();
        self.tab_bounds.clear();
        self.leaf_body_bounds.clear();
        self.scrollbar_track_bounds.clear();
        self.editor_rows_bounds.clear();
    }

    pub fn record_strip_bounds(&mut self, leaf_id: LeafId, bounds: Bounds<Pixels>) {
        if bounds.size.width <= px(0.0) || bounds.size.height <= px(0.0) {
            return;
        }
        self.strip_bounds
            .entry(leaf_id)
            .and_modify(|existing| *existing = bounds_union(*existing, bounds))
            .or_insert(bounds);
    }

    pub fn record_tab_bounds(&mut self, leaf_id: LeafId, tab_idx: usize, bounds: Bounds<Pixels>) {
        if bounds.size.width <= px(0.0) || bounds.size.height <= px(0.0) {
            return;
        }
        self.tab_bounds.entry(leaf_id).or_default().push((tab_idx, bounds));
    }

    pub fn record_leaf_body_bounds(&mut self, leaf_id: LeafId, bounds: Bounds<Pixels>) {
        if bounds.size.width <= px(0.0) || bounds.size.height <= px(0.0) {
            return;
        }
        self.leaf_body_bounds.insert(leaf_id, bounds);
    }

    pub fn record_scrollbar_track_bounds(&mut self, leaf_id: LeafId, bounds: Bounds<Pixels>) {
        if bounds.size.width <= px(0.0) || bounds.size.height <= px(0.0) {
            return;
        }
        self.scrollbar_track_bounds.insert(leaf_id, bounds);
    }

    pub fn record_editor_rows_bounds(&mut self, leaf_id: LeafId, bounds: Bounds<Pixels>) {
        if bounds.size.width <= px(0.0) || bounds.size.height <= px(0.0) {
            return;
        }
        self.editor_rows_bounds.insert(leaf_id, bounds);
    }

    pub fn resolve_target(
        &self,
        source_leaf: LeafId,
        source_idx: usize,
        source_tabs_len: usize,
        pointer_x: f32,
        pointer_y: f32,
    ) -> Option<TabDropTarget> {
        let pt = point(px(pointer_x), px(pointer_y));

        // Priority 1: pointer is inside a leaf's tab strip / header area.
        for (&leaf_id, strip) in &self.strip_bounds {
            if strip.contains(&pt) {
                let insert_idx = self.insertion_index_for_x(leaf_id, pointer_x);
                if leaf_id == source_leaf
                    && (insert_idx == source_idx || insert_idx == source_idx + 1)
                {
                    return None;
                }
                return Some(TabDropTarget::Strip {
                    leaf_id,
                    insert_idx,
                });
            }
        }

        // Priority 2: pointer is inside a leaf's panel body (left/right/bottom split or center move).
        for (&leaf_id, body) in &self.leaf_body_bounds {
            if body.contains(&pt) {
                let left = f32::from(body.origin.x);
                let top = f32::from(body.origin.y);
                let width = f32::from(body.size.width);
                let height = f32::from(body.size.height);
                let edge_w = (width * 0.25).clamp(40.0, 180.0).min(width * 0.4);
                let edge_h = (height * 0.25).clamp(40.0, 160.0).min(height * 0.4);
                let can_split = leaf_id != source_leaf || source_tabs_len > 1;

                if can_split {
                    let mut best: Option<(f32, SplitDropSide)> = None;
                    if edge_w > 0.0 {
                        let left_frac = (pointer_x - left) / edge_w;
                        if left_frac < 1.0 {
                            best = Some((left_frac, SplitDropSide::Left));
                        }
                        let right_frac = (left + width - pointer_x) / edge_w;
                        if right_frac < 1.0 && best.is_none_or(|(f, _)| right_frac < f) {
                            best = Some((right_frac, SplitDropSide::Right));
                        }
                    }
                    if edge_h > 0.0 {
                        let bottom_frac = (top + height - pointer_y) / edge_h;
                        if bottom_frac < 1.0 && best.is_none_or(|(f, _)| bottom_frac < f) {
                            best = Some((bottom_frac, SplitDropSide::Bottom));
                        }
                    }
                    if let Some((_, side)) = best {
                        return Some(TabDropTarget::SplitLeaf { leaf_id, side });
                    }
                }
                if leaf_id != source_leaf {
                    return Some(TabDropTarget::LeafBody { leaf_id });
                }
                return None;
            }
        }

        None
    }

    fn insertion_index_for_x(&self, leaf_id: LeafId, pointer_x: f32) -> usize {
        let Some(tabs) = self.tab_bounds.get(&leaf_id) else {
            return 0;
        };
        if tabs.is_empty() {
            return 0;
        }
        let mut sorted: Vec<(usize, Bounds<Pixels>)> = tabs.clone();
        sorted.sort_by_key(|(idx, _)| *idx);

        for (idx, bounds) in &sorted {
            let mid = f32::from(bounds.origin.x) + f32::from(bounds.size.width) * 0.5;
            if pointer_x < mid {
                return *idx;
            }
        }
        sorted.last().map(|(idx, _)| idx + 1).unwrap_or(0)
    }

    pub fn insertion_line_rect(&self, leaf_id: LeafId, insert_idx: usize) -> Option<(f32, f32, f32)> {
        let strip = self.strip_bounds.get(&leaf_id)?;
        let strip_left = f32::from(strip.origin.x);
        let strip_right = strip_left + f32::from(strip.size.width);
        let strip_top = f32::from(strip.origin.y);
        let strip_h = f32::from(strip.size.height);

        let line_x = match self.tab_bounds.get(&leaf_id) {
            None => strip_left + 8.0,
            Some(tabs) if tabs.is_empty() => strip_left + 8.0,
            Some(tabs) => {
                let mut sorted: Vec<(usize, Bounds<Pixels>)> = tabs.clone();
                sorted.sort_by_key(|(idx, _)| *idx);

                if insert_idx == 0 {
                    let first_left = f32::from(sorted[0].1.origin.x);
                    (first_left - 3.0).max(strip_left + 2.0)
                } else if insert_idx < sorted.len() {
                    let prev = &sorted[insert_idx - 1].1;
                    let next = &sorted[insert_idx].1;
                    let prev_right = f32::from(prev.origin.x) + f32::from(prev.size.width);
                    let next_left = f32::from(next.origin.x);
                    0.5 * (prev_right + next_left) - 1.5
                } else {
                    let last = &sorted[sorted.len() - 1].1;
                    let last_right = f32::from(last.origin.x) + f32::from(last.size.width);
                    (last_right + 2.0).min(strip_right - 4.0)
                }
            }
        };

        let line_top = strip_top + 6.0;
        let line_h = (strip_h - 10.0).max(20.0);
        Some((line_x, line_top, line_h))
    }
}

fn bounds_union(a: Bounds<Pixels>, b: Bounds<Pixels>) -> Bounds<Pixels> {
    let left = a.origin.x.min(b.origin.x);
    let top = a.origin.y.min(b.origin.y);
    let right = (a.origin.x + a.size.width).max(b.origin.x + b.size.width);
    let bottom = (a.origin.y + a.size.height).max(b.origin.y + b.size.height);
    Bounds {
        origin: point(left, top),
        size: size(right - left, bottom - top),
    }
}

impl AppView {
    pub(super) fn record_strip_bounds_canvas(&self, leaf_id: LeafId) -> impl IntoElement {
        let layout = self.tab_drop_layout.clone();
        gpui::canvas(
            move |bounds, _, _| {
                layout.borrow_mut().record_strip_bounds(leaf_id, bounds);
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0()
    }

    pub(super) fn record_leaf_body_bounds_canvas(
        &self,
        leaf_id: LeafId,
        strip_offset: f32,
    ) -> impl IntoElement {
        let layout = self.tab_drop_layout.clone();
        gpui::canvas(
            move |bounds, _, _| {
                let body_bounds = if strip_offset > 0.0 {
                    Bounds {
                        origin: point(bounds.origin.x, bounds.origin.y + px(strip_offset)),
                        size: size(
                            bounds.size.width,
                            (bounds.size.height - px(strip_offset)).max(px(0.0)),
                        ),
                    }
                } else {
                    bounds
                };
                layout
                    .borrow_mut()
                    .record_leaf_body_bounds(leaf_id, body_bounds);
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0()
    }

    pub(super) fn arm_tab_drag_listener(
        leaf_id: LeafId,
        tab_id: TabId,
        tab_idx: usize,
        title: String,
        icon: &'static str,
    ) -> impl Fn(&mut Self, &MouseDownEvent, &mut Window, &mut Context<Self>) + 'static {
        move |this, event: &MouseDownEvent, _, cx| {
            this.arm_tab_drag(
                leaf_id,
                tab_id,
                tab_idx,
                title.clone(),
                icon,
                f32::from(event.position.x),
                f32::from(event.position.y),
                cx,
            );
        }
    }

    pub(super) fn arm_tab_drag(
        &mut self,
        leaf_id: LeafId,
        tab_id: TabId,
        tab_idx: usize,
        title: String,
        icon: &'static str,
        x: f32,
        y: f32,
        cx: &mut Context<Self>,
    ) {
        self.hovered_split_divider = None;
        self.tab_drag = Some(TabDragState {
            source_leaf: leaf_id,
            source_tab_id: tab_id,
            source_idx: tab_idx,
            title,
            icon,
            start_x: x,
            start_y: y,
            pointer_x: x,
            pointer_y: y,
            is_dragging: false,
            target: None,
        });
        self.tab_drag_armed.set(true);
        cx.notify();
    }

    pub(crate) fn update_tab_drag_pointer(
        &mut self,
        pointer_x: f32,
        pointer_y: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(drag) = self.tab_drag.as_mut() else {
            self.tab_drag_armed.set(false);
            return false;
        };

        drag.pointer_x = pointer_x;
        drag.pointer_y = pointer_y;

        if !drag.is_dragging {
            let dx = pointer_x - drag.start_x;
            let dy = pointer_y - drag.start_y;
            if dx.hypot(dy) <= TAB_DRAG_THRESHOLD {
                return false;
            }
            drag.is_dragging = true;
            self.tab_context_menu.is_open = false;
            self.more_options_menu.is_open = false;
            self.close_tabs_popup(cx);
            window.set_custom_drag_cursor_style(Some(gpui::CursorStyle::ClosedHand), cx);
        }

        let (source_leaf, source_idx) = self
            .tab_drag
            .as_ref()
            .map(|d| (d.source_leaf, d.source_idx))
            .unwrap();
        let source_tabs_len = self
            .state
            .leaves
            .get(&source_leaf)
            .map(|l| l.tabs.len())
            .unwrap_or(0);
        let target = self.tab_drop_layout.borrow().resolve_target(
            source_leaf,
            source_idx,
            source_tabs_len,
            pointer_x,
            pointer_y,
        );
        if let Some(drag) = self.tab_drag.as_mut() {
            drag.target = target;
        }
        cx.notify();
        true
    }

    pub(crate) fn finish_tab_drag(
        &mut self,
        pointer_x: f32,
        pointer_y: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.tab_drag_armed.set(false);
        let Some(drag) = self.tab_drag.take() else {
            return false;
        };
        if !drag.is_dragging {
            return false;
        }

        window.set_custom_drag_cursor_style(None, cx);
        let source_tabs_len = self
            .state
            .leaves
            .get(&drag.source_leaf)
            .map(|l| l.tabs.len())
            .unwrap_or(0);
        let target = self.tab_drop_layout.borrow().resolve_target(
            drag.source_leaf,
            drag.source_idx,
            source_tabs_len,
            pointer_x,
            pointer_y,
        );

        if let Some(target) = target {
            self.commit_tab_drop(&drag, target, window, cx);
        }
        cx.notify();
        true
    }

    pub(crate) fn cancel_tab_drag(&mut self, window: Option<&mut Window>, cx: &mut Context<Self>) {
        self.tab_drag_armed.set(false);
        if let Some(drag) = self.tab_drag.take() {
            if drag.is_dragging {
                if let Some(w) = window {
                    w.set_custom_drag_cursor_style(None, cx);
                }
            }
            cx.notify();
        }
    }

    fn commit_tab_drop(
        &mut self,
        drag: &TabDragState,
        target: TabDropTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let TabDropTarget::Strip { leaf_id, insert_idx } = target {
            if leaf_id == drag.source_leaf {
                if self
                    .state
                    .move_tab_in_leaf(drag.source_leaf, drag.source_idx, insert_idx)
                    .is_some()
                {
                    self.state.queue_session_state_save(false);
                }
                return;
            }
        }

        // Snapshot outgoing active note/view before mutating leaves and active_leaf,
        // otherwise select_leaf_tab_forced would snapshot into the newly activated view.
        if self.find_bar.is_open {
            self.close_find_bar(window, cx);
        }
        self.commit_title_rename_internal();
        self.flush_active_note_now(cx);
        let current_scroll_f64 = self.current_scroll_top_f64();
        self.state.snapshot_active_note_settings(
            current_scroll_f64,
            self.edit_mode,
            self.word_wrap,
            self.source_mode,
        );
        let typography = self.editor_typography();
        if let Some((view, doc)) = self.state.active_view_and_doc_mut() {
            let lines_total = doc.line_index.lines();
            view.scroll_top = current_scroll_f64;
            view.viewport.offset = view.line_at_doc_y(lines_total, current_scroll_f64);
            let line_top = view.doc_y_of_line(lines_total, view.viewport.offset);
            view.viewport.px_in_line = ((current_scroll_f64 - line_top) as f32).max(0.0);
            view.ensure_visual_cache_with_headings(
                doc,
                view.word_wrap,
                view.window.wrap_cols,
                Some(&typography),
                view.viewport.offset,
                true,
            );
        }

        let moved = match target {
            TabDropTarget::Strip { leaf_id, insert_idx } => self
                .state
                .move_tab_between_leaves(drag.source_leaf, drag.source_idx, leaf_id, insert_idx),
            TabDropTarget::LeafBody { leaf_id } => {
                let end_idx = self
                    .state
                    .leaves
                    .get(&leaf_id)
                    .map(|l| l.tabs.len())
                    .unwrap_or(0);
                self.state
                    .move_tab_between_leaves(drag.source_leaf, drag.source_idx, leaf_id, end_idx)
            }
            TabDropTarget::SplitLeaf { leaf_id, side } => {
                let (direction, insert_before) = match side {
                    SplitDropSide::Left => (SplitDirection::Row, true),
                    SplitDropSide::Right => (SplitDirection::Row, false),
                    SplitDropSide::Bottom => (SplitDirection::Column, false),
                };
                self.state.split_and_move_tab(
                    drag.source_leaf,
                    drag.source_idx,
                    leaf_id,
                    direction,
                    insert_before,
                )
            }
        };

        if let Some((new_leaf, new_idx)) = moved {
            self.select_leaf_tab_forced(new_leaf, new_idx, window, cx);
            self.layout_settle_frames.set(SCROLL_SETTLE_FRAMES);
            self.state.queue_session_state_save(false);
        }
    }

    pub(crate) fn render_tab_drag_ghost(&self, theme: &Theme) -> Option<AnyElement> {
        let drag = self.tab_drag.as_ref().filter(|d| d.is_dragging)?;
        Some(
            div()
                .absolute()
                .left(px(drag.pointer_x + 14.0))
                .top(px(drag.pointer_y + 10.0))
                .max_w(px(200.0))
                .flex()
                .flex_row()
                .items_center()
                .gap_1p5()
                .px_2p5()
                .py_1()
                .rounded_md()
                .bg(theme.bg_card)
                .border_1()
                .border_color(theme.accent)
                .shadow_lg()
                .opacity(0.92)
                .child(icons::icon(drag.icon, 12.0, theme.accent))
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.text_primary)
                        .truncate()
                        .min_w_0()
                        .child(drag.title.clone()),
                )
                .into_any_element(),
        )
    }

    pub(crate) fn render_tab_insertion_line(&self, theme: &Theme) -> Option<AnyElement> {
        let drag = self.tab_drag.as_ref().filter(|d| d.is_dragging)?;
        let TabDropTarget::Strip { leaf_id, insert_idx } = drag.target? else {
            return None;
        };
        let (line_x, line_top, line_h) = self
            .tab_drop_layout
            .borrow()
            .insertion_line_rect(leaf_id, insert_idx)?;
        Some(
            div()
                .absolute()
                .left(px(line_x))
                .top(px(line_top))
                .w(px(2.5))
                .h(px(line_h))
                .rounded_full()
                .bg(theme.accent)
                .into_any_element(),
        )
    }

    pub(crate) fn render_tab_leaf_drop_overlay(&self, theme: &Theme) -> Option<AnyElement> {
        let drag = self.tab_drag.as_ref().filter(|d| d.is_dragging)?;
        let target = drag.target?;
        let layout = self.tab_drop_layout.borrow();
        let (leaf_id, side) = match target {
            TabDropTarget::LeafBody { leaf_id } => (leaf_id, None),
            TabDropTarget::SplitLeaf { leaf_id, side } => (leaf_id, Some(side)),
            TabDropTarget::Strip { .. } => return None,
        };
        let body = layout.leaf_body_bounds.get(&leaf_id)?;
        let body_x = f32::from(body.origin.x);
        let body_y = f32::from(body.origin.y);
        let body_w = f32::from(body.size.width);
        let body_h = f32::from(body.size.height);

        let (ov_x, ov_y, ov_w, ov_h) = match side {
            Some(SplitDropSide::Left) => (body_x, body_y, body_w * 0.5, body_h),
            Some(SplitDropSide::Right) => (body_x + body_w * 0.5, body_y, body_w * 0.5, body_h),
            Some(SplitDropSide::Bottom) => (body_x, body_y + body_h * 0.5, body_w, body_h * 0.5),
            None => (body_x, body_y, body_w, body_h),
        };

        let mut fill = theme.accent;
        fill.a = 0.14;

        Some(
            div()
                .absolute()
                .left(px(ov_x + 2.0))
                .top(px(ov_y + 2.0))
                .w(px((ov_w - 4.0).max(0.0)))
                .h(px((ov_h - 4.0).max(0.0)))
                .rounded_md()
                .bg(fill)
                .border_2()
                .border_color(theme.accent)
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests;
