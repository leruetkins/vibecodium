//! Collapsible handshake panel: indirect routes ("handshakes") between two
//! notes. Every note and link on a listed route stays highlighted while the
//! rest of the graph fades, like the search panel does for matching notes.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use gpui::{
    div, point, prelude::*, px, AnyElement, Context, CursorStyle, ElementId, FocusHandle,
    IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, ShapedLine, Subscription, Window,
};

use crate::graph::HandshakeRoute;
use crate::i18n::plural_form;
use crate::icons;
use crate::theme::Theme;
use crate::views::app_view::AppView;
use crate::views::scrollbar::{overlay_scrollbar, ScrollbarGeometry, ScrollbarStyle};
use crate::views::settings_view::{
    render_stepper_control, render_toggle_switch_with_theme,
};
use crate::views::tab_list::{cursor_target_offset, MIN_MOVE, MIN_SCROLL_RANGE};
use crate::workspace::TabId;

use super::search_panel::{graph_search_blink, GraphBlurSlot, GraphTextFieldTarget};
use super::{GraphSearchField, GraphViewState, GRAPH_PANEL_BUTTON};

/// Bounds of the two adjustable limits.
pub(crate) const HANDSHAKE_MIN_DEPTH: usize = 2;
pub(crate) const HANDSHAKE_MAX_DEPTH: usize = 20;
pub(crate) const HANDSHAKE_MIN_ROUTES: usize = 1;
pub(crate) const HANDSHAKE_MAX_ROUTES: usize = 20;

/// Maximum number of stacked exclusion fields.
const MAX_HANDSHAKE_EXCLUDES: usize = 10;

/// Scrollbar lane of the handshake panel: the track sits in the panel's right
/// padding (the panel is inset by 10 px), so it never covers the route rows.
const HANDSHAKE_SCROLLBAR_STYLE: ScrollbarStyle = ScrollbarStyle {
    track_w: 10.0,
    thumb_w: 5.0,
    thumb_w_active: 6.0,
    thumb_inset: 2.0,
    min_thumb_h: 24.0,
    track_right_offset: -10.0,
};

const DEFAULT_DEPTH: usize = 10;
const DEFAULT_ROUTES: usize = 10;

/// One listed route card. `index` is the route's position in `routes`, which
/// the graph spotlight relies on; the rest drives the card's labels.
struct HandshakeRow {
    index: usize,
    from: String,
    to: String,
    handshakes: usize,
    key: String,
    pinned: bool,
}

/// State of one graph tab's handshake panel.
pub(crate) struct GraphHandshakeState {
    pub(crate) visible: bool,
    pub(crate) collapsed: bool,
    /// Source and target note fields (labelled A and B in the panel).
    pub(crate) from: Option<GraphSearchField>,
    pub(crate) to: Option<GraphSearchField>,
    /// Notes barred from every route: their matches are removed from the
    /// endpoints and from the paths between them.
    pub(crate) exclude_fields: Vec<GraphSearchField>,
    /// Endpoint values loaded from the session, applied when the fields are
    /// first created (creating fields needs focus handles from the view).
    pub(crate) pending_from: Option<super::GraphPanelField>,
    pub(crate) pending_to: Option<super::GraphPanelField>,
    /// Exclusion values loaded from the session.
    pub(crate) pending_excludes: Option<Vec<super::GraphPanelField>>,
    /// Maximum number of links in one listed route.
    pub(crate) max_handshakes: usize,
    /// Maximum number of routes listed in the panel.
    pub(crate) max_routes: usize,
    pub(crate) routes: Vec<HandshakeRoute>,
    /// Found-routes list collapsed by its own arrow, independent of the panel.
    pub(crate) list_collapsed: bool,
    /// List the routes by descending handshake count instead of discovery
    /// order (shortest routes first).
    pub(crate) sort_desc: bool,
    /// Master switch for the panel's effect on the graph. Turning it off keeps
    /// the endpoints, routes and pins but stops the spotlight.
    pub(crate) enabled: bool,
    /// Route display keys pinned by the user. While any pin matches a current
    /// route, only the pinned routes are listed and lit on the graph.
    pub(crate) pinned: HashSet<String>,
    /// Index of the route row currently hovered in the list; while set, only
    /// that route's notes and links stay lit on the graph.
    pub(crate) hovered_route: Option<usize>,
    /// Always-visible route titles, keyed by node index.
    pub(crate) label_cache: HashMap<u32, ShapedLine>,
    /// A/B letters above the route endpoints, keyed by node index.
    pub(crate) letter_cache: HashMap<u32, ShapedLine>,
    pub(crate) blur_subscription: Option<Subscription>,
}

impl Default for GraphHandshakeState {
    fn default() -> Self {
        Self {
            visible: false,
            collapsed: false,
            from: None,
            to: None,
            exclude_fields: Vec::new(),
            pending_from: None,
            pending_to: None,
            pending_excludes: None,
            max_handshakes: DEFAULT_DEPTH,
            max_routes: DEFAULT_ROUTES,
            routes: Vec::new(),
            list_collapsed: false,
            sort_desc: false,
            enabled: true,
            pinned: HashSet::new(),
            hovered_route: None,
            label_cache: HashMap::new(),
            letter_cache: HashMap::new(),
            blur_subscription: None,
        }
    }
}

