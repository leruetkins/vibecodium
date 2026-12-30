use super::*;

const SYNC_SPIN_DURATION: Duration = Duration::from_millis(900);

fn spinner_delta(anim_start: &Cell<Option<std::time::Instant>>) -> f32 {
    let now = std::time::Instant::now();
    let start = match anim_start.get() {
        Some(start) => start,
        None => {
            anim_start.set(Some(now));
            now
        }
    };
    (now.saturating_duration_since(start).as_secs_f32() / SYNC_SPIN_DURATION.as_secs_f32()) % 1.0
}

fn rotating_refresh_icon(size: f32, color: gpui::Rgba, delta: f32) -> gpui::Svg {
    icons::icon(icons::ICON_REFRESH, size, color).with_transformation(
        gpui::Transformation::rotate(gpui::radians(delta * std::f32::consts::TAU)),
    )
}

/// Isolated view for the status-bar sync indicator and the shared spinner clock.
///
/// Keeping this as a sibling of `AppView` inside `RootView` ensures that a
/// running sync spinner (or sync progress label update, or reload-button spin)
/// only dirties `SyncIndicatorView` and `RootView`, never `AppView` or its subtrees.
#[derive(Default)]
pub struct SyncIndicatorView {
    status: Option<(&'static str, String, bool)>,
    reloading: bool,
    text_muted: Option<gpui::Rgba>,
    anim_start: Rc<Cell<Option<std::time::Instant>>>,
}

impl SyncIndicatorView {
    pub fn set_status(
        &mut self,
        next: Option<(&'static str, String, bool)>,
        cx: &mut Context<Self>,
    ) {
        if self.status != next {
            self.status = next;
            if !self.is_animating() {
                self.anim_start.set(None);
            }
            cx.notify();
        }
    }

    pub fn set_reloading(&mut self, reloading: bool, cx: &mut Context<Self>) {
        if self.reloading != reloading {
            self.reloading = reloading;
            if !self.is_animating() {
                self.anim_start.set(None);
            }
            cx.notify();
        }
    }

    pub fn set_text_muted(&mut self, color: gpui::Rgba, cx: &mut Context<Self>) {
        if self.text_muted != Some(color) {
            self.text_muted = Some(color);
            cx.notify();
        }
    }

    pub fn is_spinning(&self) -> bool {
        matches!(self.status, Some((_, _, true)))
    }

    pub fn is_animating(&self) -> bool {
        self.is_spinning() || self.reloading
    }

    pub fn current_delta(&self) -> Option<f32> {
        self.is_animating()
            .then(|| spinner_delta(&self.anim_start))
    }
}

impl Render for SyncIndicatorView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::perf::RedrawCounters::record(&crate::perf::REDRAW.sync_indicator);
        let is_animating = self.is_animating();
        let delta = if is_animating {
            window.request_looping_animation_frame();
            Some(spinner_delta(&self.anim_start))
        } else {
            self.anim_start.set(None);
            None
        };

        let Some((icon, label, spinning)) = self.status.as_ref() else {
            return div().id("status-sync-empty").into_any_element();
        };
        let text_muted = self
            .text_muted
            .or_else(|| cx.try_global::<crate::theme::ActiveTheme>().map(|t| t.0.text_muted))
            .unwrap_or_else(|| gpui::rgba(0x888888ff));
        // Only a running pass spins. Static states (offline, failed, unsynced,
        // login, deletions) keep a still icon so no animation frames are scheduled.
        let icon_el = if *spinning {
            rotating_refresh_icon(12.0, text_muted, delta.unwrap_or(0.0)).into_any_element()
        } else {
            icons::icon(icon, 12.0, text_muted).into_any_element()
        };

