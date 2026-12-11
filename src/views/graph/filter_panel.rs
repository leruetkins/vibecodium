//! Collapsible Obsidian-style Filters panel in the graph's top-right corner
//! beside Search. Two blocks of stacked fields: the filter block keeps notes
//! matching any of its queries, the inverse-filter block removes notes matching
//! any of its queries. Both accept the same query syntax (`path:`, `file:`,
//! `tag:`, `#tag`, `OR`, `-term`). Each field can be toggled to exact-title
//! mode, where its whole value must equal the note title.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use gpui::{
    div, prelude::*, px, AnyElement, Context, CursorStyle, ElementId, FocusHandle, IntoElement,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, SharedString, Subscription, Window,
};

use crate::blink_manager::BlinkManager;
use crate::fonts::ui_font_family;
use crate::graph::GraphFilterConfig;
use crate::icons;
use crate::theme::Theme;
use crate::views::app_view::AppView;
use crate::views::settings_view::render_toggle_switch_with_theme;
use crate::views::text_input::TextInput;
use crate::workspace::TabId;

use super::{GraphViewState, GRAPH_PANEL_BUTTON};

/// Maximum number of stacked fields in one filter block.
const MAX_GRAPH_FILTER_FIELDS: usize = 10;

#[derive(Clone, Copy, PartialEq, Eq)]
enum FilterInputKind {
    Include,
    Exclude,
}

impl FilterInputKind {
    /// Prefix shared by the element ids of this block's controls.
    fn id_prefix(self) -> &'static str {
        match self {
            Self::Include => "graph-filter",
            Self::Exclude => "graph-filter-exclude",
        }
    }
}

/// One text field of a filter block, bound to its own focus handle.
pub(crate) struct GraphFilterField {
    pub(crate) focus: Option<FocusHandle>,
    pub(crate) input: TextInput,
}

impl GraphFilterField {
    fn new(focus: FocusHandle) -> Self {
        Self {
            input: TextInput::new(focus.clone()),
            focus: Some(focus),
        }
    }
}

#[derive(Default)]
pub(crate) struct GraphFilterPanelState {
    pub(crate) visible: bool,
    pub(crate) collapsed: bool,
    pub(crate) include_fields: Vec<GraphFilterField>,
    pub(crate) exclude_fields: Vec<GraphFilterField>,
    pub(crate) config: GraphFilterConfig,
    /// Include-block values loaded from the session, applied when the fields
    /// are first created (creating fields needs focus handles from the view).
    pub(crate) pending_include: Option<Vec<super::GraphPanelField>>,
    /// Exclude-block values loaded from the session.
    pub(crate) pending_exclude: Option<Vec<super::GraphPanelField>>,
    pub(crate) blur_subscription: Option<Subscription>,
    pub(crate) exclude_blur_subscription: Option<Subscription>,
}

impl GraphFilterPanelState {
    fn fields_mut(
        &mut self,
        kind: FilterInputKind,
    ) -> (&mut Vec<GraphFilterField>, &mut Vec<String>, &mut Vec<bool>) {
        match kind {
            FilterInputKind::Include => (
                &mut self.include_fields,
                &mut self.config.queries,
                &mut self.config.query_exact,
            ),
            FilterInputKind::Exclude => (
                &mut self.exclude_fields,
                &mut self.config.exclude_queries,
                &mut self.config.exclude_exact,
            ),
        }
    }

    fn fields(&self, kind: FilterInputKind) -> &[GraphFilterField] {
        match kind {
            FilterInputKind::Include => &self.include_fields,
            FilterInputKind::Exclude => &self.exclude_fields,
        }
    }

    fn query_mut(&mut self, kind: FilterInputKind, index: usize) -> Option<&mut String> {
        let queries = match kind {
            FilterInputKind::Include => &mut self.config.queries,
            FilterInputKind::Exclude => &mut self.config.exclude_queries,
        };
        queries.get_mut(index)
    }

    /// Whether the field at `index` matches the whole note title.
    fn exact(&self, kind: FilterInputKind, index: usize) -> bool {
        let flags = match kind {
            FilterInputKind::Include => &self.config.query_exact,
            FilterInputKind::Exclude => &self.config.exclude_exact,
        };
        flags.get(index).copied().unwrap_or(false)
    }

