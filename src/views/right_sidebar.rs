use std::cell::RefCell;
use std::path::PathBuf;
use gpui::{
    div, point, prelude::*, px, AnyElement, Context, IntoElement, MouseButton, MouseDownEvent,
    Styled, Window,
};
use crate::document_buffer::{DocumentBuffer, DocumentId};
use crate::icons;
use crate::theme::Theme;
use crate::views::app_view::AppView;
use crate::views::scrollbar::{overlay_scrollbar, ScrollbarGeometry};
use crate::views::sidebar::tree::sidebar_scrollbar_style;

mod image_links;
mod links;
mod properties;
pub(crate) use image_links::collect_image_link_entries;
pub(crate) use links::*;

/// Built-in panels in the right-sidebar header, mutually exclusive with each other.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RightSidebarPanel {
    #[default]
    Outline,
    Outgoing,
    Backlinks,
    Images,
    Properties,
}

impl RightSidebarPanel {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Outline => "outline",
            Self::Outgoing => "outgoing",
            Self::Backlinks => "backlinks",
            Self::Images => "images",
            Self::Properties => "properties",
        }
    }

    pub fn from_str(value: Option<&str>) -> Self {
        match value {
            Some("outgoing") => Self::Outgoing,
            Some("backlinks") => Self::Backlinks,
            Some("images") => Self::Images,
            Some("properties") => Self::Properties,
            _ => Self::Outline,
        }
    }

    /// Panels that the combined-links mode merges into a single "links" tab.
    fn is_link_panel(self) -> bool {
        matches!(self, Self::Outgoing | Self::Backlinks | Self::Images)
    }
}

pub(super) const RIGHT_SCROLL_PADDING: f32 = 12.0;

/// One heading shown in the right-sidebar outline panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutlineItem {
    pub level: usize,
    pub title: String,
    pub line: usize,
}

/// Built-in right-sidebar panel state: selected panel, heading cache of the
/// active note and link-list cache keyed by document path and index revision.
#[derive(Default)]
pub struct OutlineState {
    pub open: bool,
    pub panel: RightSidebarPanel,
    pub outgoing_collapsed: bool,
    pub backlinks_collapsed: bool,
    pub images_collapsed: bool,
    pub cache: RefCell<Option<(DocumentId, u64, Vec<OutlineItem>)>>,
    pub(crate) links: RefCell<
        Option<(
            PathBuf,
            u64,
            u64,
            Option<Vec<LinkEntry>>,
            Option<Vec<LinkEntry>>,
        )>,
    >,
    pub(crate) image_links: RefCell<Option<(DocumentId, u64, String, u64, Vec<LinkEntry>)>>,
}

impl AppView {
    /// Toggles the collapsed state of the right sidebar.
    pub fn toggle_right_sidebar(&mut self, cx: &mut Context<Self>) {
        self.right_sidebar_collapsed = !self.right_sidebar_collapsed;
        cx.notify();
    }

    /// Selects a built-in panel; clicking the selected one hides it again.
    pub fn select_panel(&mut self, panel: RightSidebarPanel, cx: &mut Context<Self>) {
        let combined = self.config.ui.combine_right_sidebar_links;
        let is_same_combined =
            combined && panel.is_link_panel() && self.outline.panel.is_link_panel();
        if self.outline.open && (self.outline.panel == panel || is_same_combined) {
            self.outline.open = false;
        } else {
            if (!is_same_combined && self.outline.panel != panel) || !self.outline.open {
                self.set_right_sidebar_scroll_top(0.0);
            }
            self.outline.panel = panel;
            self.outline.open = true;
            self.right_sidebar_collapsed = false;
        }
        cx.notify();
    }

