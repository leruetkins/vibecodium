use super::*;

pub(super) mod wheel;

#[derive(Clone, Copy, Debug)]
pub(crate) struct ActiveLeafFrameMetrics {
    pub left_w: f32,
    pub win_w: f32,
    pub avail_h: f32,
    pub div_len: f32,
    pub x0: f32,
    pub x1: f32,
    pub y1: f32,
    pub body_y0: f32,
    pub body_y1: f32,
    pub in_titlebar: bool,
    pub touches_left: bool,
    pub touches_right: bool,
    pub touches_bottom: bool,
}

impl ActiveLeafFrameMetrics {
    /// Returns `(top, bottom)` clipped to a vertical line spanning workspace `[ny .. ny + node_h]`.
    pub(crate) fn vertical_segment_in_span(&self, ny: f32, node_h: f32) -> Option<(f32, f32)> {
        let seg_top = self.body_y0;
        let seg_bot = if self.touches_bottom {
            self.avail_h
        } else {
            (self.body_y1 + self.div_len).min(self.avail_h)
        };
        let rel_top = (seg_top - ny).clamp(0.0, node_h);
        let rel_bot = (seg_bot - ny).clamp(0.0, node_h);
        (rel_bot > rel_top).then_some((rel_top, rel_bot))
    }

    /// Builds a `1px` vertical accent stripe for a side divider (`width = None` fills `left_0..right_0`;
    /// `Some(w)` pins `w` along `right_0`), snapping `top_0` / `bottom_0` when flush with workspace edges.
    pub(crate) fn render_vertical_edge_stripe(
        &self,
        id: &'static str,
        width: Option<f32>,
        color: gpui::Rgba,
    ) -> gpui::Stateful<Div> {
        let mut el = div().id(id).absolute().bg(color);
        el = match width {
            Some(w) => el.right_0().w(px(w)),
            None => el.left_0().right_0(),
        };
        if self.in_titlebar {
            el = el.top_0();
        } else {
            el = el.top(px(self.body_y0));
        }
        if self.touches_bottom {
            el = el.bottom_0();
        } else {
            let bot = (self.body_y1 + self.div_len).min(self.avail_h);
            let top = if self.in_titlebar { 0.0 } else { self.body_y0 };
            el = el.h(px((bot - top).max(0.0)));
        }
        el
    }
}

