use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;
use std::time::{Duration, Instant};
use gpui::{
    canvas, div, point, prelude::*, px, uniform_list, AnyElement, Bounds, ClipboardItem, Context,
    DispatchPhase, EventEmitter, FocusHandle, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, Pixels, Point, ScrollHandle, ScrollWheelEvent, SharedString, Task,
    UniformListScrollHandle, Window,
};
use crate::blink_manager::BlinkManager;
use crate::icons;
use crate::snap::{snap_x, snapped_span};
use crate::theme::{Theme, MENU_ITEM_FONT_SIZE};
use crate::views::scrollbar::{
    overlay_scrollbar, ScrollbarDrag, ScrollbarGeometry, ScrollbarStyle,
};
use super::model::*;

const POPUP_SCROLLBAR_STYLE: ScrollbarStyle = ScrollbarStyle {
    track_w: 12.0,
    thumb_w: 5.0,
    thumb_w_active: 7.0,
    thumb_inset: 2.0,
    min_thumb_h: 24.0,
    track_right_offset: 0.0,
};

/// Emitted when [`TabListPopup`]'s delayed row hover tooltip appears or hides.
#[derive(Clone, Copy, Debug)]
pub struct TabListTooltipEvent;

/// Dropdown list of open tabs with cursor driven scrolling.
pub struct TabListPopup {
    theme: Theme,
    tabs: Vec<TabEntry>,
    active_ix: Option<usize>,
    /// Action header above the list; `None` hides it (e.g. locale picker).
    header: Option<TabListHeader>,
    /// Extra cap on the list viewport height; `None` lets it fill free space.
    max_list_h: Option<Pixels>,
    /// Light exponential smoothing (time constant, ms) instead of direct
    /// follow; `None` stands exactly where the cursor put it. Only small
    /// popups (e.g. locales) opt in — the tabs list stays instant.
    smooth_tau_ms: Option<f32>,
    /// Timestamp of the previous animation frame (for `dt`); only used when
    /// `smooth_tau_ms` is set.
    last_frame: Option<Instant>,
    scroll: UniformListScrollHandle,
    /// List viewport in window coordinates; filled in prepaint through a canvas.
    bounds: Rc<Cell<Bounds<Pixels>>>,
    /// Wanted offset (<= 0). `None` until the mouse has moved or the keyboard acted.
    target_y: Option<Pixels>,
    /// Last observed cursor position; the very first event only primes it.
    last_mouse_y: Option<Pixels>,
    focus_handle: FocusHandle,
    custom_width: Option<Pixels>,
    width_full: bool,
    show_icons: bool,
    subtitle_below: bool,
    palette_modal: bool,
    embedded: bool,
    highlight_matches: bool,
    hover_tooltip_delay: Option<Duration>,
    hover_tooltip_seq: u64,
    hover_tooltip_hovered_ix: Option<usize>,
    hover_tooltip_cursor_pos: Point<Pixels>,
    hover_tooltip_visible: Option<(usize, String, f32, f32)>,
    hover_tooltip_task: Option<Task<()>>,
    footer_hints: Option<(SharedString, SharedString, SharedString)>,
    custom_row_height: Option<f32>,
    search_enabled: bool,
    external_filter: bool,
    search_placeholder: SharedString,
    search_query: String,
    no_matches_label: SharedString,
    /// When set, the typed search text is offered as an extra row under this
    /// label and selected like any other entry (id `tabs.len()`).
    custom_entry_label: Option<SharedString>,
    filtered_indices: Vec<usize>,
    cursor_filtered_ix: Option<usize>,
    search_cursor_pos: usize,
    search_selection_anchor: Option<usize>,
    search_is_mouse_selecting: bool,
    search_is_focused: bool,
    search_box_origin_x: Rc<Cell<f32>>,
    blink: BlinkManager,
    scrollbar_drag: ScrollbarDrag,
}

/// Returns the normalized word range `(start, end)` around character index `pos`.
pub(crate) fn search_word_range_at(text: &str, pos: usize) -> (usize, usize) {
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return (0, 0);
    }
    let pos = pos.min(chars.len().saturating_sub(1));
    let is_word_char = |c: char| c.is_alphanumeric() || c == '_';
    let target_is_word = is_word_char(chars[pos]);
    let mut start = pos;
    while start > 0 && is_word_char(chars[start - 1]) == target_is_word && !chars[start - 1].is_whitespace() {
        start -= 1;
    }
    let mut end = pos + 1;
    while end < chars.len() && is_word_char(chars[end]) == target_is_word && !chars[end].is_whitespace() {
        end += 1;
    }
    (start, end)
}

pub(super) fn match_rank(tab: &TabEntry, q: &str, ix: usize) -> Option<(u8, u8, usize)> {
    let title_lower = tab.title.to_lowercase();
    let folder_rank = if tab.icon == icons::ICON_FOLDER { 1u8 } else { 0u8 };
    let root_rank = if tab.subtitle.is_none() { 0u8 } else { 1u8 };

    if title_lower == q {
        return Some((folder_rank, root_rank, ix));
    }
    if title_lower.starts_with(q) {
        return Some((2 + folder_rank, root_rank, ix));
    }
    if title_lower.contains(q) {
        return Some((4 + folder_rank, root_rank, ix));
    }
    let sub_match = tab
        .subtitle
        .as_ref()
        .is_some_and(|s| s.to_lowercase().contains(q));
    if sub_match {
        return Some((6 + folder_rank, root_rank, ix));
    }
    None
}

impl TabListPopup {
    /// Builds the popup. The caller has to focus [`TabListPopup::focus_handle`]
    /// after the entity is created, otherwise the keyboard will not work.
    pub fn new(
        tabs: Vec<TabEntry>,
        active_ix: Option<usize>,
        theme: Theme,
        header: Option<TabListHeader>,
        max_list_h: Option<Pixels>,
        smooth_tau_ms: Option<f32>,
        cx: &mut Context<Self>,
    ) -> Self {
        let scroll = UniformListScrollHandle::new();
        let filtered_indices: Vec<usize> = (0..tabs.len()).collect();
        let active_ix = match active_ix {
            Some(ix) if !tabs.is_empty() && ix < tabs.len() => Some(ix),
            _ => None,
        };
        // Show the active tab right away; the first mouse move must not make the list jump.
        // scroll.scroll_to_item(active_ix, ScrollStrategy::Center);
        Self {
            theme,
            tabs,
            active_ix,
            header,
            max_list_h,
            smooth_tau_ms,
            scroll,
            bounds: Rc::new(Cell::new(Bounds::default())),
            target_y: None,
            last_mouse_y: None,
            last_frame: None,
            focus_handle: cx.focus_handle(),
            custom_width: None,
            width_full: false,
            show_icons: true,
            subtitle_below: false,
            palette_modal: false,
            embedded: false,
            highlight_matches: false,
            hover_tooltip_delay: None,
            hover_tooltip_seq: 0,
            hover_tooltip_hovered_ix: None,
            hover_tooltip_cursor_pos: point(px(0.0), px(0.0)),
            hover_tooltip_visible: None,
            hover_tooltip_task: None,
            footer_hints: None,
            custom_row_height: None,
            search_enabled: false,
            external_filter: false,
            search_placeholder: SharedString::from("Поиск..."),
            search_query: String::new(),
            no_matches_label: SharedString::from("Ничего не найдено"),
            custom_entry_label: None,
            filtered_indices,
            cursor_filtered_ix: None,
            search_cursor_pos: 0,
            search_selection_anchor: None,
            search_is_mouse_selecting: false,
            search_is_focused: false,
            search_box_origin_x: Rc::new(Cell::new(0.0)),
            blink: BlinkManager::new(),
            scrollbar_drag: ScrollbarDrag::default(),
        }
    }

