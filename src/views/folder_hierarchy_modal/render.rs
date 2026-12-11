//! Full modal overlay UI for the built-in `folder-hierarchy` Core Plugin.

use gpui::{
    div, point, prelude::*, px, rgba, Context, IntoElement, MouseButton, MouseDownEvent,
    SharedString, Window,
};

use crate::i18n::{t, t_args};
use crate::icons;
use crate::plugins::folder_hierarchy::{BuilderMode, Category, FolderNode};
use crate::theme::Theme;
use crate::views::app_view::AppView;
use crate::views::scrollbar::{overlay_scrollbar, ScrollbarGeometry, ScrollbarStyle};

use super::tree_render::{
    removed_line_color, render_tree_pane, status_linked_fg, status_new_fg, status_trash_fg,
};
use super::{
    MODAL_H, MODAL_W, OVERSCAN_ROWS, PREVIEW_ROW_GAP, PREVIEW_ROW_H, PREVIEW_ROW_STRIDE,
};

fn count_selected_totals(
    node: &FolderNode,
    selected: &std::collections::HashSet<String>,
    picked: &std::collections::HashSet<String>,
) -> (usize, usize) {
    let mut folders = usize::from(selected.contains(&node.path));
    let mut files = node
        .files
        .iter()
        .filter(|f| **f != node.note_path && picked.contains(*f))
        .count();
    for child in &node.children {
        let (cf, cfl) = count_selected_totals(child, selected, picked);
        folders += cf;
        files += cfl;
    }
    (folders, files)
}

fn opaque_rgba(color: gpui::Rgba) -> gpui::Rgba {
    gpui::Rgba { a: 1.0, ..color }
}

