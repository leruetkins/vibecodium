use std::path::PathBuf;
use std::time::Duration;
use gpui::{
    div, prelude::*, px, rgba, AppContext, Context, Entity, IntoElement, KeyDownEvent, MouseButton,
    SharedString, Styled, Subscription, TextRun, Window,
};
use crate::icons;
use crate::theme::Theme;
use crate::views::app_view::AppView;
use crate::views::sidebar::folder_actions;
use crate::views::tab_list::{
    TabEntry, TabListEvent, TabListPopup, TabListTooltipEvent, ROW_HEIGHT,
};

const MOVE_MODAL_MAX_ROWS: usize = 15;
const MOVE_TOOLTIP_DELAY: Duration = Duration::from_secs(2);

/// Modals triggered by folder context menu actions.
pub enum FolderModal {
    None,
    Delete {
        folder_path: PathBuf,
        folder_name: String,
    },
    Move {
        folder_path: PathBuf,
        folder_name: String,
        available_folders: Vec<PathBuf>,
        popup: Entity<TabListPopup>,
        _subscriptions: [Subscription; 2],
    },
}

impl PartialEq for FolderModal {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::None, Self::None) => true,
            (
                Self::Delete {
                    folder_path: a_path,
                    folder_name: a_name,
                },
                Self::Delete {
                    folder_path: b_path,
                    folder_name: b_name,
                },
            ) => a_path == b_path && a_name == b_name,
            (
                Self::Move {
                    folder_path: a_path,
                    folder_name: a_name,
                    available_folders: a_folders,
                    popup: a_popup,
                    ..
                },
                Self::Move {
                    folder_path: b_path,
                    folder_name: b_name,
                    available_folders: b_folders,
                    popup: b_popup,
                    ..
                },
            ) => {
                a_path == b_path
                    && a_name == b_name
                    && a_folders == b_folders
                    && a_popup == b_popup
            }
            _ => false,
        }
    }
}

impl Default for FolderModal {
    fn default() -> Self {
        Self::None
    }
}

impl AppView {
    /// Opens the delete folder confirmation modal.
    pub fn open_delete_folder_modal(&mut self, folder_path: PathBuf, cx: &mut Context<Self>) {
        let fallback_folder = self.t("common.folder");
        let folder_name = folder_path
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or(fallback_folder);

        self.folder_modal = FolderModal::Delete {
            folder_path,
            folder_name,
        };
        cx.notify();
    }

    /// Opens the move folder modal.
    pub fn open_move_folder_modal(
        &mut self,
        folder_path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let fallback_folder = self.t("common.folder");
        let folder_name = folder_path
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or(fallback_folder);

        let ws_root = self.state.workspace_path.clone().unwrap_or_default();
        let all_folders = folder_actions::collect_all_workspace_folders(&ws_root);
        // Exclude the folder itself and any nested children to prevent circular move
        let available_folders: Vec<PathBuf> = all_folders
            .into_iter()
            .filter(|p| !p.starts_with(&folder_path))
            .collect();

        let tabs: Vec<TabEntry> = available_folders
            .iter()
            .enumerate()
            .map(|(id, folder)| {
                let label = if *folder == ws_root {
                    self.t("common.root")
                } else {
                    folder_actions::get_relative_path_string(&ws_root, folder).replace('\\', "/")
                };
                TabEntry {
                    id,
                    title: SharedString::from(label),
                    subtitle: None,
                    icon: icons::ICON_FOLDER,
                    font_family: None,
                    dot_color: None,
                    trailing_icon: None,
                }
            })
            .collect();

        let theme = self.theme.clone();
        let search_placeholder = self.t("settings.toolbar.search");
        let no_matches_label = self.t("sidebar.no_matches");
        let window_h: f32 = window.viewport_size().height.into();
        let max_list_h = (ROW_HEIGHT * MOVE_MODAL_MAX_ROWS as f32)
            .min((window_h - 220.0).max(ROW_HEIGHT * 5.0));
        let popup = cx.new(|cx| {
            TabListPopup::new(
                tabs,
                None,
                theme,
                None,
                Some(px(max_list_h)),
                Some(50.0),
                cx,
            )
            .with_full_width()
            .with_search(search_placeholder)
            .with_no_matches_label(no_matches_label)
            .with_highlight_matches()
            .with_hover_tooltip_delay(MOVE_TOOLTIP_DELAY)
            .as_embedded()
        });

        let subscription = cx.subscribe_in(
            &popup,
            window,
            |this, _popup, event: &TabListEvent, window, cx| match event {
                TabListEvent::Activate(id) => {
                    let dest = match &this.folder_modal {
                        FolderModal::Move { available_folders, .. } => {
                            available_folders.get(*id).cloned()
                        }
                        _ => None,
                    };
                    if let Some(dest_parent) = dest {
                        this.commit_folder_move(dest_parent, Some(window), cx);
                    }
                }
                TabListEvent::Dismiss => {
                    this.close_folder_modal(Some(window), cx);
                }
                TabListEvent::FoldTabs
                | TabListEvent::BookmarkTabs
                | TabListEvent::CloseAllTabs => {}
            },
        );
        let tooltip_subscription =
            cx.subscribe(&popup, |_this, _popup, _: &TabListTooltipEvent, cx| {
                cx.notify();
            });

        let focus_handle = popup.read(cx).focus_handle();
        self.folder_modal = FolderModal::Move {
            folder_path,
            folder_name,
            available_folders,
            popup,
            _subscriptions: [subscription, tooltip_subscription],
        };
        window.focus(&focus_handle);
        cx.notify();
    }

