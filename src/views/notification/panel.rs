use gpui::{
    div, px, prelude::*, Context, IntoElement, MouseButton, MouseDownEvent, ParentElement, Styled,
    Window,
};

use crate::icons;
use crate::theme::Theme;
use crate::views::app_view::AppView;

/// State of the notification history dropdown opened from the titlebar bell.
#[derive(Clone, Copy, Debug, Default)]
pub struct NotificationPanelState {
    pub is_open: bool,
}

/// Width of the history dropdown; the same column the toasts use.
const PANEL_WIDTH: f32 = 340.0;

impl AppView {
    /// Open or close the history dropdown from the titlebar bell.
    pub(crate) fn toggle_notification_panel(&mut self, cx: &mut Context<Self>) {
        if self.notification_panel.is_open {
            self.close_notification_panel(cx);
        } else {
            self.notification_panel.is_open = true;
            self.state.notifications.mark_notifications_read();
            cx.notify();
        }
    }

    /// Close the history dropdown.
    pub(crate) fn close_notification_panel(&mut self, cx: &mut Context<Self>) {
        if self.notification_panel.is_open {
            self.notification_panel.is_open = false;
            cx.notify();
        }
    }

    /// Titlebar bell: unread badge plus the history dropdown toggle.
    ///
    /// Hidden while the history is empty, so the header keeps no bell with
    /// nothing behind it.
    pub(crate) fn render_notification_bell(
        &self,
        theme: &Theme,
        cx: &Context<Self>,
    ) -> Option<impl IntoElement> {
        if self.state.notifications.history_is_empty() {
            return None;
        }

        let unread = self.state.notifications.unread_notifications();
        let is_open = self.notification_panel.is_open;
        let hover_bg = theme.bg_hover;

        Some(
            div()
            .id("notification-bell")
            .flex()
            .items_center()
            .justify_center()
            .h_full()
            .w(px(32.0))
            .flex_shrink_0()
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.toggle_notification_panel(cx);
                }),
            )
            .child(
                div()
                    .id("notification-bell-inner")
                    .relative()
                    .flex()
                    .items_center()
                    .justify_center()
                    .w(px(28.0))
                    .h(px(28.0))
                    .rounded_md()
                    .when(is_open, |d| d.bg(hover_bg))
                    .hover(move |d| d.bg(hover_bg))
                    .child(icons::icon(
                        icons::ICON_BELL,
                        15.0,
                        if is_open { theme.text_primary } else { theme.text_muted },
                    ))
                    .when(unread > 0, |d| {
                        d.child(
                            div()
                                .id("notification-bell-badge")
                                .absolute()
                                .top(px(0.0))
                                .right(px(0.0))
                                .min_w(px(14.0))
                                .h(px(14.0))
                                .px(px(3.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded_full()
                                .bg(theme.marked_line_red())
                                .child(
                                    div()
                                        .text_size(px(9.0))
                                        .text_color(gpui::white())
                                        .child(if unread > 9 {
                                            "9+".to_string()
                                        } else {
                                            unread.to_string()
                                        }),
                                ),
                        )
                    }),
            ),
        )
    }

    /// History dropdown: every notification the toasts already retired.
    pub fn render_notification_panel(
        &self,
        theme: &Theme,
        window: &Window,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let window_h: f32 = window.bounds().size.height.into();
        let entries = self.state.notifications.history();
        let has_entries = !entries.is_empty();
        let title = self.t("notifications.title");
        let clear_label = self.t("notifications.clear_all");
        let empty_label = self.t("notifications.empty");
        let hover_bg = theme.bg_hover;

        let header = div()
            .flex()
            .items_center()
            .justify_between()
            .pb(px(6.0))
            .border_b_1()
            .border_color(theme.border)
            .child(
                div()
                    .text_sm()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(theme.text_primary)
                    .child(title),
            )
            .when(has_entries, |d| {
                d.child(
                    div()
                        .id("notification-history-clear")
                        .flex_shrink_0()
                        .cursor_pointer()
                        .px(px(4.0))
                        .rounded(px(4.0))
                        .text_xs()
                        .text_color(theme.text_muted)
                        .hover(move |d| d.bg(hover_bg))
                        .on_click(cx.listener(|this, _, _, cx| {
                            cx.stop_propagation();
                            this.state.notifications.clear_notification_history();
                            cx.notify();
                        }))
                        .child(clear_label),
                )
            });

        let row_count = entries.len();
        let rows = entries.into_iter().rev().enumerate().map(|(index, notif)| {
            let is_last = index + 1 == row_count;
            let close_id = notif.id.clone();
            div()
                .id(gpui::ElementId::Name(
                    format!("notification-history-{}", notif.id).into(),
                ))
                .flex()
                .flex_row()
                .items_start()
                .gap_2()
                .px(px(6.0))
                .py(px(6.0))
                .when(!is_last, |d| {
                    d.border_b_1().border_color(theme.border_subtle)
                })
                .hover(move |d| d.bg(hover_bg))
                .child(icons::icon(
                    notif.notif_type.icon_path(),
                    14.0,
                    notif.notif_type.icon_color(theme),
                ))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap(px(1.0))
                        .when_some(notif.title, |d, title| {
                            d.child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme.text_primary)
                                    .child(title),
                            )
                        })
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.text_secondary)
                                .line_height(gpui::relative(1.35))
                                .child(notif.message),
                        ),
                )
                // Close button: forgets just this history entry.
                .child(
                    div()
                        .id(gpui::ElementId::Name(
                            format!("notification-history-close-{}", notif.id).into(),
                        ))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .w(px(18.0))
                        .h(px(18.0))
                        .rounded(px(4.0))
                        .cursor_pointer()
                        .hover(move |d| d.bg(hover_bg))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| {
                            cx.stop_propagation();
                        })
                        .child(icons::icon(icons::ICON_CLOSE, 12.0, theme.text_muted))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            if this.state.notifications.dismiss_history_notification(&close_id) {
                                cx.notify();
                            }
                        })),
                )
        });

        div()
            .id("notifications-panel-overlay")
            .absolute()
            .inset_0()
            .cursor(gpui::CursorStyle::Arrow)
            .on_mouse_move(|_, _, cx| {
                cx.stop_propagation();
            })
            .on_scroll_wheel(|_, _, cx| {
                cx.stop_propagation();
            })
            // Backdrop: any click outside the panel closes it.
            .child(
                div()
                    .id("notifications-panel-backdrop")
                    .absolute()
                    .inset_0()
                    .cursor(gpui::CursorStyle::Arrow)
                    .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                        this.close_notification_panel(cx);
                    }))
                    .on_mouse_down(MouseButton::Right, cx.listener(|this, _, _, cx| {
                        this.close_notification_panel(cx);
                    }))
                    .on_mouse_move(|_, _, cx| {
                        cx.stop_propagation();
                    })
                    .on_scroll_wheel(|_, _, cx| {
                        cx.stop_propagation();
                    }),
            )
            .child(
                div()
                    .id("notifications-panel")
                    .absolute()
                    .top(px(42.0))
                    .right(px(8.0))
                    .w(px(PANEL_WIDTH))
                    .max_h(px((window_h * 0.6).max(200.0)))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .bg(theme.bg_sidebar)
                    .border_1()
                    .border_color(theme.border)
                    .rounded_lg()
                    .shadow_xl()
                    .p_2()
                    .cursor(gpui::CursorStyle::Arrow)
                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    .on_mouse_down(MouseButton::Right, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    .on_scroll_wheel(|_, _, cx| {
                        cx.stop_propagation();
                    })
                    .child(header)
                    .child(if has_entries {
                        div()
                            .id("notifications-panel-list")
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_h(px(0.0))
                            .overflow_y_scroll()
                            .children(rows)
                            .into_any_element()
                    } else {
                        div()
                            .flex()
                            .items_center()
                            .justify_center()
                            .w_full()
                            .py(px(16.0))
                            .text_xs()
                            .text_color(theme.text_muted)
                            .child(empty_label)
                            .into_any_element()
                    }),
            )
    }
}