impl AppView {
    pub fn render_folder_hierarchy_modal(
        &self,
        theme: &Theme,
        window: &Window,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let Some(ref state) = self.folder_hierarchy_modal else {
            return div().id("fh-modal-empty").into_any_element();
        };

        let (header, toolbar, hints, body, footer) =
            self.render_folder_hierarchy_sections(state, false, theme, window, cx);

        // Backdrop + centered modal panel (deferred + occlude blocks hit-testing underneath)
        let backdrop_col = if theme.is_dark {
            rgba(0x000000cc)
        } else {
            rgba(0x00000080)
        };

        let is_dragging_link = state.drag_link.is_some();
        let panel_cursor = if state.resizing_split {
            gpui::CursorStyle::ResizeLeftRight
        } else if is_dragging_link {
            gpui::CursorStyle::PointingHand
        } else {
            gpui::CursorStyle::Arrow
        };
        gpui::deferred(
            div()
                .id("fh-modal-backdrop")
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(backdrop_col)
                .occlude()
                .cursor(panel_cursor)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        cx.stop_propagation();
                        this.close_folder_hierarchy_modal(cx);
                    }),
                )
                .on_mouse_down(MouseButton::Right, |_, _, cx| {
                    cx.stop_propagation();
                })
                .on_mouse_down(MouseButton::Middle, |_, _, cx| {
                    cx.stop_propagation();
                })
                .on_mouse_move(cx.listener(|this, event: &gpui::MouseMoveEvent, window, cx| {
                    cx.stop_propagation();
                    this.handle_folder_hierarchy_mouse_move(event, window, cx);
                }))
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        cx.stop_propagation();
                        this.handle_folder_hierarchy_mouse_up(window, cx);
                    }),
                )
                .on_click(|_, _, cx| {
                    cx.stop_propagation();
                })
                .on_scroll_wheel(|_, _, cx| {
                    cx.stop_propagation();
                })
                .child(
                    div()
                        .id("fh-modal-panel")
                        .track_focus(&state.focus_handle)
                        .w(px(MODAL_W))
                        .max_w(gpui::relative(0.92))
                        .h(px(MODAL_H))
                        .max_h(gpui::relative(0.88))
                        .flex()
                        .flex_col()
                        .bg(opaque_rgba(theme.bg_editor))
                        .border_1()
                        .border_color(theme.border)
                        .rounded(px(10.0))
                        .shadow_xl()
                        .overflow_hidden()
                        .occlude()
                        .cursor(panel_cursor)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                cx.stop_propagation();
                                if let Some(modal) = this.active_folder_hierarchy_state_mut() {
                                    if modal.preview_tooltip.take().is_some() {
                                        cx.notify();
                                    }
                                }
                            }),
                        )
                        .on_mouse_down(MouseButton::Right, |_, _, cx| {
                            cx.stop_propagation();
                        })
                        .on_mouse_down(MouseButton::Middle, |_, _, cx| {
                            cx.stop_propagation();
                        })
                        .on_click(|_, _, cx| {
                            cx.stop_propagation();
                        })
                        .on_scroll_wheel(|_, _, cx| {
                            cx.stop_propagation();
                        })
                        .child(header)
                        .child(toolbar)
                        .child(hints)
                        .child(body)
                        .child(footer),
                ),
        )
        .with_priority(980)
        .into_any_element()
    }

    pub fn render_folder_hierarchy_tab(
        &self,
        leaf_id: crate::workspace::LeafId,
        is_leaf_active: bool,
        theme: &Theme,
        window: &Window,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let Some(ref state) = self.folder_hierarchy_tab else {
            return div()
                .id(SharedString::from(format!("fh-tab-empty-{}", leaf_id.0)))
                .flex_1()
                .size_full()
                .bg(theme.bg_editor)
                .into_any_element();
        };

        let (header, toolbar, hints, body, footer) =
            self.render_folder_hierarchy_sections(state, true, theme, window, cx);
        let panel_cursor = if state.resizing_split {
            gpui::CursorStyle::ResizeLeftRight
        } else if state.drag_link.is_some() {
            gpui::CursorStyle::PointingHand
        } else {
            gpui::CursorStyle::Arrow
        };

        div()
            .id(SharedString::from(format!("fh-tab-panel-{}", leaf_id.0)))
            .track_focus(&state.focus_handle)
            .flex_1()
            .w_full()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .bg(theme.bg_editor)
            .overflow_hidden()
            .cursor(panel_cursor)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    if !is_leaf_active {
                        this.switch_to_leaf(leaf_id, window, cx);
                    }
                    if let Some(ref st) = this.folder_hierarchy_tab {
                        window.focus(&st.focus_handle);
                    }
                }),
            )
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                if this.handle_folder_hierarchy_key_down(event, window, cx) {
                    cx.stop_propagation();
                }
            }))
            .child(header)
            .child(toolbar)
            .child(hints)
            .child(body)
            .child(footer)
            .into_any_element()
    }

    fn render_folder_hierarchy_sections(
        &self,
        state: &super::FolderHierarchyModalState,
        is_tab: bool,
        theme: &Theme,
        window: &Window,
        cx: &Context<Self>,
    ) -> (gpui::Div, gpui::Div, gpui::Div, gpui::Div, gpui::Div) {
        let lang = self.config.ui.language.as_str();
        let is_build = state.mode == BuilderMode::Build;
        let search_focused = state.search_focus_handle.is_focused(window);

        let title = if is_build {
            t("folder_hierarchy.modal.title_build", lang)
        } else {
            t("folder_hierarchy.modal.title_remove", lang)
        };

        // 1. Header
        let mut header_actions = div().flex().flex_row().items_center().gap_1().flex_shrink_0();
        if is_tab {
            header_actions = header_actions.child(
                div()
                    .id("fh-tab-collapse")
                    .w(px(22.0))
                    .h(px(22.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .flex_shrink_0()
                    .rounded_md()
                    .cursor_pointer()
                    .hover(|h| h.bg(theme.bg_hover))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, window, cx| {
                            cx.stop_propagation();
                            this.collapse_folder_hierarchy_tab_to_modal(window, cx);
                        }),
                    )
                    .child(icons::icon(icons::ICON_RESTORE, 12.0, theme.text_muted)),
            );
        } else {
            header_actions = header_actions
                .child(
                    div()
                        .id("fh-modal-expand")
                        .w(px(22.0))
                        .h(px(22.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .flex_shrink_0()
                        .rounded_md()
                        .cursor_pointer()
                        .hover(|h| h.bg(theme.bg_hover))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, window, cx| {
                                cx.stop_propagation();
                                this.expand_folder_hierarchy_modal_to_tab(window, cx);
                            }),
                        )
                        .child(icons::icon(icons::ICON_FULLSCREEN, 13.0, theme.text_muted)),
                )
                .child(self.image_close_button(
                    "fh-modal-close-x",
                    theme,
                    cx.listener(|this, _, _, cx| this.close_folder_hierarchy_modal(cx)),
                ));
        }

        let header = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .px(px(20.0))
            .pt(px(14.0))
            .pb(px(10.0))
            .border_b_1()
            .border_color(theme.border_subtle)
            .child(
                div()
                    .text_size(px(15.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(theme.text_primary)
                    .child(title),
            )
            .child(header_actions);

        // 2. Toolbar (search box + 4 action buttons)
        let placeholder = t("folder_hierarchy.modal.search_placeholder", lang);
        let search_elem = state.search_input.render(
            &placeholder,
            theme,
            window,
            window.scale_factor(),
            12.5,
            crate::fonts::ui_font_family(),
        );
        let has_search_text = !state.search_input.text().is_empty();
        let search_focus_clone = state.search_focus_handle.clone();

        let search_box = div()
            .id("fh-search-input-box")
            .track_focus(&state.search_focus_handle)
            .flex_1()
            .min_w_0()
            .h(px(30.0))
            .px(px(10.0))
            .flex()
            .flex_row()
            .items_center()
            .gap_1p5()
            .bg(theme.bg_sidebar)
            .border_1()
            .border_color(if search_focused {
                theme.accent
            } else {
                theme.border
            })
            .rounded_md()
            .cursor(gpui::CursorStyle::IBeam)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    window.focus(&search_focus_clone);
                    if let Some(modal) = this.active_folder_hierarchy_state_mut() {
                        modal.search_input.handle_mouse_down(
                            event,
                            window,
                            12.5,
                            crate::fonts::ui_font_family(),
                        );
                        modal
                            .search_input
                            .enable_blink(super::folder_hierarchy_search_blink, cx);
                    }
                    cx.notify();
                }),
            )
            .child(div().flex_1().min_w_0().overflow_hidden().child(search_elem))
            .when(has_search_text, |box_div| {
                box_div.child(
                    div()
                        .id("fh-search-clear")
                        .w(px(16.0))
                        .h(px(16.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_sm()
                        .cursor_pointer()
                        .text_size(px(12.0))
                        .text_color(theme.text_muted)
                        .hover(|h| h.bg(theme.bg_hover).text_color(theme.text_primary))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                cx.stop_propagation();
                                this.with_folder_hierarchy_mut(|modal, wiki, lang| {
                                    modal.search_input.clear();
                                    modal.selection.search_query.clear();
                                    modal.recompute(wiki, lang);
                                });
                                cx.notify();
                            }),
                        )
                        .child("×"),
                )
            });

        let toolbar_btn = |id: &'static str, label: String, on_press: fn(&mut AppView, &mut Context<AppView>)| {
            div()
                .id(id)
                .h(px(30.0))
                .px(px(11.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded_md()
                .bg(theme.bg_card)
                .border_1()
                .border_color(theme.border)
                .text_size(px(12.0))
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(theme.text_primary)
                .whitespace_nowrap()
                .cursor_pointer()
                .hover(|h| h.bg(theme.bg_hover))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        on_press(this, cx);
                    }),
                )
                .child(label)
        };

        let toolbar = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_1p5()
            .px(px(20.0))
            .pt(px(10.0))
            .pb(px(6.0))
            .child(search_box)
            .child(toolbar_btn(
                "fh-btn-select-all",
                t("folder_hierarchy.modal.select_all", lang),
                |this, cx| {
                    this.with_folder_hierarchy_mut(|modal, wiki, lang| {
                        modal
                            .selection
                            .set_all(true, &modal.journal, &modal.existing_files);
                        modal.recompute(wiki, lang);
                    });
                    cx.notify();
                },
            ))
            .child(toolbar_btn(
                "fh-btn-clear-all",
                t("folder_hierarchy.modal.clear_all", lang),
                |this, cx| {
                    this.with_folder_hierarchy_mut(|modal, wiki, lang| {
                        modal
                            .selection
                            .set_all(false, &modal.journal, &modal.existing_files);
                        modal.recompute(wiki, lang);
                    });
                    cx.notify();
                },
            ))
            .child(toolbar_btn(
                "fh-btn-expand-all",
                t("folder_hierarchy.modal.expand_all", lang),
                |this, cx| {
                    this.with_folder_hierarchy_mut(|modal, wiki, lang| {
                        modal.selection.set_all_expanded(true);
                        modal.recompute(wiki, lang);
                    });
                    cx.notify();
                },
            ))
            .child(toolbar_btn(
                "fh-btn-collapse-all",
                t("folder_hierarchy.modal.collapse_all", lang),
                |this, cx| {
                    this.with_folder_hierarchy_mut(|modal, wiki, lang| {
                        modal.selection.set_all_expanded(false);
                        modal.recompute(wiki, lang);
                    });
                    cx.notify();
                },
            ));

        // 3. Hints
        let hints = div()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .px(px(20.0))
            .pb(px(6.0))
            .text_size(px(11.5))
            .text_color(theme.text_muted)
            .when(is_build, |h| {
                h.child(t("folder_hierarchy.modal.hint_branch", lang))
                    .child(t("folder_hierarchy.modal.hint_drag", lang))
            })
            .when(!is_build, |h| {
                h.child(t("folder_hierarchy.modal.hint_remove", lang))
            });

        // 4. Filter + Legend row (left column top)
        let (cnt_new, cnt_chg, cnt_rem) = state.counts;
        let filter_pill = |id: &'static str, cat: Category, label: String| {
            let active = state.selection.graph_filter.contains(&cat);
            div()
                .id(id)
                .flex()
                .flex_row()
                .items_center()
                .gap_1p5()
                .cursor_pointer()
                .px(px(4.0))
                .py(px(2.0))
                .rounded(px(4.0))
                .hover(|h| h.bg(theme.bg_hover))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.with_folder_hierarchy_mut(|modal, wiki, lang| {
                            if !modal.selection.graph_filter.remove(&cat) {
                                modal.selection.graph_filter.insert(cat);
                            }
                            modal
                                .tree_scroll_handle
                                .set_offset(point(px(0.0), px(0.0)));
                            modal.recompute(wiki, lang);
                        });
                        cx.notify();
                    }),
                )
                .child(
                    div()
                        .w(px(13.0))
                        .h(px(13.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(3.0))
                        .border_1()
                        .border_color(if active { theme.accent } else { theme.border })
                        .bg(if active {
                            theme.accent
                        } else {
                            rgba(0x00000000)
                        })
                        .when(active, |b| {
                            b.child(icons::icon(icons::ICON_CHECK, 9.0, theme.text_on_accent))
                        }),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(if active {
                            theme.text_primary
                        } else {
                            theme.text_secondary
                        })
                        .child(label),
                )
        };

        let filter_row = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(
                div()
                    .text_size(px(11.5))
                    .text_color(theme.text_muted)
                    .child(t("folder_hierarchy.modal.filter_prefix", lang)),
            )
            .child(filter_pill(
                "fh-filter-new",
                Category::New,
                t_args(
                    "folder_hierarchy.modal.filter_new",
                    lang,
                    &[("count", &cnt_new.to_string())],
                ),
            ))
            .child(filter_pill(
                "fh-filter-changed",
                Category::Changed,
                t_args(
                    "folder_hierarchy.modal.filter_changed",
                    lang,
                    &[("count", &cnt_chg.to_string())],
                ),
            ))
            .child(filter_pill(
                "fh-filter-removed",
                Category::Removed,
                t_args(
                    "folder_hierarchy.modal.filter_removed",
                    lang,
                    &[("count", &cnt_rem.to_string())],
                ),
            ));

        let legend_row = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_3p5()
            .text_size(px(11.0))
            .text_color(theme.text_muted)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1p5()
                    .child(div().w(px(16.0)).h(px(2.5)).rounded_full().bg(theme.text_primary))
                    .child(t("folder_hierarchy.modal.legend_new", lang)),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1p5()
                    .child(div().w(px(16.0)).h(px(1.2)).bg(theme.text_muted))
                    .child(t("folder_hierarchy.modal.legend_kept", lang)),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1p5()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap(px(2.0))
                            .child(div().w(px(4.0)).h(px(1.8)).bg(removed_line_color(theme)))
                            .child(div().w(px(4.0)).h(px(1.8)).bg(removed_line_color(theme)))
                            .child(div().w(px(4.0)).h(px(1.8)).bg(removed_line_color(theme))),
                    )
                    .child(t("folder_hierarchy.modal.legend_removed", lang)),
            )
            .when_some(
                state
                    .drag_link
                    .as_ref()
                    .and_then(|d| d.hovered_target_folder.as_ref()),
                |row, (target_folder, _, _)| {
                    let target_label = if target_folder.is_empty() {
                        state.vault_name.as_str()
                    } else {
                        target_folder.rsplit('/').next().unwrap_or(target_folder)
                    };
                    row.child(
                        div()
                            .ml_auto()
                            .text_size(px(11.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.accent)
                            .child(t_args(
                                "folder_hierarchy.modal.drag_hint_drop",
                                lang,
                                &[("target", target_label)],
                            )),
                    )
                },
            );

        let left_column = div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .gap_1p5()
            .child(filter_row)
            .child(legend_row)
            .child(render_tree_pane(state, theme, lang, window, cx));

        // 5. Right column (summary card + Changes header & Revert + virtualized preview list)
        let (sel_folders, sel_files) = count_selected_totals(
            &state.selection.root,
            &state.selection.selected,
            &state.selection.picked_files,
        );
        let new_notes_count = state.plan.writes.iter().filter(|w| w.created).count();
        let trash_count = state.plan.writes.iter().filter(|w| w.trash).count();
        let edited_count = state
            .plan
            .writes
            .iter()
            .filter(|w| !w.created && !w.trash)
            .count();
        let conflicts_count = state.plan.conflicts.len();

        let summary_box = div()
            .w_full()
            .px(px(12.0))
            .py(px(10.0))
            .rounded_lg()
            .bg(opaque_rgba(theme.bg_sidebar))
            .border_1()
            .border_color(theme.border_subtle)
            .flex()
            .flex_col()
            .gap(px(2.5))
            .text_size(px(12.0))
            .text_color(theme.text_primary)
            .child(t_args(
                "folder_hierarchy.modal.stat_selected",
                lang,
                &[
                    ("folders", &sel_folders.to_string()),
                    ("total_folders", &count_all_folders(&state.selection.root).to_string()),
                    ("files", &sel_files.to_string()),
                    ("total_files", &count_all_files(&state.selection.root).to_string()),
                ],
            ))
            .child(t_args(
                "folder_hierarchy.modal.stat_new_notes",
                lang,
                &[("count", &new_notes_count.to_string())],
            ))
            .child(t_args(
                "folder_hierarchy.modal.stat_file_edits",
                lang,
                &[("count", &edited_count.to_string())],
            ))
            .child(t_args(
                "folder_hierarchy.modal.stat_trash",
                lang,
                &[("count", &trash_count.to_string())],
            ))
            .child(t_args(
                "folder_hierarchy.modal.stat_conflicts",
                lang,
                &[("count", &conflicts_count.to_string())],
            ));

        let has_changes = state.selection.has_pending_changes();
        let changes_header = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .pt(px(2.0))
            .child(
                div()
                    .text_size(px(12.5))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(theme.accent)
                    .child(t("folder_hierarchy.modal.changes_header", lang)),
            )
            .child(
                div()
                    .id("fh-btn-reset-changes")
                    .px(px(9.0))
                    .py(px(3.5))
                    .rounded_md()
                    .bg(theme.bg_card)
                    .border_1()
                    .border_color(theme.border)
                    .text_size(px(11.5))
                    .text_color(if has_changes {
                        theme.text_primary
                    } else {
                        theme.text_muted
                    })
                    .when(has_changes, |b| {
                        b.cursor_pointer().hover(|h| h.bg(theme.bg_hover)).on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                cx.stop_propagation();
                                this.with_folder_hierarchy_mut(|modal, wiki, lang| {
                                    modal.selection.reset_changes();
                                    modal.recompute(wiki, lang);
                                });
                                cx.notify();
                            }),
                        )
                    })
                    .child(t("folder_hierarchy.modal.reset_changes", lang)),
            );

        // Preview list (virtualized for writes + conflicts tail)
        let preview_panel = render_preview_list(state, theme, lang, cx);

        let body_w = state.body_bounds.get().1;
        let max_right = if body_w > 100.0 {
            ((body_w - 40.0) - super::MIN_LEFT_PANEL_W - super::SPLIT_RESIZER_W)
                .max(super::MIN_RIGHT_PANEL_W)
        } else {
            560.0
        };
        let right_w = if is_tab {
            state
                .right_panel_width
                .clamp(super::MIN_RIGHT_PANEL_W, max_right)
        } else {
            super::DEFAULT_RIGHT_PANEL_W
        };

        let split_resizer = if is_tab {
            let is_resizer_active = state.resizing_split || state.hovering_split_resizer;
            div()
                .id("fh-split-resizer")
                .w(px(super::SPLIT_RESIZER_W))
                .h_full()
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .cursor(gpui::CursorStyle::ResizeLeftRight)
                .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                    if let Some(modal) = this.active_folder_hierarchy_state_mut() {
                        modal.hovering_split_resizer = *hovered;
                        if *hovered {
                            modal.preview_tooltip = None;
                        }
                    }
                    cx.notify();
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        if let Some(modal) = this.active_folder_hierarchy_state_mut() {
                            modal.preview_tooltip = None;
                            if event.click_count >= 2 {
                                modal.right_panel_width = super::DEFAULT_RIGHT_PANEL_W;
                            } else {
                                modal.resizing_split = true;
                                modal.split_drag_start_x = f32::from(event.position.x);
                                modal.split_drag_start_w = right_w;
                                window.set_custom_drag_cursor_style(
                                    Some(gpui::CursorStyle::ResizeLeftRight),
                                    cx,
                                );
                            }
                        }
                        cx.notify();
                    }),
                )
                .when(is_resizer_active, |r| {
                    r.child(
                        div()
                            .w(px(2.0))
                            .h_full()
                            .rounded_full()
                            .bg(theme.accent),
                    )
                })
                .into_any_element()
        } else {
            div()
                .w(px(super::SPLIT_RESIZER_W))
                .h_full()
                .flex_shrink_0()
                .into_any_element()
        };

        let right_column = div()
            .w(px(right_w))
            .flex_shrink_0()
            .min_h_0()
            .flex()
            .flex_col()
            .gap_2()
            .child(summary_box)
            .child(changes_header)
            .child(preview_panel);

        let body_bounds_rc = state.body_bounds.clone();
        let body_measure = gpui::canvas(
            move |bounds, _, _| {
                body_bounds_rc.set((f32::from(bounds.origin.x), f32::from(bounds.size.width)));
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0();

        let body = div()
            .relative()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_row()
            .px(px(20.0))
            .py(px(6.0))
            .child(body_measure)
            .child(left_column)
            .child(split_resizer)
            .child(right_column);

        // 6. Footer
        let can_apply = !state.plan.writes.is_empty();
        let apply_label = if is_build {
            t("folder_hierarchy.modal.apply_build", lang)
        } else {
            t("folder_hierarchy.modal.apply_remove", lang)
        };

        let footer = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_end()
            .gap_2()
            .px(px(20.0))
            .py(px(12.0))
            .border_t_1()
            .border_color(theme.border_subtle)
            .child(
                div()
                    .id("fh-btn-cancel")
                    .h(px(30.0))
                    .px(px(14.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_md()
                    .bg(theme.bg_card)
                    .border_1()
                    .border_color(theme.border)
                    .text_size(px(12.5))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(theme.text_primary)
                    .cursor_pointer()
                    .hover(|h| h.bg(theme.bg_hover))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            if is_tab {
                                this.close_folder_hierarchy_tab(window, cx);
                            } else {
                                this.close_folder_hierarchy_modal(cx);
                            }
                        }),
                    )
                    .child(t("folder_hierarchy.modal.cancel", lang)),
            )
            .child(
                div()
                    .id("fh-btn-apply")
                    .h(px(30.0))
                    .px(px(16.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_md()
                    .bg(theme.accent)
                    .when(!can_apply, |b| b.opacity(0.5))
                    .text_size(px(12.5))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(theme.text_on_accent)
                    .when(can_apply, |b| {
                        b.cursor_pointer()
                            .hover(|h| h.bg(theme.accent_hover))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.apply_folder_hierarchy_plan(cx);
                                }),
                            )
                    })
                    .child(apply_label),
            );

        (header, toolbar, hints, body, footer)
    }
}

