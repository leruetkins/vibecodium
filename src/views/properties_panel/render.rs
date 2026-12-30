//! GPUI rendering for the Obsidian-style Properties block and type/suggest overlays.

use gpui::{
    div, prelude::*, px, rgba, Context, IntoElement, MouseButton, MouseDownEvent, Rgba,
    SharedString, Styled, TextRun, Window,
};

use super::{PropertyEditSession, PropertyEditTarget, PropertyMenuTarget, PropertySuggestKind};
use crate::document_buffer::{DocumentBuffer, DocumentId};
use crate::icons;
use crate::markdown::{parse_property_link, PropertyType, PropertyValue};
use crate::theme::Theme;
use crate::views::app_view::link_picker::{
    LINK_PICKER_MARGIN, LINK_PICKER_MAX_ROWS, LINK_PICKER_WIDTH,
};
use crate::views::app_view::AppView;
use crate::views::tab_list::ROW_HEIGHT;

const KEY_COL_W: f32 = 148.0;

impl AppView {
    #[allow(clippy::too_many_arguments)]
    fn render_property_text_input(
        &self,
        id: SharedString,
        session: &PropertyEditSession,
        placeholder: &str,
        bordered: bool,
        theme: &Theme,
        window: &Window,
        cx: &Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let mut input = session.input.clone();
        input.blink = self.properties_state.blink.clone();
        let pixel_scale = window.scale_factor();
        let rendered = input.render(
            placeholder,
            theme,
            window,
            pixel_scale,
            13.0,
            crate::fonts::ui_font_family(),
        );
        let focus_handle = session.input.focus_handle.clone();

        let box_origin_x_ref = session.input.box_origin_x.clone();
        let live_bounds = self.properties_state.live_input_bounds.clone();
        let live_caret_x = self.properties_state.live_caret_x.clone();
        let bounds_recorder = gpui::canvas(
            move |bounds, _window, _cx| {
                live_bounds.set(Some(bounds));
                let raw_caret_x = box_origin_x_ref.get();
                live_caret_x.set(if raw_caret_x > 0.0 {
                    raw_caret_x
                } else {
                    f32::from(bounds.origin.x)
                });
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0()
        .size_full();

        let mut box_div = div()
            .id(gpui::ElementId::Name(id))
            .relative()
            .flex_1()
            .min_w(px(72.0))
            .h(px(22.0))
            .px(px(if bordered { 5.0 } else { 2.0 }))
            .flex()
            .items_center()
            .rounded_sm()
            .when(bordered, |d| {
                d.bg(theme.bg_editor).border_1().border_color(theme.accent)
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    if let Some(session) = this.properties_state.editing.as_mut() {
                        session.input.focus(window);
                        session.input.handle_mouse_down(
                            event,
                            window,
                            13.0,
                            crate::fonts::ui_font_family(),
                        );
                    }
                    this.properties_state
                        .blink
                        .pause_and_show_view(Self::properties_blink_ref, cx);
                    cx.notify();
                }),
            )
            .on_key_down(cx.listener(|this, event, window, cx| {
                cx.stop_propagation();
                this.handle_property_input_key_down(event, window, cx);
            }))
            .child(rendered)
            .child(bounds_recorder);

        if let Some(fh) = focus_handle {
            box_div = box_div.track_focus(&fh);
        }
        box_div
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn render_properties_panel(
        &self,
        doc: &DocumentBuffer,
        lid_tag: u64,
        pad_left: f32,
        pad_right: f32,
        pad_top: f32,
        is_leaf_active: bool,
        theme: &Theme,
        window: &Window,
        cx: &Context<Self>,
    ) -> gpui::AnyElement {
        crate::perf::RedrawCounters::record(&crate::perf::REDRAW.properties_panel);
        if self.source_mode {
            self.properties_state.panel_heights.borrow_mut().remove(&lid_tag);
            self.properties_state.expanded_panel_heights.borrow_mut().remove(&lid_tag);
            return div().into_any_element();
        }

        let lang = self.config.ui.language.as_str();
        let block = self.cached_frontmatter(doc);
        let doc_id = doc.id;
        let is_collapsed = self.properties_state.properties_collapsed;
        let active_session = self
            .properties_state
            .editing
            .as_ref()
            .filter(|_| is_leaf_active)
            .filter(|s| s.doc_id == doc_id);
        let is_adding_new = active_session
            .is_some_and(|s| s.target == PropertyEditTarget::NewPropertyKey);
        let suggest_prop_idx = self
            .properties_state
            .suggest
            .as_ref()
            .filter(|_| is_leaf_active)
            .filter(|s| s.doc_id == doc_id)
            .and_then(|s| s.prop_idx);

        let entity = cx.entity();
        let collapsed_for_measure = is_collapsed;
        let height_measurer = gpui::canvas(
            |_, _, _| {},
            move |bounds, _, _, cx| {
                let measured = f32::from(bounds.size.height);
                let _ = entity.update(cx, |this, cx| {
                    let mut changed = false;
                    let prev = this
                        .properties_state
                        .panel_heights
                        .borrow()
                        .get(&lid_tag)
                        .copied()
                        .unwrap_or(0.0);
                    if prev <= 0.5 || (measured - prev).abs() > 1.0 {
                        this.properties_state
                            .panel_heights
                            .borrow_mut()
                            .insert(lid_tag, measured);
                        changed = true;
                    }
                    if !collapsed_for_measure {
                        let prev_expanded = this
                            .properties_state
                            .expanded_panel_heights
                            .borrow()
                            .get(&lid_tag)
                            .copied()
                            .unwrap_or(0.0);
                        if prev_expanded <= 0.5 || (measured - prev_expanded).abs() > 1.0 {
                            this.properties_state
                                .expanded_panel_heights
                                .borrow_mut()
                                .insert(lid_tag, measured);
                            if measured > 0.5 {
                                this.properties_state
                                    .doc_expanded_panel_heights
                                    .borrow_mut()
                                    .insert(doc_id, measured);
                            }
                            changed = true;
                        }
                    }
                    if changed {
                        cx.notify();
                    }
                });
            },
        )
        .absolute()
        .inset_0()
        .size_full();

        let add_button = |id_suffix: &str| {
            let id = SharedString::from(format!("note-prop-add-{lid_tag}-{id_suffix}"));
            let mut btn = div()
                .id(gpui::ElementId::Name(id))
                .h(px(26.0))
                .px(px(4.0))
                .flex()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .rounded_sm()
                .text_xs()
                .text_color(theme.text_muted)
                .cursor_pointer()
                .hover(|h| h.bg(theme.bg_hover).text_color(theme.text_primary))
                .child(icons::icon(icons::ICON_PLUS, 13.0, theme.text_muted))
                .child(crate::i18n::t("app.properties.add_property", lang));

            if is_leaf_active {
                btn = btn.on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        cx.stop_propagation();
                        this.start_adding_property(window, cx);
                    }),
                );
            }
            div().w_full().flex().flex_row().flex_shrink_0().child(btn)
        };