impl GraphHandshakeState {
    /// Ensures both endpoints and the first exclusion field exist. Returns
    /// true when session-restored values were applied, so the caller can
    /// recompute the routes.
    fn ensure_fields(&mut self, make: impl Fn() -> FocusHandle) -> bool {
        let mut restored = false;
        if self.from.is_none() {
            self.from = Some(match self.pending_from.take() {
                Some(value) => {
                    restored = true;
                    GraphSearchField::from_panel_field(make(), value)
                }
                None => GraphSearchField::new(make()),
            });
        }
        if self.to.is_none() {
            self.to = Some(match self.pending_to.take() {
                Some(value) => {
                    restored = true;
                    GraphSearchField::from_panel_field(make(), value)
                }
                None => GraphSearchField::new(make()),
            });
        }
        if self.exclude_fields.is_empty() {
            if let Some(values) = self.pending_excludes.take() {
                restored = true;
                for value in values {
                    self.exclude_fields
                        .push(GraphSearchField::from_panel_field(make(), value));
                }
            }
            if self.exclude_fields.is_empty() {
                self.exclude_fields.push(GraphSearchField::new(make()));
            }
        }
        restored
    }

    /// Appends an exclusion field; a given `title` pre-fills it as an
    /// exact-title exclusion. Returns false when the cap is reached.
    fn push_exclude(&mut self, handle: FocusHandle, title: Option<&str>) -> bool {
        if self.exclude_fields.len() >= MAX_HANDSHAKE_EXCLUDES {
            return false;
        }
        let mut field = GraphSearchField::new(handle);
        if let Some(title) = title {
            field.input.set_text(title.to_owned());
            field.exact_title = true;
        }
        self.exclude_fields.push(field);
        true
    }

    fn field_text(field: &Option<GraphSearchField>) -> String {
        field
            .as_ref()
            .map(|field| field.input.text().trim().to_string())
            .unwrap_or_default()
    }

    /// True when at least one endpoint has a query.
    pub(crate) fn any_query(&self) -> bool {
        !Self::field_text(&self.from).is_empty() || !Self::field_text(&self.to).is_empty()
    }

    /// True when both endpoints have a query.
    pub(crate) fn both_queries(&self) -> bool {
        !Self::field_text(&self.from).is_empty() && !Self::field_text(&self.to).is_empty()
    }

    /// True when at least one exclusion field has a query.
    fn any_exclude_query(&self) -> bool {
        self.exclude_fields
            .iter()
            .any(|field| !field.input.text().trim().is_empty())
    }

    fn is_default(&self) -> bool {
        !self.any_query()
            && !self.any_exclude_query()
            && self.max_handshakes == DEFAULT_DEPTH
            && self.max_routes == DEFAULT_ROUTES
    }

    fn clear_filters(&mut self) {
        for field in [&mut self.from, &mut self.to].into_iter().flatten() {
            field.input.clear();
            field.hits.clear();
            field.exact_title = false;
        }
        for field in self.exclude_fields.iter_mut() {
            field.input.clear();
            field.hits.clear();
            field.exact_title = false;
        }
        self.routes.clear();
        self.pinned.clear();
        self.hovered_route = None;
        self.label_cache.clear();
        self.letter_cache.clear();
        self.max_handshakes = DEFAULT_DEPTH;
        self.max_routes = DEFAULT_ROUTES;
    }

    pub(crate) fn release_memory(&mut self) {
        self.routes.clear();
        self.routes.shrink_to_fit();
        self.pinned.clear();
        self.pinned.shrink_to_fit();
        self.label_cache.clear();
        self.label_cache.shrink_to_fit();
        self.letter_cache.clear();
        self.letter_cache.shrink_to_fit();
        self.blur_subscription = None;
        for field in [&mut self.from, &mut self.to]
            .into_iter()
            .flatten()
            .chain(self.exclude_fields.iter_mut())
        {
            field.hits.clear();
            field.hits.shrink_to_fit();
        }
    }
}

impl GraphViewState {
    /// Recomputes the endpoint matches and the indirect routes between them.
    pub(crate) fn refresh_handshake(&mut self) {
        self.handshake.label_cache.clear();
        self.handshake.letter_cache.clear();
        self.handshake.routes.clear();
        self.handshake.hovered_route = None;

        let titles: Vec<String> = self
            .snapshot
            .nodes
            .iter()
            .map(|node| node.title.to_lowercase())
            .collect();
        let from_hits = self
            .handshake
            .from
            .as_ref()
            .map(|field| super::matching_nodes(&titles, field.input.text(), field.exact_title))
            .unwrap_or_default();
        let to_hits = self
            .handshake
            .to
            .as_ref()
            .map(|field| super::matching_nodes(&titles, field.input.text(), field.exact_title))
            .unwrap_or_default();
        if let Some(field) = self.handshake.from.as_mut() {
            field.hits = from_hits.clone();
        }
        if let Some(field) = self.handshake.to.as_mut() {
            field.hits = to_hits.clone();
        }

        // Every exclusion field's matches are barred from the routes.
        let mut excluded: std::collections::HashSet<u32> = std::collections::HashSet::new();
        for field in self.handshake.exclude_fields.iter_mut() {
            let hits = super::matching_nodes(&titles, field.input.text(), field.exact_title);
            excluded.extend(hits.iter().copied());
            field.hits = hits;
        }

        if from_hits.is_empty() || to_hits.is_empty() {
            self.handshake.pinned.clear();
            return;
        }

        let mut from: Vec<u32> = from_hits.into_iter().collect();
        let mut to: Vec<u32> = to_hits.into_iter().collect();
        from.sort_unstable();
        to.sort_unstable();
        self.handshake.routes = self.snapshot.handshake_routes(
            &from,
            &to,
            &excluded,
            self.handshake.max_handshakes,
            self.handshake.max_routes,
        );
        // Drop pins whose route no longer exists after the recomputation.
        let valid: HashSet<String> = self
            .handshake
            .routes
            .iter()
            .map(|route| self.handshake_route_key(route))
            .collect();
        self.handshake.pinned.retain(|key| valid.contains(key));
    }