    fn toggle_exact(&mut self, kind: FilterInputKind, index: usize) {
        let flags = match kind {
            FilterInputKind::Include => &mut self.config.query_exact,
            FilterInputKind::Exclude => &mut self.config.exclude_exact,
        };
        if let Some(slot) = flags.get_mut(index) {
            *slot = !*slot;
        }
    }

    /// Whether the field at `index` takes part in filtering.
    fn enabled(&self, kind: FilterInputKind, index: usize) -> bool {
        let flags = match kind {
            FilterInputKind::Include => &self.config.query_enabled,
            FilterInputKind::Exclude => &self.config.exclude_enabled,
        };
        flags.get(index).copied().unwrap_or(true)
    }

    fn toggle_enabled(&mut self, kind: FilterInputKind, index: usize) {
        let flags = match kind {
            FilterInputKind::Include => &mut self.config.query_enabled,
            FilterInputKind::Exclude => &mut self.config.exclude_enabled,
        };
        if let Some(slot) = flags.get_mut(index) {
            *slot = !*slot;
        }
    }

    /// Creates the block's first field and keeps the query list aligned with
    /// the field list. A session-restored block recreates all its saved fields
    /// at once, so the queries are not truncated to a single field.
    fn ensure_fields(&mut self, kind: FilterInputKind, make: impl Fn() -> FocusHandle) {
        let pending = match kind {
            FilterInputKind::Include => self.pending_include.take(),
            FilterInputKind::Exclude => self.pending_exclude.take(),
        };
        let (fields, queries, exact) = self.fields_mut(kind);
        if fields.is_empty() {
            if let Some(values) = pending {
                for value in values {
                    let mut field = GraphFilterField::new(make());
                    field.input.set_text(value.text);
                    fields.push(field);
                }
            }
            if fields.is_empty() {
                fields.push(GraphFilterField::new(make()));
            }
        }
        queries.resize(fields.len(), String::new());
        exact.resize(fields.len(), false);
        let count = fields.len();
        let enabled = match kind {
            FilterInputKind::Include => &mut self.config.query_enabled,
            FilterInputKind::Exclude => &mut self.config.exclude_enabled,
        };
        enabled.resize(count, true);
    }

    /// Appends an empty field and returns its index.
    fn push_field(&mut self, kind: FilterInputKind, handle: FocusHandle) -> Option<usize> {
        let (fields, queries, exact) = self.fields_mut(kind);
        if fields.len() >= MAX_GRAPH_FILTER_FIELDS {
            return None;
        }
        let index = fields.len();
        fields.push(GraphFilterField::new(handle));
        queries.resize(fields.len(), String::new());
        exact.resize(fields.len(), false);
        let count = fields.len();
        let enabled = match kind {
            FilterInputKind::Include => &mut self.config.query_enabled,
            FilterInputKind::Exclude => &mut self.config.exclude_enabled,
        };
        enabled.resize(count, true);
        Some(index)
    }

    fn remove_field(&mut self, kind: FilterInputKind, index: usize) {
        let (fields, queries, exact) = self.fields_mut(kind);
        if index == 0 || index >= fields.len() {
            return;
        }
        fields.remove(index);
        if index < queries.len() {
            queries.remove(index);
        }
        if index < exact.len() {
            exact.remove(index);
        }
        let enabled = match kind {
            FilterInputKind::Include => &mut self.config.query_enabled,
            FilterInputKind::Exclude => &mut self.config.exclude_enabled,
        };
        if index < enabled.len() {
            enabled.remove(index);
        }
    }

    /// Clears every field and restores the default visibility toggles.
    fn reset(&mut self) {
        self.config = GraphFilterConfig::default();
        self.config.queries = vec![String::new(); self.include_fields.len()];
        self.config.query_exact = vec![false; self.include_fields.len()];
        self.config.query_enabled = vec![true; self.include_fields.len()];
        self.config.exclude_queries = vec![String::new(); self.exclude_fields.len()];
        self.config.exclude_exact = vec![false; self.exclude_fields.len()];
        self.config.exclude_enabled = vec![true; self.exclude_fields.len()];
        for field in self
            .include_fields
            .iter_mut()
            .chain(self.exclude_fields.iter_mut())
        {
            field.input.clear();
        }
    }

    pub(crate) fn any_input_focused(&self, window: &Window) -> bool {
        self.include_fields
            .iter()
            .chain(self.exclude_fields.iter())
            .any(|field| {
                field
                    .focus
                    .as_ref()
                    .is_some_and(|handle| handle.is_focused(window))
            })
    }
}