        let Some(block) = block else {
            let mut root = div()
                .id(gpui::ElementId::from(("note-properties-panel", lid_tag)))
                .relative()
                .w_full()
                .pl(px(pad_left))
                .pr(px(pad_right))
                .pt(px(pad_top))
                .pb(px(6.0))
                .bg(theme.bg_editor)
                .flex()
                .flex_col()
                .gap(px(4.0));

            if let Some(session) = active_session.filter(|_| is_adding_new) {
                root = root
                    .child(self.render_properties_header(
                        doc_id,
                        lid_tag,
                        false,
                        lang,
                        is_leaf_active,
                        theme,
                        cx,
                    ))
                    .child(self.render_new_property_row(
                        lid_tag, session, lang, theme, window, cx,
                    ));
            } else {
                root = root.child(add_button("empty"));
            }

            return root.child(height_measurer).into_any_element();
        };

        let mut panel = div()
            .id(gpui::ElementId::from(("note-properties-panel", lid_tag)))
            .relative()
            .w_full()
            .pl(px(pad_left))
            .pr(px(pad_right))
            .pt(px(pad_top))
            .pb(px(10.0))
            .bg(theme.bg_editor)
            .flex()
            .flex_col()
            .gap(px(3.0))
            .child(self.render_properties_header(
                doc_id,
                lid_tag,
                is_collapsed,
                lang,
                is_leaf_active,
                theme,
                cx,
            ));

        if !is_collapsed {
            let mut rows_wrap = div()
                .id(gpui::ElementId::from(("note-properties-rows", lid_tag)))
                .w_full()
                .flex()
                .flex_col()
                .gap(px(2.0));

            for (prop_idx, prop) in block.properties.iter().enumerate() {
                rows_wrap = rows_wrap.child(self.render_property_row(
                    doc_id,
                    lid_tag,
                    prop_idx,
                    prop,
                    active_session,
                    suggest_prop_idx == Some(prop_idx),
                    is_leaf_active,
                    lang,
                    theme,
                    window,
                    cx,
                ));
            }

            if let Some(session) = active_session.filter(|_| is_adding_new) {
                rows_wrap = rows_wrap.child(
                    self.render_new_property_row(lid_tag, session, lang, theme, window, cx),
                );
            } else {
                rows_wrap = rows_wrap.child(add_button("footer"));
            }

            panel = panel.child(rows_wrap);
        }