    /// Display key of a route: its note titles joined with an arrow. It stays
    /// stable across recomputation, so it identifies a pinned route.
    pub(crate) fn handshake_route_key(&self, route: &HandshakeRoute) -> String {
        route
            .nodes
            .iter()
            .filter_map(|&idx| self.snapshot.nodes.get(idx as usize))
            .map(|node| node.title.as_str())
            .collect::<Vec<_>>()
            .join(" → ")
    }

    /// Indices into `routes` that stay lit on the graph. The list itself keeps
    /// showing every route so more pins can be added. With no pins this is
    /// every route; with pins it is the pinned subset, or every route again
    /// when none of the pins match a current route.
    pub(crate) fn handshake_highlighted_routes(&self) -> Vec<usize> {
        let total = self.handshake.routes.len();
        if self.handshake.pinned.is_empty() {
            return (0..total).collect();
        }
        let listed: Vec<usize> = (0..total)
            .filter(|&index| {
                self.handshake.pinned.contains(&self.handshake_route_key(
                    &self.handshake.routes[index],
                ))
            })
            .collect();
        if listed.is_empty() {
            (0..total).collect()
        } else {
            listed
        }
    }

    /// Sets one endpoint of the handshake panel to `title` and re-runs the
    /// route search. Used by the graph node context menu.
    pub(crate) fn fill_handshake_endpoint(&mut self, in_field_a: bool, title: &str) {
        self.handshake.visible = true;
        self.handshake.collapsed = false;
        let field = if in_field_a {
            self.handshake.from.as_mut()
        } else {
            self.handshake.to.as_mut()
        };
        if let Some(field) = field {
            field.input.set_text(title.to_owned());
        }
        self.refresh_handshake();
    }

    /// True while the handshake panel spotlights its notes: the matches of
    /// either endpoint while the panel is open, and the listed routes once
    /// they are found (even after the panel is collapsed or closed).
    pub(crate) fn handshake_active(&self) -> bool {
        self.handshake.enabled
            && (!self.handshake.routes.is_empty()
                || (self.handshake.visible && self.handshake.any_query()))
    }

    /// Node mask of every note the handshake panel keeps lit: the matches of
    /// either endpoint and every note on a highlighted route. While a route row
    /// in the list is hovered, only that route's notes stay lit.
    pub(crate) fn handshake_node_mask(&self) -> Vec<bool> {
        let mut mask = vec![false; self.snapshot.nodes.len()];
        if !self.handshake.enabled {
            return mask;
        }
        if let Some(route) = self
            .handshake
            .hovered_route
            .and_then(|index| self.handshake.routes.get(index))
        {
            for &idx in &route.nodes {
                if let Some(slot) = mask.get_mut(idx as usize) {
                    *slot = true;
                }
            }
            return mask;
        }
        for field in [self.handshake.from.as_ref(), self.handshake.to.as_ref()]
            .into_iter()
            .flatten()
        {
            for &idx in &field.hits {
                if let Some(slot) = mask.get_mut(idx as usize) {
                    *slot = true;
                }
            }
        }
        for index in self.handshake_highlighted_routes() {
            for &idx in &self.handshake.routes[index].nodes {
                if let Some(slot) = mask.get_mut(idx as usize) {
                    *slot = true;
                }
            }
        }
        mask
    }

    /// Links of the highlighted routes, normalized as `(min, max)` node pairs.
    /// While a route row in the list is hovered, only that route's links are
    /// returned.
    pub(crate) fn handshake_route_edges(&self) -> std::collections::HashSet<(u32, u32)> {
        let mut edges = std::collections::HashSet::new();
        if let Some(route) = self
            .handshake
            .hovered_route
            .and_then(|index| self.handshake.routes.get(index))
        {
            for pair in route.nodes.windows(2) {
                edges.insert((pair[0].min(pair[1]), pair[0].max(pair[1])));
            }
            return edges;
        }
        for index in self.handshake_highlighted_routes() {
            for pair in self.handshake.routes[index].nodes.windows(2) {
                edges.insert((pair[0].min(pair[1]), pair[0].max(pair[1])));
            }
        }
        edges
    }
}

impl AppView {
    /// Adds the note `node_id` to handshake field A (`in_field_a`) or B and
    /// opens the handshake panel.
    pub(crate) fn add_graph_node_to_handshake(
        &mut self,
        tab_id: TabId,
        node_id: &str,
        in_field_a: bool,
        cx: &mut Context<Self>,
    ) {
        let rc = self.graph_views.borrow().get(&tab_id).cloned();
        let Some(rc) = rc else {
            return;
        };
        let mut st = rc.borrow_mut();
        let Some(title) = st
            .snapshot
            .nodes
            .iter()
            .find(|node| node.id == node_id)
            .map(|node| node.title.clone())
        else {
            return;
        };
        st.handshake.ensure_fields(|| cx.focus_handle());
        st.fill_handshake_endpoint(in_field_a, &title);
        drop(st);
        cx.notify();
    }