    /// Resets the cursor blink cycle, showing the cursor and pausing blink.
    pub fn reset_cursor_blink(&mut self, cx: &mut Context<Self>) {
        self.blink.pause_and_show_view(|this| &mut this.blink, cx);
    }

    /// Enables cursor blinking when focused.
    pub fn enable_cursor_blink(&mut self, cx: &mut Context<Self>) {
        self.blink.enable_view(|this| &mut this.blink, cx);
    }

    /// Disables cursor blinking when losing focus.
    pub fn disable_cursor_blink(&mut self, cx: &mut Context<Self>) {
        self.blink.disable_view(cx);
    }

    /// Helper for cursor visibility according to BlinkManager state.
    #[inline]
    pub fn cursor_visible(&self) -> bool {
        self.blink.visible()
    }

    /// Returns the normalized `(start, end)` character range of the current selection, if any.
    pub fn search_selection_range(&self) -> Option<(usize, usize)> {
        if let Some(anchor) = self.search_selection_anchor {
            let pos = self.search_cursor_pos;
            if anchor != pos {
                return Some((anchor.min(pos), anchor.max(pos)));
            }
        }
        None
    }

    /// Handles mouse drag text selection across the search input.
    fn handle_search_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if !self.search_is_mouse_selecting {
            return;
        }
        let x: f32 = event.position.x.into();
        let box_x = self.search_box_origin_x.get();
        let rel_x = (x - box_x).max(0.0);
        let new_pos = if self.search_query.is_empty() {
            0
        } else {
            let run = gpui::TextRun {
                len: self.search_query.len(),
                font: gpui::font(crate::fonts::ui_font_family()),
                color: Default::default(),
                underline: Default::default(),
                strikethrough: None,
                background_color: None,
            };
            let shaped = window.text_system().shape_line(
                SharedString::from(self.search_query.clone()),
                px(self.search_font_size()),
                &[run],
                None,
            );
            let byte_idx = shaped.closest_index_for_x(px(rel_x));
            self.search_query[..byte_idx.min(self.search_query.len())].chars().count()
        };
        if self.search_cursor_pos != new_pos {
            self.search_cursor_pos = new_pos;
            self.reset_cursor_blink(cx);
            cx.notify();
        }
    }

    /// Finishes mouse drag selection and collapses zero-width selection.
    fn handle_search_mouse_up(&mut self, cx: &mut Context<Self>) {
        if self.search_is_mouse_selecting {
            self.search_is_mouse_selecting = false;
            if self.search_selection_anchor == Some(self.search_cursor_pos) {
                self.search_selection_anchor = None;
            }
            cx.notify();
        }
    }

    /// Overrides the default width for this popup.
    pub fn with_width(mut self, width: Pixels) -> Self {
        self.custom_width = Some(width);
        self
    }

    /// Makes the popup expand to full parent width (`.w_full()`).
    pub fn with_full_width(mut self) -> Self {
        self.width_full = true;
        self
    }

    /// Enables a search filter bar at the top of the popup.
    pub fn with_search(mut self, placeholder: impl Into<SharedString>) -> Self {
        self.search_enabled = true;
        let ph: SharedString = placeholder.into();
        self.no_matches_label = if ph.starts_with("Поиск") {
            SharedString::from("Ничего не найдено")
        } else {
            SharedString::from("No matches found")
        };
        self.search_placeholder = ph;
        self
    }

    /// Offers the typed search text as a selectable row. The row is appended
    /// to the filtered list and emits `Activate(tabs.len())`; the parent reads
    /// the text back through [`Self::search_query`].
    pub fn with_custom_entry(mut self, label: impl Into<SharedString>) -> Self {
        self.custom_entry_label = Some(label.into());
        self
    }

    /// Overrides the "no matches" empty state text.
    pub fn with_no_matches_label(mut self, label: impl Into<SharedString>) -> Self {
        self.no_matches_label = label.into();
        self
    }

    /// Replaces the entry list and optionally resets the search query.
    pub fn set_entries(
        &mut self,
        tabs: Vec<TabEntry>,
        active_ix: Option<usize>,
        clear_search: bool,
        cx: &mut Context<Self>,
    ) {
        self.active_ix = match active_ix {
            Some(ix) if !tabs.is_empty() && ix < tabs.len() => Some(ix),
            _ => None,
        };
        self.tabs = tabs;
        if clear_search {
            self.search_query.clear();
            self.search_cursor_pos = 0;
            self.search_selection_anchor = None;
        }
        self.update_filter();
        cx.notify();
    }

    /// Enables list filtering and custom-entry suggestions without rendering an
    /// internal search bar (used when a parent input drives the query).
    pub fn with_external_filter(mut self) -> Self {
        self.external_filter = true;
        self
    }

    /// Updates the filter text from an external input and refreshes matches.
    pub fn set_filter_query(&mut self, query: &str, cx: &mut Context<Self>) {
        self.search_query = query.to_string();
        self.update_filter();
        cx.notify();
    }

    /// Steps keyboard selection up or down when driven by an external input.
    pub fn step_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        self.move_selection(delta, cx);
    }

    /// Returns the activation ID currently highlighted in the filtered list.
    pub fn selected_activation_id(&self) -> Option<usize> {
        let ix = self
            .cursor_filtered_ix
            .and_then(|c_ix| self.filtered_indices.get(c_ix))
            .copied()?;
        if ix >= self.tabs.len() && self.custom_entry_label.is_some() {
            Some(ix)
        } else {
            self.tabs.get(ix).map(|tab| tab.id)
        }
    }

    #[inline]
    fn uses_filtered_list(&self) -> bool {
        self.search_enabled || self.external_filter
    }

    /// Current text of the search bar.
    pub fn search_query(&self) -> &str {
        &self.search_query
    }

    /// Updates filtered tab indices based on current search query, ranking
    /// exact file matches above folders and subtitle-only matches.
    fn update_filter(&mut self) {
        let query = self.search_query.trim();
        if !self.uses_filtered_list() || query.is_empty() {
            self.filtered_indices = (0..self.tabs.len()).collect();
        } else {
            let q = query.to_lowercase();
            let mut scored: Vec<((u8, u8, usize), usize)> = self
                .tabs
                .iter()
                .enumerate()
                .filter_map(|(ix, tab)| match_rank(tab, &q, ix).map(|rank| (rank, ix)))
                .collect();
            scored.sort_unstable_by_key(|(rank, _)| *rank);
            self.filtered_indices = scored.into_iter().map(|(_, ix)| ix).collect();
        }
        if self.custom_entry_label.is_some() {
            let q = query.to_lowercase();
            let exact_match = self.tabs.iter().any(|tab| {
                tab.title.to_lowercase() == q
                    || tab
                        .subtitle
                        .as_ref()
                        .is_some_and(|subtitle| subtitle.to_lowercase() == q)
            });
            if !query.is_empty() && !exact_match {
                self.filtered_indices.push(self.tabs.len());
            }
        }
        self.cursor_filtered_ix = if self.filtered_indices.is_empty() {
            None
        } else {
            Some(0)
        };
        let total_chars = self.search_query.chars().count();
        if self.search_cursor_pos > total_chars {
            self.search_cursor_pos = total_chars;
        }
        if let Some(anchor) = self.search_selection_anchor {
            if anchor > total_chars {
                self.search_selection_anchor = Some(total_chars);
            }
            if self.search_selection_anchor == Some(self.search_cursor_pos) {
                self.search_selection_anchor = None;
            }
        }
        let base = self.base_handle();
        base.set_offset(point(px(0.0), px(0.0)));
        self.target_y = None;
    }

    /// Hides leading icons/dots on list rows.
    pub fn without_icons(mut self) -> Self {
        self.show_icons = false;
        self
    }

    /// Displays the subtitle underneath the title in a two-line layout.
    pub fn with_subtitle_below(mut self) -> Self {
        self.subtitle_below = true;
        if self.custom_row_height.is_none() {
            self.custom_row_height = Some(42.0);
        }
        self
    }

    /// Sets a custom row height (defaults to [`ROW_HEIGHT`]).
    pub fn with_row_height(mut self, height: f32) -> Self {
        self.custom_row_height = Some(height);
        self
    }

    /// Styles the popup like the centered Command Palette (`Ctrl+P`) with 14px
    /// search/item typography, taller search bar, card background, and larger rounding.
    pub fn as_palette_modal(mut self) -> Self {
        self.palette_modal = true;
        if self.custom_row_height.is_none() {
            self.custom_row_height = Some(38.0);
        }
        self
    }

    /// Configures the popup for embedding inside an existing modal dialog:
    /// omits the outer drop shadow and lets the parent modal handle outside-clicks.
    pub fn as_embedded(mut self) -> Self {
        self.embedded = true;
        self
    }

    /// Highlights matched search query terms inside row titles.
    pub fn with_highlight_matches(mut self) -> Self {
        self.highlight_matches = true;
        self
    }

    /// Shows a delayed tooltip with the full row title when the cursor lingers over a row.
    pub fn with_hover_tooltip_delay(mut self, delay: Duration) -> Self {
        self.hover_tooltip_delay = Some(delay);
        self
    }

    /// Returns the currently visible delayed hover tooltip `(text, window_x, window_y)`.
    pub fn hover_tooltip(&self) -> Option<(&str, f32, f32)> {
        self.hover_tooltip_visible
            .as_ref()
            .map(|(_, text, x, y)| (text.as_str(), *x, *y))
    }

    fn clear_hover_tooltip(&mut self, cx: &mut Context<Self>) {
        self.hover_tooltip_seq = self.hover_tooltip_seq.wrapping_add(1);
        self.hover_tooltip_hovered_ix = None;
        self.hover_tooltip_task = None;
        if self.hover_tooltip_visible.take().is_some() {
            cx.emit(TabListTooltipEvent);
            cx.notify();
        }
    }

    fn schedule_hover_tooltip(
        &mut self,
        tab_ix: Option<usize>,
        pos: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let Some(delay) = self.hover_tooltip_delay else {
            return;
        };
        let Some(tab_ix) = tab_ix.filter(|&ix| ix < self.tabs.len()) else {
            self.clear_hover_tooltip(cx);
            return;
        };
        if self.hover_tooltip_hovered_ix == Some(tab_ix)
            && (pos.x - self.hover_tooltip_cursor_pos.x).abs() <= px(3.0)
            && (pos.y - self.hover_tooltip_cursor_pos.y).abs() <= px(3.0)
        {
            return;
        }
        self.clear_hover_tooltip(cx);
        self.hover_tooltip_seq = self.hover_tooltip_seq.wrapping_add(1);
        let seq = self.hover_tooltip_seq;
        self.hover_tooltip_hovered_ix = Some(tab_ix);
        self.hover_tooltip_cursor_pos = pos;
        self.hover_tooltip_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let _ = this.update(cx, |this, cx| {
                if this.hover_tooltip_seq == seq && this.hover_tooltip_hovered_ix == Some(tab_ix) {
                    if let Some(tab) = this.tabs.get(tab_ix) {
                        this.hover_tooltip_visible = Some((
                            tab_ix,
                            tab.title.to_string(),
                            f32::from(pos.x),
                            f32::from(pos.y),
                        ));
                        cx.emit(TabListTooltipEvent);
                        cx.notify();
                    }
                }
            });
        }));
    }

    /// Shows Obsidian-style keyboard hint footer (`↑↓ nav`, `↵ use`, `esc cancel`).
    pub fn with_footer_hints(
        mut self,
        navigate: impl Into<SharedString>,
        use_item: impl Into<SharedString>,
        cancel: impl Into<SharedString>,
    ) -> Self {
        self.footer_hints = Some((navigate.into(), use_item.into(), cancel.into()));
        self
    }

    #[inline]
    fn search_font_size(&self) -> f32 {
        if self.palette_modal { 14.0 } else { 12.0 }
    }

    /// Current height of each row in the list.
    pub fn row_h(&self) -> f32 {
        self.custom_row_height.unwrap_or(ROW_HEIGHT)
    }

    /// Focus handle the parent should focus when the popup opens.
    pub fn focus_handle(&self) -> FocusHandle {
        self.focus_handle.clone()
    }

    /// Index of the currently highlighted tab, if any.
    pub fn active_ix(&self) -> Option<usize> {
        self.active_ix
    }

    /// The base scroll handle of the list: the single source of truth for the offset.
    fn base_handle(&self) -> ScrollHandle {
        self.scroll.0.borrow().base_handle.clone()
    }

    fn scrollbar_geometry(&self, list_h: Pixels) -> Option<ScrollbarGeometry> {
        let track_h = f32::from(list_h);
        let row_h = self.row_h();
        let content_h = self.filtered_indices.len() as f32 * row_h;
        let max_offset = (content_h - track_h).max(0.0);
        let base = self.base_handle();
        ScrollbarGeometry::new(
            f32::from(self.bounds.get().origin.y),
            track_h,
            max_offset,
            -f32::from(base.offset().y),
            &POPUP_SCROLLBAR_STYLE,
        )
    }

    /// Maps the absolute cursor position to a target offset (or follows thumb drag).
    ///
    /// The repaint at the end is unconditional, and that is not an optimisation detail:
    /// the hover highlight is computed from the cursor position while a frame is built
    /// (see `hover_tab_ix`), and the window is only redrawn when a listener asks for
    /// it. A cursor that lands on a row in a single jump produces exactly one event,
    /// so gating `notify` behind "the offset changed" would leave that row unlit.
    /// Everything above only decides the offset.
    fn on_mouse_move(&mut self, pos: gpui::Point<Pixels>, cx: &mut Context<Self>) {
        if self.scrollbar_drag.active {
            self.clear_hover_tooltip(cx);
            let bounds = self.bounds.get();
            if let Some(geom) = self.scrollbar_geometry(bounds.size.height) {
                self.target_y = None;
                geom.apply_drag(&self.base_handle(), &self.scrollbar_drag, f32::from(pos.y));
                cx.notify();
            }
            return;
        }
        if self.uses_filtered_list() && self.cursor_filtered_ix.is_some() {
            self.cursor_filtered_ix = None;
        }
        let bounds = self.bounds.get();
        let in_scrollbar_lane = bounds.size.height > px(0.0)
            && self.scrollbar_geometry(bounds.size.height).is_some()
            && f32::from(pos.x)
                >= f32::from(bounds.origin.x + bounds.size.width) - POPUP_SCROLLBAR_STYLE.track_w;
        let inside_list_rows = !in_scrollbar_lane
            && bounds.size.height > px(0.0)
            && pos.y >= bounds.origin.y
            && pos.y <= bounds.origin.y + bounds.size.height;

        if inside_list_rows {
            let y = pos.y;
            match self.last_mouse_y {
                // The first event only primes the reference point: the cursor still sits over the
                // chevron that opened the panel, so acting on it would make the list jump.
                None => self.last_mouse_y = Some(y),
                // The distance is measured from the last *accepted* position, so a slow move
                // accumulates instead of being dropped event by event.
                Some(anchor) if (y - anchor).abs() >= px(MIN_MOVE) => {
                    self.last_mouse_y = Some(y);

                    let base = self.base_handle();
                    let max_scroll = base.max_offset().height;
                    if max_scroll >= px(MIN_SCROLL_RANGE) {
                        self.target_y = Some(cursor_target_offset(
                            y,
                            bounds.origin.y,
                            bounds.size.height,
                            max_scroll,
                        ));
                    }
                }
                Some(_) => {}
            }
            let hovered_tab_ix = hover_row_at(
                f32::from(pos.y),
                f32::from(bounds.origin.y),
                f32::from(bounds.size.height),
                f32::from(self.base_handle().offset().y),
                self.row_h(),
                self.filtered_indices.len(),
            )
            .and_then(|fp| self.filtered_indices.get(fp).copied());
            self.schedule_hover_tooltip(hovered_tab_ix, pos, cx);
        } else {
            self.last_mouse_y = None;
            self.clear_hover_tooltip(cx);
        }

        // Unconditional repaint: the hover highlight needs it (see the note on this function).
        cx.notify();
    }

    /// Moves the highlight and keeps it visible.
    fn move_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        self.clear_hover_tooltip(cx);
        let count = self.filtered_indices.len();
        if count == 0 {
            return;
        }
        let cur = if self.uses_filtered_list() {
            self.cursor_filtered_ix
        } else {
            self.active_ix
        };
        let next = match cur {
            Some(ix) => (ix as isize + delta).rem_euclid(count as isize) as usize,
            None => {
                if delta >= 0 {
                    0
                } else {
                    count - 1
                }
            }
        };
        if self.uses_filtered_list() {
            self.cursor_filtered_ix = Some(next);
        } else {
            self.active_ix = Some(next);
        }
        // The keyboard wins over the mouse: drop its target before recomputing.
        self.target_y = None;
        self.scroll_selection_into_view();
        cx.notify();
    }

    /// Picks the offset that shows the highlighted row with the least movement.
    /// Applied directly on the next frame (see [`animate`]).
    fn scroll_selection_into_view(&mut self) {
        let target_pos = if self.uses_filtered_list() {
            self.cursor_filtered_ix
        } else {
            self.active_ix
        };
        let Some(pos) = target_pos else {
            return;
        };
        let base = self.base_handle();
        let max_scroll = base.max_offset().height;
        let viewport = base.bounds().size.height;
        // `max_offset()` is 0 until the first layout: never clamp against it there.
        if max_scroll < px(MIN_SCROLL_RANGE) || viewport <= px(0.0) {
            return;
        }

        let offset = base.offset().y;
        let row_h = self.row_h();
        self.target_y = Some(nearest_offset(
            px(row_h) * pos as f32,
            px(row_h),
            -offset,
            viewport,
            offset,
            max_scroll,
        ));
    }

    /// Applies the pending target offset. Without smoothing the list stands
    /// exactly where the cursor (or keyboard) put it and stops dead the
    /// moment input stops; with `smooth_tau_ms` set it chases the target with
    /// a light exponential glide instead. Returns `false` when there is no
    /// animation running and no further frame is needed.
    ///
    /// `scale` is the window scale factor: the shown offset is kept on whole
    /// device pixels (see [`snap_to_device_pixel`]).
    fn animate(&mut self, scale: f32) -> bool {
        let Some(target) = self.target_y.take() else {
            self.last_frame = None;
            return false;
        };

        if self.smooth_tau_ms.is_none() {
            let base = self.base_handle();
            let max = f32::from(base.max_offset().height);
            let clamped = f32::from(target).clamp(-max, 0.0);
            let mut offset = base.offset();
            offset.y = snap_to_device_pixel(px(clamped), scale);
            base.set_offset(offset);
            return false;
        }
        let tau_ms = self.smooth_tau_ms.unwrap_or(50.0);

        // `dt` comes from the real frame time, so the glide does not depend
        // on the refresh rate. The first frame after a pause counts as 1/60 s.
        let now = Instant::now();
        let dt = self.last_frame.map_or(1.0 / 60.0, |previous| {
            now.duration_since(previous).as_secs_f32().min(MAX_FRAME_DT)
        });
        self.last_frame = Some(now);

        let base = self.base_handle();
        let max = f32::from(base.max_offset().height);
        let clamped = f32::from(target).clamp(-max, 0.0);
        let mut offset = base.offset();
        let pos = f32::from(offset.y);
        let shown = pos + (clamped - pos) * smoothing_alpha(dt, tau_ms);
        // Within a device pixel: snap onto the target and consume it.
        if (clamped - shown).abs() < 1.0 / scale {
            offset.y = snap_to_device_pixel(px(clamped), scale);
            base.set_offset(offset);
            self.last_frame = None;
            return false;
        }
        offset.y = snap_to_device_pixel(px(shown), scale);
        base.set_offset(offset);
        self.target_y = Some(target);
        true
    }

    /// Tab row under the last known cursor position, recomputed every frame.
    ///
    /// The highlight follows sliding rows during the scroll animation even
    /// with a stationary mouse, and resolves to a single row on seams (unlike
    /// CSS `:hover`, whose hitboxes include both edges).
    fn hover_tab_ix(&self) -> Option<usize> {
        let y = self.last_mouse_y?;
        let bounds = self.bounds.get();
        hover_row_at(
            f32::from(y),
            f32::from(bounds.origin.y),
            f32::from(bounds.size.height),
            f32::from(self.base_handle().offset().y),
            self.row_h(),
            self.filtered_indices.len(),
        )
    }

    /// Header action row under the cursor (0, 1 or 2), if the popup has
    /// a header at all.
    fn hover_header_ix(&self) -> Option<usize> {
        let bounds = self.bounds.get();
        if bounds.size.height <= px(0.0) {
            return None;
        }
        let y = self.last_mouse_y?;
        hover_header_at(f32::from(y) - (f32::from(bounds.origin.y) - HEADER_H))
    }

    /// Renders a single row: icon, title, optional subtitle, and a check mark
    /// for the active row only.
    fn render_row(&self, ix: usize, hovered: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let custom_entry = if ix >= self.tabs.len() {
            Some(TabEntry {
                id: ix,
                title: SharedString::from(self.search_query.trim().to_owned()),
                subtitle: self.custom_entry_label.clone(),
                icon: icons::ICON_PLUS,
                font_family: None,
                dot_color: None,
                trailing_icon: None,
            })
        } else {
            None
        };
        let tab = match &custom_entry {
            Some(entry) => entry,
            None => &self.tabs[ix],
        };
        let id = tab.id;
        let title = tab.title.clone();
        let subtitle = tab.subtitle.clone();
        let icon = tab.icon;
        let font_family = tab
            .font_family
            .clone()
            .unwrap_or_else(|| SharedString::from(crate::fonts::ui_font_family()));
        let trailing_icon = tab.trailing_icon;
        let is_active = self.active_ix == Some(ix);

        let bg_hover = self.theme.bg_hover;
        let text_primary = self.theme.text_primary;
        let text_secondary = self.theme.text_secondary;
        let text_muted = self.theme.text_muted;
        let accent = self.theme.accent;
        let icon_color = if is_active { accent } else { text_secondary };
        let leading: Option<AnyElement> = if self.show_icons {
            Some(match tab.dot_color {
                Some(color) => div()
                    .w(px(7.0))
                    .h(px(7.0))
                    .flex_shrink_0()
                    .rounded_full()
                    .bg(color)
                    .into_any_element(),
                None => icons::icon(icon, ICON_SIZE, icon_color).into_any_element(),
            })
        } else {
            None
        };

        let row = div()
            .id(("tab-list-row", ix))
            .flex()
            // `uniform_list` lays every item out with `layout_as_root`, which sizes the item to
            // its content. Without this the row is only as wide as its text, so the hitbox (and
            // with it hover and clicks) covers the title and nothing to the right of it.
            .w_full()
            .flex_shrink_0()
            .items_center()
            .gap_2p5()
            .h(px(self.row_h()))
            .px_3()
            .rounded_md()
            .cursor_pointer()
            // Manual highlight (see `hover_tab_ix`): stock hover lights every
            // hitbox sharing the cursor point, i.e. both rows on a seam.
            .when(hovered, move |row| row.bg(bg_hover));

        let title_font_size = if self.palette_modal { 14.0 } else { MENU_ITEM_FONT_SIZE };
        let subtitle_font_size = if self.palette_modal {
            12.0
        } else if self.subtitle_below {
            11.0
        } else {
            12.0
        };

        let title_el: AnyElement = if self.highlight_matches
            && self.uses_filtered_list()
            && ix < self.tabs.len()
            && !self.search_query.trim().is_empty()
        {
            let terms = crate::views::goto_search::highlight_query_terms(&self.search_query);
            crate::views::goto_search::highlight_terms(
                &title,
                &terms,
                text_primary,
                hovered,
                &self.theme,
            )
            .into_any_element()
        } else {
            title.into_any_element()
        };

        let row = if self.subtitle_below {
            let has_leading = leading.is_some();
            row.child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .gap_0p5()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .when_some(leading, |r, icon_el| r.child(icon_el))
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(title_font_size))
                                    .font_family(font_family)
                                    .text_color(text_primary)
                                    .child(title_el),
                            ),
                    )
                    .when_some(subtitle, |col, subtitle| {
                        col.child(
                            div()
                                .truncate()
                                .text_size(px(subtitle_font_size))
                                .text_color(text_muted)
                                .when(has_leading, |d| d.pl(px(22.0)))
                                .child(subtitle),
                        )
                    }),
            )
        } else {
            row.when_some(leading, |row, icon_el| row.child(icon_el))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(px(title_font_size))
                        .font_family(font_family)
                        .text_color(text_primary)
                        .child(title_el),
                )
                .when_some(subtitle, |row, subtitle| {
                    row.child(
                        div()
                            .flex_shrink_0()
                            .ml_1p5()
                            .text_size(px(subtitle_font_size))
                            .text_color(text_muted)
                            .child(subtitle),
                    )
                })
        };

        let row = row.when_some(trailing_icon, |row, tr_icon| {
            row.child(
                div()
                    .flex_shrink_0()
                    .child(icons::icon(tr_icon, 13.0, text_muted)),
            )
        });

        row.when(is_active, move |row| {
            row.child(
                div()
                    .flex_shrink_0()
                    .child(icons::icon(icons::ICON_CHECK, ICON_SIZE, text_secondary)),
            )
        })
        .on_click(cx.listener(move |_this, _event, _window, cx| {
            cx.emit(TabListEvent::Activate(id));
        }))
    }

    /// Renders one header action row: icon plus label, same metrics as a tab
    /// row so the whole panel reads as one menu. Emits the given event.
    fn render_header_row(
        &self,
        id: &'static str,
        icon: &'static str,
        label: SharedString,
        event: TabListEvent,
        hovered: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let bg_hover = self.theme.bg_hover;
        div()
            .id(id)
            .flex()
            .flex_row()
            .items_center()
            .gap_2p5()
            .h(px(ROW_HEIGHT))
            .px_3()
            .rounded_md()
            .cursor_pointer()
            .when(hovered, move |row| row.bg(bg_hover))
            .child(icons::icon(icon, ICON_SIZE, self.theme.text_secondary))
            .child(
                div()
                    .text_size(px(MENU_ITEM_FONT_SIZE))
                    .text_color(self.theme.text_primary)
                    .child(label),
            )
            .on_click(cx.listener(move |_this, _event, _window, cx| {
                cx.emit(event);
            }))
    }

    /// Renders a hairline divider between header sections.
    fn render_header_divider(&self, id: &'static str) -> impl IntoElement {
        div()
            .id(id)
            .h_px()
            .bg(self.theme.border_subtle)
            .my_1()
            .mx_1()
    }

    /// Renders the popup header: Obsidian-style tab actions above the list.
    fn render_header(&self, header: &TabListHeader, cx: &mut Context<Self>) -> impl IntoElement {
        let hover = self.hover_header_ix();
        div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .child(self.render_header_row(
                "tab-list-fold",
                icons::ICON_LAYERS,
                header.fold.clone(),
                TabListEvent::FoldTabs,
                hover == Some(0),
                cx,
            ))
            .child(self.render_header_row(
                "tab-list-bookmark",
                icons::ICON_BOOKMARK,
                header.bookmark.clone(),
                TabListEvent::BookmarkTabs,
                hover == Some(1),
                cx,
            ))
            .child(self.render_header_divider("tab-list-divider-1"))
            .child(self.render_header_row(
                "tab-list-close-all",
                icons::ICON_CLOSE,
                header.close_all.clone(),
                TabListEvent::CloseAllTabs,
                hover == Some(2),
                cx,
            ))
            .child(self.render_header_divider("tab-list-divider-2"))
    }

    /// Renders the search input row at the top of the popup.
    fn render_search_bar(
        &self,
        window: &Window,
        pixel_scale: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = &self.theme;
        let is_search_focused = self.search_is_focused;
        let query = &self.search_query;
        let query_chars: Vec<char> = query.chars().collect();
        let cursor_pos = self.search_cursor_pos.min(query_chars.len());
        let selection_range = self.search_selection_range();

        let run = gpui::TextRun {
            len: query.len(),
            font: gpui::font(crate::fonts::ui_font_family()),
            color: Default::default(),
            underline: Default::default(),
            strikethrough: None,
            background_color: None,
        };
        let search_font_size = self.search_font_size();
        let (bar_h, box_h, caret_top, caret_h, search_icon_sz, clear_icon_sz) =
            if self.palette_modal {
                (48.0, 22.0, 2.0, 18.0, 15.0, 12.0)
            } else {
                (32.0, 16.0, 0.0, 16.0, 13.0, 10.0)
            };

        let shaped = window.text_system().shape_line(
            SharedString::from(query.clone()),
            px(search_font_size),
            &[run],
            None,
        );

        let cursor_x = if query.is_empty() {
            0.0
        } else {
            let byte_index: usize = query_chars[..cursor_pos].iter().map(|c| c.len_utf8()).sum();
            snap_x(f32::from(shaped.x_for_index(byte_index)), pixel_scale)
        };

        let (sel_x1, sel_w) = if let Some((s_start, s_end)) = selection_range {
            if !query.is_empty() {
                let b1: usize = query_chars[..s_start.min(query_chars.len())].iter().map(|c| c.len_utf8()).sum();
                let b2: usize = query_chars[..s_end.min(query_chars.len())].iter().map(|c| c.len_utf8()).sum();
                snapped_span(
                    f32::from(shaped.x_for_index(b1)),
                    f32::from(shaped.x_for_index(b2)),
                    pixel_scale,
                )
            } else {
                (0.0, 0.0)
            }
        } else {
            (0.0, 0.0)
        };

        let box_cell = self.search_box_origin_x.clone();

        div()
            .id("tab-list-search-box")
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .h(px(bar_h))
            .px_3()
            .cursor(gpui::CursorStyle::IBeam)
            .on_mouse_down(MouseButton::Left, cx.listener(|this, event: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                window.focus(&this.focus_handle);
                this.search_is_focused = true;
                this.reset_cursor_blink(cx);

                let click_x: f32 = event.position.x.into();
                let box_x = this.search_box_origin_x.get();
                let rel_x = (click_x - box_x).max(0.0);

                let clicked_pos = if this.search_query.is_empty() {
                    0
                } else {
                    let run = gpui::TextRun {
                        len: this.search_query.len(),
                        font: gpui::font(crate::fonts::ui_font_family()),
                        color: Default::default(),
                        underline: Default::default(),
                        strikethrough: None,
                        background_color: None,
                    };
                    let shaped = window.text_system().shape_line(
                        SharedString::from(this.search_query.clone()),
                        px(this.search_font_size()),
                        &[run],
                        None,
                    );
                    let byte_idx = shaped.closest_index_for_x(px(rel_x));
                    this.search_query[..byte_idx.min(this.search_query.len())].chars().count()
                };

                let total_chars = this.search_query.chars().count();
                if event.click_count == 2 {
                    let (start, end) = search_word_range_at(&this.search_query, clicked_pos);
                    this.search_selection_anchor = Some(start);
                    this.search_cursor_pos = end;
                    this.search_is_mouse_selecting = false;
                } else if event.click_count >= 3 {
                    this.search_selection_anchor = Some(0);
                    this.search_cursor_pos = total_chars;
                    this.search_is_mouse_selecting = false;
                } else if event.modifiers.shift {
                    if this.search_selection_anchor.is_none() {
                        this.search_selection_anchor = Some(this.search_cursor_pos);
                    }
                    this.search_cursor_pos = clicked_pos;
                    this.search_is_mouse_selecting = true;
                } else {
                    this.search_cursor_pos = clicked_pos;
                    this.search_selection_anchor = Some(clicked_pos);
                    this.search_is_mouse_selecting = true;
                }
                cx.notify();
            }))
            .child(icons::icon(icons::ICON_SEARCH, search_icon_sz, theme.text_muted))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .h(px(box_h))
                    .child(
                        gpui::canvas(
                            move |bounds, _, _| {
                                box_cell.set(f32::from(bounds.origin.x));
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .size_full(),
                    )
                    // 1. Selection background
                    .when(selection_range.is_some() && sel_w > 0.0, |s| {
                        s.child(
                            div()
                                .absolute()
                                .left(px(sel_x1))
                                .top(px(caret_top))
                                .w(px(sel_w))
                                .h(px(caret_h))
                                .bg(theme.selection_bg)
                                .rounded_xs(),
                        )
                    })
                    // 2. Text or placeholder
                    .child(
                        if query.is_empty() {
                            div()
                                .font_family(crate::fonts::ui_font_family())
                                .text_size(px(search_font_size))
                                .line_height(px(box_h))
                                .text_color(theme.text_muted)
                                .whitespace_nowrap()
                                .child(self.search_placeholder.clone())
                        } else {
                            div()
                                .font_family(crate::fonts::ui_font_family())
                                .text_size(px(search_font_size))
                                .line_height(px(box_h))
                                .text_color(theme.text_primary)
                                .whitespace_nowrap()
                                .child(query.clone())
                        }
                    )
                    // 3. Crisp Caret
                    .when(is_search_focused && self.cursor_visible(), |s| {
                        s.child(
                            div()
                                .absolute()
                                .left(px(cursor_x))
                                .top(px(caret_top))
                                .w(px(1.5))
                                .h(px(caret_h))
                                .bg(theme.accent)
                                .rounded_xs(),
                        )
                    }),
            )
            .when(!query.is_empty(), |bar| {
                bar.child(
                    div()
                        .id("tab-list-search-clear")
                        .w(px(20.0))
                        .h(px(20.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .rounded_xs()
                        .hover(|h| h.bg(theme.bg_hover))
                        .child(icons::icon(icons::ICON_CLOSE, clear_icon_sz, theme.text_muted))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(|this, _, window, cx| {
                            cx.stop_propagation();
                            this.search_query.clear();
                            this.search_cursor_pos = 0;
                            this.search_selection_anchor = None;
                            this.search_is_mouse_selecting = false;
                            this.reset_cursor_blink(cx);
                            this.clear_hover_tooltip(cx);
                            this.update_filter();
                            window.focus(&this.focus_handle);
                            cx.notify();
                        })),
                )
            })
    }

    /// Renders a horizontal divider separating the search box from list rows.
    fn render_search_divider(&self) -> impl IntoElement {
        div()
            .id("tab-list-search-divider")
            .h_px()
            .w_full()
            .bg(self.theme.border)
            .mb_1()
    }
}

