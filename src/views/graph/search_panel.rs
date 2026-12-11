//! Collapsible search panel in the graph's top-right corner. Up to ten stacked
//! fields (A..J) each search by their own text; matching notes stay highlighted
//! while the rest of the graph fades into the background.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    div, prelude::*, px, AnyElement, Context, CursorStyle, ElementId, IntoElement, KeyDownEvent,
    MouseButton, MouseDownEvent, MouseMoveEvent, SharedString, Window,
};

use crate::blink_manager::BlinkManager;
use crate::fonts::ui_font_family;
use crate::icons;
use crate::theme::Theme;
use crate::views::app_view::AppView;
use crate::views::settings_view::render_toggle_switch_with_theme;
use crate::workspace::TabId;

use super::{
    GraphSearchField, GraphSearchState, GraphViewState, GRAPH_PANEL_BUTTON,
    MAX_GRAPH_SEARCH_FIELDS,
};

pub(super) fn graph_search_blink(app: &mut AppView) -> &mut BlinkManager {
    &mut app.graph_search_blink
}

/// State slot holding the blur subscription of a graph input.
#[derive(Clone, Copy)]
pub(super) enum GraphBlurSlot {
    Search,
    Handshake,
}

/// Which graph panel text field a row edits.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum GraphTextFieldTarget {
    Search(usize),
    HandshakeFrom,
    HandshakeTo,
    HandshakeExclude(usize),
}

impl GraphTextFieldTarget {
    fn field(self, st: &GraphViewState) -> Option<&GraphSearchField> {
        match self {
            Self::Search(index) => st.search.fields.get(index),
            Self::HandshakeFrom => st.handshake.from.as_ref(),
            Self::HandshakeTo => st.handshake.to.as_ref(),
            Self::HandshakeExclude(index) => st.handshake.exclude_fields.get(index),
        }
    }

    fn field_mut(self, st: &mut GraphViewState) -> Option<&mut GraphSearchField> {
        match self {
            Self::Search(index) => st.search.fields.get_mut(index),
            Self::HandshakeFrom => st.handshake.from.as_mut(),
            Self::HandshakeTo => st.handshake.to.as_mut(),
            Self::HandshakeExclude(index) => st.handshake.exclude_fields.get_mut(index),
        }
    }

    fn letter(self) -> char {
        match self {
            Self::Search(index) => GraphSearchState::field_letter(index),
            Self::HandshakeFrom => 'A',
            Self::HandshakeTo => 'B',
            Self::HandshakeExclude(index) => GraphSearchState::field_letter(index),
        }
    }

    /// Exclusion rows carry a red "remove" glyph instead of a field letter.
    fn is_exclude(self) -> bool {
        matches!(self, Self::HandshakeExclude(_))
    }

    fn placeholder_key(self) -> &'static str {
        match self {
            Self::HandshakeExclude(_) => "graph.handshake_exclude_placeholder",
            _ => "graph.search_placeholder",
        }
    }

    fn refresh(self, st: &mut GraphViewState) {
        match self {
            Self::Search(_) => st.refresh_search(),
            Self::HandshakeFrom | Self::HandshakeTo | Self::HandshakeExclude(_) => {
                st.refresh_handshake()
            }
        }
    }

    fn collapse(self, st: &mut GraphViewState) {
        match self {
            Self::Search(_) => st.search.collapsed = true,
            Self::HandshakeFrom | Self::HandshakeTo | Self::HandshakeExclude(_) => {
                st.handshake.collapsed = true
            }
        }
    }

    fn blur_slot(self) -> GraphBlurSlot {
        match self {
            Self::Search(_) => GraphBlurSlot::Search,
            Self::HandshakeFrom | Self::HandshakeTo | Self::HandshakeExclude(_) => {
                GraphBlurSlot::Handshake
            }
        }
    }

    fn field_id(self, tab_id: TabId) -> String {
        match self {
            Self::Search(index) => format!("graph-search-field-{}-{}", tab_id.0, index),
            Self::HandshakeFrom => format!("graph-handshake-field-{}-from", tab_id.0),
            Self::HandshakeTo => format!("graph-handshake-field-{}-to", tab_id.0),
            Self::HandshakeExclude(index) => {
                format!("graph-handshake-exclude-field-{}-{}", tab_id.0, index)
            }
        }
    }

    fn clear_id(self, tab_id: TabId) -> String {
        match self {
            Self::Search(index) => format!("graph-search-clear-{}-{}", tab_id.0, index),
            Self::HandshakeFrom => format!("graph-handshake-clear-{}-from", tab_id.0),
            Self::HandshakeTo => format!("graph-handshake-clear-{}-to", tab_id.0),
            Self::HandshakeExclude(index) => {
                format!("graph-handshake-exclude-clear-{}-{}", tab_id.0, index)
            }
        }
    }

    fn exact_id(self, tab_id: TabId) -> String {
        match self {
            Self::Search(index) => format!("graph-search-exact-{}-{}", tab_id.0, index),
            Self::HandshakeFrom => format!("graph-handshake-exact-{}-from", tab_id.0),
            Self::HandshakeTo => format!("graph-handshake-exact-{}-to", tab_id.0),
            Self::HandshakeExclude(index) => {
                format!("graph-handshake-exclude-exact-{}-{}", tab_id.0, index)
            }
        }
    }

    /// Only the handshake endpoints and exclusions offer the exact-title toggle.
    fn supports_exact_title(self) -> bool {
        matches!(
            self,
            Self::HandshakeFrom | Self::HandshakeTo | Self::HandshakeExclude(_)
        )
    }
}