        panel.child(height_measurer).into_any_element()
    }

    /// Left-aligned `Properties >` entry point shown in the note while the block
    /// itself lives in the right sidebar: one clickable header instead of a second
    /// copy of the frontmatter.
    ///
    /// `is_open` paints the pressed state; the entry point stays in place while the
    /// panel is displayed, so the note always shows where its properties went.
    pub(crate) fn render_properties_sidebar_hint(
        &self,
        lid_tag: u64,
        pad_left: f32,
        pad_right: f32,
        is_leaf_active: bool,
        is_open: bool,
        lang: &str,
        theme: &Theme,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let color = if is_open { theme.accent } else { theme.text_muted };
        let mut hint = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(4.0))
            .h(px(26.0))
            // The right edge is a chevron whose glyph has its own side margin,
            // so the text needs a larger left inset to look centered.
            .pl(px(8.0))
            .pr(px(4.0))
            .rounded_sm()
            .text_xs()
            .text_color(color)
            .when(is_open, |d| d.bg(theme.bg_selected))
            .child(crate::i18n::t("app.properties.title", lang))
            .child(icons::icon(icons::ICON_CHEVRON_RIGHT, 12.0, color));

        // In an inactive pane the click only activates the pane: the sidebar
        // shows the active note, so opening it from here would be misleading.
        if is_leaf_active {
            hint = hint
                .cursor_pointer()
                .when(is_open, |d| d.hover(|h| h.bg(theme.bg_hover)))
                .when(!is_open, |d| {
                    d.hover(|h| h.bg(theme.bg_hover).text_color(theme.text_primary))
                })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        if is_open {
                            // Pressed: the click releases the button, returns the
                            // properties to the note and hides the sidebar. Without
                            // the second call the sidebar stayed open and looked stuck.
                            this.select_panel(
                                crate::views::right_sidebar::RightSidebarPanel::Properties,
                                cx,
                            );
                            this.toggle_right_sidebar(cx);
                        } else {
                            // `open_panel`, not `select_panel`: the panel can already
                            // be selected while the sidebar is collapsed.
                            this.open_panel(
                                crate::views::right_sidebar::RightSidebarPanel::Properties,
                                cx,
                            );
                        }
                    }),
                );
        }

        div()
            .id(gpui::ElementId::from(("note-properties-sidebar-hint", lid_tag)))
            .w_full()
            .h(px(super::PROPERTIES_HINT_H))
            .flex()
            .flex_row()
            .items_center()
            .justify_start()
            .pl(px(pad_left))
            .pr(px(pad_right))
            .bg(theme.bg_editor)
            .child(hint)
    }

    fn render_properties_header(
        &self,
        doc_id: DocumentId,
        lid_tag: u64,
        is_collapsed: bool,
        lang: &str,
        is_leaf_active: bool,
        theme: &Theme,
        cx: &Context<Self>,
    ) -> gpui::Div {
        let mut header = div()
            .id(gpui::ElementId::from(("note-properties-header", lid_tag)))
            .h(px(26.0))
            .px(px(4.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .rounded_sm()
            .text_xs()
            .text_color(theme.text_muted)
            .cursor_pointer()
            .hover(|h| h.bg(theme.bg_hover).text_color(theme.text_primary))
            .child(icons::icon(
                if is_collapsed {
                    icons::ICON_CHEVRON_RIGHT
                } else {
                    icons::ICON_CHEVRON_DOWN
                },
                13.0,
                theme.text_muted,
            ))
            .child(crate::i18n::t("app.properties.title", lang));

        if is_leaf_active {
            header = header.on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.toggle_properties_collapsed(doc_id, cx);
                }),
            );
        }

        // The pin lives on the inline instance only: pinned properties stay at
        // the top of the note, unpinned ones scroll with its content.
        let pin_button =
            (!self.properties_panel_in_sidebar(doc_id)).then(|| {
                let pinned = self.properties_state.properties_pinned;
                let mut btn = div()
                    .id(gpui::ElementId::from(("note-properties-pin", lid_tag)))
                    .w(px(20.0))
                    .h(px(20.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_sm()
                    .cursor_pointer()
                    .hover(|h| h.bg(theme.bg_selected))
                    .child(icons::icon(
                        icons::ICON_PIN,
                        12.0,
                        if pinned { theme.accent } else { theme.text_muted },
                    ));
                if is_leaf_active {
                    btn = btn.on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.toggle_properties_pinned(doc_id, cx);
                        }),
                    );
                }
                btn
            });

        div()
            .w_full()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(2.0))
            .child(header)
            .children(pin_button)
    }

    fn render_property_type_button(
        &self,
        id: SharedString,
        icon_path: &'static str,
        target: PropertyMenuTarget,
        interactive: bool,
        theme: &Theme,
        cx: &Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let mut btn = div()
            .id(gpui::ElementId::Name(id))
            .w(px(20.0))
            .h(px(22.0))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .rounded_sm()
            .cursor_pointer()
            .hover(|h| h.bg(theme.bg_selected))
            .child(icons::icon(icon_path, 14.0, theme.text_muted));

        if interactive {
            btn = btn.on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.toggle_property_menu(
                        target,
                        f32::from(event.position.x),
                        f32::from(event.position.y) + 12.0,
                        cx,
                    );
                }),
            );
        }
        btn
    }

    fn render_new_property_row(
        &self,
        lid_tag: u64,
        session: &PropertyEditSession,
        lang: &str,
        theme: &Theme,
        window: &Window,
        cx: &Context<Self>,
    ) -> gpui::Div {
        let doc_id = session.doc_id;
        let menu_target = PropertyMenuTarget::NewProperty { doc_id };
        let row_border = Rgba {
            a: 0.75,
            ..theme.border
        };
        let value_bg = if theme.is_dark {
            rgba(0xffffff0a)
        } else {
            rgba(0x00000007)
        };
        let row_entity = cx.entity();
        let new_row_bounds_recorder = gpui::canvas(
            |_, _, _| {},
            move |bounds, _, _, cx| {
                let _ = row_entity.update(cx, |this, _| {
                    *this.properties_state.new_row_bounds.borrow_mut() = Some(bounds);
                });
            },
        )
        .absolute()
        .inset_0()
        .size_full();

        div()
            .relative()
            .w_full()
            .flex_shrink_0()
            .min_h(px(28.0))
            .flex()
            .flex_row()
            .rounded_md()
            .border_1()
            .border_color(row_border)
            .overflow_hidden()
            .child(new_row_bounds_recorder)
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.toggle_property_menu(
                        menu_target,
                        f32::from(event.position.x),
                        f32::from(event.position.y) + 8.0,
                        cx,
                    );
                }),
            )
            .child(
                div()
                    .w(px(KEY_COL_W))
                    .flex_shrink_0()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(5.0))
                    .px(px(6.0))
                    .bg(theme.bg_editor)
                    .child(self.render_property_type_button(
                        SharedString::from(format!("prop-type-new-{lid_tag}")),
                        session.prop_type.icon_path(),
                        menu_target,
                        true,
                        theme,
                        cx,
                    ))
                    .child(self.render_property_text_input(
                        SharedString::from(format!("note-prop-new-key-{lid_tag}")),
                        session,
                        &crate::i18n::t("app.properties.name_placeholder", lang),
                        false,
                        theme,
                        window,
                        cx,
                    )),
            )
            .child(div().w(px(1.0)).bg(row_border))
            .child(
                div()
                    .flex_1()
                    .px(px(8.0))
                    .flex()
                    .items_center()
                    .bg(value_bg)
                    .text_xs()
                    .text_color(theme.text_muted)
                    .child(crate::i18n::t("app.properties.empty_value", lang)),
            )
    }

    #[allow(clippy::too_many_arguments)]
    fn render_property_row(
        &self,
        doc_id: DocumentId,
        lid_tag: u64,
        prop_idx: usize,
        prop: &crate::markdown::NoteProperty,
        active_session: Option<&PropertyEditSession>,
        has_suggest: bool,
        is_leaf_active: bool,
        lang: &str,
        theme: &Theme,
        window: &Window,
        cx: &Context<Self>,
    ) -> gpui::Div {
        let is_editing_key = active_session
            .is_some_and(|s| s.target == PropertyEditTarget::KeyName { prop_idx });
        let is_editing_row = active_session.is_some_and(|s| {
            matches!(
                s.target,
                PropertyEditTarget::KeyName { prop_idx: i }
                    | PropertyEditTarget::ScalarValue { prop_idx: i }
                    | PropertyEditTarget::ListAddItem { prop_idx: i }
                    if i == prop_idx
            )
        });
        let menu_target = PropertyMenuTarget::Existing { doc_id, prop_idx };
        let has_menu = self
            .properties_state
            .menu
            .as_ref()
            .is_some_and(|m| is_leaf_active && m.target == menu_target);
        let is_row_active = is_editing_row || has_suggest || has_menu;

        let active_border = if theme.is_dark {
            Rgba {
                a: 0.9,
                ..theme.text_muted
            }
        } else {
            Rgba {
                a: 0.55,
                ..theme.text_muted
            }
        };
        let active_value_bg = if theme.is_dark {
            rgba(0xffffff0a)
        } else {
            rgba(0x00000007)
        };

        let type_btn = self.render_property_type_button(
            SharedString::from(format!("prop-type-{lid_tag}-{prop_idx}")),
            prop.prop_type.icon_path(),
            menu_target,
            is_leaf_active,
            theme,
            cx,
        );

        let mut key_cell = div()
            .w(px(KEY_COL_W))
            .min_h(px(26.0))
            .flex_shrink_0()
            .px(px(6.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(5.0))
            .when(is_row_active, |d| d.bg(theme.bg_editor))
            .when(!is_row_active, |d| {
                d.rounded_sm().hover(|h| h.bg(theme.bg_hover))
            })
            .child(type_btn);

        if is_editing_key {
            if let Some(session) = active_session {
                key_cell = key_cell.child(self.render_property_text_input(
                    SharedString::from(format!("prop-key-input-{lid_tag}-{prop_idx}")),
                    session,
                    &crate::i18n::t("app.properties.name_placeholder", lang),
                    false,
                    theme,
                    window,
                    cx,
                ));
            }
        } else {
            let mut key_label = div()
                .id(gpui::ElementId::Name(SharedString::from(format!(
                    "prop-key-lbl-{lid_tag}-{prop_idx}"
                ))))
                .flex_1()
                .min_w_0()
                .text_xs()
                .text_color(if is_row_active {
                    theme.text_primary
                } else {
                    theme.text_secondary
                })
                .truncate()
                .cursor_pointer()
                .child(prop.key.clone());
            if is_leaf_active {
                key_label = key_label.on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.start_editing_property(
                            doc_id,
                            PropertyEditTarget::KeyName { prop_idx },
                            window,
                            cx,
                        );
                    }),
                );
            }
            key_cell = key_cell.child(key_label);
        }

        let value_cell = self.render_property_value_cell(
            doc_id,
            lid_tag,
            prop_idx,
            prop,
            active_session,
            is_row_active,
            is_leaf_active,
            lang,
            theme,
            window,
            cx,
        );

        let row_entity = cx.entity();
        let row_bounds_recorder = gpui::canvas(
            |_, _, _| {},
            move |bounds, _, _, cx| {
                if is_leaf_active {
                    let _ = row_entity.update(cx, |this, _| {
                        this.properties_state
                            .row_bounds
                            .borrow_mut()
                            .insert((doc_id, prop_idx), bounds);
                    });
                }
            },
        )
        .absolute()
        .inset_0()
        .size_full();

        div()
            .relative()
            .w_full()
            .flex_shrink_0()
            .flex()
            .flex_row()
            .rounded_md()
            .border_1()
            .border_color(if is_row_active {
                active_border
            } else {
                rgba(0x00000000)
            })
            .overflow_hidden()
            .when(is_leaf_active, |d| {
                d.on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        this.toggle_property_menu(
                            menu_target,
                            f32::from(event.position.x),
                            f32::from(event.position.y) + 8.0,
                            cx,
                        );
                    }),
                )
            })
            .child(row_bounds_recorder)
            .child(key_cell)
            .when(is_row_active, |d| d.child(div().w(px(1.0)).bg(active_border)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .when(is_row_active, |d| d.bg(active_value_bg))
                    .child(value_cell),
            )
    }

    #[allow(clippy::too_many_arguments)]
    fn render_property_value_cell(
        &self,
        doc_id: DocumentId,
        lid_tag: u64,
        prop_idx: usize,
        prop: &crate::markdown::NoteProperty,
        active_session: Option<&PropertyEditSession>,
        is_row_active: bool,
        is_leaf_active: bool,
        lang: &str,
        theme: &Theme,
        window: &Window,
        cx: &Context<Self>,
    ) -> gpui::AnyElement {
        let is_editing_scalar = active_session
            .is_some_and(|s| s.target == PropertyEditTarget::ScalarValue { prop_idx });
        let is_adding_list = active_session
            .is_some_and(|s| s.target == PropertyEditTarget::ListAddItem { prop_idx });

        if prop.prop_type == PropertyType::Checkbox {
            let checked = matches!(prop.value, PropertyValue::Bool(true));
            let mut box_btn = div()
                .id(gpui::ElementId::Name(SharedString::from(format!(
                    "prop-chk-{lid_tag}-{prop_idx}"
                ))))
                .w(px(15.0))
                .h(px(15.0))
                .rounded_sm()
                .border_1()
                .border_color(if checked { theme.accent } else { theme.border })
                .bg(if checked { theme.accent } else { rgba(0x00000000) })
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .when(checked, |d| {
                    d.child(icons::icon(icons::ICON_CHECK, 11.0, theme.text_on_accent))
                });
            if is_leaf_active {
                box_btn = box_btn.on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.toggle_checkbox_property(doc_id, prop_idx, cx);
                    }),
                );
            }
            return div()
                .flex_1()
                .min_w_0()
                .min_h(px(26.0))
                .px(px(6.0))
                .flex()
                .items_center()
                .child(box_btn)
                .into_any_element();
        }

        if prop.prop_type.is_list() {
            let pill_bg = if prop.prop_type == PropertyType::Tags {
                Rgba {
                    a: if theme.is_dark { 0.16 } else { 0.12 },
                    ..theme.accent
                }
            } else if theme.is_dark {
                rgba(0xffffff0f)
            } else {
                rgba(0x00000009)
            };
            let missing_link_color = Rgba {
                a: 0.62,
                ..theme.accent
            };

            let items: &[String] = match &prop.value {
                PropertyValue::List(items) => items.as_slice(),
                _ => &[],
            };

            let mut wrap = div()
                .id(gpui::ElementId::Name(SharedString::from(format!(
                    "prop-list-cell-{lid_tag}-{prop_idx}"
                ))))
                .flex_1()
                .min_w_0()
                .min_h(px(26.0))
                .px(px(6.0))
                .py(px(2.0))
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(4.0))
                .cursor_text()
                .when(!is_row_active, |d| d.rounded_sm().hover(|h| h.bg(theme.bg_hover)));

            if is_leaf_active {
                wrap = wrap.on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.start_editing_property(
                            doc_id,
                            PropertyEditTarget::ListAddItem { prop_idx },
                            window,
                            cx,
                        );
                    }),
                );
            }

            for (item_idx, raw_item) in items.iter().enumerate() {
                let mut pill = div()
                    .id(gpui::ElementId::Name(SharedString::from(format!(
                        "prop-pill-{lid_tag}-{prop_idx}-{item_idx}"
                    ))))
                    .h(px(22.0))
                    .px(px(7.0))
                    .rounded_full()
                    .bg(pill_bg)
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(4.0));

                if let Some((target, label)) = parse_property_link(raw_item) {
                    let exists = self.wiki_target_exists_cached(target);
                    let target_owned = target.to_string();
                    let mut link_lbl = div()
                        .id(gpui::ElementId::Name(SharedString::from(format!(
                            "prop-link-{lid_tag}-{prop_idx}-{item_idx}"
                        ))))
                        .text_xs()
                        .text_color(if exists {
                            theme.accent
                        } else {
                            missing_link_color
                        })
                        .when(exists, |d| d.underline())
                        .cursor_pointer()
                        .hover(|h| h.underline())
                        .child(label);
                    let hover_target = target_owned.clone();
                    let tooltip_key = super::PropertyLinkTooltipKey {
                        doc_id,
                        prop_idx,
                        item_idx: Some(item_idx),
                    };
                    link_lbl = link_lbl.on_hover(cx.listener(
                        move |this, hovered: &bool, window, cx| {
                            if *hovered {
                                let text = this.property_wiki_link_path(&hover_target);
                                let pos = window.mouse_position();
                                this.properties_state.link_tooltip =
                                    Some(super::PropertyLinkTooltipState {
                                        key: tooltip_key,
                                        text,
                                        x: pos.x.into(),
                                        y: pos.y.into(),
                                    });
                                cx.notify();
                            } else if this
                                .properties_state
                                .link_tooltip
                                .as_ref()
                                .is_some_and(|tip| tip.key == tooltip_key)
                            {
                                this.properties_state.link_tooltip = None;
                                cx.notify();
                            }
                        },
                    ));
                    if is_leaf_active {
                        link_lbl = link_lbl.on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.open_property_wiki_link(&target_owned, window, cx);
                            }),
                        );
                    }
                    pill = pill.child(link_lbl);
                } else {
                    let text_color = if prop.prop_type == PropertyType::Tags {
                        theme.accent
                    } else {
                        theme.text_primary
                    };
                    pill = pill.child(
                        div()
                            .text_xs()
                            .text_color(text_color)
                            .child(raw_item.clone()),
                    );
                }

                let mut del_btn = div()
                    .id(gpui::ElementId::Name(SharedString::from(format!(
                        "prop-pill-del-{lid_tag}-{prop_idx}-{item_idx}"
                    ))))
                    .w(px(14.0))
                    .h(px(14.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .cursor_pointer()
                    .hover(|h| h.bg(theme.bg_selected))
                    .child(icons::icon(icons::ICON_CLOSE, 9.0, theme.text_muted));
                if is_leaf_active {
                    del_btn = del_btn.on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.remove_property_list_item(doc_id, prop_idx, item_idx, cx);
                        }),
                    );
                }
                pill = pill.child(del_btn);
                wrap = wrap.child(pill);
            }

            if is_adding_list {
                if let Some(session) = active_session {
                    let placeholder = if prop.prop_type == PropertyType::Tags {
                        crate::i18n::t("app.properties.add_tag_placeholder", lang)
                    } else {
                        crate::i18n::t("app.properties.add_item_placeholder", lang)
                    };
                    wrap = wrap.child(self.render_property_text_input(
                        SharedString::from(format!("prop-list-input-{lid_tag}-{prop_idx}")),
                        session,
                        &placeholder,
                        false,
                        theme,
                        window,
                        cx,
                    ));
                }
            }

            return wrap.into_any_element();
        }

        // Scalar properties: Text, Number, Date, Datetime.
        if is_editing_scalar {
            if let Some(session) = active_session {
                return div()
                    .flex_1()
                    .min_w_0()
                    .min_h(px(26.0))
                    .px(px(4.0))
                    .flex()
                    .items_center()
                    .child(self.render_property_text_input(
                        SharedString::from(format!("prop-scalar-input-{lid_tag}-{prop_idx}")),
                        session,
                        &crate::i18n::t("app.properties.empty_value", lang),
                        false,
                        theme,
                        window,
                        cx,
                    ))
                    .into_any_element();
            }
        }

        let display_text = match &prop.value {
            PropertyValue::Text(s) if !s.is_empty() => Some(s.as_str()),
            _ => None,
        };

        let mut row = div()
            .id(gpui::ElementId::Name(SharedString::from(format!(
                "prop-scalar-cell-{lid_tag}-{prop_idx}"
            ))))
            .flex_1()
            .min_w_0()
            .min_h(px(26.0))
            .px(px(6.0))
            .flex()
            .flex_row()
            .items_center()
            .cursor_text()
            .when(!is_row_active, |d| d.rounded_sm().hover(|h| h.bg(theme.bg_hover)));

        if is_leaf_active {
            row = row.on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.start_editing_property(
                        doc_id,
                        PropertyEditTarget::ScalarValue { prop_idx },
                        window,
                        cx,
                    );
                }),
            );
        }

        if let Some(text) = display_text {
            if let Some((target, label)) = parse_property_link(text) {
                let exists = self.wiki_target_exists_cached(target);
                let target_owned = target.to_string();
                let mut link_lbl = div()
                    .id(gpui::ElementId::Name(SharedString::from(format!(
                        "prop-scalar-link-{lid_tag}-{prop_idx}"
                    ))))
                    .text_xs()
                    .text_color(if exists {
                        theme.accent
                    } else {
                        Rgba {
                            a: 0.62,
                            ..theme.accent
                        }
                    })
                    .when(exists, |d| d.underline())
                    .cursor_pointer()
                    .hover(|h| h.underline())
                    .child(label);
                let hover_target = target_owned.clone();
                let tooltip_key = super::PropertyLinkTooltipKey {
                    doc_id,
                    prop_idx,
                    item_idx: None,
                };
                link_lbl = link_lbl.on_hover(cx.listener(
                    move |this, hovered: &bool, window, cx| {
                        if *hovered {
                            let text = this.property_wiki_link_path(&hover_target);
                            let pos = window.mouse_position();
                            this.properties_state.link_tooltip =
                                Some(super::PropertyLinkTooltipState {
                                    key: tooltip_key,
                                    text,
                                    x: pos.x.into(),
                                    y: pos.y.into(),
                                });
                            cx.notify();
                        } else if this
                            .properties_state
                            .link_tooltip
                            .as_ref()
                            .is_some_and(|tip| tip.key == tooltip_key)
                        {
                            this.properties_state.link_tooltip = None;
                            cx.notify();
                        }
                    },
                ));
                if is_leaf_active {
                    link_lbl = link_lbl.on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.open_property_wiki_link(&target_owned, window, cx);
                        }),
                    );
                }
                row = row.child(link_lbl);
            } else {
                row = row.child(
                    div()
                        .text_xs()
                        .text_color(theme.text_primary)
                        .truncate()
                        .child(text.to_string()),
                );
            }
        } else {
            row = row.child(
                div()
                    .text_xs()
                    .text_color(theme.text_muted)
                    .child(crate::i18n::t("app.properties.empty_value", lang)),
            );
        }

        row.into_any_element()
    }

    pub(crate) fn render_property_suggest(&self, _window: &Window) -> Option<gpui::AnyElement> {
        let suggest = self.properties_state.suggest.as_ref()?;
        let fallback_row = match suggest.prop_idx {
            Some(idx) => self
                .properties_state
                .row_bounds
                .borrow()
                .get(&(suggest.doc_id, idx))
                .copied(),
            None => *self.properties_state.new_row_bounds.borrow(),
        };
        let fallback_anchor = fallback_row
            .map(|b| {
                let x_off = if suggest.prop_idx.is_some() {
                    KEY_COL_W + 6.0
                } else {
                    28.0
                };
                (
                    f32::from(b.origin.x) + x_off,
                    f32::from(b.origin.y + b.size.height) + 4.0,
                )
            })
            .unwrap_or(suggest.anchor_pos);

        let (popup_w, row_count) = match &suggest.kind {
            PropertySuggestKind::Links { items, .. } => (LINK_PICKER_WIDTH, items.len()),
            PropertySuggestKind::Tags { tags } => (super::TAG_PICKER_WIDTH, tags.len()),
            PropertySuggestKind::NewPropertyKey { items } => (super::KEY_PICKER_WIDTH, items.len()),
        };
        let visible_rows = row_count.clamp(1, LINK_PICKER_MAX_ROWS) as f32;
        let est_h = visible_rows * ROW_HEIGHT + 12.0;

        let child = div()
            .id("property-suggest-popup-anchor")
            .absolute()
            .top_0()
            .left_0()
            .child(suggest.popup.clone())
            .into_any_element();

        Some(
            CaretAnchoredOverlay {
                child: Some(child),
                live_bounds: self.properties_state.live_input_bounds.clone(),
                live_caret_x: self.properties_state.live_caret_x.clone(),
                fallback_anchor,
                popup_w,
                est_h,
            }
            .into_any_element(),
        )
    }

    pub(crate) fn render_property_type_menu(
        &self,
        theme: &Theme,
        window: &Window,
        cx: &Context<Self>,
    ) -> gpui::AnyElement {
        let Some(menu) = self.properties_state.menu.as_ref() else {
            return div().into_any_element();
        };
        let Some(doc) = self.state.active_document() else {
            return div().into_any_element();
        };
        let (target_doc_id, current_type) = match menu.target {
            PropertyMenuTarget::Existing { doc_id, prop_idx } => {
                if doc.id != doc_id {
                    return div().into_any_element();
                }
                let Some(block) = self.cached_frontmatter(doc) else {
                    return div().into_any_element();
                };
                let Some(prop) = block.properties.get(prop_idx) else {
                    return div().into_any_element();
                };
                (doc_id, prop.prop_type)
            }
            PropertyMenuTarget::NewProperty { doc_id } => {
                if doc.id != doc_id {
                    return div().into_any_element();
                }
                let Some(session) = self.properties_state.editing.as_ref().filter(|s| {
                    s.doc_id == doc_id && s.target == PropertyEditTarget::NewPropertyKey
                }) else {
                    return div().into_any_element();
                };
                (doc_id, session.prop_type)
            }
        };
        let _ = target_doc_id;

        let lang = self.config.ui.language.as_str();
        let win_bounds = window.bounds();
        let win_w = f32::from(win_bounds.size.width).max(320.0);
        let win_h = f32::from(win_bounds.size.height).max(240.0);
        let menu_w = 196.0f32;
        let sub_w = 186.0f32;
        let est_main_h = 160.0f32;
        let left = menu.anchor_x.clamp(8.0, win_w - menu_w - 8.0);
        let top = menu.anchor_y.clamp(8.0, win_h - est_main_h - 8.0);
        let danger_color = if theme.is_dark {
            rgba(0xf2555aff)
        } else {
            rgba(0xd93025ff)
        };

        let make_close_sub_on_hover = || {
            cx.listener(|this, hovered: &bool, _, cx| {
                if *hovered {
                    this.set_property_menu_submenu(false, cx);
                }
            })
        };

        let panel = div()
            .id("property-type-menu")
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px(menu_w))
            .p(px(4.0))
            .rounded_md()
            .bg(theme.bg_card)
            .border_1()
            .border_color(theme.border)
            .shadow_md()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _, _, cx| cx.stop_propagation()),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|_, _, _, cx| cx.stop_propagation()),
            )
            .child(
                div()
                    .id("prop-menu-type-trigger")
                    .h(px(26.0))
                    .px(px(8.0))
                    .rounded_sm()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .cursor_pointer()
                    .when(menu.type_submenu_open, |d| d.bg(theme.bg_hover))
                    .hover(|h| h.bg(theme.bg_hover))
                    .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                        if *hovered {
                            this.set_property_menu_submenu(true, cx);
                        }
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            cx.stop_propagation();
                            let is_open = this
                                .properties_state
                                .menu
                                .as_ref()
                                .is_some_and(|m| m.type_submenu_open);
                            this.set_property_menu_submenu(!is_open, cx);
                        }),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.0))
                            .child(icons::icon(icons::ICON_INFO, 14.0, theme.text_secondary))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.text_primary)
                                    .child(crate::i18n::t("app.properties.property_type", lang)),
                            ),
                    )
                    .child(icons::icon(
                        icons::ICON_CHEVRON_RIGHT,
                        13.0,
                        theme.text_muted,
                    )),
            )
            .child(
                div()
                    .id("prop-menu-cut")
                    .h(px(26.0))
                    .px(px(8.0))
                    .rounded_sm()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .cursor_pointer()
                    .hover(|h| h.bg(theme.bg_hover))
                    .on_hover(make_close_sub_on_hover())
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, window, cx| {
                            cx.stop_propagation();
                            this.cut_property_from_menu(window, cx);
                        }),
                    )
                    .child(icons::icon(icons::ICON_SCISSORS, 14.0, theme.text_secondary))
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.text_primary)
                            .child(crate::i18n::t("editor.context.cut", lang)),
                    ),
            )
            .child(
                div()
                    .id("prop-menu-copy")
                    .h(px(26.0))
                    .px(px(8.0))
                    .rounded_sm()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .cursor_pointer()
                    .hover(|h| h.bg(theme.bg_hover))
                    .on_hover(make_close_sub_on_hover())
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            cx.stop_propagation();
                            this.copy_property_from_menu(cx);
                        }),
                    )
                    .child(icons::icon(icons::ICON_COPY, 14.0, theme.text_secondary))
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.text_primary)
                            .child(crate::i18n::t("editor.context.copy", lang)),
                    ),
            )
            .child(
                div()
                    .id("prop-menu-paste")
                    .h(px(26.0))
                    .px(px(8.0))
                    .rounded_sm()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .cursor_pointer()
                    .hover(|h| h.bg(theme.bg_hover))
                    .on_hover(make_close_sub_on_hover())
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, window, cx| {
                            cx.stop_propagation();
                            this.paste_property_from_menu(window, cx);
                        }),
                    )
                    .child(icons::icon(
                        icons::ICON_CLIPBOARD_CHECK,
                        14.0,
                        theme.text_secondary,
                    ))
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.text_primary)
                            .child(crate::i18n::t("editor.context.paste", lang)),
                    ),
            )
            .child(div().h(px(1.0)).mx(px(4.0)).my(px(2.0)).bg(theme.border_subtle))
            .child(
                div()
                    .id("prop-menu-delete")
                    .h(px(26.0))
                    .px(px(8.0))
                    .rounded_sm()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .cursor_pointer()
                    .hover(|h| h.bg(theme.bg_hover))
                    .on_hover(make_close_sub_on_hover())
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, window, cx| {
                            cx.stop_propagation();
                            this.delete_from_property_menu(window, cx);
                        }),
                    )
                    .child(icons::icon(icons::ICON_TRASH_2, 14.0, danger_color))
                    .child(
                        div()
                            .text_xs()
                            .text_color(danger_color)
                            .child(crate::i18n::t("app.properties.delete_property", lang)),
                    ),
            );

        let submenu = if menu.type_submenu_open {
            let sub_left = if left + menu_w + 4.0 + sub_w <= win_w - 8.0 {
                left + menu_w + 4.0
            } else {
                (left - sub_w - 4.0).max(8.0)
            };
            let est_sub_h = PropertyType::user_selectable_types().len() as f32 * 28.0 + 10.0;
            let sub_top = top.clamp(8.0, (win_h - est_sub_h - 8.0).max(8.0));
            let mut sub_panel = div()
                .id("property-type-submenu")
                .absolute()
                .left(px(sub_left))
                .top(px(sub_top))
                .w(px(sub_w))
                .p(px(4.0))
                .rounded_md()
                .bg(theme.bg_card)
                .border_1()
                .border_color(theme.border)
                .shadow_md()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|_, _, _, cx| cx.stop_propagation()),
                );

            for kind in PropertyType::user_selectable_types() {
                let kind = *kind;
                let active = kind == current_type
                    || (kind == PropertyType::Multitext && current_type == PropertyType::Aliases);
                sub_panel = sub_panel.child(
                    div()
                        .id(gpui::ElementId::Name(SharedString::from(format!(
                            "prop-menu-type-{}",
                            kind.i18n_key()
                        ))))
                        .h(px(26.0))
                        .px(px(8.0))
                        .rounded_sm()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .cursor_pointer()
                        .hover(|h| h.bg(theme.bg_hover))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.select_menu_property_type(kind, window, cx);
                            }),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(8.0))
                                .child(icons::icon(kind.icon_path(), 14.0, theme.text_secondary))
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme.text_primary)
                                        .child(crate::i18n::t(kind.i18n_key(), lang)),
                                ),
                        )
                        .when(active, |d| {
                            d.child(icons::icon(icons::ICON_CHECK, 12.0, theme.accent))
                        }),
                );
            }
            Some(sub_panel)
        } else {
            None
        };

        gpui::deferred(
            div()
                .id("property-type-menu-backdrop")
                .absolute()
                .inset_0()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.close_property_menu(cx);
                    }),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|this, _, _, cx| {
                        this.close_property_menu(cx);
                    }),
                )
                .child(panel)
                .children(submenu),
        )
        .with_priority(1005)
        .into_any_element()
    }

    /// Floating tooltip with the resolved path of a hovered properties link.
    pub fn render_property_link_tooltip_overlay(
        &self,
        theme: &Theme,
        window: &Window,
    ) -> Option<impl IntoElement> {
        let tip = self.properties_state.link_tooltip.as_ref()?;
        let content = tip.text.clone();
        let run = TextRun {
            len: content.len(),
            font: gpui::font(crate::fonts::ui_font_family()),
            color: Default::default(),
            underline: Default::default(),
            strikethrough: None,
            background_color: None,
        };
        let shaped = window.text_system().shape_line(
            SharedString::from(content.clone()),
            px(12.0),
            &[run],
            None,
        );
        let text_w = f32::from(shaped.width);
        // px(6.0) padding on both sides plus the 1px border on each side.
        let window_w: f32 = window.bounds().size.width.into();
        let window_h: f32 = window.bounds().size.height.into();
        let total_w = (text_w + 14.0).min((window_w - 16.0).max(8.0));
        let x = (tip.x - total_w / 2.0)
            .max(8.0)
            .min((window_w - total_w - 8.0).max(8.0));
        let y = (tip.y + 18.0).min((window_h - 28.0).max(8.0));

        Some(
            div()
                .id("property-link-tooltip")
                .absolute()
                .left(px(x))
                .top(px(y))
                .max_w(px(total_w))
                .px(px(6.0))
                .py(px(2.0))
                .bg(theme.bg_card)
                .border_1()
                .border_color(theme.border_subtle)
                .rounded_md()
                .shadow_md()
                .font_family(crate::fonts::ui_font_family())
                .text_size(px(12.0))
                .text_color(theme.text_primary)
                .truncate()
                .child(content),
        )
    }
}