impl Render for TabListPopup {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let prev_offset_y = self.base_handle().offset().y;
        // Keep the animation alive until the offset reaches its target.
        if self.animate(window.scale_factor()) {
            window.request_animation_frame();
        }
        if self.hover_tooltip_delay.is_some() && self.base_handle().offset().y != prev_offset_y {
            let new_ix = self
                .last_mouse_y
                .and_then(|_| self.hover_tab_ix())
                .and_then(|fp| self.filtered_indices.get(fp).copied());
            self.schedule_hover_tooltip(new_ix, self.hover_tooltip_cursor_pos, cx);
        }

        let pixel_scale = window.scale_factor();
        let is_popup_focused = self.focus_handle.is_focused(window);
        if self.search_enabled {
            if is_popup_focused {
                if !self.search_is_focused || !self.blink.is_enabled() {
                    self.search_is_focused = true;
                    self.blink.enable_view(|s| &mut s.blink, cx);
                }
            } else if self.search_is_focused {
                self.search_is_focused = false;
                self.blink.disable_view(cx);
                self.search_selection_anchor = None;
                self.search_is_mouse_selecting = false;
            }
        }

        // Almost the whole window height when there are many tabs, content height otherwise.
        // The anchor top is not zero (the panel opens below the titlebar plus a gap), so
        // the free space below the anchor is what bounds the height, otherwise the panel
        // would run out of the window at the bottom.
        let free_height = if self.palette_modal {
            (window.viewport_size().height - px(100.0)).max(px(200.0))
        } else {
            window.viewport_size().height - px(WINDOW_ANCHOR_TOP + POPUP_GAP) - px(WINDOW_MARGIN)
        };
        // The panel height is header + search + list viewport + footer + its padding and border.
        let header_h = if self.header.is_some() {
            px(HEADER_H)
        } else {
            px(0.0)
        };
        let search_h = if self.search_enabled {
            px(if self.palette_modal { 53.0 } else { 37.0 })
        } else {
            px(0.0)
        };
        let footer_h = if self.footer_hints.is_some() {
            px(33.0)
        } else {
            px(0.0)
        };
        let chrome = px(PANEL_CHROME);
        let row_h = self.row_h();
        let has_no_matches = self.uses_filtered_list() && self.filtered_indices.is_empty();
        let list_h = if has_no_matches {
            px(44.0)
        } else {
            let lh = (px(row_h) * self.filtered_indices.len() as f32)
                .min((free_height - header_h - search_h - footer_h - chrome).max(px(0.0)));
            match self.max_list_h {
                Some(cap) => lh.min(cap),
                None => lh,
            }
        };
        let height = header_h + search_h + list_h + footer_h + chrome;