impl AppView {
    pub(super) fn any_graph_input_focused(&self, window: &Window) -> bool {
        self.graph_views.borrow().values().any(|rc| {
            let st = rc.borrow();
            let search_focused = st.search.fields.iter().any(|field| {
                field
                    .focus
                    .as_ref()
                    .is_some_and(|handle| handle.is_focused(window))
            });
            let handshake_focused = [st.handshake.from.as_ref(), st.handshake.to.as_ref()]
                .into_iter()
                .flatten()
                .chain(st.handshake.exclude_fields.iter())
                .any(|field| {
                    field
                        .focus
                        .as_ref()
                        .is_some_and(|handle| handle.is_focused(window))
                });
            let filter_focused = st.filter_panel.any_input_focused(window);
            search_focused || handshake_focused || filter_focused
        })
    }

    /// Stops the caret blink timer as soon as a graph field loses focus, so an
    /// unfocused input does not keep the window repainting.
    pub(super) fn arm_graph_search_blur(
        &self,
        slot: GraphBlurSlot,
        state_rc: &Rc<RefCell<GraphViewState>>,
        handle: &gpui::FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let subscription = cx.on_blur(handle, window, |this, window, cx| {
            // Moving focus to another graph input must keep the caret alive.
            if !this.any_graph_input_focused(window) {
                this.graph_search_blink.disable(cx);
            }
        });
        let mut st = state_rc.borrow_mut();
        match slot {
            GraphBlurSlot::Search => st.search.blur_subscription = Some(subscription),
            GraphBlurSlot::Handshake => st.handshake.blur_subscription = Some(subscription),
        }
    }

    /// Adds the next empty search field (labelled by its order letter).
    fn push_graph_search_field(
        &mut self,
        state_rc: &Rc<RefCell<GraphViewState>>,
        cx: &mut Context<Self>,
    ) {
        let mut st = state_rc.borrow_mut();
        if st.search.fields.len() >= MAX_GRAPH_SEARCH_FIELDS {
            return;
        }
        let handle = cx.focus_handle();
        st.search.fields.push(GraphSearchField::new(handle));
    }