impl AppView {
    pub(super) fn render_leaf_tab_bar_strip(
        &self,
        leaf_id: crate::workspace::LeafId,
        in_titlebar: bool,
        available_strip_w: f32,
        theme: &Theme,
        window: &mut Window,
        cx: &Context<Self>,
    ) -> gpui::Stateful<Div> {
        let leaf = self.state.leaves.get(&leaf_id);
        let active_tab_index = leaf.map(|l| l.active_tab_index).unwrap_or(0);
        let num_tabs = leaf.map(|l| l.tabs.len()).unwrap_or(0);

        // Keep the panel strip an exact whole number of device pixels so its bottom
        // border coincides with the tabs' bottom and the active-tab baseline mask.
        let scale = window.scale_factor();
        let strip_h = if scale > 0.0 { (38.0 * scale).round() / scale } else { 38.0 };

        let tab_layout = crate::views::tabs_menu::calculate_tab_widths(
            num_tabs,
            Some(active_tab_index),
            available_strip_w,
            160.0,
            6.0,
            32.0,
            6.0,
            8.0,
            32.0,
            6.0,
        );
        let tab_widths = tab_layout.widths;
        let is_tabs_overflowing = tab_layout.is_overflowing;
        let effective_tab_gap = tab_layout.tab_gap;
        let active_tab_shrinking = is_tabs_overflowing
            && num_tabs > 1
            && active_tab_index < num_tabs
            && tab_widths.get(active_tab_index).copied().unwrap_or(160.0) < 160.0;

        let cap_top = 4.0;
        let sep_top = 13.0;
        let border_h = crate::snap::frame_border_px(scale);

        let is_leaf_focused = self.state.workspace.active_leaf == leaf_id;
        let is_multi_pane = self.state.leaves.len() > 1;
        let active_pane_border_color = if is_leaf_focused && is_multi_pane {
            theme.accent
        } else {
            theme.border
        };
        let is_tab_dragging = self.tab_drag.as_ref().is_some_and(|d| d.is_dragging);
        let hovered_tab = if is_tab_dragging {
            None
        } else {
            self.hovered_tab
                .and_then(|(l, i)| if l == leaf_id && i < num_tabs { Some(i) } else { None })
        };

        let mut tabs_strip = div()
            .id(gpui::ElementId::Name(format!("tabs-strip-inner-{}", leaf_id.0).into()))
            .flex()
            .flex_row()
            .items_end()
            .gap(px(effective_tab_gap))
            .h_full()
            .pl(px(8.0))
            .min_w_0()
            .when(is_tabs_overflowing, |d| d.flex_1())
            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                if !hovered {
                    this.tab_wheel_remainder.set(0.0);
                    if let Some((l, _)) = this.hovered_tab {
                        if l == leaf_id {
                            this.hovered_tab = None;
                            cx.notify();
                        }
                    }
                }
            }));

        let snap = |v: f32| if scale > 0.0 { (v * scale).round() / scale } else { v };
        let div_w = snap(1.0);
        let leading_extra_mr = (6.0 - effective_tab_gap).max(0.0);
        let leading_sep_right = snap(-3.0);
        let sep_right = snap(-(effective_tab_gap / 2.0).floor());

        let first_tab_active = active_tab_index == 0;
        let show_leading_divider = num_tabs > 0 && !first_tab_active && hovered_tab != Some(0);
        let divider_color = if theme.is_dark {
            gpui::rgba(0xcdd6f440)
        } else {
            gpui::rgba(0x1e203030)
        };

        let swap_buttons = self.config.ui.swap_tab_bar_buttons;

        let leading_button = if swap_buttons {
            div()
                .id(gpui::ElementId::Name(format!("leaf-btn-new-tab-{}", leaf_id.0).into()))
                .relative()
                .flex()
                .items_center()
                .justify_center()
                .h_full()
                .w(px(32.0))
                .mr(px(leading_extra_mr))
                .flex_shrink_0()
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, window, cx| {
                    if let Some(leaf) = this.state.leaves.get_mut(&leaf_id) {
                        let num = leaf.tabs.len();
                        leaf.tabs.insert(0, crate::workspace::Tab::new_empty());
                        if num > 0 {
                            leaf.active_tab_index = leaf.active_tab_index.saturating_add(1);
                        } else {
                            leaf.active_tab_index = 1;
                        }
                        this.select_leaf_tab(leaf_id, 0, window, cx);
                    }
                }))
                .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                    if *hovered {
                        if let Some((l, _)) = this.hovered_tab {
                            if l == leaf_id {
                                this.hovered_tab = None;
                                cx.notify();
                            }
                        }
                    }
                }))
                .when(show_leading_divider, |d| {
                    d.child(
                        div()
                            .id("new-tab-separator")
                            .absolute()
                            .top(px(sep_top))
                            .h(px(16.0))
                            .w(px(div_w))
                            .right(px(leading_sep_right))
                            .bg(divider_color),
                    )
                })
                .child(
                    div()
                        .id("btn-new-tab-inline-inner")
                        .flex()
                        .items_center()
                        .justify_center()
                        .w(px(28.0))
                        .h(px(28.0))
                        .rounded_md()
                        .cursor_pointer()
                        .hover(|h| h.bg(theme.bg_hover))
                        .child(icons::icon(icons::ICON_PLUS, 15.0, theme.text_muted)),
                )
        } else {
            div()
                .id(gpui::ElementId::Name(format!("leaf-btn-new-note-{}", leaf_id.0).into()))
                .relative()
                .flex()
                .items_center()
                .justify_center()
                .h_full()
                .w(px(32.0))
                .mr(px(leading_extra_mr))
                .flex_shrink_0()
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.state.workspace.active_leaf = leaf_id;
                    this.create_new_note_at_front(window, cx);
                }))
                .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                    if *hovered {
                        if let Some((l, _)) = this.hovered_tab {
                            if l == leaf_id {
                                this.hovered_tab = None;
                                cx.notify();
                            }
                        }
                    }
                }))
                .when(show_leading_divider, |d| {
                    d.child(
                        div()
                            .id("new-note-separator")
                            .absolute()
                            .top(px(sep_top))
                            .h(px(16.0))
                            .w(px(div_w))
                            .right(px(leading_sep_right))
                            .bg(divider_color),
                    )
                })
                .child(
                    div()
                        .id("btn-new-note-inline-inner")
                        .flex()
                        .items_center()
                        .justify_center()
                        .w(px(28.0))
                        .h(px(28.0))
                        .rounded_md()
                        .cursor_pointer()
                        .hover(|h| h.bg(theme.bg_hover))
                        .child(icons::icon(icons::ICON_NOTE_CREATE, 15.0, theme.text_muted)),
                )
        };

        tabs_strip = tabs_strip.child(leading_button);

        if let Some(leaf) = leaf {
            for (tab_idx, tab) in leaf.tabs.iter().enumerate() {
                let is_active = tab_idx == active_tab_index;
                let is_next_active = active_tab_index == tab_idx + 1;
                let is_last_tab = tab_idx + 1 == num_tabs;
                let show_divider = if is_last_tab {
                    !is_active && hovered_tab != Some(tab_idx)
                } else {
                    !is_active
                        && !is_next_active
                        && hovered_tab != Some(tab_idx)
                        && hovered_tab != Some(tab_idx + 1)
                };

                let (title, is_dirty, tab_path, tab_icon) = match &tab.content {
                    crate::workspace::TabContent::Document { id } => {
                        if let Some(doc) = self.state.documents.get(id) {
                            let display_title = self
                                .pending_rename_display_title(&doc.path)
                                .unwrap_or_else(|| doc.title.clone());
                            (display_title, doc.is_dirty, Some(doc.path.clone()), icons::ICON_FILE_TEXT)
                        } else if let Some(meta) = self.state.doc_meta.get(id) {
                            let display_title = self
                                .pending_rename_display_title(&meta.path)
                                .unwrap_or_else(|| meta.title.clone());
                            (display_title, meta.is_dirty, Some(meta.path.clone()), icons::ICON_FILE_TEXT)
                        } else {
                            (self.t("common.untitled"), false, None, icons::ICON_FILE_TEXT)
                        }
                    }
                    crate::workspace::TabContent::Empty => {
                        (self.t("tabs.newTab"), false, Some(std::path::PathBuf::from("newtab")), icons::ICON_FILE_TEXT)
                    }
                    crate::workspace::TabContent::Plugin { view_id } => {
                        (view_id.clone(), false, Some(std::path::PathBuf::from(format!("plugin:{}", view_id))), icons::ICON_PLUG)
                    }
                    crate::workspace::TabContent::Graph => {
                        (self.t("graph.tab_title"), false, None, icons::ICON_GRAPH)
                    }
                    crate::workspace::TabContent::FolderHierarchy => {
                        let lang = &self.config.ui.language;
                        let title = match self.folder_hierarchy_tab.as_ref().map(|s| s.mode) {
                            Some(crate::plugins::folder_hierarchy::BuilderMode::Remove) => {
                                crate::i18n::t("folder_hierarchy.modal.title_remove", lang)
                            }
                            _ => crate::i18n::t("folder_hierarchy.modal.title_build", lang),
                        };
                        (title, false, None, icons::ICON_FOLDER_INPUT)
                    }
                };

                let tab_w = tab_widths.get(tab_idx).copied().unwrap_or(160.0);
                let tab_path_context = tab_path.clone();
                let drag_title = title.clone();
                let is_dragged_tab = is_tab_dragging
                    && self
                        .tab_drag
                        .as_ref()
                        .is_some_and(|d| d.source_leaf == leaf_id && d.source_tab_id == tab.id);

                let is_focused_tab = is_active && is_leaf_focused;

                let mut tab_item = div()
                    .id(gpui::ElementId::Name(format!("leaf-tab-item-{}-{}", leaf_id.0, tab_idx).into()))
                    .relative()
                    .flex()
                    .flex_row()
                    .items_center()
                    .h_full()
                    .cursor_pointer()
                    .when(!is_tabs_overflowing, |d| {
                        d.w(px(tab_w)).flex_shrink_0()
                    })
                    .when(is_tabs_overflowing && is_active && !active_tab_shrinking && num_tabs > 1, |d| {
                        d.w(px(160.0)).flex_shrink_0()
                    })
                    .when(
                        is_tabs_overflowing
                            && ((is_active && (active_tab_shrinking || num_tabs <= 1))
                                || (!is_active && !active_tab_shrinking)),
                        |d| d.flex_1().min_w_0(),
                    )
                    .when(is_tabs_overflowing && !is_active && active_tab_shrinking, |d| {
                        d.w(px(0.0)).flex_shrink_0().overflow_hidden()
                    })
                    .when(is_dragged_tab, |d| d.opacity(0.45))
                    .child(
                        gpui::canvas(
                            {
                                let layout = self.tab_drop_layout.clone();
                                move |bounds, _, _| {
                                    layout.borrow_mut().record_tab_bounds(leaf_id, tab_idx, bounds);
                                }
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .inset_0(),
                    )
                    .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                        if this.tab_drag.as_ref().is_some_and(|d| d.is_dragging) {
                            return;
                        }
                        if *hovered && this.hovered_tab != Some((leaf_id, tab_idx)) {
                            this.hovered_tab = Some((leaf_id, tab_idx));
                            cx.notify();
                        }
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(Self::arm_tab_drag_listener(
                            leaf_id,
                            tab.id,
                            tab_idx,
                            drag_title.clone(),
                            tab_icon,
                        )),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.select_leaf_tab_centered(leaf_id, tab_idx, window, cx);
                    }))
                    .on_mouse_down(MouseButton::Middle, cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.close_leaf_tab(leaf_id, tab_idx, window, cx);
                    }));

                if let Some(p) = tab_path_context {
                    tab_item = tab_item.on_mouse_down(MouseButton::Right, cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        let x: f32 = event.position.x.into();
                        let y: f32 = event.position.y.into();
                        this.open_tab_context_menu(p.clone(), Some(leaf_id), Some(tab_idx), x, y, cx);
                    }));
                }

                let ext_r = (effective_tab_gap / 2.0).ceil();
                let ext_l = (effective_tab_gap - ext_r).max(0.0);
                let tab_id = tab.id;

                tab_item = tab_item.when(!is_active, |tab| {
                    // No own bg/bottom border: the strip's bottom border (titlebar-editor-
                    // bottom-border / leaf-panel-bottom-border) must show through uniformly.
                    // The tab's element border re-paints the same line with a different
                    // subpixel snap (border width stays fractional while the border div's
                    // layout height rounds to whole device pixels), darkening the line's
                    // top device row under every inactive tab.
                    let tab = tab.rounded_t_lg();
                    if hovered_tab == Some(tab_idx) {
                        tab.child(
                            div()
                                .absolute()
                                // Keep the hover fill strictly above the snapped bottom border
                                // so it never dims or clips the upper pixel row at fractional DPI.
                                .top(px(cap_top))
                                .bottom(px(border_h))
                                .left_0()
                                .right_0()
                                .rounded_t_lg()
                                .bg(theme.bg_hover),
                        )
                    } else {
                        tab
                    }
                });

                if show_divider && tab_w >= 2.0 {
                    tab_item = tab_item.child(
                        div()
                            .id(gpui::ElementId::Name(format!("leaf-tab-separator-{}-{}", leaf_id.0, tab_idx).into()))
                            .absolute()
                            .top(px(sep_top))
                            .h(px(16.0))
                            .w(px(div_w))
                            .right(px(sep_right))
                            .bg(divider_color),
                    );
                }

                tab_item = tab_item
                    .child(
                        div()
                            .id(gpui::ElementId::Name(format!("leaf-tab-hit-l-{}-{}", leaf_id.0, tab_idx).into()))
                            .absolute()
                            .top_0()
                            .bottom_0()
                            .left(px(-ext_l))
                            .w(px(ext_l))
                            .cursor_pointer()
                            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                                if this.tab_drag.as_ref().is_some_and(|d| d.is_dragging) {
                                    return;
                                }
                                if *hovered && this.hovered_tab != Some((leaf_id, tab_idx)) {
                                    this.hovered_tab = Some((leaf_id, tab_idx));
                                    cx.notify();
                                }
                            }))
                            .on_mouse_down(MouseButton::Left, cx.listener({
                                let title = drag_title.clone();
                                move |this, event: &MouseDownEvent, _, cx| {
                                    cx.stop_propagation();
                                    this.arm_tab_drag(
                                        leaf_id,
                                        tab_id,
                                        tab_idx,
                                        title.clone(),
                                        tab_icon,
                                        f32::from(event.position.x),
                                        f32::from(event.position.y),
                                        cx,
                                    );
                                }
                            }))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.select_leaf_tab_centered(leaf_id, tab_idx, window, cx);
                            })),
                    )
                    .child(
                        div()
                            .id(gpui::ElementId::Name(format!("leaf-tab-hit-r-{}-{}", leaf_id.0, tab_idx).into()))
                            .absolute()
                            .top_0()
                            .bottom_0()
                            .right(px(-ext_r))
                            .w(px(ext_r))
                            .cursor_pointer()
                            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                                if this.tab_drag.as_ref().is_some_and(|d| d.is_dragging) {
                                    return;
                                }
                                if *hovered && this.hovered_tab != Some((leaf_id, tab_idx)) {
                                    this.hovered_tab = Some((leaf_id, tab_idx));
                                    cx.notify();
                                }
                            }))
                            .on_mouse_down(MouseButton::Left, cx.listener({
                                let title = drag_title.clone();
                                move |this, event: &MouseDownEvent, _, cx| {
                                    cx.stop_propagation();
                                    this.arm_tab_drag(
                                        leaf_id,
                                        tab_id,
                                        tab_idx,
                                        title.clone(),
                                        tab_icon,
                                        f32::from(event.position.x),
                                        f32::from(event.position.y),
                                        cx,
                                    );
                                }
                            }))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.select_leaf_tab_centered(leaf_id, tab_idx, window, cx);
                            })),
                    );

                if is_active {
                    let active_tab_bg = theme.bg_editor;
                    let strip_bg = theme.bg_sidebar;
                    tab_item = tab_item.child(
                        gpui::canvas(
                            |_, _, _| {},
                            move |bounds, (), window, _| {
                                paint_active_tab_chrome(
                                    bounds,
                                    cap_top,
                                    border_h,
                                    active_tab_bg,
                                    strip_bg,
                                    active_pane_border_color,
                                    window,
                                );
                            },
                        )
                        .absolute()
                        .inset_0(),
                    );
                }

                tabs_strip = tabs_strip.child(
                    tab_item
                        // Tab selection area (icon + title + dirty dot)
                        .child(
                            div()
                                .id(gpui::ElementId::Name(
                                    format!("leaf-tab-select-{}-{}", leaf_id.0, tab_idx).into(),
                                 ))
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(if tab_w < 48.0 { px(2.0) } else { px(6.0) })
                                .h_full()
                                .pl(if !is_active && tab_w < 40.0 { px(2.0) } else { px(10.0) })
                                .pr(if tab_w < 40.0 { px(2.0) } else { px(4.0) })
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .cursor_pointer()
                                .child(icons::icon(
                                    tab_icon,
                                    12.0,
                                    if is_focused_tab {
                                        theme.accent
                                    } else if is_active {
                                        theme.text_secondary
                                    } else {
                                        theme.text_muted
                                    },
                                ))
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(if is_focused_tab {
                                            gpui::FontWeight::SEMIBOLD
                                        } else if is_active {
                                            gpui::FontWeight::MEDIUM
                                        } else {
                                            gpui::FontWeight::NORMAL
                                        })
                                        .text_color(if is_focused_tab {
                                            theme.text_primary
                                        } else if is_active {
                                            theme.text_secondary
                                        } else {
                                            theme.text_muted
                                        })
                                        .truncate()
                                        .flex_1()
                                        .min_w_0()
                                        .child(title),
                                )
                                .when(is_active && is_dirty, |tab| {
                                    tab.child(
                                        div()
                                            .text_xs()
                                            .text_color(theme.accent)
                                            .child("●"),
                                    )
                                }),
                        )
                        // Tab close button (isolated sibling)
                        .when(is_active || tab_w >= 56.0, |tab| {
                            tab.child(
                                div()
                                    .id(gpui::ElementId::Name(
                                        format!("leaf-tab-close-{}-{}", leaf_id.0, tab_idx).into(),
                                    ))
                                    .p_0p5()
                                    .mr_1p5()
                                    .flex_shrink_0()
                                    .rounded_sm()
                                    .cursor_pointer()
                                    .hover(|h| h.bg(theme.bg_hover))
                                    .child(icons::icon(icons::ICON_CLOSE, 10.0, theme.text_muted))
                                    .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| {
                                        cx.stop_propagation();
                                    })
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        cx.stop_propagation();
                                        this.close_leaf_tab(leaf_id, tab_idx, window, cx);
                                    })),
                            )
                        }),
                );
            }
        }

        let trailing_button = if swap_buttons {
            div()
                .id(gpui::ElementId::Name(format!("leaf-btn-new-note-{}", leaf_id.0).into()))
                .flex()
                .items_center()
                .justify_center()
                .h_full()
                .w(px(32.0))
                .flex_shrink_0()
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.state.workspace.active_leaf = leaf_id;
                    this.create_new_note(window, cx);
                }))
                .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                    if *hovered {
                        if let Some((l, _)) = this.hovered_tab {
                            if l == leaf_id {
                                this.hovered_tab = None;
                                cx.notify();
                            }
                        }
                    }
                }))
                .child(
                    div()
                        .id("btn-new-note-inline-inner")
                        .flex()
                        .items_center()
                        .justify_center()
                        .w(px(28.0))
                        .h(px(28.0))
                        .rounded_md()
                        .cursor_pointer()
                        .hover(|h| h.bg(theme.bg_hover))
                        .child(icons::icon(icons::ICON_NOTE_CREATE, 15.0, theme.text_muted)),
                )
        } else {
            div()
                .id(gpui::ElementId::Name(format!("leaf-btn-new-tab-{}", leaf_id.0).into()))
                .flex()
                .items_center()
                .justify_center()
                .h_full()
                .w(px(32.0))
                .flex_shrink_0()
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, window, cx| {
                    if let Some(leaf) = this.state.leaves.get_mut(&leaf_id) {
                        leaf.tabs.push(crate::workspace::Tab::new_empty());
                        let new_idx = leaf.tabs.len() - 1;
                        this.select_leaf_tab(leaf_id, new_idx, window, cx);
                    }
                }))
                .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                    if *hovered {
                        if let Some((l, _)) = this.hovered_tab {
                            if l == leaf_id {
                                this.hovered_tab = None;
                                cx.notify();
                            }
                        }
                    }
                }))
                .child(
                    div()
                        .id("btn-new-tab-inline-inner")
                        .flex()
                        .items_center()
                        .justify_center()
                        .w(px(28.0))
                        .h(px(28.0))
                        .rounded_md()
                        .cursor_pointer()
                        .hover(|h| h.bg(theme.bg_hover))
                        .child(icons::icon(icons::ICON_PLUS, 15.0, theme.text_muted)),
                )
        };

        let tabs_strip = wheel::attach(tabs_strip, leaf_id, cx);

        if in_titlebar {
            div()
                .id(gpui::ElementId::Name(format!("leaf-tab-strip-titlebar-{}", leaf_id.0).into()))
                .relative()
                .flex()
                .flex_row()
                .items_end()
                .gap(px(6.0))
                .min_w_0()
                .max_w(px(available_strip_w))
                .overflow_hidden()
                .when(is_tabs_overflowing, |d| d.w(px(available_strip_w)))
                .h_full()
                .child(self.record_strip_bounds_canvas(leaf_id))
                .child(tabs_strip)
                .child(trailing_button)
        } else {
            div()
                .id(gpui::ElementId::Name(format!("leaf-tab-strip-panel-{}", leaf_id.0).into()))
                .relative()
                .flex()
                .flex_row()
                .items_center()
                .h(px(strip_h))
                .w_full()
                .min_w_0()
                .bg(theme.bg_sidebar)
                .child(
                    div()
                        .id(gpui::ElementId::Name(format!("leaf-panel-bottom-border-{}", leaf_id.0).into()))
                        .absolute()
                        .bottom_0()
                        .left_0()
                        .right_0()
                        .h(px(border_h))
                        .bg(active_pane_border_color),
                )
                .child(
                    div()
                        .id(gpui::ElementId::Name(format!("leaf-tab-strip-panel-inner-{}", leaf_id.0).into()))
                        .relative()
                        .flex()
                        .flex_row()
                        .items_end()
                        .gap(px(6.0))
                        .min_w_0()
                        .max_w(px(available_strip_w))
                        .overflow_hidden()
                        .when(is_tabs_overflowing, |d| d.w(px(available_strip_w)))
                        .h_full()
                        .child(self.record_strip_bounds_canvas(leaf_id))
                        .child(tabs_strip)
                        .child(trailing_button),
                )
                .child(Self::attach_leaf_activate_mouse_down(
                    div()
                        .id(gpui::ElementId::Name(format!("leaf-panel-spacer-{}", leaf_id.0).into()))
                        .relative()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .child(self.record_strip_bounds_canvas(leaf_id)),
                    leaf_id,
                    cx,
                ))
                .child(
                    div()
                        .id(gpui::ElementId::Name(format!("leaf-panel-tabs-btn-wrap-{}", leaf_id.0).into()))
                        .flex()
                        .items_center()
                        .h_full()
                        .flex_shrink_0()
                        .px_1()
                        .child(self.render_leaf_tabs_dropdown_button(leaf_id, theme, cx)),
                )
        }
    }

    /// Activates `leaf_id` on left press without preventing default or stopping propagation,
    /// so native titlebar drag/double-click on `WindowControlArea::Drag` regions keeps working.
    fn attach_leaf_activate_mouse_down(
        el: gpui::Stateful<Div>,
        leaf_id: crate::workspace::LeafId,
        cx: &Context<Self>,
    ) -> gpui::Stateful<Div> {
        el.on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _, window, cx| {
                if this.state.workspace.active_leaf != leaf_id {
                    this.switch_to_leaf(leaf_id, window, cx);
                }
            }),
        )
    }

    pub(super) fn render_titlebar_editor_header(
        &self,
        is_maximized: bool,
        theme: &Theme,
        window: &mut Window,
        cx: &Context<Self>,
    ) -> gpui::Stateful<Div> {
        let scale = window.scale_factor();
        let div_len = crate::snap::frame_border_px(scale);

        let mut header = div()
            .id("titlebar-editor-header-col")
            .relative()
            .flex()
            .flex_row()
            .items_center()
            .flex_1()
            .h_full()
            .min_w_0()
            .overflow_hidden()
            .bg(theme.bg_sidebar)
            // Continuous bottom border line running across the editor header column
            .child(
                div()
                    .id("titlebar-editor-bottom-border")
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .right_0()
                    .h(px(div_len))
                    .bg(theme.border),
            );

        let top_cols = self.state.workspace.top_columns();
        let num_cols = top_cols.len();

        let win_w: f32 = window.viewport_size().width.into();
        let win_h: f32 = window.viewport_size().height.into();
        let (left_sb, right_sb) = self.effective_sidebar_widths(win_w);
        let macos_inset = super::sidebar_toggle::macos_traffic_light_inset(window);
        let sidebar_area_w = if self.sidebar_collapsed {
            44.0 + macos_inset
        } else {
            left_sb + div_len
        };
        let right_sidebar_area_w = if self.right_sidebar_collapsed { 0.0 } else { right_sb + div_len };
        let header_w = (win_w - sidebar_area_w - right_sidebar_area_w).max(100.0);
        let avail_h = (win_h - 66.0).max(100.0);
        let bell_w = if self.state.notifications.history_is_empty() { 0.0 } else { 32.0 };
        let right_controls_w = (if self.right_sidebar_collapsed { 178.0 } else { 40.0 }) + bell_w;

        for (col_idx, col) in top_cols.iter().enumerate() {
            let is_last = col_idx + 1 == num_cols;
            let col_w = self
                .state
                .workspace
                .leaf_pixel_bounds(col.leaf_id, header_w, avail_h, scale)
                .map(|(x0, _, x1, _)| (x1 - x0).max(0.0))
                .unwrap_or_else(|| (header_w * col.ratio).max(60.0));
            let raw_strip_w = if is_last {
                (col_w - right_controls_w - 40.0).max(40.0)
            } else {
                (col_w - 40.0).max(40.0)
            };
            let available_strip_w = if scale > 0.0 {
                ((raw_strip_w * scale).floor() / scale).max(40.0)
            } else {
                raw_strip_w
            };

            let mut col_div = div()
                .id(gpui::ElementId::from(("titlebar-top-col", col_idx)))
                .relative()
                .flex()
                .flex_row()
                .items_center()
                .h_full()
                .min_w_0()
                .overflow_hidden();

            if is_last {
                col_div = col_div.flex_1().min_w_0();
            } else {
                col_div = col_div.w(px(col_w)).flex_shrink_0();
            }

            if self.state.leaves.len() > 1 && self.state.workspace.active_leaf == col.leaf_id {
                col_div = col_div.child(
                    div()
                        .id(gpui::ElementId::from(("titlebar-col-bottom-border", col_idx)))
                        .absolute()
                        .bottom_0()
                        .left_0()
                        .right_0()
                        .h(px(div_len))
                        .bg(theme.accent),
                );
            }

            // Tab bar strip for this top column leaf
            col_div = col_div.child(
                self.render_leaf_tab_bar_strip(col.leaf_id, true, available_strip_w, theme, window, cx)
            );

            // Drag area filling empty space in this top column
            let drag_leaf_id = col.leaf_id;
            col_div = col_div.child(Self::attach_leaf_activate_mouse_down(
                div()
                    .id(gpui::ElementId::from(("titlebar-col-drag", col_idx)))
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .window_control_area(WindowControlArea::Drag)
                    // `occlude()` keeps the tracked root out of the hit test here;
                    // otherwise its `prevent_default` on mouse-down cancels the
                    // native window move.
                    .occlude()
                    .child(self.record_strip_bounds_canvas(drag_leaf_id)),
                drag_leaf_id,
                cx,
            ));

            // Open tabs dropdown button for this leaf on the right side of the window, closer to divider
            col_div = col_div.child(
                div()
                    .id(gpui::ElementId::from(("titlebar-col-tabs-btn-wrap", col_idx)))
                    .flex()
                    .items_center()
                    .h_full()
                    .flex_shrink_0()
                    .px_1()
                    .child(self.render_leaf_tabs_dropdown_button(col.leaf_id, theme, cx)),
            );

            // Notification bell sits at the editor header's right edge, next to
            // the tabs dropdown and before the window controls. It appears only
            // once the history has something to show.
            if is_last {
                if let Some(bell) = self.render_notification_bell(theme, cx) {
                    col_div = col_div.child(
                        div()
                            .id("titlebar-notification-bell-wrap")
                            .flex()
                            .items_center()
                            .h_full()
                            .flex_shrink_0()
                            .child(bell),
                    );
                }
            }

            // On the rightmost column: anchor the window controls
            if is_last {
                col_div = col_div.child(
                    div()
                        .id("titlebar-right-controls-group")
                        .flex()
                        .flex_row()
                        .items_center()
                        .h_full()
                        .flex_shrink_0()
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .h_full()
                                .flex_shrink_0()
                                .gap_1()
                                .px_1()
                                .child(self.render_right_sidebar_toggle_button(theme, cx)),
                        )
                        .when(self.right_sidebar_collapsed, |d| {
                            d.child(self.render_window_control_buttons(theme, is_maximized, cx))
                        }),
                );
            }

            header = header.child(col_div);

            // Draggable split divider after this column if present
            if let Some(ref div_info) = col.divider_after {
                let div_path = div_info.path.clone();
                let div_idx = div_info.divider_index;
                let init_ratio = div_info.initial_ratio;

                let is_active = self.split_drag_state.as_ref().map(|d| {
                    d.direction == crate::workspace::SplitDirection::Row
                        && d.path == div_path
                        && d.divider_index == div_idx
                }).unwrap_or(false);

                let is_hovered = self.hovered_split_divider.as_ref().map(|(dir, path, idx)| {
                    *dir == crate::workspace::SplitDirection::Row
                        && *path == div_path
                        && *idx == div_idx
                }).unwrap_or(false);

                let is_resizing_or_hovered = is_active || is_hovered;
                let divider_color = if is_resizing_or_hovered { theme.accent } else { theme.border };
                let touches_active_top_col = self.state.leaves.len() > 1
                    && (col.leaf_id == self.state.workspace.active_leaf
                        || top_cols
                            .get(col_idx + 1)
                            .is_some_and(|next| next.leaf_id == self.state.workspace.active_leaf));

                header = header.child(
                    div()
                        .id(gpui::ElementId::from(("titlebar-split-divider", col_idx)))
                        .relative()
                        .w(px(div_len))
                        .h_full()
                        .flex_shrink_0()
                        .bg(divider_color)
                        .when(touches_active_top_col, |d| {
                            d.child(
                                div()
                                    .absolute()
                                    .bottom_0()
                                    .left_0()
                                    .right_0()
                                    .h(px(div_len))
                                    .bg(theme.accent),
                            )
                        })
                        .child(
                            div()
                                .id(gpui::ElementId::from(("titlebar-split-divider-hitbox", col_idx)))
                                .absolute()
                                .top_0()
                                .bottom_0()
                                .left(px(-4.0))
                                .w(px(9.0))
                                .cursor(gpui::CursorStyle::ResizeColumn)
                                .on_hover(cx.listener({
                                    let div_path = div_path.clone();
                                    move |this, hovered: &bool, _, cx| {
                                        this.hovered_split_divider = if *hovered && !this.is_dragging_scrollbar && !this.is_dragging_h_scrollbar {
                                            Some((crate::workspace::SplitDirection::Row, div_path.clone(), div_idx))
                                        } else {
                                            None
                                        };
                                        cx.notify();
                                    }
                                }))
                                .on_mouse_down(MouseButton::Left, cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                                    cx.stop_propagation();
                                    this.is_mouse_selecting = false;
                                    this.is_dragging_scrollbar = false;
                                    this.is_dragging_h_scrollbar = false;
                                    this.is_hovering_editor_scrollbar = false;
                                    this.is_hovering_editor_thumb = false;
                                    let top_y = this.current_scroll_top_f64();
                                    if let Some((view, doc)) = this.state.active_view_and_doc_mut() {
                                        view.viewport.offset = view.line_at_doc_y(doc.line_index.lines(), top_y);
                                    }
                                    let win_w: f32 = window.bounds().size.width.into();
                                    let (editor_left_w, editor_right_w) = this.effective_editor_side_widths(win_w);
                                    let workspace_w = (win_w - editor_left_w - editor_right_w).max(100.0);
                                    let span = (workspace_w * this.state.workspace.horizontal_span_of_node(&div_path)).max(100.0);
                                    this.split_drag_state = Some(crate::workspace::SplitDragState {
                                        path: div_path.clone(),
                                        direction: crate::workspace::SplitDirection::Row,
                                        divider_index: div_idx,
                                        start_pos: event.position.x.into(),
                                        span,
                                        initial_ratio: init_ratio,
                                    });
                                    window.set_custom_drag_cursor_style(Some(gpui::CursorStyle::ResizeColumn), cx);
                                    cx.notify();
                                })),
                        ),
                );
            }
        }

        header
    }

    pub(crate) fn active_leaf_frame_metrics(&self, window: &Window) -> Option<ActiveLeafFrameMetrics> {
        if self.state.leaves.len() <= 1 {
            return None;
        }
        let active_leaf = self.state.workspace.active_leaf;
        let win_w: f32 = window.bounds().size.width.into();
        let win_h: f32 = window.bounds().size.height.into();
        let scale = window.scale_factor();
        let (left_w, right_w) = self.effective_editor_side_widths(win_w);
        let avail_w = (win_w - left_w - right_w).max(100.0);
        let avail_h = (win_h - 66.0).max(100.0);
        let div_len = crate::snap::frame_border_px(scale);
        let strip_h = crate::workspace::snap_split_px(38.0, scale);

        let (x0, y0, x1, y1) = self
            .state
            .workspace
            .leaf_pixel_bounds(active_leaf, avail_w, avail_h, scale)?;
        let (h_start, h_width) = self.state.workspace.horizontal_span_of_leaf(active_leaf);
        let (v_start, v_height) = self.state.workspace.vertical_span_of_leaf(active_leaf);
        let in_titlebar = self.state.workspace.is_leaf_in_titlebar(active_leaf);

        let body_y0 = if in_titlebar {
            0.0
        } else {
            (y0 + strip_h - div_len).max(0.0)
        };

        Some(ActiveLeafFrameMetrics {
            left_w,
            win_w,
            avail_h,
            div_len,
            x0,
            x1,
            y1,
            body_y0,
            body_y1: y1,
            in_titlebar,
            touches_left: h_start <= 1e-4,
            touches_right: (h_start + h_width) >= 1.0 - 1e-4,
            touches_bottom: (v_start + v_height) >= 1.0 - 1e-4,
        })
    }

    pub(super) fn render_workspace_node(
        &self,
        node: &crate::workspace::WorkspaceNode,
        tree_path: &[usize],
        avail_w: f32,
        avail_h: f32,
        theme: &Theme,
        window: &mut Window,
        cx: &Context<Self>,
    ) -> gpui::Stateful<Div> {
        crate::perf::RedrawCounters::record(&crate::perf::REDRAW.workspace_node);
        let active_frame = self.active_leaf_frame_metrics(window);
        self.render_workspace_node_at(
            node,
            tree_path,
            0.0,
            0.0,
            avail_w,
            avail_h,
            active_frame.as_ref(),
            theme,
            window,
            cx,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn render_workspace_node_at(
        &self,
        node: &crate::workspace::WorkspaceNode,
        tree_path: &[usize],
        nx: f32,
        ny: f32,
        avail_w: f32,
        avail_h: f32,
        active_frame: Option<&ActiveLeafFrameMetrics>,
        theme: &Theme,
        window: &mut Window,
        cx: &Context<Self>,
    ) -> gpui::Stateful<Div> {
        match node {
            crate::workspace::WorkspaceNode::Split { direction, children, ratios } => {
                let is_row = *direction == crate::workspace::SplitDirection::Row;
                let mut container = div()
                    .id(gpui::ElementId::from(("split-container", tree_path.first().copied().unwrap_or(0))))
                    .flex()
                    .flex_1()
                    .size_full()
                    .min_w_0()
                    .min_h_0()
                    .overflow_hidden();

                if is_row {
                    container = container.flex_row();
                } else {
                    container = container.flex_col();
                }

                let scale = window.scale_factor();
                let main_avail = if is_row { avail_w } else { avail_h };
                let cross_avail = if is_row { avail_h } else { avail_w };
                let (div_len, panes) =
                    crate::workspace::split_pane_metrics(ratios, children.len(), main_avail, scale);

                for (idx, child) in children.iter().enumerate() {
                    let (offset, main_size) = panes[idx];
                    if idx > 0 {
                        let div_idx = idx - 1;
                        let div_path = tree_path.to_vec();
                        let dir = *direction;
                        let init_ratio = ratios.get(div_idx).copied().unwrap_or(0.5);

                        let is_active = self.split_drag_state.as_ref().map(|d| {
                            d.direction == dir && d.path == div_path && d.divider_index == div_idx
                        }).unwrap_or(false);

                        let is_hovered = self.hovered_split_divider.as_ref().map(|(d, path, idx)| {
                            *d == dir && *path == div_path && *idx == div_idx
                        }).unwrap_or(false);

                        let is_resizing_or_hovered = is_active || is_hovered;
                        let divider_color = if is_resizing_or_hovered { theme.accent } else { theme.border };

                        let mut divider_el = div()
                            .id(gpui::ElementId::from(("split-divider", div_idx)))
                            .relative()
                            .flex_shrink_0()
                            .bg(divider_color);

                        let prev_end = panes[idx - 1].0 + panes[idx - 1].1;
                        if is_row {
                            divider_el = divider_el.w(px(div_len)).h_full();
                            if !is_resizing_or_hovered {
                                if let Some(m) = active_frame {
                                    let div_x0 = nx + prev_end;
                                    let div_x1 = nx + offset;
                                    if (m.x1 - div_x0).abs() <= 1.5 || (m.x0 - div_x1).abs() <= 1.5 {
                                        if let Some((seg_top, seg_bot)) = m.vertical_segment_in_span(ny, avail_h) {
                                            divider_el = divider_el.child(
                                                div()
                                                    .absolute()
                                                    .top(px(seg_top))
                                                    .h(px(seg_bot - seg_top))
                                                    .left_0()
                                                    .right_0()
                                                    .bg(theme.accent),
                                            );
                                        }
                                    }
                                }
                            }
                            divider_el = divider_el
                                .child(
                                    div()
                                        .id(gpui::ElementId::from(("split-divider-hitbox-r", div_idx)))
                                        .absolute()
                                        .top_0()
                                        .bottom_0()
                                        .left(px(-4.0))
                                        .w(px(9.0))
                                        .cursor(gpui::CursorStyle::ResizeColumn)
                                        .on_hover(cx.listener({
                                            let div_path = div_path.clone();
                                            move |this, hovered: &bool, _, cx| {
                                                this.hovered_split_divider = if *hovered && !this.is_dragging_scrollbar && !this.is_dragging_h_scrollbar {
                                                    Some((dir, div_path.clone(), div_idx))
                                                } else {
                                                    None
                                                };
                                                cx.notify();
                                            }
                                        }))
                                        .on_mouse_down(MouseButton::Left, cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                                            cx.stop_propagation();
                                            this.is_mouse_selecting = false;
                                            this.is_dragging_scrollbar = false;
                                            this.is_dragging_h_scrollbar = false;
                                            this.is_hovering_editor_scrollbar = false;
                                            this.is_hovering_editor_thumb = false;
                                            let top_y = this.current_scroll_top_f64();
                                            if let Some((view, doc)) = this.state.active_view_and_doc_mut() {
                                                view.viewport.offset = view.line_at_doc_y(doc.line_index.lines(), top_y);
                                            }
                                            let span = avail_w.max(100.0);
                                            this.split_drag_state = Some(crate::workspace::SplitDragState {
                                                path: div_path.clone(),
                                                direction: dir,
                                                divider_index: div_idx,
                                                start_pos: event.position.x.into(),
                                                span,
                                                initial_ratio: init_ratio,
                                            });
                                            window.set_custom_drag_cursor_style(Some(gpui::CursorStyle::ResizeColumn), cx);
                                            cx.notify();
                                        }))
                                );
                        } else {
                            divider_el = divider_el.h(px(div_len)).w_full();
                            if !is_resizing_or_hovered {
                                if let Some(m) = active_frame {
                                    let div_y0 = ny + prev_end;
                                    if (m.y1 - div_y0).abs() <= 1.5 {
                                        let mut seg_left = (m.x0 - nx).clamp(0.0, avail_w);
                                        let mut seg_right = (m.x1 - nx).clamp(0.0, avail_w);
                                        if seg_left > 0.5 {
                                            seg_left = (seg_left - div_len).max(0.0);
                                        }
                                        if seg_right + 0.5 < avail_w {
                                            seg_right = (seg_right + div_len).min(avail_w);
                                        }
                                        if seg_right > seg_left {
                                            divider_el = divider_el.child(
                                                div()
                                                    .absolute()
                                                    .top_0()
                                                    .bottom_0()
                                                    .left(px(seg_left))
                                                    .w(px(seg_right - seg_left))
                                                    .bg(theme.accent),
                                            );
                                        }
                                    }
                                }
                            }
                            divider_el = divider_el
                                .child(
                                    div()
                                        .id(gpui::ElementId::from(("split-divider-hitbox-c", div_idx)))
                                        .absolute()
                                        .left_0()
                                        .right_0()
                                        .top(px(-4.0))
                                        .h(px(9.0))
                                        .cursor(gpui::CursorStyle::ResizeRow)
                                        .on_hover(cx.listener({
                                            let div_path = div_path.clone();
                                            move |this, hovered: &bool, _, cx| {
                                                this.hovered_split_divider = if *hovered && !this.is_dragging_scrollbar && !this.is_dragging_h_scrollbar {
                                                    Some((dir, div_path.clone(), div_idx))
                                                } else {
                                                    None
                                                };
                                                cx.notify();
                                            }
                                        }))
                                        .on_mouse_down(MouseButton::Left, cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                                            cx.stop_propagation();
                                            this.is_mouse_selecting = false;
                                            this.is_dragging_scrollbar = false;
                                            this.is_dragging_h_scrollbar = false;
                                            this.is_hovering_editor_scrollbar = false;
                                            this.is_hovering_editor_thumb = false;
                                            let top_y = this.current_scroll_top_f64();
                                            if let Some((view, doc)) = this.state.active_view_and_doc_mut() {
                                                view.viewport.offset = view.line_at_doc_y(doc.line_index.lines(), top_y);
                                            }
                                            let win_h: f32 = window.bounds().size.height.into();
                                            let span = (win_h - 66.0).max(100.0);
                                            this.split_drag_state = Some(crate::workspace::SplitDragState {
                                                path: div_path.clone(),
                                                direction: dir,
                                                divider_index: div_idx,
                                                start_pos: event.position.y.into(),
                                                span,
                                                initial_ratio: init_ratio,
                                            });
                                            window.set_custom_drag_cursor_style(Some(gpui::CursorStyle::ResizeRow), cx);
                                            cx.notify();
                                        }))
                                );
                        }
                        container = container.child(divider_el);
                    }

                    let is_last = idx + 1 == children.len();
                    let (cell_x, cell_y, cell_w, cell_h) = if is_row {
                        (nx + offset, ny, main_size, cross_avail)
                    } else {
                        (nx, ny + offset, cross_avail, main_size)
                    };

                    let mut child_path = tree_path.to_vec();
                    child_path.push(idx);

                    let child_rendered = self.render_workspace_node_at(
                        child,
                        &child_path,
                        cell_x,
                        cell_y,
                        cell_w,
                        cell_h,
                        active_frame,
                        theme,
                        window,
                        cx,
                    );
                    let mut pane_wrapper = div()
                        .flex()
                        .min_w_0()
                        .min_h_0()
                        .overflow_hidden();

                    if is_row {
                        if is_last {
                            pane_wrapper = pane_wrapper.flex_1().min_w_0().h_full();
                        } else {
                            pane_wrapper = pane_wrapper.w(px(main_size)).flex_shrink_0().h_full();
                        }
                    } else {
                        if is_last {
                            pane_wrapper = pane_wrapper.flex_1().min_h_0().w_full();
                        } else {
                            pane_wrapper = pane_wrapper.h(px(main_size)).flex_shrink_0().w_full();
                        }
                    }

                    container = container.child(pane_wrapper.child(child_rendered));
                }

                container
            }
            crate::workspace::WorkspaceNode::Leaf { id } => {
                self.render_workspace_leaf(*id, theme, window, cx)
            }
        }
    }

    pub(super) fn render_workspace_leaf(
        &self,
        leaf_id: crate::workspace::LeafId,
        theme: &Theme,
        window: &mut Window,
        cx: &Context<Self>,
    ) -> gpui::Stateful<Div> {
        let is_active = self.state.workspace.active_leaf == leaf_id;
        let in_titlebar = self.state.workspace.is_leaf_in_titlebar(leaf_id);
        let scale = window.scale_factor();
        let strip_h = if scale > 0.0 { (38.0 * scale).round() / scale } else { 38.0 };
        let body_top_offset = if in_titlebar { 0.0 } else { strip_h };

        let mut leaf_container = div()
            .id(gpui::ElementId::Name(format!("workspace-leaf-{}", leaf_id.0).into()))
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .size_full()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .bg(theme.bg_editor)
            .child(self.record_leaf_body_bounds_canvas(leaf_id, body_top_offset));

        if !in_titlebar {
            let viewport_w: f32 = window.viewport_size().width.into();
            let (sidebar_area_w, right_sidebar_area_w) = self.effective_editor_side_widths(viewport_w);
            let workspace_w = (viewport_w - sidebar_area_w - right_sidebar_area_w).max(100.0);
            let panel_w = (workspace_w * self.state.workspace.horizontal_width_ratio_of_leaf(leaf_id)).max(60.0);
            let raw_strip_w = (panel_w - 40.0).max(40.0);
            let available_strip_w = if scale > 0.0 {
                ((raw_strip_w * scale).floor() / scale).max(40.0)
            } else {
                raw_strip_w
            };
            leaf_container = leaf_container.child(self.render_leaf_tab_bar_strip(leaf_id, false, available_strip_w, theme, window, cx));
        }

        let active_tab = self.state.leaves.get(&leaf_id).and_then(|l| l.active_tab());
        let body_el: gpui::AnyElement = if let Some(tab) = active_tab {
            match &tab.content {
                crate::workspace::TabContent::Graph => {
                    self.render_graph_tab(tab.id, leaf_id, is_active, theme, window, cx)
                        .into_any_element()
                }
                crate::workspace::TabContent::FolderHierarchy => {
                    self.render_folder_hierarchy_tab(leaf_id, is_active, theme, window, cx)
                        .into_any_element()
                }
                _ if is_active => {
                    self.render_central_editor(None, None, true, Some(leaf_id), theme, window, cx)
                        .into_any_element()
                }
                crate::workspace::TabContent::Document { id } => {
                    if let Some(doc) = self.state.documents.get(id) {
                        let view = self.state.views.get(&tab.id);
                        self.render_central_editor(view, Some(doc), false, Some(leaf_id), theme, window, cx)
                            .into_any_element()
                    } else {
                        div()
                            .flex()
                            .items_center()
                            .justify_center()
                            .size_full()
                            .text_color(theme.text_muted)
                            .child("Document not found")
                            .into_any_element()
                    }
                }
                crate::workspace::TabContent::Empty => {
                    self.render_central_editor(None, None, false, Some(leaf_id), theme, window, cx)
                        .into_any_element()
                }
                crate::workspace::TabContent::Plugin { view_id } => {
                    if let Some(leaf) = self.plugin_leaf_views.get(view_id) {
                        div()
                            .id(gpui::ElementId::Name(format!("leaf-plugin-view-{}", leaf_id.0).into()))
                            .flex()
                            .flex_col()
                            .size_full()
                            .p(px(16.0))
                            .overflow_scroll()
                            .child(crate::plugins::ui::render_ui_node(
                                &leaf.tree,
                                &leaf.plugin_id,
                                0,
                                theme,
                                self.active_plugin_input.as_ref(),
                                &self.plugin_input_focus_handle,
                                self.active_plugin_select.as_ref(),
                                self.plugin_select_popup.as_ref(),
                                self.plugin_input_blink.visible(),
                                window,
                                cx,
                                None,
                            ))
                            .into_any_element()
                    } else {
                        div().into_any_element()
                    }
                }
            }
        } else {
            div()
                .flex()
                .items_center()
                .justify_center()
                .size_full()
                .text_color(theme.text_muted)
                .child("No open tabs")
                .into_any_element()
        };

        leaf_container = leaf_container.child(body_el);

        leaf_container
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct TabCapCacheKey {
    cap_w: u32,
    cap_h: u32,
    border_dev: u32,
    r_flare_dev: u32,
    r_top_dev: u32,
    fill_rgba: u32,
    stroke_rgba: u32,
}

fn rgba_to_u32(c: gpui::Rgba) -> u32 {
    let r = (c.r.clamp(0.0, 1.0) * 255.0).round() as u32;
    let g = (c.g.clamp(0.0, 1.0) * 255.0).round() as u32;
    let b = (c.b.clamp(0.0, 1.0) * 255.0).round() as u32;
    let a = (c.a.clamp(0.0, 1.0) * 255.0).round() as u32;
    (r << 24) | (g << 16) | (b << 8) | a
}

fn alpha_mask_to_solid_bgra(src: &[u8], color: gpui::Rgba) -> Vec<u8> {
    let r = (color.r.clamp(0.0, 1.0) * 255.0).round() as u8;
    let g = (color.g.clamp(0.0, 1.0) * 255.0).round() as u8;
    let b = (color.b.clamp(0.0, 1.0) * 255.0).round() as u8;
    let a_mul = color.a.clamp(0.0, 1.0);
    let mut out = Vec::with_capacity(src.len());
    for px in src.chunks_exact(4) {
        let cov = px[3];
        if cov == 0 {
            out.extend_from_slice(&[0, 0, 0, 0]);
        } else {
            let a = if (a_mul - 1.0).abs() < 1e-4 {
                cov
            } else {
                (cov as f32 * a_mul).round().clamp(0.0, 255.0) as u8
            };
            out.extend_from_slice(&[b, g, r, a]);
        }
    }
    out
}

fn mirror_bgra_horizontal(width: u32, src: &[u8]) -> Vec<u8> {
    let mut out = src.to_vec();
    let row_bytes = width as usize * 4;
    for row in out.chunks_exact_mut(row_bytes) {
        let mut l = 0;
        let mut r = row_bytes.saturating_sub(4);
        while l < r {
            for c in 0..4 {
                row.swap(l + c, r + c);
            }
            l += 4;
            r -= 4;
        }
    }
    out
}

fn make_render_image(width: u32, height: u32, bgra: Vec<u8>) -> Option<std::sync::Arc<gpui::RenderImage>> {
    let img = image::RgbaImage::from_raw(width, height, bgra)?;
    let frame = image::Frame::new(img);
    Some(std::sync::Arc::new(gpui::RenderImage::new(
        smallvec::smallvec![frame],
    )))
}

#[derive(Clone)]
pub(super) struct ActiveTabCapSprites {
    pub left_fill: std::sync::Arc<gpui::RenderImage>,
    pub right_fill: std::sync::Arc<gpui::RenderImage>,
    pub left_stroke: std::sync::Arc<gpui::RenderImage>,
    pub right_stroke: std::sync::Arc<gpui::RenderImage>,
}

const CORNER_TAPER_PX: f32 = 2.0;
const CORNER_EDGE_ALPHA: f32 = 0.75;
const VERTICAL_EDGE_ALPHA: f32 = 0.88;

fn corner_taper_alpha(dist: f32) -> f32 {
    let t = (dist / CORNER_TAPER_PX).clamp(0.0, 1.0);
    CORNER_EDGE_ALPHA + (1.0 - CORNER_EDGE_ALPHA) * t
}

fn flare_vertical_radius(cap_h: u32, border_dev: u32, r_flare_dev: u32, r_top_dev: u32) -> f32 {
    let extra = if r_flare_dev >= 4
        && cap_h >= border_dev + r_top_dev + r_flare_dev + 2
    {
        2.0
    } else {
        0.0
    };
    r_flare_dev as f32 + extra
}

/// Applies subtle translucency (`CORNER_EDGE_ALPHA`) along the inner vertical wall
/// and a `2px` outer-edge transition at the top/bottom horizontal corners (`border_dev >= 2`).
fn apply_corner_edge_taper(
    data: &mut [u8],
    cap_w: u32,
    cap_h: u32,
    border_dev: u32,
    r_flare_dev: u32,
    r_top_dev: u32,
) {
    if border_dev < 2 || cap_w == 0 || cap_h == 0 {
        return;
    }
    let scale_alpha = |buf: &mut [u8], x: u32, y: u32, factor: f32| {
        if x >= cap_w || y >= cap_h || factor >= 0.999 {
            return;
        }
        let idx = ((y * cap_w + x) * 4) as usize;
        if idx + 3 < buf.len() && buf[idx + 3] > 0 {
            buf[idx + 3] = ((buf[idx + 3] as f32) * factor).round().clamp(0.0, 255.0) as u8;
        }
    };

    let border = border_dev as f32;
    let r_flare_v = flare_vertical_radius(cap_h, border_dev, r_flare_dev, r_top_dev);
    let y_top_tan = 0.5 * border + r_top_dev as f32;
    let y_bot_tan = cap_h as f32 - 0.5 * border - r_flare_v;

    // 1. Vertical wall inner pixel(s): uniform slight translucency along the vertical segment.
    if y_bot_tan > y_top_tan {
        let y_start = (y_top_tan - 1.0).floor().max(0.0) as u32;
        let y_end = y_bot_tan.floor().min((cap_h - 1) as f32) as u32;
        for x in (r_flare_dev + 1)..(r_flare_dev + border_dev).min(cap_w) {
            for py in y_start..=y_end {
                scale_alpha(data, x, py, VERTICAL_EDGE_ALPHA);
            }
        }
    }

    // 2. Top corner tangent upper row(s): short transition only at the cap boundary.
    let x_top_tan = r_flare_dev as f32 + 0.5 * border + r_top_dev as f32;
    let top_x_start = x_top_tan.floor().max(0.0) as u32;
    for y in 0..(border_dev - 1).min(cap_h) {
        for px in top_x_start..cap_w {
            scale_alpha(data, px, y, CORNER_EDGE_ALPHA);
        }
    }

    // 3. Bottom flare tangent lower row(s): short transition only at the cap boundary.
    if r_flare_dev > 0 && cap_h >= border_dev {
        for y in (cap_h - (border_dev - 1))..cap_h {
            scale_alpha(data, 0, y, CORNER_EDGE_ALPHA);
        }
    }
}

fn rasterize_tab_cap_sprites(
    key: TabCapCacheKey,
    fill: gpui::Rgba,
    stroke_color: gpui::Rgba,
) -> Option<ActiveTabCapSprites> {
    // Cubic Bezier control-point factor approximating a 90-degree circular arc.
    const K: f32 = 0.55228475;

    let border = key.border_dev as f32;
    let r_flare = key.r_flare_dev as f32;
    let r_flare_v = flare_vertical_radius(key.cap_h, key.border_dev, key.r_flare_dev, key.r_top_dev);
    let r_top = key.r_top_dev as f32;
    let w = key.cap_w as f32;
    let h = key.cap_h as f32;

    let x_wall = r_flare + 0.5 * border;
    let y_top = 0.5 * border;
    let y_base = h - 0.5 * border;

    let trace_contour = |pb: &mut tiny_skia::PathBuilder| {
        pb.move_to(0.0, y_base);
        if r_flare > 0.01 {
            pb.cubic_to(
                r_flare * K,
                y_base,
                x_wall,
                y_base - r_flare_v * (1.0 - K),
                x_wall,
                y_base - r_flare_v,
            );
        }
        if y_base - r_flare_v > y_top + r_top + 0.01 {
            pb.line_to(x_wall, y_top + r_top);
        }
        if r_top > 0.01 {
            pb.cubic_to(
                x_wall,
                y_top + r_top * (1.0 - K),
                x_wall + r_top * (1.0 - K),
                y_top,
                x_wall + r_top,
                y_top,
            );
        }
        if w > x_wall + r_top + 0.01 {
            pb.line_to(w, y_top);
        }
    };

    let mut mask_paint = tiny_skia::Paint::default();
    mask_paint.set_color(tiny_skia::Color::WHITE);
    mask_paint.anti_alias = true;

    let mut fill_pixmap = tiny_skia::Pixmap::new(key.cap_w, key.cap_h)?;
    let mut fill_pb = tiny_skia::PathBuilder::new();
    trace_contour(&mut fill_pb);
    fill_pb.line_to(w, h);
    fill_pb.line_to(0.0, h);
    fill_pb.close();
    if let Some(fill_path) = fill_pb.finish() {
        fill_pixmap.fill_path(
            &fill_path,
            &mask_paint,
            tiny_skia::FillRule::Winding,
            tiny_skia::Transform::identity(),
            None,
        );
    }

    let mut stroke_pixmap = tiny_skia::Pixmap::new(key.cap_w, key.cap_h)?;
    let mut stroke_pb = tiny_skia::PathBuilder::new();
    trace_contour(&mut stroke_pb);
    if let Some(stroke_path) = stroke_pb.finish() {
        let stroke = tiny_skia::Stroke {
            width: border,
            ..Default::default()
        };
        stroke_pixmap.stroke_path(
            &stroke_path,
            &mask_paint,
            &stroke,
            tiny_skia::Transform::identity(),
            None,
        );
    }

    apply_corner_edge_taper(
        stroke_pixmap.data_mut(),
        key.cap_w,
        key.cap_h,
        key.border_dev,
        key.r_flare_dev,
        key.r_top_dev,
    );

    let left_fill_bgra = alpha_mask_to_solid_bgra(fill_pixmap.data(), fill);
    let right_fill_bgra = mirror_bgra_horizontal(key.cap_w, &left_fill_bgra);
    let left_stroke_bgra = alpha_mask_to_solid_bgra(stroke_pixmap.data(), stroke_color);
    let right_stroke_bgra = mirror_bgra_horizontal(key.cap_w, &left_stroke_bgra);

    Some(ActiveTabCapSprites {
        left_fill: make_render_image(key.cap_w, key.cap_h, left_fill_bgra)?,
        right_fill: make_render_image(key.cap_w, key.cap_h, right_fill_bgra)?,
        left_stroke: make_render_image(key.cap_w, key.cap_h, left_stroke_bgra)?,
        right_stroke: make_render_image(key.cap_w, key.cap_h, right_stroke_bgra)?,
    })
}

pub(super) fn get_or_build_active_tab_caps(
    cap_w: u32,
    cap_h: u32,
    border_dev: u32,
    r_flare_dev: u32,
    r_top_dev: u32,
    fill: gpui::Rgba,
    stroke: gpui::Rgba,
) -> Option<ActiveTabCapSprites> {
    static CACHE: std::sync::OnceLock<
        std::sync::Mutex<Vec<(TabCapCacheKey, ActiveTabCapSprites)>>,
    > = std::sync::OnceLock::new();

    if cap_w == 0 || cap_h == 0 || border_dev == 0 {
        return None;
    }

    let key = TabCapCacheKey {
        cap_w,
        cap_h,
        border_dev,
        r_flare_dev,
        r_top_dev,
        fill_rgba: rgba_to_u32(fill),
        stroke_rgba: rgba_to_u32(stroke),
    };

    let cache = CACHE.get_or_init(|| std::sync::Mutex::new(Vec::new()));
    {
        let guard = cache.lock().ok()?;
        if let Some((_, sprites)) = guard.iter().find(|(k, _)| *k == key) {
            return Some(sprites.clone());
        }
    }

    let sprites = rasterize_tab_cap_sprites(key, fill, stroke)?;
    if let Ok(mut guard) = cache.lock() {
        if let Some((_, existing)) = guard.iter().find(|(k, _)| *k == key) {
            return Some(existing.clone());
        }
        if guard.len() >= 24 {
            guard.remove(0);
        }
        guard.push((key, sprites.clone()));
    }
    Some(sprites)
}

#[derive(Clone, Copy, Debug)]
pub(super) struct ActiveTabChromeLayout {
    pub cap_w: u32,
    pub cap_h: u32,
    pub border_dev: u32,
    pub r_flare_dev: u32,
    pub r_top_dev: u32,
    pub left_cap_x_dev: f32,
    pub right_cap_x_dev: f32,
    pub y_top_dev: f32,
    pub left_inner_end_dev: f32,
    pub right_inner_start_dev: f32,
    pub scale: f32,
}

pub(super) fn compute_active_tab_chrome_layout(
    bounds: gpui::Bounds<gpui::Pixels>,
    cap_top: f32,
    border_h: f32,
    scale: f32,
) -> Option<ActiveTabChromeLayout> {
    let w: f32 = bounds.size.width.into();
    let h: f32 = bounds.size.height.into();
    if w <= 0.0 || h <= 0.0 {
        return None;
    }

    let scale = if scale > 0.0 { scale } else { 1.0 };
    let border_dev = (border_h * scale).round().max(1.0);
    let x0_dev = (f32::from(bounds.origin.x) * scale).round();
    let x1_dev = (f32::from(bounds.origin.x + bounds.size.width) * scale).round();
    let y_top_dev = ((f32::from(bounds.origin.y) + cap_top) * scale).round();
    let y_bottom_dev = (f32::from(bounds.origin.y + bounds.size.height) * scale).round();

    let cap_h_f = y_bottom_dev - y_top_dev;
    let inner_w_dev = (x1_dev - x0_dev).max(0.0);
    if cap_h_f <= border_dev || inner_w_dev < 2.0 * border_dev {
        return None;
    }

    let max_r_v = ((cap_h_f - border_dev) * 0.5).floor();
    let max_r_h = ((inner_w_dev - 2.0 * border_dev) * 0.5).floor();
    let r_flare_dev = (8.0 * scale).round().min(max_r_v).max(0.0);
    let r_top_dev = (8.0 * scale).round().min(max_r_v).min(max_r_h).max(0.0);
    let cap_w_f = r_flare_dev + border_dev + r_top_dev;

    Some(ActiveTabChromeLayout {
        cap_w: cap_w_f as u32,
        cap_h: cap_h_f as u32,
        border_dev: border_dev as u32,
        r_flare_dev: r_flare_dev as u32,
        r_top_dev: r_top_dev as u32,
        left_cap_x_dev: x0_dev - r_flare_dev,
        right_cap_x_dev: x1_dev + r_flare_dev - cap_w_f,
        y_top_dev,
        left_inner_end_dev: x0_dev + border_dev + r_top_dev,
        right_inner_start_dev: x1_dev - border_dev - r_top_dev,
        scale,
    })
}

fn paint_active_tab_chrome(
    bounds: gpui::Bounds<gpui::Pixels>,
    cap_top: f32,
    border_h: f32,
    fill: gpui::Rgba,
    strip_bg: gpui::Rgba,
    stroke: gpui::Rgba,
    window: &mut Window,
) {
    let Some(layout) = compute_active_tab_chrome_layout(
        bounds,
        cap_top,
        border_h,
        window.scale_factor(),
    ) else {
        return;
    };

    let Some(caps) = get_or_build_active_tab_caps(
        layout.cap_w,
        layout.cap_h,
        layout.border_dev,
        layout.r_flare_dev,
        layout.r_top_dev,
        fill,
        stroke,
    ) else {
        return;
    };

    let scale = layout.scale;
    // Offset slightly so `floor` on origin and `ceil` on size inside `paint_image` land
    // on exact 1:1 physical pixels without texel resampling.
    let cap_size = gpui::size(
        px((layout.cap_w as f32 - 0.001) / scale),
        px((layout.cap_h as f32 - 0.001) / scale),
    );
    let y_origin = px((layout.y_top_dev + 0.001) / scale);
    let left_bounds = gpui::Bounds::new(
        gpui::point(px((layout.left_cap_x_dev + 0.001) / scale), y_origin),
        cap_size,
    );
    let right_bounds = gpui::Bounds::new(
        gpui::point(px((layout.right_cap_x_dev + 0.001) / scale), y_origin),
        cap_size,
    );

    // Clear the strip bottom border under the outer flare regions so the corner-tapered
    // upper edge of `left_stroke` / `right_stroke` blends cleanly over `strip_bg` without
    // double-blending on top of the strip border below.
    let border_log = layout.border_dev as f32 / scale;
    let base_y = (layout.y_top_dev + layout.cap_h as f32 - layout.border_dev as f32) / scale;
    let cap_w_log = layout.cap_w as f32 / scale;
    if layout.border_dev >= 2 {
        window.paint_quad(gpui::fill(
            gpui::Bounds::new(
                gpui::point(px(layout.left_cap_x_dev / scale), px(base_y)),
                gpui::size(px(cap_w_log), px(border_log)),
            ),
            strip_bg,
        ));
        window.paint_quad(gpui::fill(
            gpui::Bounds::new(
                gpui::point(px(layout.right_cap_x_dev / scale), px(base_y)),
                gpui::size(px(cap_w_log), px(border_log)),
            ),
            strip_bg,
        ));

        // Soften only the lower pixels of the strip's bottom border immediately adjacent to the
        // left and right flare corners, keeping the rest of the base line at full thickness.
        if layout.r_flare_dev > 0 {
            let taper_n = CORNER_TAPER_PX as u32;
            let feather_h = (layout.border_dev as f32 - 1.0) / scale;
            let lower_y = base_y + 1.0 / scale;
            let taper_log = taper_n as f32 / scale;
            let left_taper_x = (layout.left_cap_x_dev - taper_n as f32) / scale;
            let right_taper_x = (layout.right_cap_x_dev + layout.cap_w as f32) / scale;

            window.paint_quad(gpui::fill(
                gpui::Bounds::new(gpui::point(px(left_taper_x), px(lower_y)), gpui::size(px(taper_log), px(feather_h))),
                strip_bg,
            ));
            window.paint_quad(gpui::fill(
                gpui::Bounds::new(gpui::point(px(right_taper_x), px(lower_y)), gpui::size(px(taper_log), px(feather_h))),
                strip_bg,
            ));

            let step_w = 1.0 / scale;
            for i in 0..taper_n {
                let alpha_l = corner_taper_alpha((taper_n - 1 - i) as f32 + 0.5);
                window.paint_quad(gpui::fill(
                    gpui::Bounds::new(
                        gpui::point(px(left_taper_x + i as f32 / scale), px(lower_y)),
                        gpui::size(px(step_w), px(feather_h)),
                    ),
                    gpui::Rgba { a: stroke.a * alpha_l, ..stroke },
                ));
                let alpha_r = corner_taper_alpha(i as f32 + 0.5);
                window.paint_quad(gpui::fill(
                    gpui::Bounds::new(
                        gpui::point(px(right_taper_x + i as f32 / scale), px(lower_y)),
                        gpui::size(px(step_w), px(feather_h)),
                    ),
                    gpui::Rgba { a: stroke.a * alpha_r, ..stroke },
                ));
            }
        }
    }

    // Paint fill layer first, then stroke layer, so GPU linear-space blending matches
    // the straight quad top border identically on both inner and outer edges of the curve.
    let _ = window.paint_image(left_bounds, gpui::Corners::default(), caps.left_fill, 0, false);
    let _ = window.paint_image(right_bounds, gpui::Corners::default(), caps.right_fill, 0, false);

    let center_w_dev = layout.right_inner_start_dev - layout.left_inner_end_dev;
    if center_w_dev > 0.0 {
        let center_x = layout.left_inner_end_dev / scale;
        let center_w = center_w_dev / scale;
        let y_top = layout.y_top_dev / scale;
        let center_h = layout.cap_h as f32 / scale;

        if layout.border_dev >= 2 {
            let solid_h = 1.0 / scale;
            let feather_h = (layout.border_dev as f32 - 1.0) / scale;
            let lower_y = y_top + feather_h;
            // Start body fill below the tapered upper row so the top outer edge blends over `strip_bg`.
            window.paint_quad(gpui::fill(
                gpui::Bounds::new(
                    gpui::point(px(center_x), px(lower_y)),
                    gpui::size(px(center_w), px((center_h - feather_h).max(0.0))),
                ),
                fill,
            ));
            let _ = window.paint_image(left_bounds, gpui::Corners::default(), caps.left_stroke, 0, false);
            let _ = window.paint_image(right_bounds, gpui::Corners::default(), caps.right_stroke, 0, false);

            // Top lower (inner) row stays full thickness across the entire tab.
            window.paint_quad(gpui::fill(
                gpui::Bounds::new(gpui::point(px(center_x), px(lower_y)), gpui::size(px(center_w), px(solid_h))),
                stroke,
            ));

            let taper_n = CORNER_TAPER_PX as u32;
            let center_cols = center_w_dev.round() as u32;
            let step_w = 1.0 / scale;
            if center_cols > 2 * taper_n {
                let mid_x = center_x + taper_n as f32 / scale;
                let mid_w = (center_cols - 2 * taper_n) as f32 / scale;
                window.paint_quad(gpui::fill(
                    gpui::Bounds::new(gpui::point(px(mid_x), px(y_top)), gpui::size(px(mid_w), px(feather_h))),
                    stroke,
                ));
                for i in 0..taper_n {
                    let alpha = corner_taper_alpha(i as f32 + 0.5);
                    let col = gpui::Rgba { a: stroke.a * alpha, ..stroke };
                    window.paint_quad(gpui::fill(
                        gpui::Bounds::new(
                            gpui::point(px(center_x + i as f32 / scale), px(y_top)),
                            gpui::size(px(step_w), px(feather_h)),
                        ),
                        col,
                    ));
                    window.paint_quad(gpui::fill(
                        gpui::Bounds::new(
                            gpui::point(px(center_x + (center_cols - 1 - i) as f32 / scale), px(y_top)),
                            gpui::size(px(step_w), px(feather_h)),
                        ),
                        col,
                    ));
                }
            } else {
                for i in 0..center_cols {
                    let d = (i as f32 + 0.5).min((center_cols - 1 - i) as f32 + 0.5);
                    let alpha = corner_taper_alpha(d);
                    window.paint_quad(gpui::fill(
                        gpui::Bounds::new(
                            gpui::point(px(center_x + i as f32 / scale), px(y_top)),
                            gpui::size(px(step_w), px(feather_h)),
                        ),
                        gpui::Rgba { a: stroke.a * alpha, ..stroke },
                    ));
                }
            }
        } else {
            window.paint_quad(gpui::fill(
                gpui::Bounds::new(gpui::point(px(center_x), px(y_top)), gpui::size(px(center_w), px(center_h))),
                fill,
            ));
            let _ = window.paint_image(left_bounds, gpui::Corners::default(), caps.left_stroke, 0, false);
            let _ = window.paint_image(right_bounds, gpui::Corners::default(), caps.right_stroke, 0, false);
            window.paint_quad(gpui::fill(
                gpui::Bounds::new(gpui::point(px(center_x), px(y_top)), gpui::size(px(center_w), px(border_log))),
                stroke,
            ));
        }
    } else {
        let _ = window.paint_image(left_bounds, gpui::Corners::default(), caps.left_stroke, 0, false);
        let _ = window.paint_image(right_bounds, gpui::Corners::default(), caps.right_stroke, 0, false);
    }
}
