//! Integration of the Graph View tab into `AppView`.

use std::cell::RefCell;
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Instant;

use gpui::{
    div, prelude::*, px, Context, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ScrollWheelEvent, Window,
};

use crate::document_buffer::DocumentId;
use crate::graph::{
    add_link_to_properties, default_link_property_key, NodeKind, REHEAT_ALPHA,
};
use crate::markdown::{build_frontmatter_edit, parse_frontmatter_from_doc};
use crate::theme::Theme;
use crate::views::app_view::AppView;
use crate::views::graph::render::graph_canvas;
use crate::views::graph::{
    GraphAction, GraphPanelField, GraphPanelState, GraphSearchField, GraphViewState, LinkNotice,
    LinkUndo,
};
use crate::workspace::{LeafId, Tab, TabContent, TabId};

impl AppView {
    pub fn active_tab_is_graph(&self) -> bool {
        let active_leaf = self.state.workspace.active_leaf;
        self.state
            .leaves
            .get(&active_leaf)
            .and_then(|l| l.active_tab())
            .is_some_and(|t| matches!(t.content, TabContent::Graph))
    }

    pub fn has_visible_graph_tab(&self) -> bool {
        self.state.leaves.values().any(|leaf| {
            leaf.active_tab()
                .is_some_and(|t| matches!(t.content, TabContent::Graph))
        })
    }

    pub(crate) fn set_sidebar_row_hovered(
        &mut self,
        path: PathBuf,
        is_folder: bool,
        hovered: bool,
        cx: &mut Context<Self>,
    ) {
        let entry = (path, is_folder);
        let changed = if hovered {
            if self.hovered_sidebar_entry.as_ref() != Some(&entry) {
                self.hovered_sidebar_entry = Some(entry);
                true
            } else {
                false
            }
        } else if self.hovered_sidebar_entry.as_ref() == Some(&entry) {
            self.hovered_sidebar_entry = None;
            true
        } else {
            false
        };
        if changed && self.has_visible_graph_tab() {
            cx.notify();
        }
    }

    pub fn open_graph_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let leaf_id = self.state.workspace.active_leaf;
        let existing_idx = self.state.leaves.get(&leaf_id).and_then(|leaf| {
            leaf.tabs
                .iter()
                .position(|t| matches!(t.content, TabContent::Graph))
        });

        if let Some(idx) = existing_idx {
            self.select_leaf_tab(leaf_id, idx, window, cx);
            return;
        }

        let target_idx = if let Some(leaf) = self.state.leaves.get_mut(&leaf_id) {
            let replace_empty = leaf
                .active_tab()
                .is_some_and(|t| matches!(t.content, TabContent::Empty) && !t.pinned);
            if replace_empty {
                let idx = leaf.active_tab_index;
                leaf.tabs[idx].content = TabContent::Graph;
                idx
            } else {
                leaf.tabs.push(Tab::new_graph());
                let idx = leaf.tabs.len() - 1;
                leaf.active_tab_index = idx;
                idx
            }
        } else {
            return;
        };