        let bounds = self.bounds.clone();
        let count = self.filtered_indices.len();

        let bg_panel = if self.palette_modal {
            self.theme.bg_card
        } else {
            self.theme.bg_sidebar
        };
        let border = self.theme.border;

        let mut popup = div()
            .id("tab-list-popup")
            .relative()
            .flex()
            .flex_col()
            // The panel occludes the editor behind it: without its own
            // blocking hitbox, mouse presses pass through to the editor.
            .occlude();
        if self.width_full {
            popup = popup.w_full();
        } else {
            popup = popup.w(self.custom_width.unwrap_or(px(LIST_WIDTH)));
        }
        popup = popup
            .h(height)
            .py(px(PANEL_PAD_Y))
            // Horizontal panel padding: every row (header and tabs) sits
            // inset from the border, so hover highlights never touch the edge.
            .px_1p5()
            .bg(bg_panel)
            .border_1()
            .border_color(border);
        if self.palette_modal {
            popup = popup.rounded_xl().shadow_xl();
        } else if self.embedded {
            popup = popup.rounded_md();
        } else {
            popup = popup.rounded_md().shadow_lg();
        }
        popup
            .overflow_hidden()
            .track_focus(&self.focus_handle)
            .on_scroll_wheel(cx.listener(|this, _, _, cx| {
                this.clear_hover_tooltip(cx);
                if this.max_list_h.is_some() {
                    this.target_y = None;
                    cx.notify();
                }
                cx.stop_propagation();
            }))
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                if this.search_enabled && this.search_is_mouse_selecting {
                    this.handle_search_mouse_move(event, window, cx);
                } else {
                    this.on_mouse_move(event.position, cx);
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, cx| {
                if this.scrollbar_drag.active {
                    this.scrollbar_drag.end();
                    cx.notify();
                }
                if this.search_enabled && this.search_is_mouse_selecting {
                    this.handle_search_mouse_up(cx);
                }
            }))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _, _, cx| {
                if this.scrollbar_drag.active {
                    this.scrollbar_drag.end();
                    cx.notify();
                }
            }))
            // Leaving the panel clears the manual highlight (see `hover_tab_ix`):
            // without this the last row would stay lit forever.
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                if !hovered {
                    this.last_mouse_y = None;
                    this.clear_hover_tooltip(cx);
                    if this.search_is_mouse_selecting {
                        this.search_is_mouse_selecting = false;
                    }
                    cx.notify();
                }
            }))
            .when(!self.embedded, |d| {
                d.on_mouse_down_out(cx.listener(|_this, _event, _window, cx| {
                    cx.emit(TabListEvent::Dismiss);
                }))
            })
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _window, cx| {
                let key = event.keystroke.key.as_str();
                let ctrl = event.keystroke.modifiers.control || event.keystroke.modifiers.platform;
                let shift = event.keystroke.modifiers.shift;
                let alt = event.keystroke.modifiers.alt;

                match key {
                    "escape" => {
                        cx.stop_propagation();
                        cx.emit(TabListEvent::Dismiss);
                        return;
                    }
                    "down" => {
                        cx.stop_propagation();
                        this.move_selection(1, cx);
                        return;
                    }
                    "up" => {
                        cx.stop_propagation();
                        this.move_selection(-1, cx);
                        return;
                    }
                    "enter" => {
                        cx.stop_propagation();
                        let target_ix = if this.uses_filtered_list() {
                            this.cursor_filtered_ix
                                .and_then(|c_ix| this.filtered_indices.get(c_ix))
                                .copied()
                        } else {
                            this.active_ix
                        };
                        if let Some(ix) = target_ix {
                            if ix >= this.tabs.len() && this.custom_entry_label.is_some() {
                                cx.emit(TabListEvent::Activate(ix));
                            } else if let Some(tab) = this.tabs.get(ix) {
                                cx.emit(TabListEvent::Activate(tab.id));
                            }
                        }
                        return;
                    }
                    _ => {}
                }

                if !this.search_enabled {
                    return;
                }

                this.reset_cursor_blink(cx);
                this.clear_hover_tooltip(cx);

                // Ctrl + A (Select All)
                if ctrl && (key.eq_ignore_ascii_case("a") || key == "ф" || key == "Ф") {
                    cx.stop_propagation();
                    this.search_selection_anchor = Some(0);
                    this.search_cursor_pos = this.search_query.chars().count();
                    cx.notify();
                    return;
                }

                // Ctrl + C (Copy)
                if ctrl && (key.eq_ignore_ascii_case("c") || key == "с" || key == "С") {
                    cx.stop_propagation();
                    if let Some((s_start, s_end)) = this.search_selection_range() {
                        let selected: String = this.search_query.chars().skip(s_start).take(s_end - s_start).collect();
                        cx.write_to_clipboard(ClipboardItem::new_string(selected));
                    }
                    return;
                }

                // Ctrl + X (Cut)
                if ctrl && (key.eq_ignore_ascii_case("x") || key == "ч" || key == "Ч") {
                    cx.stop_propagation();
                    if let Some((s_start, s_end)) = this.search_selection_range() {
                        let selected: String = this.search_query.chars().skip(s_start).take(s_end - s_start).collect();
                        cx.write_to_clipboard(ClipboardItem::new_string(selected));
                        let mut chars: Vec<char> = this.search_query.chars().collect();
                        chars.drain(s_start..s_end);
                        this.search_query = chars.into_iter().collect();
                        this.search_cursor_pos = s_start;
                        this.search_selection_anchor = None;
                        this.update_filter();
                        cx.notify();
                    }
                    return;
                }

                // Ctrl + V (Paste)
                if ctrl && (key.eq_ignore_ascii_case("v") || key == "м" || key == "М") {
                    cx.stop_propagation();
                    if let Some(item) = cx.read_from_clipboard() {
                        if let Some(text) = item.text() {
                            let filtered = crate::document_buffer::sanitize_single_line_paste(&text);
                            if !filtered.is_empty() {
                                let mut chars: Vec<char> = this.search_query.chars().collect();
                                let pos = if let Some((s_start, s_end)) = this.search_selection_range() {
                                    chars.drain(s_start..s_end);
                                    this.search_selection_anchor = None;
                                    s_start
                                } else {
                                    this.search_cursor_pos.min(chars.len())
                                };
                                for (i, c) in filtered.chars().enumerate() {
                                    chars.insert(pos + i, c);
                                }
                                this.search_cursor_pos = pos + filtered.chars().count();
                                this.search_query = chars.into_iter().collect();
                                this.update_filter();
                                cx.notify();
                            }
                        }
                    }
                    return;
                }

                // Ctrl + U (Clear line)
                if ctrl && key.eq_ignore_ascii_case("u") {
                    cx.stop_propagation();
                    this.search_query.clear();
                    this.search_cursor_pos = 0;
                    this.search_selection_anchor = None;
                    this.update_filter();
                    cx.notify();
                    return;
                }

                if ctrl {
                    return;
                }

                // Left Arrow
                if key == "left" {
                    cx.stop_propagation();
                    if shift {
                        if this.search_selection_anchor.is_none() {
                            this.search_selection_anchor = Some(this.search_cursor_pos);
                        }
                        if this.search_cursor_pos > 0 {
                            this.search_cursor_pos -= 1;
                        }
                    } else if let Some((s_start, _)) = this.search_selection_range() {
                        this.search_cursor_pos = s_start;
                        this.search_selection_anchor = None;
                    } else if this.search_cursor_pos > 0 {
                        this.search_cursor_pos -= 1;
                    }
                    cx.notify();
                    return;
                }

                // Right Arrow
                if key == "right" {
                    cx.stop_propagation();
                    let total_chars = this.search_query.chars().count();
                    if shift {
                        if this.search_selection_anchor.is_none() {
                            this.search_selection_anchor = Some(this.search_cursor_pos);
                        }
                        if this.search_cursor_pos < total_chars {
                            this.search_cursor_pos += 1;
                        }
                    } else if let Some((_, s_end)) = this.search_selection_range() {
                        this.search_cursor_pos = s_end;
                        this.search_selection_anchor = None;
                    } else if this.search_cursor_pos < total_chars {
                        this.search_cursor_pos += 1;
                    }
                    cx.notify();
                    return;
                }

                // Home
                if key == "home" {
                    cx.stop_propagation();
                    if shift {
                        if this.search_selection_anchor.is_none() {
                            this.search_selection_anchor = Some(this.search_cursor_pos);
                        }
                        this.search_cursor_pos = 0;
                    } else {
                        this.search_selection_anchor = None;
                        this.search_cursor_pos = 0;
                    }
                    cx.notify();
                    return;
                }

                // End
                if key == "end" {
                    cx.stop_propagation();
                    let total_chars = this.search_query.chars().count();
                    if shift {
                        if this.search_selection_anchor.is_none() {
                            this.search_selection_anchor = Some(this.search_cursor_pos);
                        }
                        this.search_cursor_pos = total_chars;
                    } else {
                        this.search_selection_anchor = None;
                        this.search_cursor_pos = total_chars;
                    }
                    cx.notify();
                    return;
                }

                // Backspace
                if key == "backspace" {
                    cx.stop_propagation();
                    let mut chars: Vec<char> = this.search_query.chars().collect();
                    if let Some((s_start, s_end)) = this.search_selection_range() {
                        chars.drain(s_start..s_end);
                        this.search_cursor_pos = s_start;
                        this.search_selection_anchor = None;
                        this.search_query = chars.into_iter().collect();
                        this.update_filter();
                        cx.notify();
                    } else {
                        let pos = this.search_cursor_pos.min(chars.len());
                        if pos > 0 {
                            chars.remove(pos - 1);
                            this.search_cursor_pos = pos - 1;
                            this.search_query = chars.into_iter().collect();
                            this.update_filter();
                            cx.notify();
                        }
                    }
                    return;
                }

                // Delete
                if key == "delete" {
                    cx.stop_propagation();
                    let mut chars: Vec<char> = this.search_query.chars().collect();
                    if let Some((s_start, s_end)) = this.search_selection_range() {
                        chars.drain(s_start..s_end);
                        this.search_cursor_pos = s_start;
                        this.search_selection_anchor = None;
                        this.search_query = chars.into_iter().collect();
                        this.update_filter();
                        cx.notify();
                    } else {
                        let pos = this.search_cursor_pos.min(chars.len());
                        if pos < chars.len() {
                            chars.remove(pos);
                            this.search_query = chars.into_iter().collect();
                            this.update_filter();
                            cx.notify();
                        }
                    }
                    return;
                }

                // Normal Character input
                if !alt {
                    let text_to_insert = if key == "space" {
                        Some(" ")
                    } else if let Some(ch) = &event.keystroke.key_char {
                        if ch.chars().all(|c| !c.is_control()) {
                            Some(ch.as_str())
                        } else {
                            None
                        }
                    } else if key.chars().count() == 1 {
                        let c = key.chars().next().unwrap();
                        if !c.is_control() {
                            Some(key)
                        } else {
                            None
                        }
                    } else {
                        None
                    };

                    if let Some(text) = text_to_insert {
                        let filtered: String = text
                            .chars()
                            .filter(|c| !c.is_control() && *c != '\n' && *c != '\r')
                            .collect();
                        if !filtered.is_empty() {
                            cx.stop_propagation();
                            let mut chars: Vec<char> = this.search_query.chars().collect();
                            let pos = if let Some((s_start, s_end)) = this.search_selection_range() {
                                chars.drain(s_start..s_end);
                                this.search_selection_anchor = None;
                                s_start
                            } else {
                                this.search_cursor_pos.min(chars.len())
                            };
                            for (i, c) in filtered.chars().enumerate() {
                                chars.insert(pos + i, c);
                            }
                            this.search_cursor_pos = pos + filtered.chars().count();
                            this.search_query = chars.into_iter().collect();
                            this.update_filter();
                            cx.notify();
                        }
                    }
                }
            }))
            .when(self.search_enabled, |d| {
                d.child(self.render_search_bar(window, pixel_scale, cx))
                    .child(self.render_search_divider())
            })
            .when_some(self.header.clone(), |d, header| {
                d.child(self.render_header(&header, cx))
            })
            .child(
                // The list viewport. The canvas measures exactly this box, so the
                // cursor mapping is not offset by the header, the search bar, the panel padding
                // or its border.
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .when(has_no_matches, |parent| {
                        let empty_font = if self.palette_modal { 14.0 } else { 12.0 };
                        parent.child(
                            div()
                                .w_full()
                                .h(px(44.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(px(empty_font))
                                .text_color(self.theme.text_muted)
                                .child(self.no_matches_label.clone()),
                        )
                    })
                    .when(!has_no_matches, |parent| {
                        let scrollbar_geom = self.scrollbar_geometry(list_h);
                        let has_scrollbar = scrollbar_geom.is_some();
                        let suppress_wheel = self.max_list_h.is_none();
                        let popup_entity = cx.entity().downgrade();
                        let dragging = self.scrollbar_drag.active;
                        let theme = self.theme.clone();
                        parent
                            .child(
                                canvas(
                                    move |viewport, _window, _cx| bounds.set(viewport),
                                    move |viewport, _state, window, _cx| {
                                        let entity = popup_entity.clone();
                                        window.on_mouse_event(
                                            move |event: &ScrollWheelEvent, phase, _window, cx| {
                                                if phase == DispatchPhase::Capture
                                                    && viewport.contains(&event.position)
                                                {
                                                    if suppress_wheel {
                                                        cx.stop_propagation();
                                                    } else {
                                                        let _ = entity.update(cx, |this, cx| {
                                                            this.clear_hover_tooltip(cx);
                                                            this.target_y = None;
                                                            cx.notify();
                                                        });
                                                    }
                                                }
                                            },
                                        );
                                    },
                                )
                                .absolute()
                                .size_full(),
                            )
                            .child(
                                div()
                                    .size_full()
                                    .when(has_scrollbar, |d| d.pr(px(12.0)))
                                    .child(
                                        uniform_list(
                                            "tab-list-popup-rows",
                                            count,
                                            cx.processor(|this, range: Range<usize>, _window, cx| {
                                                let hover = this.hover_tab_ix();
                                                range
                                                    .map(|filtered_pos| {
                                                        let tab_ix =
                                                            this.filtered_indices[filtered_pos];
                                                        let is_hovered = hover
                                                            == Some(filtered_pos)
                                                            || this.cursor_filtered_ix
                                                                == Some(filtered_pos);
                                                        this.render_row(tab_ix, is_hovered, cx)
                                                    })
                                                    .collect::<Vec<_>>()
                                            }),
                                        )
                                        .track_scroll(self.scroll.clone())
                                        .size_full(),
                                    ),
                            )
                            .when_some(scrollbar_geom, |d, geom| {
                                d.child(overlay_scrollbar(
                                    "tab-list-popup-scrollbar",
                                    &geom,
                                    &POPUP_SCROLLBAR_STYLE,
                                    &theme,
                                    dragging,
                                    cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                                        cx.stop_propagation();
                                        let pointer_y: f32 = event.position.y.into();
                                        let target_y = geom.offset_for_track_click(pointer_y);
                                        this.target_y = None;
                                        this.base_handle()
                                            .set_offset(point(px(0.0), px(-target_y)));
                                        this.scrollbar_drag.begin(pointer_y, target_y);
                                        cx.notify();
                                    }),
                                    cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                                        cx.stop_propagation();
                                        this.target_y = None;
                                        this.scrollbar_drag
                                            .begin(f32::from(event.position.y), geom.scroll_y);
                                        cx.notify();
                                    }),
                                ))
                            })
                    }),
            )
            .when_some(self.footer_hints.clone(), |d, (nav_hint, use_hint, cancel_hint)| {
                d.child(
                    div()
                        .id("tab-list-palette-footer")
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_center()
                        .gap_4()
                        .h(px(32.0))
                        .flex_shrink_0()
                        .border_t_1()
                        .border_color(self.theme.border)
                        .text_xs()
                        .text_color(self.theme.text_muted)
                        .child(format!("↑↓ {}", nav_hint))
                        .child(format!("↵ {}", use_hint))
                        .child(format!("esc {}", cancel_hint)),
                )
            })
    }
}
impl EventEmitter<TabListEvent> for TabListPopup {}
impl EventEmitter<TabListTooltipEvent> for TabListPopup {}