fn graph_filter_blink(app: &mut AppView) -> &mut BlinkManager {
    &mut app.graph_search_blink
}

fn workspace_root_or_dot(app: &AppView) -> PathBuf {
    app.state
        .workspace_path
        .clone()
        .unwrap_or_else(|| PathBuf::from("."))
}

impl AppView {
    fn arm_graph_filter_blur(
        &self,
        kind: FilterInputKind,
        state_rc: &Rc<RefCell<GraphViewState>>,
        handle: &FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let subscription = cx.on_blur(handle, window, |this, window, cx| {
            if !this.any_graph_input_focused(window) {
                this.graph_search_blink.disable(cx);
            }
        });
        let mut st = state_rc.borrow_mut();
        match kind {
            FilterInputKind::Include => st.filter_panel.blur_subscription = Some(subscription),
            FilterInputKind::Exclude => {
                st.filter_panel.exclude_blur_subscription = Some(subscription)
            }
        }
    }

    /// Adds the note `node_id` to the filter block (`exclude == false`) or to
    /// the inverse filter block (`exclude == true`) as an exact-title query,
    /// opens the panel and applies the filter.
    pub(crate) fn add_graph_node_to_filter(
        &mut self,
        tab_id: TabId,
        node_id: &str,
        exclude: bool,
        cx: &mut Context<Self>,
    ) {
        let rc = self.graph_views.borrow().get(&tab_id).cloned();
        let Some(rc) = rc else {
            return;
        };
        let kind = if exclude {
            FilterInputKind::Exclude
        } else {
            FilterInputKind::Include
        };
        let root = workspace_root_or_dot(self);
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
        st.filter_panel.visible = true;
        st.filter_panel.collapsed = false;
        st.filter_panel
            .ensure_fields(kind, || cx.focus_handle());
        let already = st
            .filter_panel
            .fields(kind)
            .iter()
            .any(|field| field.input.text().trim() == title);
        if !already {
            let empty = st
                .filter_panel
                .fields(kind)
                .iter()
                .position(|field| field.input.text().trim().is_empty());
            let index = match empty {
                Some(index) => Some(index),
                None => st.filter_panel.push_field(kind, cx.focus_handle()),
            };
            if let Some(index) = index {
                {
                    let (fields, queries, exact) = st.filter_panel.fields_mut(kind);
                    if let Some(field) = fields.get_mut(index) {
                        field.input.set_text(title.clone());
                    }
                    if let Some(query) = queries.get_mut(index) {
                        *query = title.clone();
                    }
                    if let Some(flag) = exact.get_mut(index) {
                        *flag = true;
                    }
                }
                // A note added from the graph context menu must actually
                // filter, even if that field had been switched off.
                let enabled = match kind {
                    FilterInputKind::Include => &mut st.filter_panel.config.query_enabled,
                    FilterInputKind::Exclude => &mut st.filter_panel.config.exclude_enabled,
                };
                if let Some(flag) = enabled.get_mut(index) {
                    *flag = true;
                }
            }
        }
        st.apply_filter(&self.state.wiki_index, &root);
        drop(st);
        cx.notify();
    }