    /// Opens or focuses a built-in panel without toggling it closed if already active.
    pub fn open_panel(&mut self, panel: RightSidebarPanel, cx: &mut Context<Self>) {
        let combined = self.config.ui.combine_right_sidebar_links;
        let is_same_combined =
            combined && panel.is_link_panel() && self.outline.panel.is_link_panel();
        if (!is_same_combined && self.outline.panel != panel) || !self.outline.open {
            self.set_right_sidebar_scroll_top(0.0);
        }
        match panel {
            RightSidebarPanel::Backlinks => self.outline.backlinks_collapsed = false,
            RightSidebarPanel::Outgoing => self.outline.outgoing_collapsed = false,
            RightSidebarPanel::Images => self.outline.images_collapsed = false,
            RightSidebarPanel::Outline | RightSidebarPanel::Properties => {}
        }
        self.outline.panel = panel;
        self.outline.open = true;
        self.right_sidebar_collapsed = false;
        cx.notify();
    }

    /// Toggles collapsed state of a built-in links section (backlinks, outgoing or images).
    pub(super) fn toggle_link_section(&mut self, kind: LinkSectionKind, cx: &mut Context<Self>) {
        match kind {
            LinkSectionKind::Backlinks => {
                self.outline.backlinks_collapsed = !self.outline.backlinks_collapsed;
            }
            LinkSectionKind::Outgoing => {
                self.outline.outgoing_collapsed = !self.outline.outgoing_collapsed;
            }
            LinkSectionKind::Images => {
                self.outline.images_collapsed = !self.outline.images_collapsed;
            }
        }
        cx.notify();
    }

    /// Scrolls the active built-in right-sidebar list to `scroll_y` pixels from the top.
    pub(crate) fn set_right_sidebar_scroll_top(&self, scroll_y: f32) {
        self.right_sidebar_scroll_handle
            .set_offset(point(px(0.0), px(-scroll_y)));
    }

    /// Follows the pointer while dragging the right-sidebar overlay scrollbar thumb.
    pub(crate) fn handle_right_sidebar_scrollbar_drag(
        &mut self,
        pointer_y: f32,
        cx: &mut Context<Self>,
    ) {
        if !self.right_sidebar_scrollbar_drag.active {
            return;
        }
        let style = sidebar_scrollbar_style();
        let Some(geometry) =
            ScrollbarGeometry::from_handle(&self.right_sidebar_scroll_handle, &style)
        else {
            return;
        };
        if geometry.apply_drag(
            &self.right_sidebar_scroll_handle,
            &self.right_sidebar_scrollbar_drag,
            pointer_y,
        ) {
            cx.notify();
        }
    }

    /// Headings of `doc` for the outline panel; the scan is cached by `(id, version)`.
    pub fn outline_items(&self, doc: &DocumentBuffer) -> Vec<OutlineItem> {
        if let Some((id, version, items)) = self.outline.cache.borrow().as_ref() {
            if *id == doc.id && *version == doc.version {
                return items.clone();
            }
        }
        let items = collect_outline(doc);
        *self.outline.cache.borrow_mut() = Some((doc.id, doc.version, items.clone()));
        items
    }

