//! Collapsible display and force settings panel in the graph's top-left corner,
//! matching the search panel's visual style with live sliders.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui::{
    div, prelude::*, px, AnyElement, Context, CursorStyle, ElementId, IntoElement, MouseButton,
    MouseDownEvent, SharedString,
};

use crate::graph::{GraphDisplayParams, REHEAT_ALPHA};
use crate::icons;
use crate::theme::Theme;
use crate::views::app_view::AppView;
use crate::views::settings_view::render_toggle_switch_with_theme;
use crate::workspace::TabId;

use super::{GraphViewState, GRAPH_PANEL_BUTTON};

pub(crate) const SLIDER_TRACK_W: f32 = 236.0;
const SLIDER_THUMB_W: f32 = 14.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GraphSliderId {
    NodeScale = 0,
    LabelScale = 1,
    DepthContrast = 2,
    Repulsion = 3,
    LinkDistance = 4,
    CenterForce = 5,
}

impl GraphSliderId {
    pub(crate) fn range(self) -> (f32, f32) {
        match self {
            Self::NodeScale => (0.4, 2.5),
            Self::LabelScale => (0.5, 2.0),
            Self::DepthContrast => (0.0, 1.0),
            Self::Repulsion => (0.25, 2.5),
            Self::LinkDistance => (0.35, 2.5),
            Self::CenterForce => (0.15, 3.0),
        }
    }

    pub(crate) fn is_force(self) -> bool {
        matches!(self, Self::Repulsion | Self::LinkDistance | Self::CenterForce)
    }

    pub(crate) fn get(self, p: &GraphDisplayParams) -> f32 {
        match self {
            Self::NodeScale => p.node_scale,
            Self::LabelScale => p.label_scale,
            Self::DepthContrast => p.depth_contrast,
            Self::Repulsion => p.repulsion_scale,
            Self::LinkDistance => p.link_distance_scale,
            Self::CenterForce => p.center_scale,
        }
    }

    pub(crate) fn set(self, p: &mut GraphDisplayParams, val: f32) {
        let (lo, hi) = self.range();
        let v = val.clamp(lo, hi);
        match self {
            Self::NodeScale => p.node_scale = v,
            Self::LabelScale => p.label_scale = v,
            Self::DepthContrast => p.depth_contrast = v,
            Self::Repulsion => p.repulsion_scale = v,
            Self::LinkDistance => p.link_distance_scale = v,
            Self::CenterForce => p.center_scale = v,
        }
    }

    pub(crate) fn fraction(self, p: &GraphDisplayParams) -> f32 {
        let (lo, hi) = self.range();
        ((self.get(p) - lo) / (hi - lo)).clamp(0.0, 1.0)
    }

    pub(crate) fn set_fraction(self, p: &mut GraphDisplayParams, frac: f32) {
        let (lo, hi) = self.range();
        let val = lo + (hi - lo) * frac.clamp(0.0, 1.0);
        self.set(p, val);
    }

    pub(crate) fn format_value(self, p: &GraphDisplayParams) -> String {
        let v = self.get(p);
        match self {
            Self::DepthContrast => format!("{}%", (v * 100.0).round() as i32),
            _ => format!("{v:.2}×"),
        }
    }

    fn label_key(self) -> &'static str {
        match self {
            Self::NodeScale => "graph.settings_node_scale",
            Self::LabelScale => "graph.settings_label_scale",
            Self::DepthContrast => "graph.settings_depth_contrast",
            Self::Repulsion => "graph.settings_repulsion",
            Self::LinkDistance => "graph.settings_link_distance",
            Self::CenterForce => "graph.settings_center_force",
        }
    }
}

pub(crate) struct GraphSettingsPanelState {
    pub(crate) visible: bool,
    pub(crate) collapsed: bool,
    pub(crate) active_slider: Option<(GraphSliderId, f32)>,
    pub(crate) slider_origins: [Rc<Cell<f32>>; 6],
}

impl Default for GraphSettingsPanelState {
    fn default() -> Self {
        Self {
            visible: false,
            collapsed: false,
            active_slider: None,
            slider_origins: std::array::from_fn(|_| Rc::new(Cell::new(0.0))),
        }
    }
}

impl GraphViewState {
    pub(crate) fn apply_display_params(&mut self, next: GraphDisplayParams, reheat_forces: bool) {
        let next = next.clamped();
        if (next.label_scale - self.params.label_scale).abs() > 1e-4
            || (next.depth_contrast - self.params.depth_contrast).abs() > 1e-4
            || next.fade_overlapping_labels != self.params.fade_overlapping_labels
        {
            self.labels.clear();
        }
        self.params = next;
        self.sim.repulsion_scale = next.repulsion_scale;
        self.sim.link_distance_scale = next.link_distance_scale;
        self.sim.center_scale = next.center_scale;
        if reheat_forces {
            self.sim.reheat(REHEAT_ALPHA);
        }
    }