        div()
            .id("status-sync")
            .flex()
            .items_center()
            .gap_1p5()
            .text_color(text_muted)
            .child(
                div()
                    .w(px(14.0))
                    .h(px(14.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon_el),
            )
            .child(div().max_w(px(320.0)).truncate().child(label.clone()))
            .into_any_element()
    }
}

/// Thin window root that separates the cached `AppView` workspace from the
/// status bar and `SyncIndicatorView` (plus the lockstep sidebar reload icon overlay).
///
/// When `SyncIndicatorView` advances its spinner animation, GPUI marks
/// `SyncIndicatorView` and `RootView` dirty while leaving `AppView` clean so
/// `AnyView::cached` reuses its layout, prepaint, and paint ranges verbatim.
pub struct RootView {
    pub app: Entity<AppView>,
    pub sync_indicator: Entity<SyncIndicatorView>,
    _app_observer: Subscription,
}

impl RootView {
    pub fn new(app: Entity<AppView>, cx: &mut Context<Self>) -> Self {
        let (initial_sync, initial_muted) = {
            let view = app.read(cx);
            (view.sync_status_bar(), view.theme.text_muted)
        };
        let sync_indicator = cx.new(|_| SyncIndicatorView {
            status: initial_sync,
            reloading: false,
            text_muted: Some(initial_muted),
            anim_start: Rc::new(Cell::new(None)),
        });
        let weak_indicator = sync_indicator.downgrade();
        app.update(cx, |this, _| {
            this.sync_indicator = Some(weak_indicator);
        });
        // Keep the status bar fresh whenever `AppView` updates without ever
        // notifying `AppView` back from `SyncIndicatorView`.
        let weak_ind_obs = sync_indicator.downgrade();
        let app_observer = cx.observe(&app, move |_this, app, cx| {
            let muted = app.read(cx).theme.text_muted;
            if let Some(ind) = weak_ind_obs.upgrade() {
                ind.update(cx, |ind, cx| ind.set_text_muted(muted, cx));
            }
            cx.notify();
        });
        Self {
            app,
            sync_indicator,
            _app_observer: app_observer,
        }
    }

    fn render_status_bar(&self, window: &Window, cx: &Context<Self>) -> impl IntoElement {
        crate::perf::RedrawCounters::record(&crate::perf::REDRAW.status_bar);
        let line_px = crate::snap::frame_border_px(window.scale_factor());
        let app_entity = self.app.clone();
        let app = self.app.read(cx);
        let theme = app.theme.clone();
        let active_frame = app.active_leaf_frame_metrics(window);
        let dictation = app.dictation_status_text();
        let left_text = dictation
            .as_ref()
            .cloned()
            .unwrap_or_else(|| app.state.status_text.clone());
        let left_color = if dictation.is_some() {
            theme.accent
        } else {
            theme.text_muted
        };
        let index_chip = app.state.workspace_path.is_some().then(|| {
            match app.state.search_worker.build_progress() {
                Some(pct) => format!("{} {}", app.t("search.indexing"), pct),
                None => app.t("search.index_ready").to_string(),
            }
        });
        let stats_label = app.state.active_document().map(|doc| {
            use crate::state::TextStats;
            match doc.text_stats() {
                TextStats::Exact { words, chars } => format!("{}w • {}c", words, chars),
                TextStats::Large { bytes } => {
                    format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
                }
            }
        });
        let line_col_label = app.state.active_view_and_doc().map(|(view, doc)| {
            let (line, col) = view.line_col(doc);
            format!("Ln {}, Col {}", line + 1, col + 1)
        });
        let plugin_items = app.state.status_bar.all();
        let sidebar_collapsed = app.sidebar_collapsed;
        let ribbon_visible = app.state.session.ribbon_visible;
        let right_sidebar_collapsed = app.right_sidebar_collapsed;
        let note_width_slider = app.render_note_width_slider_for(app_entity.clone(), &theme);

        div()
            .id("app-status-bar")
            .relative()
            .flex()
            .flex_shrink_0()
            .flex_row()
            .items_center()
            .justify_between()
            .h(px(28.0))
            .w_full()
            .min_w_0()
            .overflow_hidden()
            .pt(px(line_px))
            .px_4()
            .bg(theme.bg_sidebar)
            .child(
                div()
                    .id("status-bar-top-border")
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .h(px(line_px))
                    .bg(theme.border),
            )
            .when_some(active_frame.filter(|m| m.touches_bottom), |d, m| {
                let has_left_edge = !m.touches_left || !sidebar_collapsed || ribbon_visible;
                let seg_left = if has_left_edge {
                    (m.left_w + m.x0 - m.div_len).max(0.0)
                } else {
                    0.0
                };
                let seg_right = if !m.touches_right || !right_sidebar_collapsed {
                    (m.left_w + m.x1 + m.div_len).min(m.win_w)
                } else {
                    m.win_w
                };
                d.child(
                    div()
                        .id("status-bar-active-border")
                        .absolute()
                        .top_0()
                        .left(px(seg_left))
                        .w(px((seg_right - seg_left).max(0.0)))
                        .h(px(line_px))
                        .bg(theme.accent),
                )
            })
            .text_xs()
            .text_color(theme.text_muted)
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_color(left_color)
                    .child(left_text),
            )
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .gap_4()
                    .items_center()
                    // Isolated sync status entity: spinning frames redraw only
                    // this view and the thin status bar shell.
                    .child(self.sync_indicator.clone())
                    .when_some(index_chip, |s, chip_label| {
                        let app_for_click = app_entity.clone();
                        s.child(
                            div()
                                .id("status-index")
                                .cursor_pointer()
                                .hover(|h| h.text_color(theme.text_secondary))
                                .child(chip_label)
                                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                    cx.stop_propagation();
                                })
                                .on_click(move |_, _, cx| {
                                    app_for_click.update(cx, |this, cx| {
                                        if let Some(path) =
                                            this.state.search_worker.index_file_path()
                                        {
                                            let shown = path.display().to_string();
                                            cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                                                shown.clone(),
                                            ));
                                            let msg = this.t_fmt("search.index_copied", &[&shown]);
                                            this.push_notification(
                                                crate::views::notification::NotificationType::Info,
                                                None,
                                                msg,
                                                Some(3000),
                                                cx,
                                            );
                                            cx.notify();
                                        }
                                    });
                                }),
                        )
                    })
                    .when_some(stats_label, |s, label| {
                        s.child(div().id("status-text-stats").child(label))
                    })
                    .when_some(line_col_label, |s, label| s.child(label))
                    .children(plugin_items.into_iter().map(|item| {
                        div()
                            .id(gpui::SharedString::from(item.id.clone()))
                            .child(item.text)
                    }))
                    .child(note_width_slider)
                    .when(cfg!(debug_assertions), |s| {
                        s.child(format!("{} FPS", crate::perf::live_fps()))
                    }),
            )
    }
}