fn count_all_folders(node: &FolderNode) -> usize {
    1 + node.children.iter().map(count_all_folders).sum::<usize>()
}

fn count_all_files(node: &FolderNode) -> usize {
    let direct = node.files.iter().filter(|f| **f != node.note_path).count();
    direct + node.children.iter().map(count_all_files).sum::<usize>()
}

fn render_preview_list(
    state: &super::FolderHierarchyModalState,
    theme: &Theme,
    lang: &str,
    cx: &Context<AppView>,
) -> gpui::AnyElement {
    let writes = &state.plan.writes;
    let conflicts = &state.plan.conflicts;

    if writes.is_empty() && conflicts.is_empty() {
        return div()
            .flex_1()
            .min_h_0()
            .p(px(12.0))
            .rounded_lg()
            .bg(opaque_rgba(theme.bg_card))
            .border_1()
            .border_color(theme.border_subtle)
            .text_size(px(12.0))
            .text_color(theme.text_muted)
            .child(t("folder_hierarchy.modal.no_changes", lang))
            .into_any_element();
    }

    let total_items = writes.len() + conflicts.len();
    let vp_h_raw = f32::from(state.preview_scroll_handle.bounds().size.height);
    let vp_h = if vp_h_raw > 20.0 { vp_h_raw } else { 360.0 };
    let total_h = (total_items as f32) * PREVIEW_ROW_STRIDE;
    let max_offset = (total_h - vp_h).max(0.0);
    let scroll_y = (-f32::from(state.preview_scroll_handle.offset().y)).clamp(0.0, max_offset);
    let start_row = (scroll_y / PREVIEW_ROW_STRIDE).floor() as usize;
    let visible_cnt = (vp_h / PREVIEW_ROW_STRIDE).ceil() as usize;
    let visible_start = start_row.saturating_sub(OVERSCAN_ROWS);
    let visible_end = (start_row + visible_cnt + OVERSCAN_ROWS).min(total_items);
    let top_spacer = visible_start as f32 * PREVIEW_ROW_STRIDE;
    let bottom_spacer =
        (total_h - visible_end as f32 * PREVIEW_ROW_STRIDE).max(0.0);

    let mut list = div()
        .id("fh-preview-scroll-list")
        .track_scroll(&state.preview_scroll_handle)
        .w_full()
        .h_full()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap(px(PREVIEW_ROW_GAP))
        .p(px(8.0))
        .pr(px(16.0))
        .on_scroll_wheel(cx.listener(|this, _, _, cx| {
            if let Some(modal) = this.active_folder_hierarchy_state_mut() {
                if modal.preview_tooltip.take().is_some() {
                    cx.notify();
                }
            }
        }));

    if top_spacer > 0.0 {
        list = list.child(
            div()
                .id("fh-preview-top-spacer")
                .w_full()
                .h(px(top_spacer))
                .flex_shrink_0(),
        );
    }

    for idx in visible_start..visible_end {
        if let Some(write) = writes.get(idx) {
            let w_path = write.path.clone();
            let w_open_path = write.path.clone();
            let can_open = state.vault_root.join(&write.path).is_file();
            let can_revert = state.selection.can_revert_write(&write.path);
            let mut lines: Vec<(String, gpui::Rgba)> = Vec::new();
            if write.trash {
                lines.push((
                    t("folder_hierarchy.modal.preview_trash", lang),
                    status_trash_fg(theme),
                ));
            } else if write.created {
                if write.targets.is_empty() {
                    lines.push((
                        t("folder_hierarchy.modal.preview_create_empty", lang),
                        status_new_fg(theme),
                    ));
                } else {
                    lines.push((
                        t_args(
                            "folder_hierarchy.modal.preview_create_note",
                            lang,
                            &[("targets", &write.targets.join(", "))],
                        ),
                        status_new_fg(theme),
                    ));
                }
            } else {
                if !write.targets.is_empty() {
                    lines.push((
                        t_args(
                            "folder_hierarchy.modal.preview_plus",
                            lang,
                            &[("targets", &write.targets.join(", "))],
                        ),
                        status_linked_fg(theme),
                    ));
                }
                if !write.removed_targets.is_empty() {
                    lines.push((
                        t_args(
                            "folder_hierarchy.modal.preview_minus",
                            lang,
                            &[("targets", &write.removed_targets.join(", "))],
                        ),
                        status_trash_fg(theme),
                    ));
                }
            }

            let tip_path = write.path.clone();
            let tip_lines = lines.clone();
            let mut item_card = div()
                .id(SharedString::from(format!("fh-preview-write-{idx}")))
                .w_full()
                .h(px(PREVIEW_ROW_H))
                .flex_shrink_0()
                .px(px(8.0))
                .py(px(6.0))
                .rounded_md()
                .bg(theme.bg_sidebar)
                .border_1()
                .border_color(theme.border_subtle)
                .flex()
                .flex_col()
                .justify_center()
                .gap(px(2.0))
                .on_hover(cx.listener(move |this, hovered: &bool, window, cx| {
                    if let Some(modal) = this.active_folder_hierarchy_state_mut() {
                        if *hovered {
                            if !modal.resizing_split
                                && !modal.preview_scroll_drag.active
                                && modal.drag_link.is_none()
                            {
                                let pos = window.mouse_position();
                                modal.preview_tooltip = Some(super::PreviewCardTooltip {
                                    idx,
                                    path: tip_path.clone(),
                                    lines: tip_lines.clone(),
                                    is_conflict: false,
                                    x: pos.x.into(),
                                    y: pos.y.into(),
                                });
                            }
                        } else if modal
                            .preview_tooltip
                            .as_ref()
                            .is_some_and(|t| t.idx == idx)
                        {
                            modal.preview_tooltip = None;
                        }
                    }
                    cx.notify();
                }))
                .when(can_open, |card| {
                    card.cursor_pointer()
                        .hover(|h| h.bg(theme.bg_hover))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.open_folder_hierarchy_preview_file(&w_open_path, window, cx);
                            }),
                        )
                })
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap_1()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_size(px(11.5))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(theme.text_primary)
                                .child(write.path.clone()),
                        )
                        .when(can_revert, |row| {
                            row.child(
                                div()
                                    .id(SharedString::from(format!("fh-revert-one-{idx}")))
                                    .w(px(18.0))
                                    .h(px(18.0))
                                    .flex_shrink_0()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded_sm()
                                    .cursor_pointer()
                                    .text_size(px(12.0))
                                    .text_color(theme.text_muted)
                                    .hover(|h| h.bg(theme.bg_hover).text_color(theme.text_primary))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.with_folder_hierarchy_mut(|modal, wiki, lang| {
                                                modal.selection.revert_write(
                                                    &w_path,
                                                    &modal.journal,
                                                    &modal.existing_files,
                                                );
                                                modal.recompute(wiki, lang);
                                            });
                                            cx.notify();
                                        }),
                                    )
                                    .child("×"),
                            )
                        }),
                );

            for (txt, col) in lines {
                item_card = item_card.child(
                    div()
                        .w_full()
                        .truncate()
                        .text_size(px(10.5))
                        .text_color(col)
                        .child(txt),
                );
            }
            list = list.child(item_card);
        } else if let Some(conflict) = conflicts.get(idx - writes.len()) {
            let c_open_path = conflict.path.clone();
            let tip_path = conflict.path.clone();
            let tip_reason = conflict.reason.clone();
            let tip_reason_col = theme.text_secondary;
            let can_open = state.vault_root.join(&conflict.path).is_file();
            list = list.child(
                div()
                    .id(SharedString::from(format!("fh-preview-conflict-{idx}")))
                    .w_full()
                    .h(px(PREVIEW_ROW_H))
                    .flex_shrink_0()
                    .px(px(8.0))
                    .py(px(6.0))
                    .rounded_md()
                    .bg(theme.bg_sidebar)
                    .border_1()
                    .border_color(status_trash_fg(theme))
                    .flex()
                    .flex_col()
                    .justify_center()
                    .gap(px(2.0))
                    .on_hover(cx.listener(move |this, hovered: &bool, window, cx| {
                        if let Some(modal) = this.active_folder_hierarchy_state_mut() {
                            if *hovered {
                                if !modal.resizing_split
                                    && !modal.preview_scroll_drag.active
                                    && modal.drag_link.is_none()
                                {
                                    let pos = window.mouse_position();
                                    modal.preview_tooltip = Some(super::PreviewCardTooltip {
                                        idx,
                                        path: tip_path.clone(),
                                        lines: vec![(tip_reason.clone(), tip_reason_col)],
                                        is_conflict: true,
                                        x: pos.x.into(),
                                        y: pos.y.into(),
                                    });
                                }
                            } else if modal
                                .preview_tooltip
                                .as_ref()
                                .is_some_and(|t| t.idx == idx)
                            {
                                modal.preview_tooltip = None;
                            }
                        }
                        cx.notify();
                    }))
                    .when(can_open, |card| {
                        card.cursor_pointer()
                            .hover(|h| h.bg(theme.bg_hover))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, window, cx| {
                                    cx.stop_propagation();
                                    this.open_folder_hierarchy_preview_file(
                                        &c_open_path,
                                        window,
                                        cx,
                                    );
                                }),
                            )
                    })
                    .child(
                        div()
                            .w_full()
                            .truncate()
                            .text_size(px(11.5))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(status_trash_fg(theme))
                            .child(conflict.path.clone()),
                    )
                    .child(
                        div()
                            .w_full()
                            .truncate()
                            .text_size(px(10.5))
                            .text_color(theme.text_secondary)
                            .child(conflict.reason.clone()),
                    ),
            );
        }
    }

    if bottom_spacer > 0.0 {
        list = list.child(
            div()
                .id("fh-preview-bottom-spacer")
                .w_full()
                .h(px(bottom_spacer))
                .flex_shrink_0(),
        );
    }

    let style = ScrollbarStyle::default();
    let geom = ScrollbarGeometry::from_handle(&state.preview_scroll_handle, &style);

    div()
        .id("fh-preview-wrap")
        .relative()
        .flex_1()
        .min_h_0()
        .w_full()
        .rounded_lg()
        .bg(opaque_rgba(theme.bg_card))
        .border_1()
        .border_color(theme.border_subtle)
        .overflow_hidden()
        .child(list)
        .when_some(geom, |wrap, g| {
            let track_g = g;
            let thumb_g = g;
            wrap.child(overlay_scrollbar(
                "fh-preview-scrollbar",
                &g,
                &style,
                theme,
                state.preview_scroll_drag.active,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    let pointer_y: f32 = event.position.y.into();
                    let target = track_g.offset_for_track_click(pointer_y);
                    if let Some(modal) = this.active_folder_hierarchy_state_mut() {
                        modal
                            .preview_scroll_handle
                            .set_offset(point(px(0.0), px(-target)));
                        modal.preview_scroll_drag.begin(pointer_y, target);
                    }
                    cx.notify();
                }),
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    if let Some(modal) = this.active_folder_hierarchy_state_mut() {
                        modal
                            .preview_scroll_drag
                            .begin(f32::from(event.position.y), thumb_g.scroll_y);
                    }
                    cx.notify();
                }),
            ))
        })
        .into_any_element()
}