    /// Closes any currently open folder modal.
    pub fn close_folder_modal(&mut self, window: Option<&mut Window>, cx: &mut Context<Self>) {
        if self.folder_modal != FolderModal::None {
            self.folder_modal = FolderModal::None;
            if let Some(w) = window {
                w.focus(&self.focus_handle);
            }
            cx.notify();
        }
    }

    /// Commits the deletion of the folder.
    pub fn commit_folder_delete(&mut self, cx: &mut Context<Self>) {
        if let FolderModal::Delete {
            folder_path,
            folder_name,
        } = std::mem::take(&mut self.folder_modal)
        {
            match folder_actions::delete_folder_recursive(&folder_path) {
                Ok(_) => {
                    let config = self.state.settings.get_config();
                    if config.files.close_deleted_tabs {
                        self.state.handle_file_deleted(&folder_path, config.files.keep_modified_on_delete);
                    }
                    self.state.expanded_folders.remove(&folder_path);
                    self.state.reload_file_tree();
                    self.state.publish_snapshot();
                    self.state.status_text = self.t_fmt("sidebar.folder_deleted", &[&folder_name]);
                }
                Err(e) => {
                    let msg = self.t_fmt("sidebar.error_deleting", &[&e]);
                    self.push_notification(
                        crate::views::notification::NotificationType::Error,
                        None,
                        msg,
                        Some(6000),
                        cx,
                    );
                }
            }
            cx.notify();
        }
    }

    /// Commits moving the folder or file to selected destination.
    pub fn commit_folder_move(
        &mut self,
        dest_parent: PathBuf,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        if let FolderModal::Move { folder_path, .. } = std::mem::take(&mut self.folder_modal) {
            if let Some(w) = window {
                w.focus(&self.focus_handle);
            }
            let is_folder = folder_path.is_dir();
            if let Err(e) = self.perform_or_confirm_move(folder_path, dest_parent, is_folder, cx) {
                let msg = self.t_fmt("sidebar.error_moving", &[&e]);
                self.push_notification(
                    crate::views::notification::NotificationType::Error,
                    None,
                    msg,
                    Some(6000),
                    cx,
                );
            }
            cx.notify();
        }
    }