    pub(crate) fn render_graph_filter_panel(
        &self,
        tab_id: TabId,
        state_rc: Rc<RefCell<GraphViewState>>,
        theme: &Theme,
        window: &mut Window,
        cx: &Context<Self>,
    ) -> AnyElement {
        let (visible, collapsed, config, include_count, exclude_count) = {
            let mut st = state_rc.borrow_mut();
            if st.filter_panel.visible {
                st.filter_panel
                    .ensure_fields(FilterInputKind::Include, || cx.focus_handle());
                st.filter_panel
                    .ensure_fields(FilterInputKind::Exclude, || cx.focus_handle());
            }
            (
                st.filter_panel.visible,
                st.filter_panel.collapsed,
                st.filter_panel.config.clone(),
                st.filter_panel.include_fields.len(),
                st.filter_panel.exclude_fields.len(),
            )
        };

        let is_default = config.is_default();
        let active = config.is_active();

        if !visible {
            let rc = Rc::clone(&state_rc);
            let right_rc = Rc::clone(&state_rc);
            let marker = active;
            return div()
                .id(ElementId::Name(
                    format!("graph-filter-open-{}", tab_id.0).into(),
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
                .on_mouse_down(MouseButton::Right, cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    let root = workspace_root_or_dot(this);
                    {
                        let mut st = right_rc.borrow_mut();
                        st.filter_panel.config.enabled = !st.filter_panel.config.enabled;
                        st.apply_filter(&this.state.wiki_index, &root);
                    }
                    cx.notify();
                }))
                .on_click(cx.listener(move |_, _, _, cx| {
                    {
                        let mut st = rc.borrow_mut();
                        st.filter_panel.visible = true;
                        st.filter_panel.collapsed = false;
                        st.filter_panel
                            .ensure_fields(FilterInputKind::Include, || cx.focus_handle());
                        st.filter_panel
                            .ensure_fields(FilterInputKind::Exclude, || cx.focus_handle());
                    }
                    cx.notify();
                }))
                .child(icons::icon(
                    icons::ICON_LAYERS,
                    14.0,
                    if active {
                        theme.accent
                    } else if !config.enabled {
                        theme.text_muted
                    } else {
                        theme.text_secondary
                    },
                ))
                .into_any_element();
        }

        let chevron = if collapsed {
            icons::ICON_CHEVRON_RIGHT
        } else {
            icons::ICON_CHEVRON_DOWN
        };

        let collapse = self.graph_panel_icon_button(
            format!("graph-filter-collapse-{}", tab_id.0),
            chevron,
            theme,
            cx,
            {
                let rc = Rc::clone(&state_rc);
                move |_, _, cx| {
                    {
                        let mut st = rc.borrow_mut();
                        st.filter_panel.collapsed = !st.filter_panel.collapsed;
                    }
                    cx.notify();
                }
            },
        );

        let mut panel = div()
            .id(ElementId::Name(
                format!("graph-filter-panel-{}", tab_id.0).into(),
            ))
            .w(px(260.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .p(px(10.0))
            .bg(theme.bg_card)
            .border_1()
            .border_color(if active {
                theme.accent
            } else {
                theme.border
            })
            .rounded_lg()
            .shadow_xl()
            // Gray only a switched-off panel that still has configured values.
            .opacity(if !config.enabled && !is_default {
                0.6
            } else {
                1.0
            })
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
                            .child(self.t("graph.filters_title")),
                    )
                    .child({
                        let power_rc = Rc::clone(&state_rc);
                        div()
                            .id(ElementId::Name(
                                format!("graph-filter-power-{}", tab_id.0).into(),
                            ))
                            .flex()
                            .flex_shrink_0()
                            .cursor(CursorStyle::PointingHand)
                            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                cx.stop_propagation();
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let root = workspace_root_or_dot(this);
                                {
                                    let mut st = power_rc.borrow_mut();
                                    st.filter_panel.config.enabled =
                                        !st.filter_panel.config.enabled;
                                    st.apply_filter(&this.state.wiki_index, &root);
                                }
                                cx.notify();
                            }))
                            .child(render_toggle_switch_with_theme(config.enabled, theme))
                    })
                    .when(!is_default, |row| {
                        row.child(self.graph_panel_icon_button(
                            format!("graph-filter-reset-{}", tab_id.0),
                            icons::ICON_REFRESH,
                            theme,
                            cx,
                            {
                                let rc = Rc::clone(&state_rc);
                                move |this, _, cx| {
                                    let root = workspace_root_or_dot(this);
                                    let mut st = rc.borrow_mut();
                                    st.filter_panel.reset();
                                    st.apply_filter(&this.state.wiki_index, &root);
                                    cx.notify();
                                }
                            },
                        ))
                    })
                    .child(self.graph_panel_icon_button(
                        format!("graph-filter-close-{}", tab_id.0),
                        icons::ICON_CLOSE,
                        theme,
                        cx,
                        {
                            let rc = Rc::clone(&state_rc);
                            move |this, window, cx| {
                                let was_focused = {
                                    let mut st = rc.borrow_mut();
                                    st.filter_panel.visible = false;
                                    st.filter_panel.any_input_focused(window)
                                };
                                if was_focused {
                                    this.graph_search_blink.disable(cx);
                                    window.focus(&this.focus_handle);
                                }
                                cx.notify();
                            }
                        },
                    )),
            );

        if !collapsed {
            panel = panel
                .child(self.render_graph_filter_section(
                    tab_id,
                    FilterInputKind::Include,
                    "graph.filters_include_title",
                    config.filters_enabled,
                    include_count,
                    Rc::clone(&state_rc),
                    theme,
                    window,
                    cx,
                ))
                .child(self.render_graph_filter_section(
                    tab_id,
                    FilterInputKind::Exclude,
                    "graph.filters_exclude_title",
                    config.exclude_filters_enabled,
                    exclude_count,
                    Rc::clone(&state_rc),
                    theme,
                    window,
                    cx,
                ))
                .child(self.render_graph_filter_toggle(
                    format!("graph-filter-tags-{}", tab_id.0),
                    "graph.filter_tags",
                    config.show_tags,
                    Rc::clone(&state_rc),
                    theme,
                    cx,
                    |cfg| cfg.show_tags = !cfg.show_tags,
                ))
                .child(self.render_graph_filter_toggle(
                    format!("graph-filter-attachments-{}", tab_id.0),
                    "graph.filter_attachments",
                    config.show_attachments,
                    Rc::clone(&state_rc),
                    theme,
                    cx,
                    |cfg| cfg.show_attachments = !cfg.show_attachments,
                ))
                .child(self.render_graph_filter_toggle(
                    format!("graph-filter-existing-{}", tab_id.0),
                    "graph.filter_existing_only",
                    config.existing_files_only,
                    Rc::clone(&state_rc),
                    theme,
                    cx,
                    |cfg| cfg.existing_files_only = !cfg.existing_files_only,
                ))
                .child(self.render_graph_filter_toggle(
                    format!("graph-filter-orphans-{}", tab_id.0),
                    "graph.filter_orphans",
                    config.show_orphans,
                    Rc::clone(&state_rc),
                    theme,
                    cx,
                    |cfg| cfg.show_orphans = !cfg.show_orphans,
                ))
                .child(self.render_graph_filter_toggle(
                    format!("graph-filter-neighbors-{}", tab_id.0),
                    "graph.filter_neighbors",
                    config.include_neighbors,
                    state_rc,
                    theme,
                    cx,
                    |cfg| cfg.include_neighbors = !cfg.include_neighbors,
                ));
        }

        panel.into_any_element()
    }

    /// Renders one filter block: a title, its stacked query fields and the
    /// button that appends another field.
    fn render_graph_filter_section(
        &self,
        tab_id: TabId,
        kind: FilterInputKind,
        title_key: &str,
        enabled: bool,
        field_count: usize,
        state_rc: Rc<RefCell<GraphViewState>>,
        theme: &Theme,
        window: &mut Window,
        cx: &Context<Self>,
    ) -> AnyElement {
        let toggle_rc = Rc::clone(&state_rc);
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
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_xs()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.text_secondary)
                            .child(self.t(title_key)),
                    )
                    .child(
                        div()
                            .id(ElementId::Name(
                                format!("{}-enabled-{}", kind.id_prefix(), tab_id.0).into(),
                            ))
                            .cursor(CursorStyle::PointingHand)
                            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                cx.stop_propagation();
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let root = workspace_root_or_dot(this);
                                {
                                    let mut st = toggle_rc.borrow_mut();
                                    match kind {
                                        FilterInputKind::Include => {
                                            st.filter_panel.config.filters_enabled =
                                                !st.filter_panel.config.filters_enabled;
                                        }
                                        FilterInputKind::Exclude => {
                                            st.filter_panel.config.exclude_filters_enabled =
                                                !st.filter_panel.config.exclude_filters_enabled;
                                        }
                                    }
                                    st.apply_filter(&this.state.wiki_index, &root);
                                }
                                cx.notify();
                            }))
                            .child(render_toggle_switch_with_theme(enabled, theme)),
                    ),
            );

        for index in 0..field_count {
            section = section.child(self.render_graph_filter_input_row(
                tab_id,
                kind,
                index,
                Rc::clone(&state_rc),
                theme,
                window,
                cx,
            ));
        }

        if field_count < MAX_GRAPH_FILTER_FIELDS {
            let add_rc = Rc::clone(&state_rc);
            section = section.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .ml(px(-3.0))
                    .child(self.graph_panel_icon_button(
                        format!("{}-add-{}", kind.id_prefix(), tab_id.0),
                        icons::ICON_CIRCLE_PLUS,
                        theme,
                        cx,
                        move |this, window, cx| {
                            let index = {
                                let mut st = add_rc.borrow_mut();
                                st.filter_panel.push_field(kind, cx.focus_handle())
                            };
                            let Some(index) = index else {
                                return;
                            };
                            let focus = add_rc
                                .borrow()
                                .filter_panel
                                .fields(kind)
                                .get(index)
                                .and_then(|field| field.focus.clone());
                            if let Some(handle) = focus {
                                window.focus(&handle);
                                this.graph_search_blink
                                    .enable_view(graph_filter_blink, cx);
                                this.graph_search_blink
                                    .pause_and_show_view(graph_filter_blink, cx);
                                this.arm_graph_filter_blur(
                                    kind, &add_rc, &handle, window, cx,
                                );
                            }
                            cx.notify();
                        },
                    )),
            );
        }

        section.into_any_element()
    }

    fn render_graph_filter_input_row(
        &self,
        tab_id: TabId,
        kind: FilterInputKind,
        index: usize,
        state_rc: Rc<RefCell<GraphViewState>>,
        theme: &Theme,
        window: &mut Window,
        cx: &Context<Self>,
    ) -> AnyElement {
        let (mut input, handle, is_focused, query_empty, exact_title, field_enabled) = {
            let st = state_rc.borrow();
            let Some(field) = st.filter_panel.fields(kind).get(index) else {
                return div().into_any_element();
            };
            let is_focused = field
                .focus
                .as_ref()
                .is_some_and(|handle| handle.is_focused(window));
            (
                field.input.clone(),
                field.focus.clone(),
                is_focused,
                field.input.text().trim().is_empty(),
                st.filter_panel.exact(kind, index),
                st.filter_panel.enabled(kind, index),
            )
        };
        let Some(handle) = handle else {
            return div().into_any_element();
        };

        input.blink = self.graph_search_blink.clone();
        let (placeholder_key, icon_path) = match kind {
            FilterInputKind::Include => {
                ("graph.filters_placeholder", icons::ICON_LAYERS)
            }
            FilterInputKind::Exclude => {
                ("graph.filters_exclude_placeholder", icons::ICON_CLOSE)
            }
        };
        // The leading icon doubles as the field toggle: accent while the
        // filter is active, muted when switched off.
        let icon_color = if field_enabled {
            theme.accent
        } else {
            theme.text_muted
        };
        let input_el = input.render(
            &self.t(placeholder_key),
            theme,
            window,
            window.scale_factor(),
            12.0,
            ui_font_family(),
        );

        let id_prefix = kind.id_prefix();
        let down_rc = Rc::clone(&state_rc);
        let move_rc = Rc::clone(&state_rc);
        let up_rc = Rc::clone(&state_rc);
        let key_rc = Rc::clone(&state_rc);
        let clear_rc = Rc::clone(&state_rc);
        let word_rc = Rc::clone(&state_rc);
        let enable_rc = Rc::clone(&state_rc);
        let down_focus = handle.clone();

        let mut row = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .child(
                div()
                    .id(ElementId::Name(
                        format!("{id_prefix}-input-{}-{}", tab_id.0, index).into(),
                    ))
                    .track_focus(&handle)
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .h(px(30.0))
                    .px(px(8.0))
                    .flex_1()
                    .min_w_0()
                    .rounded_md()
                    .border_1()
                    .border_color(if is_focused {
                        theme.accent
                    } else {
                        theme.border
                    })
                    .bg(theme.bg_editor)
                    .opacity(if field_enabled { 1.0 } else { 0.55 })
                    .cursor(CursorStyle::IBeam)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            window.focus(&down_focus);
                            {
                                let mut st = down_rc.borrow_mut();
                                let (fields, _, _) = st.filter_panel.fields_mut(kind);
                                if let Some(field) = fields.get_mut(index) {
                                    field.input.handle_mouse_down(
                                        event,
                                        window,
                                        12.0,
                                        ui_font_family(),
                                    );
                                }
                            }
                            this.graph_search_blink
                                .enable_view(graph_filter_blink, cx);
                            this.graph_search_blink
                                .pause_and_show_view(graph_filter_blink, cx);
                            this.arm_graph_filter_blur(
                                kind, &down_rc, &down_focus, window, cx,
                            );
                            cx.notify();
                        }),
                    )
                    .on_mouse_move(
                        cx.listener(move |_this, event: &MouseMoveEvent, window, cx| {
                            let changed = {
                                let mut st = move_rc.borrow_mut();
                                let (fields, _, _) = st.filter_panel.fields_mut(kind);
                                match fields.get_mut(index) {
                                    Some(field) if field.input.is_mouse_selecting => {
                                        field.input.handle_mouse_move(
                                            event,
                                            window,
                                            12.0,
                                            ui_font_family(),
                                        );
                                        true
                                    }
                                    _ => false,
                                }
                            };
                            if changed {
                                cx.notify();
                            }
                        }),
                    )
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(move |_this, _, _, cx| {
                            let changed = {
                                let mut st = up_rc.borrow_mut();
                                let (fields, _, _) = st.filter_panel.fields_mut(kind);
                                match fields.get_mut(index) {
                                    Some(field) if field.input.is_mouse_selecting => {
                                        field.input.handle_mouse_up();
                                        true
                                    }
                                    _ => false,
                                }
                            };
                            if changed {
                                cx.notify();
                            }
                        }),
                    )
                    .on_key_down(cx.listener(
                        move |this, event: &KeyDownEvent, window, cx| {
                            cx.stop_propagation();
                            if event.keystroke.key == "escape" {
                                key_rc.borrow_mut().filter_panel.collapsed = true;
                                this.graph_search_blink.disable(cx);
                                window.focus(&this.focus_handle);
                                cx.notify();
                                return;
                            }
                            let root = workspace_root_or_dot(this);
                            {
                                let mut st = key_rc.borrow_mut();
                                let next_query = {
                                    let (fields, _, _) = st.filter_panel.fields_mut(kind);
                                    match fields.get_mut(index) {
                                        Some(field) => field
                                            .input
                                            .handle_key_down(event, cx)
                                            .then(|| field.input.text().to_string()),
                                        None => None,
                                    }
                                };
                                if let Some(query) = next_query {
                                    if let Some(slot) =
                                        st.filter_panel.query_mut(kind, index)
                                    {
                                        *slot = query;
                                    }
                                    st.apply_filter(&this.state.wiki_index, &root);
                                }
                            }
                            this.graph_search_blink
                                .pause_and_show_view(graph_filter_blink, cx);
                            cx.notify();
                        },
                    ))
                    .child(
                        // Clicking the leading icon enables/disables this
                        // field without clearing its query.
                        div()
                            .id(ElementId::Name(
                                format!(
                                    "{id_prefix}-enable-{}-{}",
                                    tab_id.0, index
                                )
                                .into(),
                            ))
                            .flex()
                            .items_center()
                            .justify_center()
                            .flex_shrink_0()
                            .w(px(16.0))
                            .h(px(16.0))
                            .rounded_sm()
                            .cursor(CursorStyle::PointingHand)
                            .hover(|h| h.bg(theme.bg_hover))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                cx.stop_propagation();
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let root = workspace_root_or_dot(this);
                                {
                                    let mut st = enable_rc.borrow_mut();
                                    st.filter_panel.toggle_enabled(kind, index);
                                    st.apply_filter(&this.state.wiki_index, &root);
                                }
                                this.graph_search_blink
                                    .pause_and_show_view(graph_filter_blink, cx);
                                cx.notify();
                            }))
                            .child(icons::icon(icon_path, 13.0, icon_color)),
                    )
                    .child(input_el)
                    .child(
                        // Toggle between query matching and exact-title matching.
                        div()
                            .id(ElementId::Name(
                                format!("{id_prefix}-exact-{}-{}", tab_id.0, index).into(),
                            ))
                            .flex()
                            .items_center()
                            .justify_center()
                            .w(px(18.0))
                            .h(px(16.0))
                            .flex_shrink_0()
                            .rounded_sm()
                            .bg(if exact_title {
                                theme.bg_selected
                            } else {
                                theme.bg_hover
                            })
                            .cursor(CursorStyle::PointingHand)
                            .hover(|h| h.bg(theme.border))
                            .text_size(px(9.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(if exact_title {
                                theme.accent
                            } else {
                                theme.text_muted
                            })
                            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                cx.stop_propagation();
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let root = workspace_root_or_dot(this);
                                {
                                    let mut st = word_rc.borrow_mut();
                                    st.filter_panel.toggle_exact(kind, index);
                                    st.apply_filter(&this.state.wiki_index, &root);
                                }
                                this.graph_search_blink
                                    .pause_and_show_view(graph_filter_blink, cx);
                                cx.notify();
                            }))
                            .child("ab"),
                    )
                    .when(!query_empty, |field| {
                        field.child(
                            div()
                                .id(ElementId::Name(
                                    format!(
                                        "{id_prefix}-clear-{}-{}",
                                        tab_id.0, index
                                    )
                                    .into(),
                                ))
                                .flex()
                                .items_center()
                                .justify_center()
                                .w(px(16.0))
                                .h(px(16.0))
                                .flex_shrink_0()
                                .rounded_full()
                                .bg(theme.bg_hover)
                                .cursor(CursorStyle::PointingHand)
                                .hover(|h| h.bg(theme.border))
                                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                    cx.stop_propagation();
                                })
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        let root = workspace_root_or_dot(this);
                                        {
                                            let mut st = clear_rc.borrow_mut();
                                            let (fields, _, _) =
                                                st.filter_panel.fields_mut(kind);
                                            if let Some(field) = fields.get_mut(index) {
                                                field.input.clear();
                                            }
                                            if let Some(slot) =
                                                st.filter_panel.query_mut(kind, index)
                                            {
                                                slot.clear();
                                            }
                                            st.apply_filter(
                                                &this.state.wiki_index,
                                                &root,
                                            );
                                        }
                                        this.graph_search_blink
                                            .pause_and_show_view(
                                                graph_filter_blink,
                                                cx,
                                            );
                                        cx.notify();
                                    },
                                ))
                                .child(icons::icon(
                                    icons::ICON_CLOSE,
                                    10.0,
                                    theme.text_muted,
                                )),
                        )
                    }),
            );

        if index > 0 {
            // Extra fields can be removed; the first field of each block stays
            // and is only closed together with the whole panel.
            let remove_rc = Rc::clone(&state_rc);
            row = row.child(self.graph_panel_icon_button(
                format!("{id_prefix}-remove-{}-{}", tab_id.0, index),
                icons::ICON_CLOSE,
                theme,
                cx,
                move |this, window, cx| {
                    let (next_focus, keep_caret) = {
                        let mut st = remove_rc.borrow_mut();
                        if index == 0 || index >= st.filter_panel.fields(kind).len() {
                            return;
                        }
                        let was_focused = st.filter_panel.fields(kind)[index]
                            .focus
                            .as_ref()
                            .is_some_and(|handle| handle.is_focused(window));
                        st.filter_panel.remove_field(kind, index);
                        let root = workspace_root_or_dot(this);
                        st.apply_filter(&this.state.wiki_index, &root);
                        let keep_caret = st.filter_panel.any_input_focused(window);
                        let next_focus = if was_focused {
                            st.filter_panel
                                .fields(kind)
                                .get(index - 1)
                                .and_then(|field| field.focus.clone())
                        } else {
                            None
                        };
                        (next_focus, keep_caret)
                    };
                    if let Some(handle) = next_focus {
                        window.focus(&handle);
                        this.graph_search_blink
                            .enable_view(graph_filter_blink, cx);
                        this.graph_search_blink
                            .pause_and_show_view(graph_filter_blink, cx);
                        this.arm_graph_filter_blur(kind, &remove_rc, &handle, window, cx);
                    } else if keep_caret {
                        this.graph_search_blink
                            .pause_and_show_view(graph_filter_blink, cx);
                    }
                    cx.notify();
                },
            ));
        }

        row.into_any_element()
    }

    fn render_graph_filter_toggle(
        &self,
        id: String,
        label_key: &str,
        checked: bool,
        state_rc: Rc<RefCell<GraphViewState>>,
        theme: &Theme,
        cx: &Context<Self>,
        toggle: impl Fn(&mut GraphFilterConfig) + 'static,
    ) -> AnyElement {
        div()
            .id(ElementId::Name(SharedString::from(id)))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .cursor(CursorStyle::PointingHand)
            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                cx.stop_propagation();
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                let root = workspace_root_or_dot(this);
                {
                    let mut st = state_rc.borrow_mut();
                    toggle(&mut st.filter_panel.config);
                    st.apply_filter(&this.state.wiki_index, &root);
                }
                cx.notify();
            }))
            .child(
                div()
                    .text_xs()
                    .text_color(theme.text_secondary)
                    .child(self.t(label_key)),
            )
            .child(render_toggle_switch_with_theme(checked, theme))
            .into_any_element()
    }
}