impl Render for RootView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::perf::RedrawCounters::record(&crate::perf::REDRAW.root_view);
        crate::perf::REDRAW.maybe_log_tick();
        let is_maximized = window.is_maximized();
        let line_px = crate::snap::frame_border_px(window.scale_factor());
        let (theme, show_window_border, reload_bounds) = {
            let app = self.app.read(cx);
            (
                app.theme.clone(),
                !is_maximized && app.config.ui.window_border,
                app.reload_btn_bounds.get(),
            )
        };
        let reload_delta = self.sync_indicator.read(cx).current_delta();

        let mut cached_style = gpui::StyleRefinement::default();
        cached_style.flex_grow = Some(1.0);
        cached_style.flex_shrink = Some(1.0);
        cached_style.flex_basis = Some(gpui::relative(0.0).into());
        cached_style.size.width = Some(gpui::relative(1.0).into());
        cached_style.min_size.width = Some(px(0.0).into());
        cached_style.min_size.height = Some(px(0.0).into());
        let app_child = gpui::AnyView::from(self.app.clone()).cached(cached_style);

        let app_for_move = self.app.clone();
        let app_for_up = self.app.clone();

        div()
            .id("window-root")
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .overflow_hidden()
            .bg(theme.bg_app)
            .font_family(crate::fonts::ui_font_family())
            .text_color(theme.text_primary)
            .on_mouse_move(move |event: &MouseMoveEvent, window, cx| {
                if app_for_move.read(cx).is_dragging_note_width_slider {
                    let x: f32 = event.position.x.into();
                    app_for_move.update(cx, |this, cx| {
                        let track_x = this.note_width_slider_origin_x.get();
                        let rel_x = x - track_x;
                        const TRACK_W: f32 = 120.0;
                        let new_pct = ((rel_x / TRACK_W) * 100.0).round().clamp(0.0, 100.0) as u32;
                        this.set_editor_width_pct(new_pct, window, cx);
                    });
                }
            })
            .on_mouse_up(MouseButton::Left, move |_, _, cx| {
                if app_for_up.read(cx).is_dragging_note_width_slider {
                    app_for_up.update(cx, |this, cx| {
                        this.is_dragging_note_width_slider = false;
                        this.save_settings(cx);
                    });
                }
            })
            .child(app_child)
            .child(self.render_status_bar(window, cx))
            // Lockstep overlay for the sidebar reload button icon: has no hitbox,
            // so hover and clicks pass straight through to `btn-reload-vault` while
            // `AppView` stays cached.
            .when_some(reload_delta.zip(reload_bounds), |d, (delta, bounds)| {
                d.child(
                    div()
                        .absolute()
                        .left(bounds.origin.x)
                        .top(bounds.origin.y)
                        .w(bounds.size.width)
                        .h(bounds.size.height)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(rotating_refresh_icon(13.0, theme.text_muted, delta)),
                )
            })
            .when(show_window_border, |d| {
                d.child(crate::window_ops::window_border_overlay(
                    theme.border,
                    line_px,
                ))
            })
    }
}
