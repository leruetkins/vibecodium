use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use gpui::{
    canvas, div, px, prelude::FluentBuilder, Context, InteractiveElement, IntoElement, MouseButton,
    MouseExitEvent, MouseMoveEvent, ParentElement, StatefulInteractiveElement, Styled, Window,
};
use crate::icons;
use crate::theme::Theme;
use crate::views::app_view::AppView;

mod history;
mod panel;

pub use history::*;
pub use panel::*;

/// Geometry of the collapsed notification pile, matching the Sonner toaster.
const STACK_WIDTH: f32 = 340.0;
/// Visible strip of every layer behind the front card.
const STACK_PEEK: f32 = 14.0;
/// Distance between cards once the pile is fanned out.
const STACK_GAP: f32 = 8.0;
/// Width reduction of every layer behind the front card.
const STACK_SCALE_STEP: f32 = 0.05;
/// Number of layers drawn while the pile is collapsed.
const STACK_VISIBLE_DEPTH: usize = 3;
/// Time for the pile to fan out or collapse.
const STACK_TRANSITION_SECS: f32 = 0.16;

/// Notification severity level matching GPUI Kit's NotificationType.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NotificationType {
    #[default]
    Info,
    Success,
    Warning,
    Error,
}

impl NotificationType {
    /// SVG icon path for this notification type.
    pub fn icon_path(&self) -> &'static str {
        match self {
            Self::Info => icons::ICON_INFO,
            Self::Success => icons::ICON_CHECK,
            Self::Warning => icons::ICON_TRIANGLE_ALERT,
            Self::Error => icons::ICON_CIRCLE_ALERT,
        }
    }

    /// Primary accent/indicator color for this notification type.
    pub fn icon_color(&self, theme: &Theme) -> gpui::Rgba {
        match self {
            Self::Info => theme.accent,
            Self::Success => theme.success,
            Self::Warning => {
                if theme.is_dark {
                    gpui::rgba(0xf9e2afff)
                } else {
                    gpui::rgba(0xdf8e1dff)
                }
            }
            Self::Error => theme.marked_line_red(),
        }
    }
}

/// Represents an active toast notification item.
#[derive(Clone, Debug)]
pub struct NotificationItem {
    pub id: String,
    pub notif_type: NotificationType,
    pub title: Option<String>,
    pub message: String,
    pub timeout_ms: Option<u64>,
    pub created_at: Instant,
    pub is_hovered: bool,
    pub owner: Option<String>,
}

/// Thread-safe registry holding active notifications.
#[derive(Default)]
pub struct NotificationRegistry {
    items: Mutex<Vec<NotificationItem>>,
    /// Whether the pointer has fanned the pile out.
    stack_expanded: AtomicBool,
    /// Animated fan-out progress: 0 collapsed, 1 expanded.
    stack_progress: Mutex<f32>,
    /// Whether the frame loop that advances `stack_progress` is running.
    stack_animating: AtomicBool,
    /// Measured card heights in creation order, for the expanded layout.
    heights: Mutex<Vec<(String, f32)>>,
    /// Notifications that already left the screen, readable from the bell panel.
    history: Mutex<NotificationHistory>,
}

impl NotificationRegistry {
    /// Create an empty notification registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// Push a notification or update an existing one if the ID already exists.
    pub fn push(&self, item: NotificationItem) {
        let mut items = self.items.lock().unwrap();
        if let Some(pos) = items.iter().position(|i| i.id == item.id) {
            items[pos] = item;
        } else {
            items.push(item);
        }
    }

    /// Update the text of an existing notification by id.
    pub fn update(&self, id: &str, message: &str) {
        let mut items = self.items.lock().unwrap();
        if let Some(item) = items.iter_mut().find(|i| i.id == id) {
            item.message = message.to_string();
        }
    }

    /// Dismiss a notification by id. Returns true if it was removed.
    pub fn dismiss(&self, id: &str) -> bool {
        let mut items = self.items.lock().unwrap();
        if let Some(pos) = items.iter().position(|i| i.id == id) {
            let item = items.remove(pos);
            self.history.lock().unwrap().archive(item);
            if items.is_empty() {
                self.reset_stack();
            }
            true
        } else {
            false
        }
    }

    /// Set hover state for a notification (used to pause auto-dismiss).
    pub fn set_hovered(&self, id: &str, hovered: bool) {
        let mut items = self.items.lock().unwrap();
        if let Some(item) = items.iter_mut().find(|i| i.id == id) {
            item.is_hovered = hovered;
        }
    }