        self.select_leaf_tab_forced(leaf_id, target_idx, window, cx);
        self.state.save_session_state();
        cx.notify();
    }

    pub fn prune_graph_views(&self) {
        let alive: std::collections::HashSet<TabId> = self
            .state
            .leaves
            .values()
            .flat_map(|leaf| leaf.tabs.iter())
            .filter(|tab| matches!(tab.content, TabContent::Graph))
            .map(|tab| tab.id)
            .collect();
        let mut map = self.graph_views.borrow_mut();
        let mut pruned_any = false;
        map.retain(|tab_id, state_rc| {
            let keep = alive.contains(tab_id);
            if !keep {
                state_rc.borrow_mut().release_memory();
                pruned_any = true;
            }
            keep
        });
        if pruned_any {
            map.shrink_to_fit();
            if map.is_empty() {
                self.pending_memory_reclaim.set(2);
            }
        }
    }

    /// Forgets the cached graph state of every graph tab. Called after a vault
    /// switch so the next frame builds the new vault's graph instead of
    /// drawing the previous vault's snapshot first.
    pub fn reset_graph_views(&self) {
        let mut map = self.graph_views.borrow_mut();
        let had_views = !map.is_empty();
        for state_rc in map.values() {
            state_rc.borrow_mut().release_memory();
        }
        map.clear();
        map.shrink_to_fit();
        if had_views {
            self.pending_memory_reclaim.set(2);
        }
    }

    pub fn handle_graph_key(
        &mut self,
        event: &KeyDownEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let ks = &event.keystroke;
        // The node context menu swallows Escape instead of closing the tab.
        if self.graph_context_menu.is_open {
            if ks.key == "escape" {
                self.close_graph_context_menu(cx);
                return true;
            }
            return false;
        }
        if ks.modifiers.control || ks.modifiers.alt || ks.modifiers.platform {
            return false;
        }

        let active_tab_id = self
            .state
            .leaves
            .get(&self.state.workspace.active_leaf)
            .and_then(|l| l.active_tab())
            .filter(|t| matches!(t.content, TabContent::Graph))
            .map(|t| t.id);

        let Some(tab_id) = active_tab_id else {
            return false;
        };

        if ks.key == "escape" {
            // Escape only leaves link-creation mode; it never closes the graph
            // tab (tabs are closed with Ctrl+W like everywhere else).
            let cancelled_draft = self
                .graph_views
                .borrow()
                .get(&tab_id)
                .is_some_and(|rc| rc.borrow_mut().cancel_link_draft());
            if cancelled_draft {
                cx.notify();
                return true;
            }
            return false;
        }

        let key = ks.key.as_str();
        let state_rc = self.graph_views.borrow().get(&tab_id).cloned();
        if let Some(rc) = state_rc {
            let (handled, next_scale) = {
                let mut st = rc.borrow_mut();
                if st.is_3d() {
                    let count = st.snapshot.nodes.len();
                    let ok = match key {
                        "0" => {
                            st.camera_3d.reset(count);
                            true
                        }
                        "+" | "=" => {
                            let center = (st.viewport.0 * 0.5, st.viewport.1 * 0.5);
                            st.camera_3d.zoom_at(center, 1.12);
                            true
                        }
                        "-" | "_" => {
                            let center = (st.viewport.0 * 0.5, st.viewport.1 * 0.5);
                            st.camera_3d.zoom_at(center, 1.0 / 1.12);
                            true
                        }
                        _ => false,
                    };
                    (ok, None)
                } else {
                    let scale = match key {
                        "0" => {
                            let vp = st.viewport;
                            st.camera.reset(vp);
                            Some(1.0)
                        }
                        "+" | "=" => {
                            let center = (st.viewport.0 * 0.5, st.viewport.1 * 0.5);
                            st.camera.zoom_at(center, 1.12);
                            Some(st.camera.target_scale)
                        }
                        "-" | "_" => {
                            let center = (st.viewport.0 * 0.5, st.viewport.1 * 0.5);
                            st.camera.zoom_at(center, 1.0 / 1.12);
                            Some(st.camera.target_scale)
                        }
                        _ => None,
                    };
                    (scale.is_some(), scale)
                }
            };
            if let Some(scale) = next_scale {
                self.state.session.graph_scale = scale;
            }
            if handled {
                cx.notify();
                return true;
            }
        }
        false
    }

    pub(crate) fn current_graph_target_scale(&self) -> Option<f32> {
        let views = self.graph_views.borrow();
        let active_leaf = self.state.workspace.active_leaf;
        if let Some(tab_id) = self
            .state
            .leaves
            .get(&active_leaf)
            .and_then(|l| l.active_tab())
            .filter(|t| matches!(t.content, TabContent::Graph))
            .map(|t| t.id)
        {
            if let Some(rc) = views.get(&tab_id) {
                return Some(rc.borrow().camera.target_scale);
            }
        }
        views.values().next().map(|rc| rc.borrow().camera.target_scale)
    }

    /// Filled search, filter and handshake fields of the active graph tab
    /// (or any open graph tab), persisted in the session on exit.
    pub(crate) fn current_graph_panel_state(&self) -> Option<GraphPanelState> {
        let views = self.graph_views.borrow();
        let active_leaf = self.state.workspace.active_leaf;
        let active = self
            .state
            .leaves
            .get(&active_leaf)
            .and_then(|l| l.active_tab())
            .filter(|t| matches!(t.content, TabContent::Graph))
            .map(|t| t.id)
            .and_then(|id| views.get(&id));
        let rc = active.or_else(|| views.values().next())?;
        let st = rc.borrow();

        let filter_fields = |queries: &[String], exact: &[bool], enabled: &[bool]| {
            queries
                .iter()
                .enumerate()
                .map(|(i, text)| GraphPanelField {
                    text: text.clone(),
                    exact: exact.get(i).copied().unwrap_or(false),
                    enabled: enabled.get(i).copied().unwrap_or(true),
                })
                .collect::<Vec<_>>()
        };

        Some(GraphPanelState {
            search: st
                .search
                .fields
                .iter()
                .map(GraphSearchField::to_panel_field)
                .collect(),
            search_enabled: st.search.enabled,
            search_visible: st.search.visible,
            search_collapsed: st.search.collapsed,
            filters: filter_fields(
                &st.filter_panel.config.queries,
                &st.filter_panel.config.query_exact,
                &st.filter_panel.config.query_enabled,
            ),
            filtering_enabled: st.filter_panel.config.enabled,
            filters_enabled: st.filter_panel.config.filters_enabled,
            filter_excludes: filter_fields(
                &st.filter_panel.config.exclude_queries,
                &st.filter_panel.config.exclude_exact,
                &st.filter_panel.config.exclude_enabled,
            ),
            filter_excludes_enabled: st.filter_panel.config.exclude_filters_enabled,
            handshake_enabled: st.handshake.enabled,
            handshake_from: GraphSearchField::to_panel_field_opt(&st.handshake.from),
            handshake_to: GraphSearchField::to_panel_field_opt(&st.handshake.to),
            handshake_excludes: st
                .handshake
                .exclude_fields
                .iter()
                .map(GraphSearchField::to_panel_field)
                .collect(),
        })
    }

    /// Persists the current tab's filled graph panels into the current
    /// vault's `.vault` folder. Called on exit and before switching vaults.
    pub(crate) fn save_graph_panels(&self) {
        if let (Some(root), Some(panels)) = (
            self.state.workspace_path.as_deref(),
            self.current_graph_panel_state(),
        ) {
            crate::views::graph::save_panels(root, &panels);
        }
    }

    fn graph_view_state(&self, tab_id: TabId) -> Rc<RefCell<GraphViewState>> {
        let mut map = self.graph_views.borrow_mut();
        if let Some(existing) = map.get(&tab_id) {
            return Rc::clone(existing);
        }
        let root = self
            .state
            .workspace_path
            .clone()
            .unwrap_or_else(|| PathBuf::from("."));
        let mut view_state = GraphViewState::new(&self.state.wiki_index, &root);
        view_state.camera = crate::graph::GraphCamera::with_scale(self.state.session.graph_scale);
        view_state.set_3d_mode(self.config.ui.graph_3d_mode);
        view_state.apply_display_params(self.config.ui.graph_params, false);
        let panels =
            crate::views::graph::load_panels(self.state.workspace_path.as_deref());
        view_state.restore_panels(&self.state.wiki_index, &root, &panels);
        let state = Rc::new(RefCell::new(view_state));
        map.insert(tab_id, Rc::clone(&state));
        state
    }

    pub(crate) fn render_graph_tab(
        &self,
        tab_id: TabId,
        leaf_id: LeafId,
        is_leaf_active: bool,
        theme: &Theme,
        window: &mut Window,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let state_rc = self.graph_view_state(tab_id);
        let root = self
            .state
            .workspace_path
            .clone()
            .unwrap_or_else(|| PathBuf::from("."));
        let now = Instant::now();

        let (cursor, unresolved_badge, draft_badge, notice_badge, zoom_pct, is_3d, keep_animating) = {
            let mut st = state_rc.borrow_mut();
            st.sync(&self.state.wiki_index, &root, now);
            st.common_dash_enabled = self.config.ui.graph_animate_common_links;
            st.link_direction_markers_enabled = self.config.ui.graph_link_direction_markers;
            st.set_3d_mode(self.config.ui.graph_3d_mode);
            st.set_hovered_sidebar_entry(
                self.hovered_sidebar_entry
                    .as_ref()
                    .map(|(path, is_folder)| (path.as_path(), *is_folder)),
            );
            // The search fields need a focus handle and a text buffer; create
            // them once per graph tab, restoring saved queries if any.
            if st.search.fields.is_empty() {
                if let Some(pending) = st.search.pending.take() {
                    for value in pending {
                        st.search.fields.push(
                            crate::views::graph::GraphSearchField::from_panel_field(
                                cx.focus_handle(),
                                value,
                            ),
                        );
                    }
                }
                if st.search.fields.is_empty() {
                    let handle = cx.focus_handle();
                    st.search
                        .fields
                        .push(crate::views::graph::GraphSearchField::new(handle));
                }
                st.refresh_search();
            }
            let keep_animating = st.step(now);
            let cursor = st.cursor_style();
            let zoom_pct = st.zoom_pct();
            let is_3d = st.is_3d();

            let unresolved_badge = if st.drag.is_none() && st.link_draft.is_none() {
                st.hover.and_then(|idx| {
                    let node = st.snapshot.nodes.get(idx as usize)?;
                    if node.kind != NodeKind::Unresolved {
                        return None;
                    }
                    let (screen, r) = st.node_screen_pos_and_radius(idx as usize)?;
                    Some((
                        screen.0 + r + 8.0,
                        (screen.1 - 12.0).max(8.0),
                        node.title.clone(),
                    ))
                })
            } else {
                None
            };

            let draft_badge = st.link_draft.and_then(|draft| {
                let src = st.snapshot.nodes.get(draft.source as usize)?.title.clone();
                let dst = draft
                    .target
                    .and_then(|t| st.snapshot.nodes.get(t as usize))
                    .map(|n| n.title.clone());
                Some((src, dst))
            });

            // The "link created" badge lives for a limited time; hide it and
            // stop the animation loop once it expires.
            let notice_active = st
                .link_notice
                .as_ref()
                .is_some_and(|n| !n.is_expired(now));
            if !notice_active {
                st.link_notice = None;
            }
            let notice_badge = notice_active.then(|| {
                let n = st.link_notice.as_ref().expect("checked above");
                (n.message.clone(), n.seconds_left(now))
            });
            let keep_animating = keep_animating || notice_active;

            (cursor, unresolved_badge, draft_badge, notice_badge, zoom_pct, is_3d, keep_animating)
        };

        if keep_animating {
            window.request_animation_frame();
        }

    let down_rc = Rc::clone(&state_rc);
    let right_down_rc = Rc::clone(&state_rc);
    let mid_down_rc = Rc::clone(&state_rc);
    let move_rc = Rc::clone(&state_rc);
    let up_rc = Rc::clone(&state_rc);
    let up_out_rc = Rc::clone(&state_rc);
    let right_up_rc = Rc::clone(&state_rc);
    let right_up_out_rc = Rc::clone(&state_rc);
    let mid_up_rc = Rc::clone(&state_rc);
    let mid_up_out_rc = Rc::clone(&state_rc);
    let wheel_rc = Rc::clone(&state_rc);
    let leave_rc = Rc::clone(&state_rc);
    let undo_rc = Rc::clone(&state_rc);

        let mut container = div()
            .id(gpui::ElementId::Name(format!("graph-view-{}", tab_id.0).into()))
            .relative()
            .flex_1()
            .w_full()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .bg(theme.bg_editor)
            .cursor(cursor)
            // The graph pane owns the app focus handle while it is visible, so
            // Escape (cancel a link draft / close the node menu) and the zoom
            // keys reach `handle_graph_key` without an editor tab rendered.
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if this.handle_graph_key(event, window, cx) {
                    cx.stop_propagation();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    if !is_leaf_active {
                        this.switch_to_leaf(leaf_id, window, cx);
                    }
                    window.focus(&this.focus_handle);
                    this.graph_search_blink.disable(cx);
                    let action = {
                        let mut st = down_rc.borrow_mut();
                        let local = (
                            f32::from(event.position.x) - st.origin.0,
                            f32::from(event.position.y) - st.origin.1,
                        );
                        if event.click_count >= 2 && !event.modifiers.shift {
                            st.on_double_click(local)
                        } else {
                            st.on_mouse_down_with_alt(
                                local,
                                MouseButton::Left,
                                event.modifiers.shift,
                                event.modifiers.alt,
                            );
                            GraphAction::None
                        }
                    };
                    if action != GraphAction::None {
                        this.handle_graph_action(tab_id, action, window, cx);
                    } else {
                        cx.notify();
                    }
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    if !is_leaf_active {
                        this.switch_to_leaf(leaf_id, window, cx);
                    }
                    window.focus(&this.focus_handle);
                    this.graph_search_blink.disable(cx);
                    let pan_started = {
                        let mut st = right_down_rc.borrow_mut();
                        if st.is_3d() {
                            let local = (
                                f32::from(event.position.x) - st.origin.0,
                                f32::from(event.position.y) - st.origin.1,
                            );
                            if st.hit_test(local).is_none() && st.hit_test_edge(local).is_none() {
                                st.on_mouse_down_with_alt(local, MouseButton::Right, false, false);
                                true
                            } else {
                                false
                            }
                        } else {
                            false
                        }
                    };
                    if pan_started {
                        cx.notify();
                    } else {
                        this.open_graph_context_menu_at(
                            tab_id,
                            f32::from(event.position.x),
                            f32::from(event.position.y),
                            cx,
                        );
                    }
                }),
            )
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    if !is_leaf_active {
                        this.switch_to_leaf(leaf_id, window, cx);
                    }
                    window.focus(&this.focus_handle);
                    this.graph_search_blink.disable(cx);
                    {
                        let mut st = mid_down_rc.borrow_mut();
                        let local = (
                            f32::from(event.position.x) - st.origin.0,
                            f32::from(event.position.y) - st.origin.1,
                        );
                        st.on_mouse_down_with_alt(local, MouseButton::Middle, false, false);
                    }
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(move |_this, event: &MouseMoveEvent, _window, cx| {
                let changed = {
                    let mut st = move_rc.borrow_mut();
                    if st.update_active_slider(f32::from(event.position.x)) {
                        true
                    } else {
                        let local = (
                            f32::from(event.position.x) - st.origin.0,
                            f32::from(event.position.y) - st.origin.1,
                        );
                        st.on_mouse_move(local)
                    }
                };
                if changed {
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseUpEvent, window, cx| {
                    if let Some(params) = up_rc.borrow_mut().finish_active_slider() {
                        this.persist_graph_params(params, cx);
                        return;
                    }
                    let action = {
                        let mut st = up_rc.borrow_mut();
                        let local = (
                            f32::from(event.position.x) - st.origin.0,
                            f32::from(event.position.y) - st.origin.1,
                        );
                        st.on_mouse_up(local, MouseButton::Left)
                    };
                    this.handle_graph_action(tab_id, action, window, cx);
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseUpEvent, window, cx| {
                    if let Some(params) = up_out_rc.borrow_mut().finish_active_slider() {
                        this.persist_graph_params(params, cx);
                        return;
                    }
                    let action = {
                        let mut st = up_out_rc.borrow_mut();
                        let local = (
                            f32::from(event.position.x) - st.origin.0,
                            f32::from(event.position.y) - st.origin.1,
                        );
                        st.on_mouse_up(local, MouseButton::Left)
                    };
                    this.handle_graph_action(tab_id, action, window, cx);
                }),
            )
            .on_mouse_up(
                MouseButton::Right,
                cx.listener(move |_this, event: &MouseUpEvent, _window, cx| {
                    let mut st = right_up_rc.borrow_mut();
                    let local = (
                        f32::from(event.position.x) - st.origin.0,
                        f32::from(event.position.y) - st.origin.1,
                    );
                    st.on_mouse_up(local, MouseButton::Right);
                    cx.notify();
                }),
            )
            .on_mouse_up_out(
                MouseButton::Right,
                cx.listener(move |_this, event: &MouseUpEvent, _window, cx| {
                    let mut st = right_up_out_rc.borrow_mut();
                    let local = (
                        f32::from(event.position.x) - st.origin.0,
                        f32::from(event.position.y) - st.origin.1,
                    );
                    st.on_mouse_up(local, MouseButton::Right);
                    cx.notify();
                }),
            )
            .on_mouse_up(
                MouseButton::Middle,
                cx.listener(move |_this, event: &MouseUpEvent, _window, cx| {
                    let mut st = mid_up_rc.borrow_mut();
                    let local = (
                        f32::from(event.position.x) - st.origin.0,
                        f32::from(event.position.y) - st.origin.1,
                    );
                    st.on_mouse_up(local, MouseButton::Middle);
                    cx.notify();
                }),
            )
            .on_mouse_up_out(
                MouseButton::Middle,
                cx.listener(move |_this, event: &MouseUpEvent, _window, cx| {
                    let mut st = mid_up_out_rc.borrow_mut();
                    let local = (
                        f32::from(event.position.x) - st.origin.0,
                        f32::from(event.position.y) - st.origin.1,
                    );
                    st.on_mouse_up(local, MouseButton::Middle);
                    cx.notify();
                }),
            )
            .on_scroll_wheel(cx.listener(move |this, event: &ScrollWheelEvent, _window, cx| {
                let notches: f32 = match event.delta {
                    gpui::ScrollDelta::Lines(delta) => delta.y / 3.0,
                    gpui::ScrollDelta::Pixels(delta) => f32::from(delta.y) / 100.0,
                };
                if notches.abs() <= f32::EPSILON {
                    return;
                }
                let next_scale = {
                    let mut st = wheel_rc.borrow_mut();
                    let local = (
                        f32::from(event.position.x) - st.origin.0,
                        f32::from(event.position.y) - st.origin.1,
                    );
                    st.on_scroll_wheel(local, notches);
                    (!st.is_3d()).then_some(st.camera.target_scale)
                };
                if let Some(scale) = next_scale {
                    this.state.session.graph_scale = scale;
                }
                cx.notify();
            }))
            .on_hover(cx.listener(move |_this, hovered: &bool, _window, cx| {
                if !*hovered && leave_rc.borrow_mut().on_mouse_leave() {
                    cx.notify();
                }
            }))
            .child(graph_canvas(Rc::clone(&state_rc), theme.clone()));

        if let Some((x, y, title)) = unresolved_badge {
            let label = format!("{}: {}", self.t("graph.unresolved"), title);
            container = container.child(
                div()
                    .absolute()
                    .left(px(x))
                    .top(px(y))
                    .px(px(8.0))
                    .py(px(3.0))
                    .rounded_md()
                    .bg(theme.bg_card)
                    .border_1()
                    .border_color(theme.border)
                    .text_xs()
                    .text_color(theme.text_secondary)
                    .child(label),
            );
        }

        if let Some((src, dst)) = draft_badge {
            let msg = match dst {
                Some(target) => format!("{src} → {target}"),
                None => format!("{src} → {}", self.t("graph.link_hint")),
            };
            container = container.child(
                div()
                    .absolute()
                    .left(px(12.0))
                    .bottom(px(12.0))
                    .px(px(10.0))
                    .py(px(4.0))
                    .rounded_md()
                    .bg(theme.bg_card)
                    .border_1()
                    .border_color(theme.accent)
                    .text_xs()
                    .text_color(theme.text_primary)
                    .child(msg),
            );
        }

        if let Some((msg, secs_left)) = notice_badge {
            let undo_label = format!("{} ({secs_left})", self.t("graph.undo"));
            container = container.child(
                div()
                    .id(gpui::ElementId::Name(
                        format!("graph-link-notice-{}", tab_id.0).into(),
                    ))
                    .absolute()
                    .left(px(12.0))
                    .bottom(px(12.0))
                    .flex()
                    .items_center()
                    .gap_2()
                    // Keep graph pan and leaf switching away from the badges.
                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    .child(
                        div()
                            .px(px(10.0))
                            .py(px(4.0))
                            .rounded_md()
                            .bg(theme.bg_card)
                            .border_1()
                            .border_color(theme.accent)
                            .text_xs()
                            .text_color(theme.text_primary)
                            .child(msg),
                    )
                    .child(
                        div()
                            .id(gpui::ElementId::Name(
                                format!("graph-link-undo-{}", tab_id.0).into(),
                            ))
                            .text_xs()
                            .text_color(theme.text_secondary)
                            .cursor_pointer()
                            .hover(|s| s.text_color(theme.text_primary))
                            .child(undo_label)
                            .on_click(cx.listener(move |this, _, _window, cx| {
                                let notice = undo_rc.borrow_mut().link_notice.take();
                                if let Some(n) = notice {
                                    this.undo_graph_link(n.undo, cx);
                                }
                            })),
                    ),
            );
        }

        container = container.child(self.render_graph_settings_panel(
            tab_id,
            Rc::clone(&state_rc),
            theme,
            cx,
        ));

        container = container.child(
            div()
                .absolute()
                .right(px(12.0))
                .top(px(12.0))
                .flex()
                .flex_row()
                .items_start()
                .gap(px(8.0))
                .child(self.render_graph_filter_panel(
                    tab_id,
                    Rc::clone(&state_rc),
                    theme,
                    window,
                    cx,
                ))
                .child(self.render_graph_handshake_panel(
                    tab_id,
                    Rc::clone(&state_rc),
                    theme,
                    window,
                    cx,
                ))
                .child(self.render_graph_search_panel(
                    tab_id,
                    Rc::clone(&state_rc),
                    theme,
                    window,
                    cx,
                )),
        );

        container = container.child(self.render_graph_bottom_pills(
            tab_id,
            state_rc,
            is_3d,
            zoom_pct,
            theme,
            cx,
        ));

        container
    }

    fn handle_graph_action(
        &mut self,
        tab_id: TabId,
        action: GraphAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match action {
            GraphAction::None => cx.notify(),
            GraphAction::ResetCamera => {
                let is_3d = self
                    .graph_views
                    .borrow()
                    .get(&tab_id)
                    .is_some_and(|rc| rc.borrow().is_3d());
                if !is_3d {
                    self.state.session.graph_scale = 1.0;
                }
                cx.notify();
            }
            GraphAction::Open(path) => {
                if path.exists() {
                    self.select_note(path, true, window, cx);
                }
            }
            GraphAction::CreateLink { source, target } => {
                self.apply_graph_link_to_source_note(tab_id, source, target, cx);
            }
        }
    }

    fn apply_graph_link_to_source_note(
        &mut self,
        tab_id: TabId,
        source_idx: u32,
        target_idx: u32,
        cx: &mut Context<Self>,
    ) {
        let state_rc = {
            let map = self.graph_views.borrow();
            map.get(&tab_id).cloned()
        };
        let Some(rc) = state_rc else {
            return;
        };

        let (source_rel, source_abs, target_rel, source_title, target_title) = {
            let st = rc.borrow();
            let Some(src) = st.snapshot.nodes.get(source_idx as usize) else {
                return;
            };
            let Some(dst) = st.snapshot.nodes.get(target_idx as usize) else {
                return;
            };
            let Some(src_abs) = src.path.clone() else {
                return;
            };
            if dst.kind != NodeKind::Note {
                return;
            }
            (
                src.id.clone(),
                src_abs,
                dst.id.clone(),
                src.title.clone(),
                dst.title.clone(),
            )
        };

        let targets = self.state.wiki_index.vault_targets();
        let default_key = default_link_property_key(&self.config.ui.language);
        let mut updated_ok = false;
        let mut already_exists = false;
        let mut undo_data: Option<LinkUndo> = None;

        if let Some(doc_id) = self
            .state
            .find_document_by_path(&source_abs)
            .filter(|id| self.state.documents.contains_key(id))
        {
            let mut props = self
                .state
                .documents
                .get(&doc_id)
                .and_then(parse_frontmatter_from_doc)
                .map(|b| b.properties)
                .unwrap_or_default();
            let original_props = props.clone();

            if !add_link_to_properties(
                &mut props,
                default_key,
                &source_rel,
                &target_rel,
                Some(&targets),
            ) {
                already_exists = true;
            } else {
                let edit = self
                    .state
                    .documents
                    .get(&doc_id)
                    .map(|doc| build_frontmatter_edit(doc, &props));
                if let Some((range, replacement)) = edit {
                    if !range.is_empty() || !replacement.is_empty() {
                        if self.apply_document_frontmatter(doc_id, range, replacement) {
                            self.state.wiki_index.update_paths(vec![source_abs.clone()]);
                            updated_ok = true;
                            undo_data = Some(LinkUndo::Document {
                                doc_id,
                                path: source_abs.clone(),
                                original_props,
                            });
                        }
                    }
                }
            }
        } else if let Ok(text) = std::fs::read_to_string(&source_abs) {
            let original_text = text.clone();
            if let Some(updated) = crate::graph::links::add_link_to_markdown_text(
                &text,
                default_key,
                &source_rel,
                &target_rel,
                Some(&targets),
            ) {
                if crate::save_manager::safe_write(&source_abs, &updated).is_ok() {
                    self.state.wiki_index.update_paths(vec![source_abs.clone()]);
                    updated_ok = true;
                    undo_data = Some(LinkUndo::File {
                        path: source_abs.clone(),
                        original_text,
                    });
                }
            } else {
                already_exists = true;
            }
        }

        if updated_ok {
            let mut st = rc.borrow_mut();
            st.add_edge_optimistic(source_idx, target_idx);
            st.sim.reheat(REHEAT_ALPHA);
            st.link_notice = Some(LinkNotice {
                message: format!(
                    "{}: {} → {}",
                    self.t("graph.link_created"),
                    source_title,
                    target_title
                ),
                undo: undo_data.expect("updated_ok implies an undo payload"),
                created_at: Instant::now(),
            });
            self.state.status_text = format!("{}: {}", self.t("graph.link_added"), target_title);
        } else if already_exists {
            let mut st = rc.borrow_mut();
            st.add_edge_optimistic(source_idx, target_idx);
            self.state.status_text = format!("{}: {}", self.t("graph.link_exists"), target_title);
        }
        cx.notify();
    }

    /// Applies a frontmatter replacement to an open document and persists it.
    /// Shared by link creation and its undo.
    fn apply_document_frontmatter(
        &mut self,
        doc_id: DocumentId,
        range: Range<usize>,
        replacement: String,
    ) -> bool {
        let range_start = range.start;
        let range_end = range.end;
        let repl_len = replacement.len();
        let edit_res = self.state.documents.get_mut(&doc_id).map(|doc| {
            let removed = doc.slice_to_string(range_start..range_end);
            doc.record_change(range_start, removed, replacement, range_start, range_start, None)
        });
        if let Some((_, note_edit, edit_event)) = edit_res {
            for view in self.state.views.values_mut() {
                if view.doc_id == doc_id {
                    view.visual_cache_dirty = true;
                    if view.cursor_offset >= range_end {
                        view.cursor_offset =
                            view.cursor_offset - (range_end - range_start) + repl_len;
                    }
                }
            }
            self.state.dispatch_edit_event(&edit_event, &note_edit);
            self.properties_state.doc_cache.borrow_mut().take();
            self.state.save_document(doc_id);
            return true;
        }
        false
    }

    /// Reverts a graph link operation within the notice's lifetime: restores
    /// the source note's previous frontmatter (open document) or the full-text
    /// snapshots captured before a deletion (open documents and closed files).
    fn undo_graph_link(&mut self, undo: LinkUndo, cx: &mut Context<Self>) {
        match undo {
            LinkUndo::Document {
                doc_id,
                path,
                original_props,
            } => {
                let edit = self
                    .state
                    .documents
                    .get(&doc_id)
                    .map(|doc| build_frontmatter_edit(doc, &original_props));
                if let Some((range, replacement)) = edit {
                    if !range.is_empty() || !replacement.is_empty() {
                        if self.apply_document_frontmatter(doc_id, range, replacement) {
                            self.state.wiki_index.update_paths(vec![path]);
                            self.state.status_text = self.t("graph.link_removed");
                        }
                    }
                }
            }
            LinkUndo::File { path, original_text } => {
                if crate::save_manager::safe_write(&path, &original_text).is_ok() {
                    self.state.wiki_index.update_paths(vec![path]);
                    self.state.status_text = self.t("graph.link_removed");
                }
            }
            LinkUndo::Restore(snapshots) => {
                let mut paths = Vec::with_capacity(snapshots.len());
                for snapshot in snapshots {
                    paths.push(snapshot.path.clone());
                    if let Some(doc_id) = snapshot.doc_id {
                        if self.restore_document_text(doc_id, &snapshot.original_text) {
                            continue;
                        }
                    }
                    let _ =
                        crate::save_manager::safe_write(&snapshot.path, &snapshot.original_text);
                }
                self.state.wiki_index.update_paths(paths);
                self.state.status_text = self.t("graph.links_restored");
            }
        }
        cx.notify();
    }

    /// Restores an open document to a full-text snapshot taken before a link
    /// deletion, recorded and saved like a normal edit.
    fn restore_document_text(&mut self, doc_id: DocumentId, original_text: &str) -> bool {
        let Some(current) = self.state.documents.get(&doc_id).map(|doc| doc.content()) else {
            return false;
        };
        if current == original_text {
            return true;
        }
        let edit_res = self.state.documents.get_mut(&doc_id).map(|doc| {
            doc.record_change(0, current, original_text.to_string(), 0, 0, None)
        });
        let Some((_, note_edit, edit_event)) = edit_res else {
            return false;
        };
        for view in self.state.views.values_mut() {
            if view.doc_id == doc_id {
                view.visual_cache_dirty = true;
            }
        }
        self.state.dispatch_edit_event(&edit_event, &note_edit);
        self.properties_state.doc_cache.borrow_mut().take();
        self.state.save_document(doc_id);
        true
    }
}