    /// Renders active folder modals.
    pub fn render_folder_modals(&self, theme: &Theme, window: &mut Window, cx: &Context<Self>) -> impl IntoElement {
        let dialog = match &self.folder_modal {
            FolderModal::None => div().into_any_element(),
            FolderModal::Delete { folder_name, .. } => {
                window.focus(&self.folder_modal_focus_handle);

                div()
                    .id("folder-delete-dialog")
                    .w(px(380.0))
                    .bg(theme.bg_card)
                    .border_1()
                    .border_color(theme.border)
                    .rounded_lg()
                    .shadow_xl()
                    .p_4()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .occlude()
                    .track_focus(&self.folder_modal_focus_handle)
                    .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                        if event.keystroke.key == "escape" {
                            cx.stop_propagation();
                            this.close_folder_modal(Some(window), cx);
                        } else if event.keystroke.key == "enter" {
                            cx.stop_propagation();
                            this.commit_folder_delete(cx);
                        }
                    }))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                        cx.stop_propagation();
                    })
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
                    // Title
                    .child(
                        div()
                            .text_sm()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(gpui::rgb(0xe05252))
                            .child(self.t("sidebar.delete_folder")),
                    )
                    // Description
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.text_primary)
                            .child(self.t_fmt("sidebar.delete_folder_confirm", &[folder_name])),
                    )
                    // Actions
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .justify_end()
                            .gap_2()
                            .mt_2()
                            .child(
                                div()
                                    .id("folder-delete-btn-cancel")
                                    .px_3()
                                    .py_1()
                                    .rounded_md()
                                    .text_xs()
                                    .cursor_pointer()
                                    .text_color(theme.text_secondary)
                                    .hover(|h| h.bg(theme.bg_hover))
                                    .child(self.t("common.cancel"))
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                        cx.stop_propagation();
                                    })
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        cx.stop_propagation();
                                        this.close_folder_modal(Some(window), cx);
                                    })),
                            )
                            .child(
                                div()
                                    .id("folder-delete-btn-submit")
                                    .px_3()
                                    .py_1()
                                    .rounded_md()
                                    .text_xs()
                                    .cursor_pointer()
                                    .bg(gpui::rgb(0xe05252))
                                    .text_color(gpui::rgb(0xffffff))
                                    .hover(|h| h.opacity(0.9))
                                    .child(self.t("sidebar.delete"))
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                        cx.stop_propagation();
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.commit_folder_delete(cx);
                                    })),
                            ),
                    )
                    .into_any_element()
            }
            FolderModal::Move {
                folder_name,
                popup,
                ..
            } => {
                let popup_focus = popup.read(cx).focus_handle();
                let window_size = window.bounds().size;
                let window_w: f32 = window_size.width.into();
                let window_h: f32 = window_size.height.into();
                let card_w = (620.0f32).min(window_w - 48.0).max(360.0);
                let card_max_h = (window_h - 64.0).max(300.0);

                div()
                    .id("folder-move-dialog")
                    .w(px(card_w))
                    .max_h(px(card_max_h))
                    .bg(theme.bg_card)
                    .border_1()
                    .border_color(theme.border)
                    .rounded_lg()
                    .shadow_xl()
                    .p_4()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .occlude()
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        cx.stop_propagation();
                        window.focus(&popup_focus);
                    })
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
                    // Title
                    .child(
                        div()
                            .text_sm()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.text_primary)
                            .child(self.t_fmt("sidebar.move_folder_to", &[folder_name])),
                    )
                    // Filterable folders list with overlay scrollbar
                    .child(popup.clone())
                    // Cancel Button
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .justify_end()
                            .mt_1()
                            .child(
                                div()
                                    .id("folder-move-btn-cancel")
                                    .px_3()
                                    .py_1()
                                    .rounded_md()
                                    .text_xs()
                                    .cursor_pointer()
                                    .text_color(theme.text_secondary)
                                    .hover(|h| h.bg(theme.bg_hover))
                                    .child(self.t("common.cancel"))
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                        cx.stop_propagation();
                                    })
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        cx.stop_propagation();
                                        this.close_folder_modal(Some(window), cx);
                                    })),
                            ),
                    )
                    .into_any_element()
            }
        };

        let move_tooltip = match &self.folder_modal {
            FolderModal::Move { popup, .. } => popup
                .read(cx)
                .hover_tooltip()
                .map(|(text, x, y)| (text.to_string(), x, y)),
            _ => None,
        };

        gpui::deferred(
            div()
                .id("folder-modal-backdrop")
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(rgba(0x000000aa))
                .occlude()
                .cursor(gpui::CursorStyle::Arrow)
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| {
                    cx.stop_propagation();
                    this.close_folder_modal(Some(window), cx);
                }))
                .on_mouse_down(MouseButton::Right, cx.listener(|this, _, window, cx| {
                    cx.stop_propagation();
                    this.close_folder_modal(Some(window), cx);
                }))
                .on_mouse_down(MouseButton::Middle, |_, _, cx| {
                    cx.stop_propagation();
                })
                .on_mouse_move(|_, _, cx| {
                    cx.stop_propagation();
                })
                .on_mouse_up(MouseButton::Left, |_, _, cx| {
                    cx.stop_propagation();
                })
                .on_click(|_, _, cx| {
                    cx.stop_propagation();
                })
                .on_scroll_wheel(|_, _, cx| {
                    cx.stop_propagation();
                })
                .child(dialog)
                .when_some(move_tooltip, |d, (text, x, y)| {
                    d.child(render_move_item_tooltip(text, x, y, theme, window))
                }),
        )
        .with_priority(1002)
    }
}

/// Floating tooltip with the full folder path, matching the property link tooltip style.
fn render_move_item_tooltip(
    content: String,
    tip_x: f32,
    tip_y: f32,
    theme: &Theme,
    window: &Window,
) -> impl IntoElement {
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
    let x = (tip_x - total_w / 2.0)
        .max(8.0)
        .min((window_w - total_w - 8.0).max(8.0));
    let y = (tip_y + 18.0).min((window_h - 28.0).max(8.0));

    div()
        .id("folder-move-item-tooltip")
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
        .child(content)
}