    pub(crate) fn update_active_slider(&mut self, window_x: f32) -> bool {
        let Some((id, origin_x)) = self.settings_panel.active_slider else {
            return false;
        };
        let frac = ((window_x - origin_x) / SLIDER_TRACK_W).clamp(0.0, 1.0);
        let mut next = self.params;
        id.set_fraction(&mut next, frac);
        self.apply_display_params(next, id.is_force());
        true
    }

    pub(crate) fn finish_active_slider(&mut self) -> Option<GraphDisplayParams> {
        self.settings_panel.active_slider.take()?;
        Some(self.params)
    }
}

impl AppView {
    pub(crate) fn persist_graph_params(
        &mut self,
        params: GraphDisplayParams,
        cx: &mut Context<Self>,
    ) {
        self.config.ui.graph_params = params;
        self.settings_model.update(cx, |settings, cx| {
            settings.config.ui.graph_params = params;
            settings.save(cx);
        });
    }

    /// Renders the collapsible graph display & forces panel (or its reopen button).
    pub(crate) fn render_graph_settings_panel(
        &self,
        tab_id: TabId,
        state_rc: Rc<RefCell<GraphViewState>>,
        theme: &Theme,
        cx: &Context<Self>,
    ) -> AnyElement {
        let (visible, collapsed, params, is_3d, origins) = {
            let st = state_rc.borrow();
            (
                st.settings_panel.visible,
                st.settings_panel.collapsed,
                st.params,
                st.is_3d(),
                st.settings_panel.slider_origins.clone(),
            )
        };

        if !visible {
            let rc = Rc::clone(&state_rc);
            return div()
                .id(ElementId::Name(
                    format!("graph-settings-open-{}", tab_id.0).into(),
                ))
                .absolute()
                .left(px(12.0))
                .top(px(12.0))
                .w(px(GRAPH_PANEL_BUTTON))
                .h(px(GRAPH_PANEL_BUTTON))
                .flex()
                .items_center()
                .justify_center()
                .rounded_md()
                .bg(theme.bg_card)
                .border_1()
                .border_color(theme.border)
                .cursor(CursorStyle::PointingHand)
                .hover(|h| h.bg(theme.bg_hover))
                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                    cx.stop_propagation();
                })
                .on_click(cx.listener(move |_, _, _, cx| {
                    {
                        let mut st = rc.borrow_mut();
                        st.settings_panel.visible = true;
                        st.settings_panel.collapsed = false;
                    }
                    cx.notify();
                }))
                .child(icons::icon(
                    icons::ICON_SLIDERS,
                    14.0,
                    theme.text_secondary,
                ))
                .into_any_element();
        }

        let is_default = params == GraphDisplayParams::default();
        let chevron = if collapsed {
            icons::ICON_CHEVRON_RIGHT
        } else {
            icons::ICON_CHEVRON_DOWN
        };

        let collapse = self.graph_panel_icon_button(
            format!("graph-settings-collapse-{}", tab_id.0),
            chevron,
            theme,
            cx,
            {
                let rc = Rc::clone(&state_rc);
                move |_, _, cx| {
                    {
                        let mut st = rc.borrow_mut();
                        st.settings_panel.collapsed = !st.settings_panel.collapsed;
                    }
                    cx.notify();
                }
            },
        );

        let mut panel = div()
            .id(ElementId::Name(
                format!("graph-settings-panel-{}", tab_id.0).into(),
            ))
            .absolute()
            .left(px(12.0))
            .top(px(12.0))
            .w(px(260.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .p(px(10.0))
            .bg(theme.bg_card)
            .border_1()
            .border_color(theme.border)
            .rounded_lg()
            .shadow_xl()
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
                            .text_sm()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.text_primary)
                            .child(self.t("graph.settings_title")),
                    )
                    .when(!is_default, |row| {
                        row.child(self.graph_panel_icon_button(
                            format!("graph-settings-reset-{}", tab_id.0),
                            icons::ICON_REFRESH,
                            theme,
                            cx,
                            {
                                let rc = Rc::clone(&state_rc);
                                move |this, _, cx| {
                                    let defaults = GraphDisplayParams::default();
                                    rc.borrow_mut().apply_display_params(defaults, true);
                                    this.persist_graph_params(defaults, cx);
                                    cx.notify();
                                }
                            },
                        ))
                    })
                    .child(self.graph_panel_icon_button(
                        format!("graph-settings-close-{}", tab_id.0),
                        icons::ICON_CLOSE,
                        theme,
                        cx,
                        {
                            let rc = Rc::clone(&state_rc);
                            move |_, _, cx| {
                                rc.borrow_mut().settings_panel.visible = false;
                                cx.notify();
                            }
                        },
                    )),
            );

        if !collapsed {
            panel = panel
                .child(self.render_graph_section_title("graph.settings_display", theme))
                .child(self.render_graph_slider(
                    tab_id,
                    GraphSliderId::NodeScale,
                    &params,
                    Rc::clone(&state_rc),
                    origins[GraphSliderId::NodeScale as usize].clone(),
                    theme,
                    cx,
                ))
                .child(self.render_graph_slider(
                    tab_id,
                    GraphSliderId::LabelScale,
                    &params,
                    Rc::clone(&state_rc),
                    origins[GraphSliderId::LabelScale as usize].clone(),
                    theme,
                    cx,
                ))
                .when(is_3d, |col| {
                    col.child(self.render_graph_slider(
                        tab_id,
                        GraphSliderId::DepthContrast,
                        &params,
                        Rc::clone(&state_rc),
                        origins[GraphSliderId::DepthContrast as usize].clone(),
                        theme,
                        cx,
                    ))
                })
                .child({
                    let rc = Rc::clone(&state_rc);
                    div()
                        .id(ElementId::Name(
                            format!("graph-settings-fade-overlap-{}", tab_id.0).into(),
                        ))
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
                            let next = {
                                let mut st = rc.borrow_mut();
                                let mut p = st.params;
                                p.fade_overlapping_labels = !p.fade_overlapping_labels;
                                st.apply_display_params(p, false);
                                p
                            };
                            this.persist_graph_params(next, cx);
                            cx.notify();
                        }))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_xs()
                                .text_color(theme.text_secondary)
                                .child(self.t("graph.settings_fade_overlapping_labels")),
                        )
                        .child(render_toggle_switch_with_theme(
                            params.fade_overlapping_labels,
                            theme,
                        ))
                })
                .child(
                    div()
                        .h(px(1.0))
                        .w_full()
                        .my(px(2.0))
                        .bg(theme.border),
                )
                .child(self.render_graph_section_title("graph.settings_forces", theme))
                .child(self.render_graph_slider(
                    tab_id,
                    GraphSliderId::Repulsion,
                    &params,
                    Rc::clone(&state_rc),
                    origins[GraphSliderId::Repulsion as usize].clone(),
                    theme,
                    cx,
                ))
                .child(self.render_graph_slider(
                    tab_id,
                    GraphSliderId::LinkDistance,
                    &params,
                    Rc::clone(&state_rc),
                    origins[GraphSliderId::LinkDistance as usize].clone(),
                    theme,
                    cx,
                ))
                .child(self.render_graph_slider(
                    tab_id,
                    GraphSliderId::CenterForce,
                    &params,
                    state_rc,
                    origins[GraphSliderId::CenterForce as usize].clone(),
                    theme,
                    cx,
                ));
        }

        panel.into_any_element()
    }

    fn render_graph_section_title(&self, key: &str, theme: &Theme) -> impl IntoElement {
        div()
            .text_xs()
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .text_color(theme.text_muted)
            .child(self.t(key))
    }

    #[allow(clippy::too_many_arguments)]
    fn render_graph_slider(
        &self,
        tab_id: TabId,
        id: GraphSliderId,
        params: &GraphDisplayParams,
        state_rc: Rc<RefCell<GraphViewState>>,
        origin_cell: Rc<Cell<f32>>,
        theme: &Theme,
        cx: &Context<Self>,
    ) -> AnyElement {
        let frac = id.fraction(params);
        let fill_w = SLIDER_TRACK_W * frac;
        let thumb_x = (SLIDER_TRACK_W - SLIDER_THUMB_W) * frac;
        let value_text = id.format_value(params);
        let track_bg = if theme.is_dark {
            gpui::rgba(0xffffff24)
        } else {
            gpui::rgba(0x0000001c)
        };
        let canvas_cell = Rc::clone(&origin_cell);

        div()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.text_secondary)
                            .child(self.t(id.label_key())),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.text_muted)
                            .child(value_text),
                    ),
            )
            .child(
                div()
                    .id(ElementId::Name(
                        SharedString::from(format!("graph-slider-{}-{}", tab_id.0, id as usize)),
                    ))
                    .relative()
                    .w(px(SLIDER_TRACK_W))
                    .h(px(18.0))
                    .flex()
                    .items_center()
                    .cursor(CursorStyle::PointingHand)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |_, event: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            let origin_x = origin_cell.get();
                            let mouse_x = f32::from(event.position.x);
                            let mut st = state_rc.borrow_mut();
                            st.settings_panel.active_slider = Some((id, origin_x));
                            st.update_active_slider(mouse_x);
                            cx.notify();
                        }),
                    )
                    .child(
                        gpui::canvas(
                            move |bounds, _, _| {
                                canvas_cell.set(f32::from(bounds.origin.x));
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .size_full(),
                    )
                    .child(
                        div()
                            .w_full()
                            .h(px(5.0))
                            .rounded_full()
                            .bg(track_bg)
                            .child(
                                div()
                                    .w(px(fill_w))
                                    .h_full()
                                    .rounded_full()
                                    .bg(theme.accent),
                            ),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(px(thumb_x))
                            .top(px(2.0))
                            .w(px(SLIDER_THUMB_W))
                            .h(px(SLIDER_THUMB_W))
                            .rounded_full()
                            .bg(gpui::white())
                            .border_1()
                            .border_color(if theme.is_dark {
                                gpui::rgba(0x00000040)
                            } else {
                                gpui::rgba(0x00000020)
                            })
                            .shadow_sm(),
                    ),
            )
            .into_any_element()
    }
}