    /// Adds the note `node_id` to the handshake exclusion list and opens the
    /// panel. The note's full title is pre-filled as an exact-title exclusion.
    pub(crate) fn add_graph_node_to_handshake_exclude(
        &mut self,
        tab_id: TabId,
        node_id: &str,
        cx: &mut Context<Self>,
    ) {
        let rc = self.graph_views.borrow().get(&tab_id).cloned();
        let Some(rc) = rc else {
            return;
        };
        let mut st = rc.borrow_mut();
        let Some(title) = st
            .snapshot
            .nodes
            .iter()
            .find(|node| node.id == node_id)
            .map(|node| node.title.clone())
        else {
            return;
        };
        st.handshake.visible = true;
        st.handshake.collapsed = false;
        st.handshake.ensure_fields(|| cx.focus_handle());
        let already = st
            .handshake
            .exclude_fields
            .iter()
            .any(|field| field.input.text().trim() == title);
        if !already {
            let empty = st
                .handshake
                .exclude_fields
                .iter_mut()
                .find(|field| field.input.text().trim().is_empty());
            match empty {
                Some(field) => {
                    field.input.set_text(title.clone());
                    field.exact_title = true;
                }
                None => {
                    st.handshake.push_exclude(cx.focus_handle(), Some(&title));
                }
            }
        }
        st.refresh_handshake();
        drop(st);
        cx.notify();
    }
}

impl AppView {
    /// Scrolls the handshake route list to `scroll_y` pixels from the top.
    pub(crate) fn set_handshake_scroll_top(&self, scroll_y: f32) {
        self.handshake_scroll_handle
            .set_offset(point(px(0.0), px(-scroll_y)));
    }

    /// Follows the pointer while the handshake list's overlay scrollbar thumb
    /// is being dragged.
    pub(crate) fn handle_handshake_scrollbar_drag(
        &mut self,
        pointer_y: f32,
        cx: &mut Context<Self>,
    ) {
        if !self.handshake_scrollbar_drag.active {
            return;
        }
        let style = ScrollbarStyle::default();
        let Some(geometry) =
            ScrollbarGeometry::from_handle(&self.handshake_scroll_handle, &style)
        else {
            return;
        };
        if geometry.apply_drag(
            &self.handshake_scroll_handle,
            &self.handshake_scrollbar_drag,
            pointer_y,
        ) {
            cx.notify();
        }
    }