    /// Check if a notification is currently hovered.
    pub fn is_hovered(&self, id: &str) -> bool {
        let items = self.items.lock().unwrap();
        items.iter().find(|i| i.id == id).map(|i| i.is_hovered).unwrap_or(false)
    }

    /// Check if a notification with the given id exists.
    pub fn contains(&self, id: &str) -> bool {
        let items = self.items.lock().unwrap();
        items.iter().any(|i| i.id == id)
    }

    /// Remove all notifications belonging to a specific plugin owner.
    pub fn unregister_all_of(&self, plugin_id: &str) {
        let mut items = self.items.lock().unwrap();
        items.retain(|i| i.owner.as_deref() != Some(plugin_id));
        if items.is_empty() {
            self.reset_stack();
        }
        self.history.lock().unwrap().remove_owner(plugin_id);
    }

    /// Returns a snapshot of all active notifications in creation order.
    pub fn all(&self) -> Vec<NotificationItem> {
        self.items.lock().unwrap().clone()
    }

    /// Returns the oldest notification: the one whose timer is running.
    pub fn head(&self) -> Option<NotificationItem> {
        self.items.lock().unwrap().first().cloned()
    }

    /// Returns the id of the oldest notification, if any.
    pub fn head_id(&self) -> Option<String> {
        self.items.lock().unwrap().first().map(|item| item.id.clone())
    }

    /// Dismiss all notifications.
    pub fn clear(&self) {
        let mut items = self.items.lock().unwrap();
        {
            let mut history = self.history.lock().unwrap();
            for item in items.drain(..) {
                history.archive(item);
            }
        }
        self.reset_stack();
    }

    /// Nothing is left to fan out: collapse and forget the measured cards.
    fn reset_stack(&self) {
        self.stack_expanded.store(false, Ordering::SeqCst);
        *self.stack_progress.lock().unwrap() = 0.0;
        self.heights.lock().unwrap().clear();
    }

    /// Whether the pile is fanned out under the pointer.
    pub fn is_expanded(&self) -> bool {
        self.stack_expanded.load(Ordering::SeqCst)
    }

    /// Set the fan-out target; returns whether it changed.
    pub fn set_expanded(&self, expanded: bool) -> bool {
        self.stack_expanded.swap(expanded, Ordering::SeqCst) != expanded
    }

    /// Fan-out progress: 0 collapsed, 1 expanded.
    pub fn stack_progress(&self) -> f32 {
        *self.stack_progress.lock().unwrap()
    }

    /// Claim the fan-out frame loop; false when it already runs.
    pub fn begin_stack_animation(&self) -> bool {
        !self.stack_animating.swap(true, Ordering::SeqCst)
    }

    /// Release the fan-out frame loop.
    pub fn end_stack_animation(&self) {
        self.stack_animating.store(false, Ordering::SeqCst);
    }

    /// Step the fan-out toward its target; returns whether it arrived.
    pub fn advance_stack(&self, delta_seconds: f32) -> bool {
        let target = if self.is_expanded() { 1.0 } else { 0.0 };
        let step = delta_seconds / STACK_TRANSITION_SECS;
        let mut progress = self.stack_progress.lock().unwrap();
        if *progress < target {
            *progress = (*progress + step).min(target);
        } else if *progress > target {
            *progress = (*progress - step).max(target);
        }
        *progress == target
    }

    /// Store measured card heights; returns whether they changed.
    pub fn set_heights(&self, heights: Vec<(String, f32)>) -> bool {
        let mut current = self.heights.lock().unwrap();
        if *current == heights {
            return false;
        }
        *current = heights;
        true
    }

    /// Snapshot of the measured card heights.
    pub fn heights(&self) -> Vec<(String, f32)> {
        self.heights.lock().unwrap().clone()
    }

    /// Notifications that already left the screen, oldest first.
    pub fn history(&self) -> Vec<NotificationItem> {
        self.history.lock().unwrap().entries()
    }

    /// Whether the bell has anything to show.
    pub fn history_is_empty(&self) -> bool {
        self.history.lock().unwrap().is_empty()
    }

    /// Remove one archived notification; returns whether it was there.
    pub fn dismiss_history_notification(&self, id: &str) -> bool {
        self.history.lock().unwrap().remove(id)
    }

    /// Notifications archived since the bell panel was last opened.
    pub fn unread_notifications(&self) -> usize {
        self.history.lock().unwrap().unread()
    }

    /// Everything currently in the history counts as seen.
    pub fn mark_notifications_read(&self) {
        self.history.lock().unwrap().mark_all_read();
    }

