//! Right-click menu of the explorer preview card header: picks which action
//! icons are placed into the header (rename and delete for now).

use gpui::{div, prelude::*, px, Context, MouseButton, Window};
use serde::{Deserialize, Serialize};

use crate::icons;
use crate::theme::{Theme, MENU_ITEM_FONT_SIZE, MENU_ITEM_HEIGHT};
use crate::views::app_view::AppView;

/// Action icons the user placed into the preview header.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct HeaderActions {
    pub rename: bool,
    pub delete: bool,
}

/// Open state and anchor of the header context menu.
#[derive(Clone, Debug, Default)]
pub(crate) struct HeaderMenuState {
    pub is_open: bool,
    pub position_x: f32,
    pub position_y: f32,
    pub hovered_item: Option<usize>,
}

impl AppView {
    /// Opens the header menu at the pointer position. Other context menus are
    /// closed so two overlays never stack.
    pub(crate) fn open_explorer_preview_header_menu(
        &mut self,
        x: f32,
        y: f32,
        cx: &mut Context<Self>,
    ) {
        self.file_context_menu.is_open = false;
        self.folder_context_menu.is_open = false;
        self.more_options_menu.is_open = false;
        self.explorer_preview_header_menu = HeaderMenuState {
            is_open: true,
            position_x: x,
            position_y: y,
            hovered_item: None,
        };
        cx.notify();
    }

    pub(crate) fn close_explorer_preview_header_menu(&mut self, cx: &mut Context<Self>) {
        self.explorer_preview_header_menu.is_open = false;
        self.explorer_preview_header_menu.hovered_item = None;
        cx.notify();
    }

    /// Picks the action icons placed into the preview header. The menu stays
    /// open, so both can be chosen in one go.
    pub(crate) fn render_explorer_preview_header_menu(
        &self,
        theme: &Theme,
        window: &Window,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let window_w: f32 = window.bounds().size.width.into();
        let window_h: f32 = window.bounds().size.height.into();
        let menu_w = 230.0;
        let menu_h = 2.0 * MENU_ITEM_HEIGHT + 8.0;

        let click_y = self.explorer_preview_header_menu.position_y;
        let menu_y = if click_y + menu_h + 36.0 > window_h {
            (click_y - menu_h).max(8.0)
        } else {
            click_y.max(8.0)
        };
        let mut menu_x = self.explorer_preview_header_menu.position_x.max(8.0);
        if menu_x + menu_w > window_w - 12.0 {
            menu_x = (window_w - menu_w - 12.0).max(8.0);
        }

        let actions = self.explorer_preview_header_actions;
        let render_item = |ix: usize,
                           id: &'static str,
                           icon_path: &'static str,
                           label: String,
                           is_danger: bool,
                           placed: bool,
                           on_click: Box<
            dyn Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
        >| {
            let is_hovered = self.explorer_preview_header_menu.hovered_item == Some(ix);
            let text_color = if is_danger {
                gpui::rgb(0xe05252)
            } else {
                theme.text_primary
            };
            let icon_color = if is_danger {
                gpui::rgb(0xe05252)
            } else {
                theme.text_secondary
            };

            div()
                .id(id)
                .h(px(MENU_ITEM_HEIGHT))
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .px_2p5()
                .rounded_md()
                .cursor_pointer()
                .when(is_hovered, |d| d.bg(theme.bg_hover))
                .hover(|h| h.bg(theme.bg_hover))
                .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                    if *hovered {
                        this.explorer_preview_header_menu.hovered_item = Some(ix);
                        cx.notify();
                    }
                }))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(icons::icon(icon_path, 13.0, icon_color))
                        .child(
                            div()
                                .text_size(px(MENU_ITEM_FONT_SIZE))
                                .text_color(text_color)
                                .child(label),
                        ),
                )
                // A placed action is marked, the same way menu selections are.
                .when(placed, |d| {
                    d.child(icons::icon(icons::ICON_CHECK, 13.0, theme.accent))
                })
                .on_click(move |ev, win, app| on_click(ev, win, app))
        };

        div()
            .id("explorer-preview-header-menu-overlay")
            .absolute()
            .inset_0()
            .cursor(gpui::CursorStyle::Arrow)
            .on_mouse_move(|_, _, cx| cx.stop_propagation())
            .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .id("explorer-preview-header-menu-backdrop")
                    .absolute()
                    .inset_0()
                    .cursor(gpui::CursorStyle::Arrow)
                    .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                        this.close_explorer_preview_header_menu(cx);
                    }))
                    .on_mouse_down(MouseButton::Right, cx.listener(|this, _, _, cx| {
                        this.close_explorer_preview_header_menu(cx);
                    })),
            )
            .child(
                div()
                    .id("explorer-preview-header-menu")
                    .absolute()
                    .left(px(menu_x))
                    .top(px(menu_y))
                    .w(px(menu_w))
                    .bg(theme.bg_sidebar)
                    .border_1()
                    .border_color(theme.border)
                    .rounded_lg()
                    .shadow_xl()
                    .p_1()
                    .flex()
                    .flex_col()
                    .cursor(gpui::CursorStyle::Arrow)
                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    .on_mouse_down(MouseButton::Right, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    .child(render_item(
                        0,
                        "explorer-preview-header-rename",
                        icons::ICON_PENCIL,
                        self.t("sidebar.rename"),
                        false,
                        actions.rename,
                        Box::new(cx.listener(|this, _, _, cx| {
                            this.explorer_preview_header_actions.rename =
                                !this.explorer_preview_header_actions.rename;
                            this.state.session.explorer_preview_header_actions =
                                this.explorer_preview_header_actions;
                            this.state.queue_session_state_save(false);
                            cx.notify();
                        })),
                    ))
                    .child(render_item(
                        1,
                        "explorer-preview-header-delete",
                        icons::ICON_TRASH_2,
                        self.t("sidebar.delete"),
                        true,
                        actions.delete,
                        Box::new(cx.listener(|this, _, _, cx| {
                            this.explorer_preview_header_actions.delete =
                                !this.explorer_preview_header_actions.delete;
                            this.state.session.explorer_preview_header_actions =
                                this.explorer_preview_header_actions;
                            this.state.queue_session_state_save(false);
                            cx.notify();
                        })),
                    )),
            )
    }
}