    /// Renders the graph search panel (or its reopen button when closed).
    pub(crate) fn render_graph_search_panel(
        &self,
        tab_id: TabId,
        state_rc: Rc<RefCell<GraphViewState>>,
        theme: &Theme,
        window: &mut Window,
        cx: &Context<Self>,
    ) -> AnyElement {
        let (visible, collapsed, show_links, enabled, field_count, total_hits, has_query) = {
            let st = state_rc.borrow();
            (
                st.search.visible,
                st.search.collapsed,
                st.search.show_links,
                st.search.enabled,
                st.search.fields.len(),
                st.search.total_hits(),
                st.search.has_query(),
            )
        };

        if !visible {
            let rc = Rc::clone(&state_rc);
            let right_rc = Rc::clone(&state_rc);
            let active_red = gpui::rgb(0xe05252);
            let marker = enabled && has_query;
            return div()
                .id(ElementId::Name(
                    format!("graph-search-open-{}", tab_id.0).into(),
                ))
                .w(px(GRAPH_PANEL_BUTTON))
                .h(px(GRAPH_PANEL_BUTTON))
                .flex()
                .items_center()
                .justify_center()
                .rounded_md()
                .bg(theme.bg_card)
                .border_1()
                .border_color(if marker { active_red } else { theme.border })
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
                        st.search.enabled = !st.search.enabled;
                    }
                    cx.notify();
                }))
                .on_click(cx.listener(move |this, _, window, cx| {
                    {
                        let mut st = rc.borrow_mut();
                        st.search.visible = true;
                        st.search.collapsed = false;
                    }
                    if rc.borrow().search.fields.is_empty() {
                        this.push_graph_search_field(&rc, cx);
                    }
                    let focus = rc
                        .borrow()
                        .search
                        .fields
                        .first()
                        .and_then(|field| field.focus.clone());
                    if let Some(handle) = focus {
                        window.focus(&handle);
                        this.graph_search_blink.enable_view(graph_search_blink, cx);
                        this.graph_search_blink
                            .pause_and_show_view(graph_search_blink, cx);
                        this.arm_graph_search_blur(GraphBlurSlot::Search, &rc, &handle, window, cx);
                    }
                    cx.notify();
                }))
                .child(icons::icon(
                    icons::ICON_SEARCH,
                    14.0,
                    if !enabled {
                        theme.text_muted
                    } else if has_query {
                        active_red
                    } else {
                        theme.text_secondary
                    },
                ))
                .into_any_element();
        }

        let title = if has_query {
            format!("{} · {}", self.t("graph.search_title"), total_hits)
        } else {
            self.t("graph.search_title")
        };
        let chevron = if collapsed {
            icons::ICON_CHEVRON_RIGHT
        } else {
            icons::ICON_CHEVRON_DOWN
        };

        // Header: collapse chevron, title (with match count), reset, close.
        let collapse = self.graph_panel_icon_button(
            format!("graph-search-collapse-{}", tab_id.0),
            chevron,
            theme,
            cx,
            {
                let rc = Rc::clone(&state_rc);
                move |this, window, cx| {
                    let expanded = {
                        let mut st = rc.borrow_mut();
                        st.search.collapsed = !st.search.collapsed;
                        !st.search.collapsed
                    };
                    if expanded {
                        let focus = rc
                            .borrow()
                            .search
                            .fields
                            .first()
                            .and_then(|field| field.focus.clone());
                        if let Some(handle) = focus {
                            window.focus(&handle);
                            this.graph_search_blink.enable_view(graph_search_blink, cx);
                            this.graph_search_blink
                                .pause_and_show_view(graph_search_blink, cx);
                            this.arm_graph_search_blur(GraphBlurSlot::Search, &rc, &handle, window, cx);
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
                format!("graph-search-panel-{}", tab_id.0).into(),
            ))
            .w(px(260.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .p(px(10.0))
            .bg(theme.bg_card)
            .border_1()
            .border_color(if enabled && has_query {
                theme.accent
            } else {
                theme.border
            })
            .rounded_lg()
            .shadow_xl()
            // Dim only an inactive panel that still holds queries; an empty
            // panel with the switch off keeps its normal look.
            .opacity(if !enabled && has_query { 0.6 } else { 1.0 })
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
                            .text_color(if enabled && has_query {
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
                                format!("graph-search-power-{}", tab_id.0).into(),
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
                                    st.search.enabled = !st.search.enabled;
                                }
                                cx.notify();
                            }))
                            .child(render_toggle_switch_with_theme(enabled, theme))
                    })
                    .child(self.graph_panel_icon_button_colored(
                        format!("graph-search-links-{}", tab_id.0),
                        icons::ICON_LINK,
                        if show_links {
                            theme.accent
                        } else {
                            theme.text_secondary
                        },
                        show_links.then_some(theme.bg_selected),
                        theme,
                        cx,
                        {
                            let rc = Rc::clone(&state_rc);
                            move |_, _, cx| {
                                {
                                    let mut st = rc.borrow_mut();
                                    st.search.show_links = !st.search.show_links;
                                }
                                cx.notify();
                            }
                        },
                    ))
                    .when(has_query, |row| {
                        row.child(self.graph_panel_icon_button(
                            format!("graph-search-reset-{}", tab_id.0),
                            icons::ICON_REFRESH,
                            theme,
                            cx,
                            {
                                let rc = Rc::clone(&state_rc);
                                move |this, _, cx| {
                                    {
                                        let mut st = rc.borrow_mut();
                                        for field in st.search.fields.iter_mut() {
                                            field.input.clear();
                                        }
                                        st.refresh_search();
                                    }
                                    this.graph_search_blink
                                        .pause_and_show_view(graph_search_blink, cx);
                                    cx.notify();
                                }
                            },
                        ))
                    })
                    .child(self.graph_panel_icon_button(
                        format!("graph-search-close-{}", tab_id.0),
                        icons::ICON_CLOSE,
                        theme,
                        cx,
                        {
                            let rc = Rc::clone(&state_rc);
                            move |this, window, cx| {
                                {
                                    let mut st = rc.borrow_mut();
                                    st.search.visible = false;
                                    st.search.collapsed = false;
                                }
                                this.graph_search_blink.disable(cx);
                                window.focus(&this.focus_handle);
                                cx.notify();
                            }
                        },
                    )),
            );

        if !collapsed && field_count > 0 {
            for index in 0..field_count {
                panel = panel.child(self.render_graph_text_field(
                    tab_id,
                    GraphTextFieldTarget::Search(index),
                    Rc::clone(&state_rc),
                    theme,
                    window,
                    cx,
                ));
            }
            if field_count < MAX_GRAPH_SEARCH_FIELDS {
                // Add button sits at the left edge on the same vertical axis as
                // the field letters: the 18px button is centered over the 12px
                // letter column, so its 14px glyph spans exactly that column.
                panel = panel.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .ml(px(-3.0))
                        .child(self.graph_panel_icon_button(
                            format!("graph-search-add-{}", tab_id.0),
                            icons::ICON_CIRCLE_PLUS,
                            theme,
                            cx,
                            {
                                let rc = Rc::clone(&state_rc);
                                move |this, window, cx| {
                                    if rc.borrow().search.fields.len()
                                        >= MAX_GRAPH_SEARCH_FIELDS
                                    {
                                        return;
                                    }
                                    this.push_graph_search_field(&rc, cx);
                                    let focus = rc
                                        .borrow()
                                        .search
                                        .fields
                                        .last()
                                        .and_then(|field| field.focus.clone());
                                    if let Some(handle) = focus {
                                        window.focus(&handle);
                                        this.graph_search_blink
                                            .enable_view(graph_search_blink, cx);
                                        this.graph_search_blink
                                            .pause_and_show_view(graph_search_blink, cx);
                                        this.arm_graph_search_blur(GraphBlurSlot::Search, &rc, &handle, window, cx);
                                    }
                                    cx.notify();
                                }
                            },
                        )),
                );
            }
        }

        panel.into_any_element()
    }

    /// Renders one graph text field row (letter + input + clear button).
    /// Search fields and the handshake endpoints share this row.
    pub(super) fn render_graph_text_field(
        &self,
        tab_id: TabId,
        target: GraphTextFieldTarget,
        state_rc: Rc<RefCell<GraphViewState>>,
        theme: &Theme,
        window: &mut Window,
        cx: &Context<Self>,
    ) -> AnyElement {
        let (mut input, handle, query, is_focused, exact_title) = {
            let st = state_rc.borrow();
            let Some(field) = target.field(&st) else {
                return div().into_any_element();
            };
            let is_focused = field
                .focus
                .as_ref()
                .is_some_and(|handle| handle.is_focused(window));
            (
                field.input.clone(),
                field.focus.clone(),
                field.input.text().to_string(),
                is_focused,
                field.exact_title,
            )
        };
        let Some(handle) = handle else {
            return div().into_any_element();
        };
        input.blink = self.graph_search_blink.clone();
        let input_element = input.render(
            &self.t(target.placeholder_key()),
            theme,
            window,
            window.scale_factor(),
            12.0,
            ui_font_family(),
        );
        let is_exclude = target.is_exclude();
        let exclude_color = if query.trim().is_empty() {
            theme.text_muted
        } else {
            gpui::rgb(0xe05252)
        };
        let letter = target.letter().to_string();
        let removable = match target {
            GraphTextFieldTarget::Search(index)
            | GraphTextFieldTarget::HandshakeExclude(index) => index > 0,
            GraphTextFieldTarget::HandshakeFrom | GraphTextFieldTarget::HandshakeTo => false,
        };

        let down_rc = Rc::clone(&state_rc);
        let move_rc = Rc::clone(&state_rc);
        let up_rc = Rc::clone(&state_rc);
        let key_rc = Rc::clone(&state_rc);
        let clear_rc = Rc::clone(&state_rc);
        let word_rc = Rc::clone(&state_rc);
        let remove_rc = Rc::clone(&state_rc);
        let down_focus = handle.clone();

        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .child(
                div()
                    .w(px(12.0))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_xs()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(theme.accent)
                    .child(if is_exclude {
                        icons::icon(icons::ICON_CLOSE, 12.0, exclude_color).into_any_element()
                    } else {
                        letter.into_any_element()
                    }),
            )
            .child(
                div()
                    .id(ElementId::Name(target.field_id(tab_id).into()))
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
                    .border_color(if is_focused { theme.accent } else { theme.border })
                    .bg(theme.bg_editor)
                    .cursor(CursorStyle::IBeam)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            window.focus(&down_focus);
                            {
                                let mut st = down_rc.borrow_mut();
                                if let Some(field) = target.field_mut(&mut st) {
                                    field.input.handle_mouse_down(
                                        event,
                                        window,
                                        12.0,
                                        ui_font_family(),
                                    );
                                }
                            }
                            this.graph_search_blink.enable_view(graph_search_blink, cx);
                            this.graph_search_blink
                                .pause_and_show_view(graph_search_blink, cx);
                            this.arm_graph_search_blur(
                                target.blur_slot(),
                                &down_rc,
                                &down_focus,
                                window,
                                cx,
                            );
                            cx.notify();
                        }),
                    )
                    .on_mouse_move(cx.listener(move |_this, event: &MouseMoveEvent, window, cx| {
                        let changed = {
                            let mut st = move_rc.borrow_mut();
                            match target.field_mut(&mut st) {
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
                    }))
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(move |_this, _, _, cx| {
                            let changed = {
                                let mut st = up_rc.borrow_mut();
                                match target.field_mut(&mut st) {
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
                    .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                        cx.stop_propagation();
                        if event.keystroke.key == "escape" {
                            target.collapse(&mut key_rc.borrow_mut());
                            this.graph_search_blink.disable(cx);
                            window.focus(&this.focus_handle);
                            cx.notify();
                            return;
                        }
                        {
                            let mut st = key_rc.borrow_mut();
                            let changed = match target.field_mut(&mut st) {
                                Some(field) => field.input.handle_key_down(event, cx),
                                None => false,
                            };
                            if changed {
                                target.refresh(&mut st);
                            }
                        }
                        this.graph_search_blink
                            .pause_and_show_view(graph_search_blink, cx);
                        cx.notify();
                    }))
                    .when(!is_exclude, |field| {
                        field.child(icons::icon(
                            icons::ICON_SEARCH,
                            14.0,
                            theme.text_secondary,
                        ))
                    })
                    .child(input_element)
                    .when(target.supports_exact_title(), |field| {
                        // Toggle between substring and exact-title matching.
                        field.child(
                            div()
                                .id(ElementId::Name(target.exact_id(tab_id).into()))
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
                                    {
                                        let mut st = word_rc.borrow_mut();
                                        if let Some(field) = target.field_mut(&mut st) {
                                            field.exact_title = !field.exact_title;
                                        }
                                        target.refresh(&mut st);
                                    }
                                    this.graph_search_blink
                                        .pause_and_show_view(graph_search_blink, cx);
                                    cx.notify();
                                }))
                                .child("ab"),
                        )
                    })
                    .when(!query.is_empty(), |field| {
                        field.child(
                            div()
                                .id(ElementId::Name(target.clear_id(tab_id).into()))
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
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    {
                                        let mut st = clear_rc.borrow_mut();
                                        if let Some(field) = target.field_mut(&mut st) {
                                            field.input.clear();
                                        }
                                        target.refresh(&mut st);
                                    }
                                    this.graph_search_blink
                                        .pause_and_show_view(graph_search_blink, cx);
                                    cx.notify();
                                }))
                                .child(icons::icon(icons::ICON_CLOSE, 10.0, theme.text_muted)),
                        )
                    }),
            )
            .when(removable, |row| {
                // Extra fields can be removed from the panel; the first field
                // stays and is only closed together with the whole panel.
                let remove_id = match target {
                    GraphTextFieldTarget::Search(index) => {
                        format!("graph-search-remove-{}-{}", tab_id.0, index)
                    }
                    GraphTextFieldTarget::HandshakeExclude(index) => {
                        format!("graph-handshake-exclude-remove-{}-{}", tab_id.0, index)
                    }
                    GraphTextFieldTarget::HandshakeFrom | GraphTextFieldTarget::HandshakeTo => {
                        String::new()
                    }
                };
                row.child(self.graph_panel_icon_button(
                    remove_id,
                    icons::ICON_CLOSE,
                    theme,
                    cx,
                    move |this, window, cx| {
                        let (index, is_search) = match target {
                            GraphTextFieldTarget::Search(index) => (index, true),
                            GraphTextFieldTarget::HandshakeExclude(index) => (index, false),
                            GraphTextFieldTarget::HandshakeFrom
                            | GraphTextFieldTarget::HandshakeTo => return,
                        };
                        let (next_focus, keep_caret) = {
                            let mut st = remove_rc.borrow_mut();
                            let fields = if is_search {
                                &mut st.search.fields
                            } else {
                                &mut st.handshake.exclude_fields
                            };
                            if index == 0 || index >= fields.len() {
                                return;
                            }
                            let was_focused = fields[index]
                                .focus
                                .as_ref()
                                .is_some_and(|handle| handle.is_focused(window));
                            fields.remove(index);
                            let keep_caret = fields.iter().any(|field| {
                                field
                                    .focus
                                    .as_ref()
                                    .is_some_and(|handle| handle.is_focused(window))
                            });
                            let next_focus = if was_focused {
                                fields.get(index - 1).and_then(|field| field.focus.clone())
                            } else {
                                None
                            };
                            target.refresh(&mut st);
                            (next_focus, keep_caret)
                        };
                        if let Some(handle) = next_focus {
                            window.focus(&handle);
                            this.graph_search_blink.enable_view(graph_search_blink, cx);
                            this.graph_search_blink
                                .pause_and_show_view(graph_search_blink, cx);
                            this.arm_graph_search_blur(
                                target.blur_slot(),
                                &remove_rc,
                                &handle,
                                window,
                                cx,
                            );
                        } else if keep_caret {
                            this.graph_search_blink
                                .pause_and_show_view(graph_search_blink, cx);
                        }
                        cx.notify();
                    },
                ))
            })
            .into_any_element()
    }

    /// Small borderless icon button used by the graph overlay panel headers.
    pub(super) fn graph_panel_icon_button(
        &self,
        id: String,
        icon_path: &'static str,
        theme: &Theme,
        cx: &Context<Self>,
        on_click: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> impl IntoElement {
        self.graph_panel_icon_button_colored(
            id,
            icon_path,
            theme.text_secondary,
            None,
            theme,
            cx,
            on_click,
        )
    }

    pub(super) fn graph_panel_icon_button_colored(
        &self,
        id: String,
        icon_path: &'static str,
        icon_color: gpui::Rgba,
        active_bg: Option<gpui::Rgba>,
        theme: &Theme,
        cx: &Context<Self>,
        on_click: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> impl IntoElement {
        div()
            .id(ElementId::Name(SharedString::from(id)))
            .flex()
            .items_center()
            .justify_center()
            .w(px(18.0))
            .h(px(18.0))
            .flex_shrink_0()
            .rounded_sm()
            .when_some(active_bg, |d, bg| d.bg(bg))
            .cursor(CursorStyle::PointingHand)
            .hover(|h| h.bg(theme.bg_hover))
            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                cx.stop_propagation();
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                on_click(this, window, cx);
            }))
            .child(icons::icon(icon_path, 14.0, icon_color))
    }
}