    /// Forget every archived notification.
    pub fn clear_notification_history(&self) {
        self.history.lock().unwrap().clear();
    }
}

impl AppView {
    /// Push a notification toast with severity type and optional duration.
    pub fn push_notification(
        &mut self,
        notif_type: NotificationType,
        title: Option<String>,
        message: impl Into<String>,
        timeout_ms: Option<u64>,
        cx: &mut Context<Self>,
    ) -> String {
        static NOTIF_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let id = format!("toast-{}", NOTIF_COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst));
        let message_str = message.into();
        let item = NotificationItem {
            id: id.clone(),
            notif_type,
            title,
            message: message_str,
            timeout_ms,
            created_at: Instant::now(),
            is_hovered: false,
            owner: None,
        };
        self.state.notifications.push(item);
        // The bell panel and the toast stack share the top-right corner; a new
        // toast takes it back so it is not hidden behind an open panel.
        self.notification_panel.is_open = false;
        // Only the newest notification starts a timer when it is the only one:
        // queued toasts wait for the ones in front of them.
        if self.state.notifications.head_id().as_deref() == Some(id.as_str()) {
            self.spawn_notification_auto_dismiss(id.clone(), timeout_ms, cx);
        }
        cx.notify();
        id
    }

    /// Push a plugin Notice into the notification toast overlay.
    pub fn push_plugin_notice(
        &mut self,
        id: Option<String>,
        title: Option<String>,
        message: impl Into<String>,
        timeout_ms: Option<u64>,
        owner: Option<String>,
        cx: &mut Context<Self>,
    ) -> String {
        static NOTIF_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let final_id = id.unwrap_or_else(|| {
            format!("notice-{}", NOTIF_COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst))
        });
        let message_str = message.into();
        let item = NotificationItem {
            id: final_id.clone(),
            notif_type: NotificationType::Info,
            title,
            message: message_str,
            timeout_ms,
            created_at: Instant::now(),
            is_hovered: false,
            owner,
        };
        self.state.notifications.push(item);
        // A new toast takes the top-right corner back from the panel.
        self.notification_panel.is_open = false;
        if self.state.notifications.head_id().as_deref() == Some(final_id.as_str()) {
            self.spawn_notification_auto_dismiss(final_id.clone(), timeout_ms, cx);
        }
        cx.notify();
        final_id
    }

    /// Dismiss a notification by ID. When the oldest one goes, the next in
    /// the queue starts its own countdown.
    pub fn dismiss_notification(&mut self, id: &str, cx: &mut Context<Self>) {
        let was_head = self.state.notifications.head_id().as_deref() == Some(id);
        if self.state.notifications.dismiss(id) {
            cx.notify();
            if was_head {
                if let Some(next) = self.state.notifications.head() {
                    self.spawn_notification_auto_dismiss(next.id, next.timeout_ms, cx);
                }
            }
        }
    }

    /// Fan the notification pile out while the pointer is over it, and let the
    /// frame loop animate the transition.
    pub fn set_notifications_expanded(&mut self, expanded: bool, cx: &mut Context<Self>) {
        if self.state.notifications.set_expanded(expanded) {
            self.animate_notification_stack(cx);
        }
    }

    /// Advance the fan-out progress in the foreground until it reaches its target.
    fn animate_notification_stack(&mut self, cx: &mut Context<Self>) {
        let notifications = self.state.notifications.clone();
        if !notifications.begin_stack_animation() {
            return;
        }

        const FRAME: Duration = Duration::from_millis(16);
        let entity = cx.weak_entity();
        let mut async_cx = cx.to_async();
        let background = cx.background_executor().clone();

        cx.foreground_executor().spawn(async move {
            loop {
                let finished = entity
                    .update(&mut async_cx, |this, cx| {
                        let finished = this
                            .state
                            .notifications
                            .advance_stack(FRAME.as_secs_f32());
                        cx.notify();
                        finished
                    })
                    .unwrap_or(true);

                if finished {
                    notifications.end_stack_animation();
                    break;
                }
                background.timer(FRAME).await;
            }
        }).detach();
    }

    /// Spawns a background timer to automatically dismiss a notification after its timeout.
    pub fn spawn_notification_auto_dismiss(
        &self,
        id: String,
        timeout_ms: Option<u64>,
        cx: &mut Context<Self>,
    ) {
        let Some(ms) = timeout_ms else { return; };
        if ms == 0 { return; }

        let wait_dur = std::time::Duration::from_millis(ms);
        let entity = cx.weak_entity();
        let mut async_cx = cx.to_async();
        let background = cx.background_executor().clone();

        cx.foreground_executor().spawn(async move {
            background.timer(wait_dur).await;
            let _ = entity.update(&mut async_cx, |this, cx| {
                // A head that was dismissed or pushed back by hand leaves a
                // stale timer behind; it must not touch the next notification.
                if this.state.notifications.head_id().as_deref() != Some(id.as_str()) {
                    return;
                }
                if !this.state.notifications.is_hovered(&id)
                    && !this.state.notifications.is_expanded()
                {
                    this.dismiss_notification(&id, cx);
                } else {
                    // Re-check after 1.5s if the user was hovering when the timer elapsed
                    this.spawn_notification_auto_dismiss(id, Some(1500), cx);
                }
            });
        }).detach();
    }

    /// Renders the floating notification toast overlay container.
    pub fn render_notifications(
        &self,
        theme: &Theme,
        _window: &Window,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let notifs = self.state.notifications.all();
        let heights = self.state.notifications.heights();
        let progress = gpui::ease_in_out(self.state.notifications.stack_progress());
        let count = notifs.len();

        let height_of = |id: &str| -> f32 {
            heights
                .iter()
                .find_map(|(key, height)| (key == id).then_some(*height))
                .unwrap_or(0.0)
        };

        // Cards are laid out oldest first so the newest paints on top. Expanded,
        // each card sits below the total height of every newer card plus one gap
        // per rank; collapsed, every card only peeks out from behind the front.
        let mut newer_heights = vec![0.0f32; count];
        let mut total_height = 0.0f32;
        for index in (0..count).rev() {
            newer_heights[index] = total_height;
            total_height += height_of(&notifs[index].id);
        }
        let expanded_height = total_height + STACK_GAP * count.saturating_sub(1) as f32;

        let mut collapsed_height = 0.0f32;
        for (index, notif) in notifs.iter().enumerate() {
            let rank = count - 1 - index;
            if rank < STACK_VISIBLE_DEPTH {
                collapsed_height =
                    collapsed_height.max(height_of(&notif.id) + STACK_PEEK * rank as f32);
            }
        }
        let stack_height = collapsed_height + (expanded_height - collapsed_height) * progress;

        let border_color = theme.border;
        let bg_color = theme.bg_card;
        let text_primary = theme.text_primary;
        let text_secondary = theme.text_secondary;
        let text_muted = theme.text_muted;
        let bg_hover = theme.bg_hover;

        let measure_ids: Vec<String> = notifs.iter().map(|notif| notif.id.clone()).collect();
        let measure_registry = self.state.notifications.clone();

        gpui::deferred(
            div()
                .on_children_prepainted(move |children, _, cx| {
                    let measured: Vec<(String, f32)> = measure_ids
                        .iter()
                        .cloned()
                        .zip(children.iter().map(|bounds| f32::from(bounds.size.height)))
                        .collect();
                    if measure_registry.set_heights(measured) {
                        cx.refresh_windows();
                    }
                })
                .id("notification-overlay-container")
                .absolute()
                .top(px(40.0))
                .right(px(16.0))
                .w(px(STACK_WIDTH))
                .max_w(px(380.0))
                .h(px(stack_height))
                .children(notifs.into_iter().enumerate().map(move |(index, notif)| {
                    let rank = count - 1 - index;
                    let collapsed_offset = STACK_PEEK * rank as f32;
                    let expanded_offset = newer_heights[index] + STACK_GAP * rank as f32;
                    let offset = collapsed_offset + (expanded_offset - collapsed_offset) * progress;
                    let collapsed_inset = STACK_WIDTH * STACK_SCALE_STEP
                        * rank.min(STACK_VISIBLE_DEPTH - 1) as f32
                        / 2.0;
                    let inset = collapsed_inset * (1.0 - progress);
                    let collapsed_opacity = if rank < STACK_VISIBLE_DEPTH { 1.0 } else { 0.0 };
                    let opacity = collapsed_opacity + (1.0 - collapsed_opacity) * progress;

                    let id = notif.id.clone();
                    let id_hover = id.clone();
                    let id_close = id.clone();
                    let icon_path = notif.notif_type.icon_path();
                    let icon_color = notif.notif_type.icon_color(theme);

                    div()
                        .id(gpui::SharedString::from(format!("toast-{}", id)))
                        .absolute()
                        .top(px(offset))
                        .left(px(inset))
                        .right(px(inset))
                        .opacity(opacity)
                        .when(rank >= STACK_VISIBLE_DEPTH && progress == 0.0, |card| {
                            card.invisible()
                        })
                        .occlude()
                        .bg(bg_color)
                        .border_1()
                        .border_color(border_color)
                        .rounded(px(8.0))
                        .shadow_lg()
                        .p(px(12.0))
                        .flex()
                        .flex_row()
                        .items_start()
                        .gap_3()
                        .cursor(gpui::CursorStyle::Arrow)
                        .on_mouse_down(MouseButton::Left, |_, _, cx| {
                            cx.stop_propagation();
                        })
                        .on_mouse_down(MouseButton::Right, |_, _, cx| {
                            cx.stop_propagation();
                        })
                        .on_mouse_down(MouseButton::Middle, |_, _, cx| {
                            cx.stop_propagation();
                        })
                        .on_mouse_up(MouseButton::Left, |_, _, cx| {
                            cx.stop_propagation();
                        })
                        .on_mouse_up(MouseButton::Right, |_, _, cx| {
                            cx.stop_propagation();
                        })
                        .on_mouse_up(MouseButton::Middle, |_, _, cx| {
                            cx.stop_propagation();
                        })
                        .on_click(|_, _, cx| {
                            cx.stop_propagation();
                        })
                        .on_scroll_wheel(|_, _, cx| {
                            cx.stop_propagation();
                        })
                        .on_hover(cx.listener(move |this, hovered: &bool, _, _| {
                            this.state.notifications.set_hovered(&id_hover, *hovered);
                        }))
                        // Severity Icon
                        .child(icons::icon(icon_path, 18.0, icon_color))
                        // Content column (optional title + message)
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w_0()
                                .gap(px(2.0))
                                .when_some(notif.title, |s, title| {
                                    s.child(
                                        div()
                                            .text_sm()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(text_primary)
                                            .child(title),
                                    )
                                })
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(text_secondary)
                                        .line_height(gpui::relative(1.4))
                                        .child(notif.message),
                                ),
                        )
                        // Close (dismiss) button
                        .child(
                            div()
                                .id(gpui::SharedString::from(format!("toast-close-{}", id)))
                                .occlude()
                                .cursor_pointer()
                                .p(px(2.0))
                                .rounded(px(4.0))
                                .hover(move |h| h.bg(bg_hover))
                                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                    cx.stop_propagation();
                                })
                                .on_mouse_down(MouseButton::Right, |_, _, cx| {
                                    cx.stop_propagation();
                                })
                                .on_mouse_down(MouseButton::Middle, |_, _, cx| {
                                    cx.stop_propagation();
                                })
                                .on_mouse_up(MouseButton::Left, |_, _, cx| {
                                    cx.stop_propagation();
                                })
                                .on_mouse_up(MouseButton::Right, |_, _, cx| {
                                    cx.stop_propagation();
                                })
                                .on_mouse_up(MouseButton::Middle, |_, _, cx| {
                                    cx.stop_propagation();
                                })
                                .on_scroll_wheel(|_, _, cx| {
                                    cx.stop_propagation();
                                })
                                .child(icons::icon(icons::ICON_CLOSE, 14.0, text_muted))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.dismiss_notification(&id_close, cx);
                                })),
                        )
                }))
                .child(
                    canvas(
                        |_, _, _| {},
                        {
                            let registry = self.state.notifications.clone();
                            let entity = cx.entity().downgrade();
                            move |bounds, _, window, _cx| {
                                let exit_registry = registry.clone();
                                let entity_for_move = entity.clone();
                                window.on_mouse_event(move |event: &MouseMoveEvent, _, _, cx| {
                                    let hovered = bounds.contains(&event.position);
                                    if registry.is_expanded() != hovered {
                                        let _ = entity_for_move.update(cx, |this, cx| {
                                            this.set_notifications_expanded(hovered, cx)
                                        });
                                    }
                                });
                                // Leaving the window produces no further moves, so
                                // the pile would stay fanned out and keep its
                                // timers paused.
                                window.on_mouse_event(move |_: &MouseExitEvent, _, _, cx| {
                                    if exit_registry.is_expanded() {
                                        let _ = entity.update(cx, |this, cx| {
                                            this.set_notifications_expanded(false, cx)
                                        });
                                    }
                                });
                            }
                        },
                    )
                    .absolute()
                    .inset_0(),
                )
        )
        .with_priority(1100)
    }
}

#[cfg(test)]
mod tests;