/// Defers the popup until after main layout/prepaint so its Frame-1 position
/// already sees the active text input's live caret coordinates without jumping.
struct CaretAnchoredOverlay {
    child: Option<gpui::AnyElement>,
    live_bounds: std::rc::Rc<std::cell::Cell<Option<gpui::Bounds<gpui::Pixels>>>>,
    live_caret_x: std::rc::Rc<std::cell::Cell<f32>>,
    fallback_anchor: (f32, f32),
    popup_w: f32,
    est_h: f32,
}

impl gpui::Element for CaretAnchoredOverlay {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<gpui::ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&gpui::GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut gpui::App,
    ) -> (gpui::LayoutId, Self::RequestLayoutState) {
        let layout_id = self.child.as_mut().unwrap().request_layout(window, cx);
        (layout_id, ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&gpui::GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        _bounds: gpui::Bounds<gpui::Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        _cx: &mut gpui::App,
    ) {
        let viewport = window.viewport_size();
        let vw: f32 = viewport.width.into();
        let vh: f32 = viewport.height.into();

        let (ax, ay, input_top) = if let Some(b) = self.live_bounds.get() {
            let caret_x = self.live_caret_x.get();
            let x = if caret_x > 0.0 {
                caret_x
            } else {
                f32::from(b.origin.x)
            };
            (
                x,
                f32::from(b.origin.y + b.size.height) + 4.0,
                f32::from(b.origin.y),
            )
        } else {
            (
                self.fallback_anchor.0,
                self.fallback_anchor.1,
                self.fallback_anchor.1 - 26.0,
            )
        };

        let left = ax.clamp(
            LINK_PICKER_MARGIN,
            (vw - self.popup_w - LINK_PICKER_MARGIN).max(LINK_PICKER_MARGIN),
        );
        let top = if ay + self.est_h + LINK_PICKER_MARGIN > vh && input_top > self.est_h + 8.0 {
            (input_top - self.est_h - 4.0).max(LINK_PICKER_MARGIN)
        } else {
            ay.clamp(
                LINK_PICKER_MARGIN,
                (vh - self.est_h - LINK_PICKER_MARGIN).max(LINK_PICKER_MARGIN),
            )
        };

        let child = self.child.take().unwrap();
        window.defer_draw(child, gpui::point(px(left), px(top)), 1000);
    }

    fn paint(
        &mut self,
        _id: Option<&gpui::GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        _bounds: gpui::Bounds<gpui::Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        _prepaint: &mut Self::PrepaintState,
        _window: &mut Window,
        _cx: &mut gpui::App,
    ) {
    }
}

impl gpui::IntoElement for CaretAnchoredOverlay {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}
