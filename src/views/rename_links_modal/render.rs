//! UI rendering for the link-update confirmation modal (rename and move).

use std::path::Path;

use gpui::{
    div, point, prelude::*, px, rgba, Context, IntoElement, MouseButton, MouseDownEvent,
    SharedString, Styled, Window,
};

use super::{
    LinksModalKind, MODAL_LIST_MAX_H, MODAL_OVERSCAN_ROWS, MODAL_ROW_GAP, MODAL_ROW_H,
    MODAL_ROW_STRIDE,
};
use crate::icons;
use crate::theme::Theme;
use crate::views::app_view::AppView;
use crate::views::scrollbar::{overlay_scrollbar, ScrollbarGeometry};
use crate::views::sidebar::tree::sidebar_scrollbar_style;

impl AppView {
    pub fn render_rename_links_modal(&self, theme: &Theme, cx: &Context<Self>) -> gpui::AnyElement {
        let Some(state) = self.rename_links_modal.as_ref() else {
            return div().into_any_element();
        };

        let lang = self.config.ui.language.as_str();
        let ws_root = self.state.workspace_path.as_deref();
        let display_rel_or_name = |p: &Path| -> String {
            if state.kind != LinksModalKind::Rename {
                if let Some(root) = ws_root {
                    if let Ok(rel) = p.strip_prefix(root) {
                        return rel.to_string_lossy().replace('\\', "/");
                    }
                }
            }
            p.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default()
        };
        let old_name = display_rel_or_name(&state.old_path);
        let new_name = {
            let v = display_rel_or_name(&state.new_path);
            if v.is_empty() {
                state.new_title.clone()
            } else {
                v
            }
        };
        let subtitle_key = match state.kind {
            LinksModalKind::Rename => "app.rename_links_modal.subtitle",
            LinksModalKind::MoveFile => "app.rename_links_modal.move_file_subtitle",
            LinksModalKind::MoveFolder => "app.rename_links_modal.move_folder_subtitle",
        };
        let total = state.items.len();
        let checked_count = state.checked_count();
        let all_checked = state.all_checked();

        let list_h = ((total as f32) * MODAL_ROW_STRIDE).clamp(MODAL_ROW_STRIDE, MODAL_LIST_MAX_H);
        let max_offset = ((total as f32) * MODAL_ROW_STRIDE - list_h).max(0.0);
        let current_scroll_y =
            (-f32::from(self.rename_links_scroll_handle.offset().y)).clamp(0.0, max_offset);
        let start_row = (current_scroll_y / MODAL_ROW_STRIDE).floor() as usize;
        let visible_count = (list_h / MODAL_ROW_STRIDE).ceil() as usize;
        let visible_start = start_row.saturating_sub(MODAL_OVERSCAN_ROWS);
        let visible_end = (start_row + visible_count + MODAL_OVERSCAN_ROWS).min(total);
        let top_spacer_h = visible_start as f32 * MODAL_ROW_STRIDE;
        let bottom_spacer_h =
            ((total as f32 * MODAL_ROW_STRIDE) - (visible_end as f32 * MODAL_ROW_STRIDE)).max(0.0);

        let mut list = div()
            .id("rename-links-list-scroll")
            .track_scroll(&self.rename_links_scroll_handle)
            .flex()
            .flex_col()
            .h(px(list_h))
            .overflow_y_scroll()
            .gap(px(MODAL_ROW_GAP))
            .pr(px(12.0));

        if top_spacer_h > 0.0 {
            list = list.child(
                div()
                    .id("rename-links-top-spacer")
                    .w_full()
                    .h(px(top_spacer_h))
                    .flex_shrink_0(),
            );
        }

        for (rel_idx, item) in state.items[visible_start..visible_end].iter().enumerate() {
            let idx = visible_start + rel_idx;
            let checked = item.checked;
            let title = item.title.clone();
            let rel_path = item.rel_path.clone();
            let count = item.count;

            list = list.child(
                div()
                    .id(gpui::ElementId::Name(SharedString::from(format!(
                        "rename-link-item-{idx}"
                    ))))
                    .flex()
                    .flex_row()
                    .flex_shrink_0()
                    .items_center()
                    .gap(px(10.0))
                    .h(px(MODAL_ROW_H))
                    .px(px(8.0))
                    .rounded_md()
                    .cursor_pointer()
                    .hover(|h| h.bg(theme.bg_hover))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.toggle_rename_link_item(idx, cx);
                        }),
                    )
                    .child(
                        div()
                            .w(px(16.0))
                            .h(px(16.0))
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(4.0))
                            .border_1()
                            .border_color(if checked { theme.accent } else { theme.border })
                            .when(checked, |b| b.bg(theme.accent))
                            .when(!checked, |b| b.bg(theme.bg_sidebar))
                            .when(checked, |b| {
                                b.child(icons::icon(icons::ICON_CHECK, 11.0, theme.text_on_accent))
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .gap(px(1.0))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .gap_1p5()
                                            .flex_1()
                                            .min_w_0()
                                            .overflow_hidden()
                                            .child(icons::icon(
                                                icons::ICON_FILE_TEXT,
                                                13.0,
                                                theme.text_muted,
                                            ))
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .truncate()
                                                    .text_sm()
                                                    .font_weight(gpui::FontWeight::MEDIUM)
                                                    .text_color(theme.text_primary)
                                                    .child(title),
                                            ),
                                    )
                                    .when(count > 1, |row| {
                                        row.child(
                                            div()
                                                .flex_shrink_0()
                                                .text_xs()
                                                .text_color(theme.text_muted)
                                                .child(format!("×{count}")),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .pl(px(19.0))
                                    .w_full()
                                    .text_xs()
                                    .text_color(theme.text_muted)
                                    .truncate()
                                    .child(rel_path),
                            ),
                    ),
            );
        }

        if bottom_spacer_h > 0.0 {
            list = list.child(
                div()
                    .id("rename-links-bottom-spacer")
                    .w_full()
                    .h(px(bottom_spacer_h))
                    .flex_shrink_0(),
            );
        }

        let style = sidebar_scrollbar_style();
        let mut list_viewport = div()
            .id("rename-links-list-viewport")
            .relative()
            .flex()
            .flex_col()
            .rounded_md()
            .bg(theme.bg_sidebar)
            .border_1()
            .border_color(theme.border_subtle)
            .p(px(4.0))
            .child(list);

        if let Some(geometry) =
            ScrollbarGeometry::from_handle(&self.rename_links_scroll_handle, &style)
        {
            list_viewport = list_viewport.child(overlay_scrollbar(
                "rename-links-scrollbar",
                &geometry,
                &style,
                theme,
                self.rename_links_scrollbar_drag.active,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    let pointer_y: f32 = event.position.y.into();
                    let target_y = geometry.offset_for_track_click(pointer_y);
                    this.rename_links_scroll_handle
                        .set_offset(point(px(0.0), px(-target_y)));
                    this.rename_links_scrollbar_drag.begin(pointer_y, target_y);
                    cx.notify();
                }),
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.rename_links_scrollbar_drag
                        .begin(event.position.y.into(), geometry.scroll_y);
                    cx.notify();
                }),
            ));
        }

        let select_btn_label = if all_checked {
            crate::i18n::t("app.rename_links_modal.deselect_all", lang)
        } else {
            crate::i18n::t("app.rename_links_modal.select_all", lang)
        };

        let panel = div()
            .id("rename-links-panel")
            .w(px(520.0))
            .flex()
            .flex_col()
            .gap(px(10.0))
            .p(px(16.0))
            .rounded_lg()
            .bg(theme.bg_card)
            .border_1()
            .border_color(theme.border)
            .on_mouse_down(MouseButton::Left, cx.listener(|_, _, _, cx| {
                cx.stop_propagation();
            }))
            // Header
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.0))
                            .child(icons::icon(icons::ICON_TRIANGLE_ALERT, 16.0, theme.accent))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme.text_primary)
                                    .child(crate::i18n::t("app.rename_links_modal.title", lang)),
                            ),
                    )
                    .child(self.image_close_button(
                        "rename-links-close-x",
                        theme,
                        cx.listener(|this, _, window, cx| this.close_rename_links_modal(window, cx)),
                    )),
            )
            // Warning description
            .child(
                div()
                    .text_xs()
                    .text_color(theme.text_secondary)
                    .child(crate::i18n::t_args(
                        subtitle_key,
                        lang,
                        &[
                            ("old", old_name.as_str()),
                            ("count", &total.to_string()),
                            ("new", new_name.as_str()),
                        ],
                    )),
            )
            // Stats & Select All bar (plugin-style)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .px(px(2.0))
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.text_muted)
                            .child(crate::i18n::t_args(
                                "app.rename_links_modal.selected_count",
                                lang,
                                &[
                                    ("checked", &checked_count.to_string()),
                                    ("total", &total.to_string()),
                                ],
                            )),
                    )
                    .child(
                        div()
                            .id("rename-links-select-all")
                            .h(px(24.0))
                            .px(px(8.0))
                            .flex()
                            .items_center()
                            .rounded_md()
                            .bg(theme.bg_sidebar)
                            .border_1()
                            .border_color(theme.border)
                            .text_xs()
                            .text_color(theme.text_secondary)
                            .cursor_pointer()
                            .hover(|h| h.bg(theme.bg_hover))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.toggle_all_rename_link_items(cx);
                                }),
                            )
                            .child(select_btn_label),
                    ),
            )
            // Scrollable checklist
            .child(list_viewport)
            // Footer: Cancel, No, Yes
            .child(
                div()
                    .flex()
                    .flex_row()
                    .justify_end()
                    .gap(px(8.0))
                    .pt(px(2.0))
                    .child(self.rename_modal_button(
                        "rename-links-cancel",
                        crate::i18n::t("common.cancel", lang),
                        false,
                        theme,
                        cx.listener(|this, _, window, cx| {
                            cx.stop_propagation();
                            this.close_rename_links_modal(window, cx);
                        }),
                    ))
                    .child(self.rename_modal_button(
                        "rename-links-no",
                        crate::i18n::t("app.rename_links_modal.no", lang),
                        false,
                        theme,
                        cx.listener(|this, _, window, cx| {
                            cx.stop_propagation();
                            this.confirm_rename_links_modal(false, window, cx);
                        }),
                    ))
                    .child(self.rename_modal_button(
                        "rename-links-yes",
                        crate::i18n::t("app.rename_links_modal.yes", lang),
                        true,
                        theme,
                        cx.listener(|this, _, window, cx| {
                            cx.stop_propagation();
                            this.confirm_rename_links_modal(true, window, cx);
                        }),
                    )),
            );

        div()
            .id("rename-links-backdrop")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x00000059))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.close_rename_links_modal(window, cx);
                }),
            )
            .child(panel)
            .into_any_element()
    }

    fn rename_modal_button(
        &self,
        id: &'static str,
        label: String,
        primary: bool,
        theme: &Theme,
        listener: impl Fn(&MouseDownEvent, &mut Window, &mut gpui::App) + 'static,
    ) -> gpui::Stateful<gpui::Div> {
        div()
            .id(gpui::ElementId::Name(SharedString::from(id)))
            .h(px(28.0))
            .px(px(12.0))
            .flex()
            .items_center()
            .rounded_md()
            .bg(if primary { theme.accent } else { theme.bg_sidebar })
            .border_1()
            .border_color(if primary { theme.accent } else { theme.border })
            .text_xs()
            .font_weight(gpui::FontWeight::MEDIUM)
            .text_color(if primary {
                theme.text_on_accent
            } else {
                theme.text_secondary
            })
            .cursor_pointer()
            .hover(|h| {
                if primary {
                    h
                } else {
                    h.bg(theme.bg_hover)
                }
            })
            .on_mouse_down(MouseButton::Left, listener)
            .child(label)
    }
}