    /// Renders the handshake panel (or its reopen button when closed).
    pub(crate) fn render_graph_handshake_panel(
        &self,
        tab_id: TabId,
        state_rc: Rc<RefCell<GraphViewState>>,
        theme: &Theme,
        window: &mut Window,
        cx: &Context<Self>,
    ) -> AnyElement {
        let (
            visible,
            collapsed,
            max_handshakes,
            max_routes,
            any_query,
            has_exclude,
            enabled,
            active,
            both_queries,
            exclude_count,
            list_collapsed,
            sort_desc,
            rows,
            max_list_h,
        ) = {
            let mut st = state_rc.borrow_mut();
            // Materialize the fields even while the panel is hidden. Saved
            // endpoints then restore their routes and spotlights right after
            // launch instead of waiting for the first left-click that opens
            // the panel; the hidden icon and right-click toggle see them too.
            if st.handshake.ensure_fields(|| cx.focus_handle()) {
                st.refresh_handshake();
            }
            let mut rows: Vec<HandshakeRow> = (0..st.handshake.routes.len())
                .into_iter()
                .filter_map(|index| {
                    let route = st.handshake.routes.get(index)?;
                    let titles: Vec<&str> = route
                        .nodes
                        .iter()
                        .filter_map(|&idx| {
                            st.snapshot.nodes.get(idx as usize).map(|n| n.title.as_str())
                        })
                        .collect();
                    if titles.len() < 2 {
                        return None;
                    }
                    let key = titles.join(" → ");
                    let pinned = st.handshake.pinned.contains(&key);
                    Some(HandshakeRow {
                        index,
                        from: titles.first()?.to_string(),
                        to: titles.last()?.to_string(),
                        handshakes: route.handshakes(),
                        key,
                        pinned,
                    })
                })
                .collect();
            if st.handshake.sort_desc {
                rows.sort_by(|a, b| b.handshakes.cmp(&a.handshakes));
            }
            // The scroll handle exposes the list viewport from the previous
            // layout: its top in window space and its visible height.
            let list_bounds = self.handshake_scroll_handle.bounds();
            let list_top = f32::from(list_bounds.origin.y);
            let pane_bottom = if st.viewport.1 > 0.0 {
                st.origin.1 + st.viewport.1
            } else {
                f32::from(window.viewport_size().height) - 28.0
            };
            // Smart list: show every route until the list reaches the bottom
            // of the graph pane, then scroll. The first frame has no measured
            // top yet and falls back to a modest height.
            let max_list_h = if list_top > 0.0 && pane_bottom > list_top {
                (pane_bottom - list_top - 12.0).max(120.0)
            } else {
                240.0
            };
            (
                st.handshake.visible,
                st.handshake.collapsed,
                st.handshake.max_handshakes,
                st.handshake.max_routes,
                st.handshake.any_query(),
                st.handshake.any_exclude_query(),
                st.handshake.enabled,
                st.handshake_active(),
                st.handshake.both_queries(),
                st.handshake.exclude_fields.len(),
                st.handshake.list_collapsed,
                st.handshake.sort_desc,
                rows,
                max_list_h,
            )
        };
        let is_default = {
            let st = state_rc.borrow();
            st.handshake.is_default()
        };
        let has_data = any_query || has_exclude || !rows.is_empty();

        if !visible {
            let rc = Rc::clone(&state_rc);
            let right_rc = Rc::clone(&state_rc);
            let marker = active;
            return div()
                .id(ElementId::Name(
                    format!("graph-handshake-open-{}", tab_id.0).into(),
                ))
                .w(px(GRAPH_PANEL_BUTTON))
                .h(px(GRAPH_PANEL_BUTTON))
                .flex()
                .items_center()
                .justify_center()
                .rounded_md()
                .bg(theme.bg_card)
                .border_1()
                .border_color(if marker {
                    theme.accent
                } else {
                    theme.border
                })
                .cursor(CursorStyle::PointingHand)
                .hover(|h| h.bg(theme.bg_hover))
                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                    cx.stop_propagation();
                })
                // Right click toggles the effect without opening the panel.
                .on_mouse_down(MouseButton::Right, cx.listener(move |_, _, _, cx| {
                    cx.stop_propagation();
                    {
                        let mut st = right_rc.borrow_mut();
                        st.handshake.enabled = !st.handshake.enabled;
                    }
                    cx.notify();
                }))
                .on_click(cx.listener(move |this, _, window, cx| {
                    {
                        let mut st = rc.borrow_mut();
                        st.handshake.visible = true;
                        st.handshake.collapsed = false;
                        if st.handshake.ensure_fields(|| cx.focus_handle()) {
                            st.refresh_handshake();
                        }
                    }
                    let focus = rc
                        .borrow()
                        .handshake
                        .from
                        .as_ref()
                        .and_then(|field| field.focus.clone());
                    if let Some(handle) = focus {
                        window.focus(&handle);
                        this.graph_search_blink.enable_view(graph_search_blink, cx);
                        this.graph_search_blink
                            .pause_and_show_view(graph_search_blink, cx);
                        this.arm_graph_search_blur(
                            super::search_panel::GraphBlurSlot::Handshake,
                            &rc,
                            &handle,
                            window,
                            cx,
                        );
                    }
                    cx.notify();
                }))
                .child(icons::icon(
                    icons::ICON_HANDSHAKE,
                    14.0,
                    if active {
                        theme.accent
                    } else if !enabled {
                        theme.text_muted
                    } else {
                        theme.text_secondary
                    },
                ))
                .into_any_element();
        }

        let title = if rows.is_empty() {
            self.t("graph.handshake_title")
        } else {
            format!("{} · {}", self.t("graph.handshake_title"), rows.len())
        };
        let chevron = if collapsed {
            icons::ICON_CHEVRON_RIGHT
        } else {
            icons::ICON_CHEVRON_DOWN
        };

        let collapse = self.graph_panel_icon_button(
            format!("graph-handshake-collapse-{}", tab_id.0),
            chevron,
            theme,
            cx,
            {
                let rc = Rc::clone(&state_rc);
                move |this, window, cx| {
                    let expanded = {
                        let mut st = rc.borrow_mut();
                        st.handshake.collapsed = !st.handshake.collapsed;
                        !st.handshake.collapsed
                    };
                    if expanded {
                        let focus = rc
                            .borrow()
                            .handshake
                            .from
                            .as_ref()
                            .and_then(|field| field.focus.clone());
                        if let Some(handle) = focus {
                            window.focus(&handle);
                            this.graph_search_blink.enable_view(graph_search_blink, cx);
                            this.graph_search_blink
                                .pause_and_show_view(graph_search_blink, cx);
                            this.arm_graph_search_blur(
                                super::search_panel::GraphBlurSlot::Handshake,
                                &rc,
                                &handle,
                                window,
                                cx,
                            );
                        }
                    } else {
                        this.graph_search_blink.disable(cx);
                        window.focus(&this.focus_handle);
                    }
                    cx.notify();
                }
            },
        );

        let mut panel = div()
            .id(ElementId::Name(
                format!("graph-handshake-panel-{}", tab_id.0).into(),
            ))
            .w(px(260.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .p(px(10.0))
            .bg(theme.bg_card)
            .border_1()
            .border_color(if active { theme.accent } else { theme.border })
            .rounded_lg()
            .shadow_xl()
            // Gray only a switched-off panel that still holds data.
            .opacity(if !enabled && has_data { 0.6 } else { 1.0 })
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                cx.stop_propagation();
            })
            .on_mouse_down(MouseButton::Right, |_, _, cx| {
                cx.stop_propagation();
            })
            .on_scroll_wheel(|_, _, cx| {
                cx.stop_propagation();
            })
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .child(collapse)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_sm()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(if active {
                                theme.accent
                            } else {
                                theme.text_primary
                            })
                            .child(title),
                    )
                    .child({
                        let power_rc = Rc::clone(&state_rc);
                        div()
                            .id(ElementId::Name(
                                format!("graph-handshake-power-{}", tab_id.0).into(),
                            ))
                            .flex()
                            .flex_shrink_0()
                            .cursor(CursorStyle::PointingHand)
                            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                cx.stop_propagation();
                            })
                            .on_click(cx.listener(move |_, _, _, cx| {
                                {
                                    let mut st = power_rc.borrow_mut();
                                    st.handshake.enabled = !st.handshake.enabled;
                                }
                                cx.notify();
                            }))
                            .child(render_toggle_switch_with_theme(enabled, theme))
                    })
                    .when(!is_default, |row| {
                        row.child(self.graph_panel_icon_button(
                            format!("graph-handshake-reset-{}", tab_id.0),
                            icons::ICON_REFRESH,
                            theme,
                            cx,
                            {
                                let rc = Rc::clone(&state_rc);
                                move |this, _, cx| {
                                    {
                                        let mut st = rc.borrow_mut();
                                        st.handshake.clear_filters();
                                        st.refresh_handshake();
                                    }
                                    this.graph_search_blink
                                        .pause_and_show_view(graph_search_blink, cx);
                                    cx.notify();
                                }
                            },
                        ))
                    })
                    .child(self.graph_panel_icon_button(
                        format!("graph-handshake-close-{}", tab_id.0),
                        icons::ICON_CLOSE,
                        theme,
                        cx,
                        {
                            let rc = Rc::clone(&state_rc);
                            move |this, window, cx| {
                                {
                                    let mut st = rc.borrow_mut();
                                    st.handshake.visible = false;
                                    st.handshake.collapsed = false;
                                    st.handshake.hovered_route = None;
                                }
                                this.graph_search_blink.disable(cx);
                                window.focus(&this.focus_handle);
                                cx.notify();
                            }
                        },
                    )),
            );

        if !collapsed {
            panel = panel
                .child(self.render_graph_text_field(
                    tab_id,
                    GraphTextFieldTarget::HandshakeFrom,
                    Rc::clone(&state_rc),
                    theme,
                    window,
                    cx,
                ))
                .child(self.render_graph_text_field(
                    tab_id,
                    GraphTextFieldTarget::HandshakeTo,
                    Rc::clone(&state_rc),
                    theme,
                    window,
                    cx,
                ))
                .child(self.render_handshake_limit(
                    format!("graph-handshake-depth-{}", tab_id.0),
                    "graph.handshake_max_handshakes",
                    max_handshakes,
                    HANDSHAKE_MIN_DEPTH,
                    HANDSHAKE_MAX_DEPTH,
                    HandshakeLimit::Depth,
                    Rc::clone(&state_rc),
                    theme,
                    cx,
                ))
                .child(self.render_handshake_limit(
                    format!("graph-handshake-routes-{}", tab_id.0),
                    "graph.handshake_max_routes",
                    max_routes,
                    HANDSHAKE_MIN_ROUTES,
                    HANDSHAKE_MAX_ROUTES,
                    HandshakeLimit::Routes,
                    Rc::clone(&state_rc),
                    theme,
                    cx,
                ))
                .child(self.render_handshake_exclude_section(
                    tab_id,
                    exclude_count,
                    Rc::clone(&state_rc),
                    theme,
                    window,
                    cx,
                ));

            if both_queries && rows.is_empty() {
                panel = panel.child(
                    div()
                        .text_xs()
                        .text_color(theme.text_muted)
                        .child(self.t("graph.handshake_empty")),
                );
            }
            if !rows.is_empty() {
                panel = panel.child(self.render_handshake_list_header(
                    tab_id,
                    rows.len(),
                    list_collapsed,
                    sort_desc,
                    Rc::clone(&state_rc),
                    theme,
                    cx,
                ));
            }
            if !list_collapsed {
                let mut route_rows: Vec<AnyElement> = Vec::with_capacity(rows.len());
            for (row_index, row) in rows.into_iter().enumerate() {
                let HandshakeRow {
                    index,
                    from,
                    to,
                    handshakes,
                    key,
                    pinned,
                } = row;
                let count_key = match plural_form(&self.config.ui.language, handshakes as u64) {
                    0 => "graph.handshake_count_one",
                    1 => "graph.handshake_count_few",
                    _ => "graph.handshake_count_many",
                };
                let hover_rc = Rc::clone(&state_rc);
                let pin_rc = Rc::clone(&state_rc);
                let pin_key = key.clone();
                route_rows.push(
                    div()
                        .id(ElementId::Name(
                            format!("graph-handshake-route-{}-{}", tab_id.0, row_index).into(),
                        ))
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .px(px(6.0))
                        .py(px(4.0))
                        .rounded_md()
                        .when(pinned, |card| {
                            card.bg(theme.bg_hover)
                                .border_1()
                                .border_color(theme.border_subtle)
                        })
                        .hover(|card| card.bg(theme.bg_hover))
                        .on_hover(cx.listener(move |_this, hovered: &bool, _window, cx| {
                            let changed = {
                                let mut st = hover_rc.borrow_mut();
                                if *hovered {
                                    if st.handshake.hovered_route != Some(index) {
                                        st.handshake.hovered_route = Some(index);
                                        true
                                    } else {
                                        false
                                    }
                                } else if st.handshake.hovered_route == Some(index) {
                                    st.handshake.hovered_route = None;
                                    true
                                } else {
                                    false
                                }
                            };
                            if changed {
                                cx.notify();
                            }
                        }))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(1.0))
                                .child(
                                    div()
                                        .truncate()
                                        .text_xs()
                                        .text_color(theme.text_primary)
                                        .child(format!("{from} → {to}")),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme.accent)
                                        .child(self.t_fmt(count_key, &[&handshakes.to_string()])),
                                ),
                        )
                        .child(self.graph_panel_icon_button_colored(
                            format!("graph-handshake-pin-{}-{}", tab_id.0, row_index),
                            icons::ICON_PIN,
                            if pinned { theme.accent } else { theme.text_muted },
                            None,
                            theme,
                            cx,
                            move |_, _, cx| {
                                {
                                    let mut st = pin_rc.borrow_mut();
                                    if !st.handshake.pinned.remove(&pin_key) {
                                        st.handshake.pinned.insert(pin_key.clone());
                                    }
                                }
                                cx.notify();
                            },
                        ))
                        .child(self.graph_panel_icon_button(
                            format!("graph-handshake-copy-{}-{}", tab_id.0, row_index),
                            icons::ICON_COPY,
                            theme,
                            cx,
                            move |_, _, cx| {
                                cx.write_to_clipboard(gpui::ClipboardItem::new_string(key.clone()));
                            },
                        ))
                        .into_any_element(),
                );
            }

            if !route_rows.is_empty() {
                // The scroll handle reports its viewport only after the first
                // layout: request one more frame so the smart height and the
                // cursor mapping use the measured rect right away instead of
                // waiting for the next unrelated repaint.
                if self.handshake_scroll_handle.bounds().size.height <= px(0.0) {
                    window.request_animation_frame();
                }
                let scroll = div()
                    .id(ElementId::Name(
                        format!("graph-handshake-scroll-{}", tab_id.0).into(),
                    ))
                    .track_scroll(&self.handshake_scroll_handle)
                    .flex()
                    .flex_col()
                    // The rows touch each other: a gap between the cards made
                    // the route hover drop to `None` whenever the pointer
                    // crossed it, flashing every highlighted route.
                    .max_h(px(max_list_h))
                    .overflow_scroll()
                    // Cursor-driven scrolling, like the open-tabs list: the
                    // pointer's height inside the list maps to the offset, so
                    // moving towards an edge brings the hidden rows in.
                    .on_mouse_move(cx.listener(
                        move |this, event: &MouseMoveEvent, _window, cx| {
                            if this.handshake_scrollbar_drag.active {
                                return;
                            }
                            let bounds = this.handshake_scroll_handle.bounds();
                            let top = f32::from(bounds.origin.y);
                            let height = f32::from(bounds.size.height);
                            let y: f32 = event.position.y.into();
                            if top <= 0.0
                                || height <= 0.0
                                || y < top
                                || y > top + height
                            {
                                this.handshake_scroll_last_y = None;
                                return;
                            }
                            let max_scroll =
                                this.handshake_scroll_handle.max_offset().height;
                            if max_scroll < px(MIN_SCROLL_RANGE) {
                                this.handshake_scroll_last_y = None;
                                return;
                            }
                            match this.handshake_scroll_last_y {
                                // The first event only primes the reference
                                // point, so entering the list does not jump.
                                None => this.handshake_scroll_last_y = Some(y),
                                Some(anchor) if (y - anchor).abs() >= MIN_MOVE => {
                                    this.handshake_scroll_last_y = Some(y);
                                    let target = cursor_target_offset(
                                        px(y),
                                        px(top),
                                        px(height),
                                        max_scroll,
                                    );
                                    let mut offset =
                                        this.handshake_scroll_handle.offset();
                                    offset.y = target;
                                    this.handshake_scroll_handle.set_offset(offset);
                                    cx.notify();
                                }
                                Some(_) => {}
                            }
                        },
                    ))
                    .on_hover(cx.listener(|this, hovered: &bool, _window, _cx| {
                        if !*hovered {
                            this.handshake_scroll_last_y = None;
                        }
                    }))
                    .children(route_rows);

                let mut list = div()
                    .id(ElementId::Name(
                        format!("graph-handshake-list-{}", tab_id.0).into(),
                    ))
                    .relative()
                    .flex()
                    .flex_col()
                    .child(scroll);

                let style = HANDSHAKE_SCROLLBAR_STYLE;
                if let Some(geometry) =
                    ScrollbarGeometry::from_handle(&self.handshake_scroll_handle, &style)
                {
                    let dragging = self.handshake_scrollbar_drag.active;
                    list = list.child(overlay_scrollbar(
                        "graph-handshake-scrollbar-track",
                        &geometry,
                        &style,
                        theme,
                        dragging,
                        cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            let pointer_y: f32 = event.position.y.into();
                            let target_y = geometry.offset_for_track_click(pointer_y);
                            this.set_handshake_scroll_top(target_y);
                            this.handshake_scrollbar_drag.begin(pointer_y, target_y);
                            cx.notify();
                        }),
                        cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            this.handshake_scrollbar_drag
                                .begin(event.position.y.into(), geometry.scroll_y);
                            cx.notify();
                        }),
                    ));
                }
                panel = panel.child(list);
            }
            }
        }

        panel.into_any_element()
    }

    /// Compact header of the found-routes list: collapse arrow, route count
    /// and the sort-order toggle.
    fn render_handshake_list_header(
        &self,
        tab_id: TabId,
        route_count: usize,
        collapsed: bool,
        sort_desc: bool,
        state_rc: Rc<RefCell<GraphViewState>>,
        theme: &Theme,
        cx: &Context<Self>,
    ) -> AnyElement {
        let collapse_rc = Rc::clone(&state_rc);
        let sort_rc = Rc::clone(&state_rc);
        div()
            .id(ElementId::Name(
                format!("graph-handshake-list-header-{}", tab_id.0).into(),
            ))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .child(self.graph_panel_icon_button(
                format!("graph-handshake-list-collapse-{}", tab_id.0),
                if collapsed {
                    icons::ICON_CHEVRON_RIGHT
                } else {
                    icons::ICON_CHEVRON_DOWN
                },
                theme,
                cx,
                move |_, _, cx| {
                    {
                        let mut st = collapse_rc.borrow_mut();
                        st.handshake.list_collapsed = !st.handshake.list_collapsed;
                    }
                    cx.notify();
                },
            ))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_xs()
                    .text_color(theme.text_secondary)
                    .child(format!(
                        "{} · {}",
                        self.t("graph.handshake_routes"),
                        route_count
                    )),
            )
            .child(self.graph_panel_icon_button_colored(
                format!("graph-handshake-sort-{}", tab_id.0),
                if sort_desc {
                    icons::ICON_SORT_DESC
                } else {
                    icons::ICON_SORT_ASC
                },
                if sort_desc {
                    theme.accent
                } else {
                    theme.text_secondary
                },
                sort_desc.then_some(theme.bg_selected),
                theme,
                cx,
                move |_, _, cx| {
                    {
                        let mut st = sort_rc.borrow_mut();
                        st.handshake.sort_desc = !st.handshake.sort_desc;
                    }
                    cx.notify();
                },
            ))
            .into_any_element()
    }

    /// One labelled increment/decrement limit row of the handshake panel.
    #[allow(clippy::too_many_arguments)]
    fn render_handshake_limit(
        &self,
        id: String,
        label_key: &str,
        value: usize,
        min: usize,
        max: usize,
        limit: HandshakeLimit,
        state_rc: Rc<RefCell<GraphViewState>>,
        theme: &Theme,
        cx: &Context<Self>,
    ) -> AnyElement {
        let dec_rc = Rc::clone(&state_rc);
        let inc_rc = Rc::clone(&state_rc);
        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_xs()
                    .text_color(theme.text_secondary)
                    .child(self.t(label_key)),
            )
            .child(render_stepper_control(
                &id,
                &value.to_string(),
                theme,
                cx,
                move |_, cx| {
                    let mut st = dec_rc.borrow_mut();
                    let current = limit.value(&st.handshake);
                    if current > min {
                        limit.set(&mut st.handshake, current - 1);
                        st.refresh_handshake();
                    }
                    drop(st);
                    cx.notify();
                },
                move |_, cx| {
                    let mut st = inc_rc.borrow_mut();
                    let current = limit.value(&st.handshake);
                    if current < max {
                        limit.set(&mut st.handshake, current + 1);
                        st.refresh_handshake();
                    }
                    drop(st);
                    cx.notify();
                },
            ))
            .into_any_element()
    }

    /// Renders the handshake exclusion block: a title, its stacked fields and
    /// the button that appends another one.
    fn render_handshake_exclude_section(
        &self,
        tab_id: TabId,
        field_count: usize,
        state_rc: Rc<RefCell<GraphViewState>>,
        theme: &Theme,
        window: &mut Window,
        cx: &Context<Self>,
    ) -> AnyElement {
        let mut section = div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .p(px(6.0))
            .rounded_md()
            .border_1()
            .border_color(theme.border)
            .bg(theme.bg_hover)
            .child(
                div()
                    .text_xs()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(theme.text_secondary)
                    .child(self.t("graph.handshake_exclude_title")),
            );

        for index in 0..field_count {
            section = section.child(self.render_graph_text_field(
                tab_id,
                GraphTextFieldTarget::HandshakeExclude(index),
                Rc::clone(&state_rc),
                theme,
                window,
                cx,
            ));
        }

        if field_count < MAX_HANDSHAKE_EXCLUDES {
            let add_rc = Rc::clone(&state_rc);
            section = section.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .ml(px(-3.0))
                    .child(self.graph_panel_icon_button(
                        format!("graph-handshake-exclude-add-{}", tab_id.0),
                        icons::ICON_CIRCLE_PLUS,
                        theme,
                        cx,
                        move |this, window, cx| {
                            let pushed = {
                                let mut st = add_rc.borrow_mut();
                                st.handshake.push_exclude(cx.focus_handle(), None)
                            };
                            if !pushed {
                                return;
                            }
                            let focus = add_rc
                                .borrow()
                                .handshake
                                .exclude_fields
                                .last()
                                .and_then(|field| field.focus.clone());
                            if let Some(handle) = focus {
                                window.focus(&handle);
                                this.graph_search_blink
                                    .enable_view(graph_search_blink, cx);
                                this.graph_search_blink
                                    .pause_and_show_view(graph_search_blink, cx);
                                this.arm_graph_search_blur(
                                    GraphBlurSlot::Handshake,
                                    &add_rc,
                                    &handle,
                                    window,
                                    cx,
                                );
                            }
                            cx.notify();
                        },
                    )),
            );
        }

        section.into_any_element()
    }
}

/// Which handshake limit a stepper controls.
#[derive(Clone, Copy)]
enum HandshakeLimit {
    Depth,
    Routes,
}

impl HandshakeLimit {
    fn value(self, state: &GraphHandshakeState) -> usize {
        match self {
            Self::Depth => state.max_handshakes,
            Self::Routes => state.max_routes,
        }
    }

    fn set(self, state: &mut GraphHandshakeState, value: usize) {
        match self {
            Self::Depth => state.max_handshakes = value,
            Self::Routes => state.max_routes = value,
        }
    }
}