    /// Renders one built-in panel toggle in the right-sidebar header.
    fn render_builtin_panel_button(
        &self,
        theme: &Theme,
        panel: RightSidebarPanel,
        is_open: bool,
        id: &'static str,
        icon: &'static str,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        div()
            .id(id)
            .flex()
            .items_center()
            .justify_center()
            .flex_shrink_0()
            .w(px(28.0))
            .h(px(28.0))
            .rounded_md()
            .cursor_pointer()
            .when(is_open, |d| d.bg(theme.bg_card))
            .hover(|h| h.bg(theme.bg_hover))
            .child(icons::icon(
                icon,
                16.0,
                if is_open { theme.accent } else { theme.text_secondary },
            ))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.select_panel(panel, cx);
            }))
    }

    /// Wraps a scrollable right-sidebar body with a pinned header and an overlay scrollbar.
    pub(super) fn wrap_right_sidebar_panel(
        &self,
        id: &'static str,
        track_id: &'static str,
        title: String,
        count: Option<usize>,
        collapse_target: Option<(LinkSectionKind, bool)>,
        scroll_container: AnyElement,
        theme: &Theme,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let has_title = !title.is_empty();
        let style = sidebar_scrollbar_style();
        let mut viewport = div()
            .id(gpui::ElementId::from(gpui::SharedString::from(format!("{id}-viewport"))))
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(scroll_container);

        if let Some(geometry) =
            ScrollbarGeometry::from_handle(&self.right_sidebar_scroll_handle, &style)
        {
            viewport = viewport.child(overlay_scrollbar(
                track_id,
                &geometry,
                &style,
                theme,
                self.right_sidebar_scrollbar_drag.active,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    if this.is_resizing_any() {
                        return;
                    }
                    cx.stop_propagation();
                    let pointer_y: f32 = event.position.y.into();
                    let target_y = geometry.offset_for_track_click(pointer_y);
                    this.set_right_sidebar_scroll_top(target_y);
                    this.right_sidebar_scrollbar_drag.begin(pointer_y, target_y);
                    cx.notify();
                }),
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    if this.is_resizing_any() {
                        return;
                    }
                    cx.stop_propagation();
                    this.right_sidebar_scrollbar_drag
                        .begin(event.position.y.into(), geometry.scroll_y);
                    cx.notify();
                }),
            ));
        }

        let header = div()
            .id(gpui::ElementId::from(gpui::SharedString::from(format!("{id}-header"))))
            .h(px(22.0))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_between()
            .px_2()
            .rounded_sm()
            .text_xs()
            .font_weight(gpui::FontWeight::BOLD)
            .text_color(if collapse_target.is_some() {
                theme.accent
            } else {
                theme.text_muted
            })
            .when_some(collapse_target, |h, (section_kind, _)| {
                h.cursor_pointer()
                    .hover(|s| s.bg(theme.bg_hover))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.toggle_link_section(section_kind, cx);
                    }))
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .min_w_0()
                    .when_some(collapse_target, |row, (section_kind, collapsed)| {
                        row.child(icons::icon(
                            if collapsed {
                                icons::ICON_CHEVRON_RIGHT
                            } else {
                                icons::ICON_CHEVRON_DOWN
                            },
                            12.0,
                            theme.text_muted,
                        ))
                        .child(icons::icon(
                            section_kind.icon(),
                            13.0,
                            theme.accent,
                        ))
                    })
                    .child(
                        div()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(title),
                    ),
            )
            .when_some(count.filter(|&n| n > 0), |header, n| {
                header.child(
                    div()
                        .font_weight(gpui::FontWeight::NORMAL)
                        .text_color(theme.text_muted)
                        .child(n.to_string()),
                )
            });

        let mut panel = div()
            .id(id)
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .p(px(4.0))
            .rounded(px(4.0))
            .bg(theme.bg_card);
        // The properties panel draws its own collapsible header, so an empty
        // title leaves this helper header out.
        if has_title {
            panel = panel.child(header);
        }
        panel.child(viewport)
    }

    /// Renders the active note's headings; a row click moves the caret there.
    fn render_outline_panel(&self, theme: &Theme, cx: &Context<Self>) -> impl IntoElement {
        let items = self
            .state
            .active_document()
            .map(|doc| self.outline_items(doc))
            .unwrap_or_default();

        let mut list = div()
            .id("right-sidebar-outline-scroll")
            .track_scroll(&self.right_sidebar_scroll_handle)
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .pr(px(RIGHT_SCROLL_PADDING));

        if items.is_empty() {
            list = list.child(
                div()
                    .px_2p5()
                    .py_1()
                    .text_xs()
                    .text_color(theme.text_muted)
                    .child(self.t("app.outline.empty")),
            );
        }

        for item in items {
            let line = item.line;
            let indent = 6.0 + item.level.saturating_sub(1) as f32 * 12.0;
            list = list.child(
                div()
                    .id(gpui::ElementId::from(gpui::SharedString::from(format!(
                        "outline-item-{line}"
                    ))))
                    .flex()
                    .items_center()
                    .pl(px(indent))
                    .pr_2()
                    .py(px(4.0))
                    .rounded_md()
                    .cursor_pointer()
                    .hover(|h| h.bg(theme.bg_hover))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.jump_to_doc_line(line, cx);
                        window.focus(&this.focus_handle);
                        this.reset_editor_cursor_blink(cx);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_sm()
                            .text_color(theme.text_secondary)
                            .child(item.title.clone()),
                    ),
            );
        }

        self.wrap_right_sidebar_panel(
            "right-sidebar-outline",
            "right-sidebar-outline-scrollbar",
            self.t("app.outline.title"),
            None,
            None,
            list.into_any_element(),
            theme,
            cx,
        )
    }

    /// Renders the 1px resizer divider between the editor and right sidebar with interactive hitbox.
    pub fn render_right_resizer(
        &self,
        theme: &Theme,
        window: &Window,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let is_resizer_active = self.is_resizing_right_sidebar || self.is_hovering_right_resizer;
        let resizer_color = if is_resizer_active {
            theme.accent
        } else {
            theme.border
        };

        let line_px = crate::snap::frame_border_px(window.scale_factor());
        div()
            .id("right-sidebar-resizer")
            .relative()
            .flex_shrink_0()
            .w(px(line_px))
            .h_full()
            .bg(resizer_color)
            .when_some(
                (!is_resizer_active)
                    .then(|| self.active_leaf_frame_metrics(window))
                    .flatten()
                    .filter(|m| m.touches_right),
                |d, m| {
                    d.child(m.render_vertical_edge_stripe(
                        "right-resizer-active-border",
                        None,
                        theme.accent,
                    ))
                },
            )
            .child(
                div()
                    .id("right-sidebar-resizer-hitbox")
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(px(-3.0))
                    .w(px(7.0))
                    .cursor(gpui::CursorStyle::ResizeColumn)
                    .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                        this.is_hovering_right_resizer = *hovered;
                        cx.notify();
                    }))
                    .on_mouse_down(MouseButton::Left, cx.listener(|this, event: &MouseDownEvent, window, cx| {
                        if event.click_count == 2 {
                            this.toggle_right_sidebar(cx);
                        } else {
                            this.is_resizing_right_sidebar = true;
                            window.set_custom_drag_cursor_style(Some(gpui::CursorStyle::ResizeColumn), cx);
                            cx.notify();
                        }
                    })),
            )
    }

    /// Renders the right sidebar container (Obsidian-style).
    pub fn render_right_sidebar(&self, theme: &Theme, window: &Window, cx: &Context<Self>) -> impl IntoElement {
        crate::perf::RedrawCounters::record(&crate::perf::REDRAW.right_sidebar);
        let line_px = crate::snap::frame_border_px(window.scale_factor());
        let win_w: f32 = window.viewport_size().width.into();
        let (_, right_w) = self.effective_sidebar_widths(win_w);
        let mut container = div()
            .id("right-sidebar")
            .flex()
            .flex_col()
            .w(px(right_w))
            .flex_shrink_0()
            .overflow_hidden()
            .h_full()
            .bg(theme.bg_sidebar)
            // The adjacent `right-sidebar-resizer` already draws this border;
            // drawing another one here would double the separator (and stay
            // gray while the resizer turns accent).
            .p(px(8.0))
            .gap(px(6.0));

        let right_leaves: Vec<&crate::plugins::api::PluginLeafView> = self
            .plugin_leaf_views
            .values()
            .filter(|l| l.location == "right" || l.location.is_empty())
            .collect();

        // 1. Header: built-in panel toggles plus right-leaf tabs.
        let mut tab_bar = div()
            .id("right-sidebar-tabs")
            .flex()
            .flex_row()
            .items_center()
            .gap(px(4.0))
            .pb(px(4.0))
            .border_b(px(line_px))
            .border_color(theme.border);

        let combined_links = self.config.ui.combine_right_sidebar_links;
        tab_bar = tab_bar.child(self.render_builtin_panel_button(
            theme,
            RightSidebarPanel::Outline,
            self.outline.open && self.outline.panel == RightSidebarPanel::Outline,
            "btn-right-sidebar-outline",
            icons::ICON_LIST,
            cx,
        ));
        tab_bar = tab_bar.child(self.render_builtin_panel_button(
            theme,
            RightSidebarPanel::Properties,
            self.outline.open && self.outline.panel == RightSidebarPanel::Properties,
            "btn-right-sidebar-properties",
            icons::ICON_SLIDERS,
            cx,
        ));

        if combined_links {
            let is_open = self.outline.open && self.outline.panel.is_link_panel();
            tab_bar = tab_bar.child(self.render_builtin_panel_button(
                theme,
                RightSidebarPanel::Backlinks,
                is_open,
                "btn-right-sidebar-links",
                icons::ICON_LINK,
                cx,
            ));
        } else {
            tab_bar = tab_bar
                .child(self.render_builtin_panel_button(
                    theme,
                    RightSidebarPanel::Outgoing,
                    self.outline.open && self.outline.panel == RightSidebarPanel::Outgoing,
                    "btn-right-sidebar-outgoing",
                    icons::ICON_LINKS_GOING_OUT,
                    cx,
                ))
                .child(self.render_builtin_panel_button(
                    theme,
                    RightSidebarPanel::Backlinks,
                    self.outline.open && self.outline.panel == RightSidebarPanel::Backlinks,
                    "btn-right-sidebar-backlinks",
                    icons::ICON_LINKS_COMING_IN,
                    cx,
                ))
                .child(self.render_builtin_panel_button(
                    theme,
                    RightSidebarPanel::Images,
                    self.outline.open && self.outline.panel == RightSidebarPanel::Images,
                    "btn-right-sidebar-images",
                    icons::ICON_IMAGE,
                    cx,
                ));
        }

        let active_leaf = if right_leaves.is_empty() {
            None
        } else {
            let active_leaf_id = self
                .active_right_leaf
                .as_deref()
                .unwrap_or(&right_leaves[0].leaf_id);

            let active_leaf = right_leaves
                .iter()
                .find(|l| l.leaf_id == active_leaf_id)
                .copied()
                .unwrap_or(right_leaves[0]);

            for leaf in &right_leaves {
                let is_active = !self.outline.open && leaf.leaf_id == active_leaf.leaf_id;
                let leaf_id_select = leaf.leaf_id.clone();
                let leaf_id_close = leaf.leaf_id.clone();
                let icon_str = leaf.icon.as_deref().unwrap_or("layout");
                let icon_asset = crate::icons::map_obsidian_icon(icon_str);
                let title = leaf.title.clone();

                tab_bar = tab_bar.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(4.0))
                        .px(px(6.0))
                        .py(px(3.0))
                        .rounded(px(4.0))
                        .cursor_pointer()
                        .when(is_active, |d| d.bg(theme.bg_card))
                        .when(!is_active, |d| d.hover(|h| h.bg(theme.bg_hover)))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.outline.open = false;
                                this.select_right_leaf(&leaf_id_select, cx);
                            }),
                        )
                        .child(crate::icons::icon(
                            icon_asset,
                            13.0,
                            if is_active {
                                theme.accent
                            } else {
                                theme.text_muted
                            },
                        ))
                        .child(
                            div()
                                .text_xs()
                                .max_w(px(120.0))
                                .overflow_hidden()
                                .text_color(if is_active {
                                    theme.text_primary
                                } else {
                                    theme.text_muted
                                })
                                .child(title),
                        )
                        .child(
                            div()
                                .px(px(2.0))
                                .rounded(px(2.0))
                                .text_xs()
                                .text_color(theme.text_muted)
                                .hover(|h| h.bg(theme.bg_hover).text_color(theme.text_primary))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.close_plugin_leaf(&leaf_id_close, cx);
                                    }),
                                )
                                .child("×"),
                        ),
                );
            }

            Some(active_leaf)
        };

        container = container.child(tab_bar);

        if self.outline.open {
            container = container.child(match self.outline.panel {
                RightSidebarPanel::Outline => self.render_outline_panel(theme, cx).into_any_element(),
                RightSidebarPanel::Properties => {
                    self.render_right_sidebar_properties(theme, window, cx).into_any_element()
                }
                RightSidebarPanel::Outgoing | RightSidebarPanel::Backlinks | RightSidebarPanel::Images
                    if combined_links =>
                {
                    self.render_combined_link_panel(theme, cx).into_any_element()
                }
                RightSidebarPanel::Outgoing => self.render_link_panel(LinkSectionKind::Outgoing, theme, cx).into_any_element(),
                RightSidebarPanel::Backlinks => self.render_link_panel(LinkSectionKind::Backlinks, theme, cx).into_any_element(),
                RightSidebarPanel::Images => self.render_link_panel(LinkSectionKind::Images, theme, cx).into_any_element(),
            });
        } else if let Some(active_leaf) = active_leaf {
            // 2. Action buttons header if active leaf has actions
            if !active_leaf.actions.is_empty() {
                let mut actions_bar = div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_end()
                    .gap(px(4.0))
                    .py(px(2.0));

                for act in &active_leaf.actions {
                    let act_id = act.id.clone();
                    let act_plugin_id = active_leaf.plugin_id.clone();
                    let act_icon = crate::icons::map_obsidian_icon(&act.icon);
                    actions_bar = actions_bar.child(
                        div()
                            .p(px(3.0))
                            .rounded(px(4.0))
                            .cursor_pointer()
                            .hover(|h| h.bg(theme.bg_hover))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    this.trigger_plugin_action(&act_plugin_id, &act_id, cx);
                                }),
                            )
                            .child(crate::icons::icon(act_icon, 13.0, theme.text_muted)),
                    );
                }
                container = container.child(actions_bar);
            }

            // 3. Active leaf view content
            container = container.child(
                div()
                    .id("right-sidebar-leaf-content")
                    .flex()
                    .flex_col()
                    .flex_1()
                    .overflow_scroll()
                    .p(px(4.0))
                    .rounded(px(4.0))
                    .bg(theme.bg_card)
                    .child(crate::plugins::ui::render_ui_node(
                        &active_leaf.tree,
                        &active_leaf.plugin_id,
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
                    )),
            );
        } else {
            container = container.child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .h_full()
                    .text_xs()
                    .text_color(theme.text_muted)
                    .child("No active plugin views"),
            );
        }

        container
    }
}