impl AppView {
    /// Renders the cursor-anchored tooltip for a hovered card in the Changes / Conflicts list,
    /// matching the style and positioning of property link tooltips.
    pub fn render_folder_hierarchy_preview_tooltip(
        &self,
        theme: &Theme,
        window: &Window,
    ) -> Option<impl IntoElement> {
        let state = self.active_folder_hierarchy_state()?;
        if state.resizing_split || state.preview_scroll_drag.active || state.drag_link.is_some() {
            return None;
        }
        let tip = state.preview_tooltip.as_ref()?;
        let total_items = state.plan.writes.len() + state.plan.conflicts.len();
        if tip.idx >= total_items {
            return None;
        }

        let shape_width = |text: &str, font_size: f32| -> f32 {
            let run = gpui::TextRun {
                len: text.len(),
                font: gpui::font(crate::fonts::ui_font_family()),
                color: Default::default(),
                underline: Default::default(),
                strikethrough: None,
                background_color: None,
            };
            let shaped = window.text_system().shape_line(
                SharedString::from(text.to_string()),
                px(font_size),
                &[run],
                None,
            );
            f32::from(shaped.width)
        };

        let mut max_text_w = shape_width(&tip.path, 12.0);
        for (line_txt, _) in &tip.lines {
            max_text_w = max_text_w.max(shape_width(line_txt, 11.5));
        }

        let window_w: f32 = window.bounds().size.width.into();
        let window_h: f32 = window.bounds().size.height.into();
        // px(6.0) horizontal padding on each side + 1px border on each side + 2px slack = 16.0px.
        let total_w = (max_text_w + 16.0).min((window_w - 16.0).max(80.0));
        let x = (tip.x - total_w / 2.0)
            .max(8.0)
            .min((window_w - total_w - 8.0).max(8.0));

        let title_col = if tip.is_conflict {
            status_trash_fg(theme)
        } else {
            theme.text_primary
        };

        let mut box_div = div()
            .absolute()
            .left(px(x))
            .w(px(total_w))
            .max_w(px(total_w))
            .px(px(6.0))
            .py(px(3.0))
            .bg(opaque_rgba(theme.bg_card))
            .border_1()
            .border_color(theme.border_subtle)
            .rounded_md()
            .shadow_md()
            .overflow_hidden()
            .font_family(crate::fonts::ui_font_family())
            .flex()
            .flex_col()
            .gap(px(2.0))
            .child(
                div()
                    .w_full()
                    .text_size(px(12.0))
                    .text_color(title_col)
                    .child(tip.path.clone()),
            );

        for (line_txt, line_col) in &tip.lines {
            box_div = box_div.child(
                div()
                    .w_full()
                    .text_size(px(11.5))
                    .text_color(*line_col)
                    .child(line_txt.clone()),
            );
        }

        let place_above = tip.y + 18.0 + 76.0 > window_h - 8.0 && tip.y > 100.0;
        if place_above {
            box_div = box_div.bottom(px((window_h - tip.y + 10.0).max(8.0)));
        } else {
            let y = (tip.y + 18.0).min((window_h - 28.0).max(8.0));
            box_div = box_div.top(px(y));
        }

        Some(gpui::deferred(box_div).with_priority(995))
    }
}