/// Parses one line as an ATX heading; returns its level, plain-text title and line number.
fn parse_outline_line(line: &str, line_no: usize) -> Option<OutlineItem> {
    let trimmed = line.trim_start();
    let level = crate::formatting::detect_heading_level(trimmed)?;
    let mut body = trimmed.get(level + 1..).unwrap_or("").trim_end();
    // A trailing `###` closes the heading only when it stands on its own;
    // otherwise it is part of the text (so `# C#` keeps the sharp).
    if body.ends_with('#') {
        let no_hashes = body.trim_end_matches('#');
        if no_hashes.chars().last().is_some_and(|c| c.is_whitespace()) {
            body = no_hashes.trim_end();
        }
    }
    let title = crate::markdown::strip_inline_markdown(body.trim());
    if title.trim().is_empty() {
        return None;
    }
    Some(OutlineItem {
        level,
        title,
        line: line_no,
    })
}

/// Collects the heading outline of `doc`, skipping fenced code blocks.
fn collect_outline(doc: &DocumentBuffer) -> Vec<OutlineItem> {
    let mut items = Vec::new();
    let mut in_fence = false;
    for line_no in 0..doc.line_index.lines() {
        let text = doc.line_text(line_no);
        let trimmed = text.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        if let Some(item) = parse_outline_line(trimmed, line_no) {
            items.push(item);
        }
    }
    items
}

#[cfg(test)]
mod tests;
