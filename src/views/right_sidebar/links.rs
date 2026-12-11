use std::collections::HashMap;
use std::path::{Path, PathBuf};

use gpui::{div, prelude::*, px, AnyElement, ClickEvent, Context, IntoElement, Styled};

use crate::icons;
use crate::images::image_size;
use crate::search::wiki::{BacklinkRow, LinkRow};
use crate::theme::Theme;
use crate::views::app_view::AppView;

use super::{collect_image_link_entries, RIGHT_SCROLL_PADDING};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LinkSectionKind {
    Backlinks,
    Outgoing,
    Images,
}

impl LinkSectionKind {
    pub(crate) fn icon(self) -> &'static str {
        match self {
            Self::Backlinks => icons::ICON_LINKS_COMING_IN,
            Self::Outgoing => icons::ICON_LINKS_GOING_OUT,
            Self::Images => icons::ICON_IMAGE,
        }
    }
}

const SECTION_HEADER_H: f32 = 24.0;
const EMPTY_ROW_H: f32 = 24.0;
const LINK_ROW_H: f32 = 42.0;
const ROW_GAP: f32 = 2.0;
const SECTION_HEADER_STRIDE: f32 = SECTION_HEADER_H + ROW_GAP;
const EMPTY_ROW_STRIDE: f32 = EMPTY_ROW_H + ROW_GAP;
const LINK_ROW_STRIDE: f32 = LINK_ROW_H + ROW_GAP;
const OVERSCAN_PX: f32 = 260.0;

/// One document or image row in the right-sidebar links panels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LinkEntry {
    pub(crate) title: String,
    pub(crate) rel_path: String,
    pub(crate) path: PathBuf,
    pub(crate) anchor: Option<String>,
    pub(crate) line: Option<usize>,
    pub(crate) exists: bool,
    pub(crate) count: usize,
}

fn display_title_for_rel(rel: &str) -> String {
    let path = Path::new(rel);
    let is_note = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| {
            e.eq_ignore_ascii_case("md")
                || e.eq_ignore_ascii_case("markdown")
                || e.eq_ignore_ascii_case("txt")
        });
    if is_note {
        path.file_stem()
            .or_else(|| path.file_name())
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    } else {
        path.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    }
}

pub(crate) fn build_backlink_entries(rows: Vec<BacklinkRow>, root: &Path) -> Vec<LinkEntry> {
    rows.into_iter()
        .map(|row| LinkEntry {
            title: display_title_for_rel(&row.source_path),
            path: root.join(&row.source_path),
            rel_path: row.source_path,
            anchor: None,
            line: None,
            exists: true,
            count: row.count,
        })
        .collect()
}

pub(crate) fn build_outgoing_entries(rows: Vec<LinkRow>, root: &Path) -> Vec<LinkEntry> {
    let mut entries: Vec<LinkEntry> = Vec::new();
    let mut seen: HashMap<(bool, String, Option<String>), usize> = HashMap::new();

    for row in rows {
        let exists = !row.target_path.is_empty();
        let rel_path = if exists {
            row.target_path
        } else {
            let raw = if !row.target_raw.is_empty() {
                row.target_raw
            } else {
                row.target_key
            };
            let cleaned = raw.replace('\\', "/");
            let trimmed = cleaned.trim_start_matches("./");
            let name = trimmed.rsplit('/').next().unwrap_or(trimmed);
            if name.contains('.') {
                trimmed.to_string()
            } else {
                format!("{trimmed}.md")
            }
        };
        let anchor = (!row.anchor.is_empty()).then_some(row.anchor);
        let key = (
            exists,
            rel_path.to_lowercase(),
            anchor.as_deref().map(str::to_lowercase),
        );
        if let Some(&idx) = seen.get(&key) {
            entries[idx].count += 1;
            continue;
        }
        let title = display_title_for_rel(&rel_path);
        let path = root.join(&rel_path);
        seen.insert(key, entries.len());
        entries.push(LinkEntry {
            title,
            rel_path,
            path,
            anchor,
            line: None,
            exists,
            count: 1,
        });
    }

    entries
}

fn flush_spacer(id_prefix: &str, spacer_seq: &mut usize, pending_h: &mut f32, out: &mut Vec<AnyElement>) {
    if *pending_h > 0.0 {
        let idx = *spacer_seq;
        *spacer_seq += 1;
        let h = *pending_h;
        *pending_h = 0.0;
        out.push(
            div()
                .id(gpui::ElementId::from(gpui::SharedString::from(format!(
                    "{id_prefix}-spacer-{idx}"
                ))))
                .w_full()
                .h(px(h))
                .flex_shrink_0()
                .into_any_element(),
        );
    }
}

impl AppView {
    /// Link rows for the active note, cached independently per kind until the
    /// document version (for outgoing links) or index revision changes.
    pub(super) fn link_entries(&self, backlinks: bool) -> Vec<LinkEntry> {
        let Some(doc) = self.state.active_document() else {
            return Vec::new();
        };
        let path = doc.path.clone();
        let doc_version = doc.version;
        let revision = self.state.wiki_index.revision();

        {
            let cache = self.outline.links.borrow();
            if let Some((cached_path, cached_rev, cached_ver, cached_back, cached_out)) =
                cache.as_ref()
            {
                if *cached_path == path && *cached_rev == revision {
                    if backlinks {
                        if let Some(entries) = cached_back {
                            return entries.clone();
                        }
                    } else if *cached_ver == doc_version {
                        if let Some(entries) = cached_out {
                            return entries.clone();
                        }
                    }
                }
            }
        }

        let root = self.state.workspace_path.clone().unwrap_or_default();
        let entries = if backlinks {
            build_backlink_entries(self.state.wiki_index.backlinks(&path), &root)
        } else {
            let text = doc.to_string();
            build_outgoing_entries(self.state.wiki_index.outgoing_from_text(&path, &text), &root)
        };

        let mut cache = self.outline.links.borrow_mut();
        let path_changed = cache
            .as_ref()
            .is_some_and(|(cached_path, _, _, _, _)| *cached_path != path);
        if path_changed {
            self.set_right_sidebar_scroll_top(0.0);
        }
        match cache.as_mut() {
            Some((cached_path, cached_rev, cached_ver, cached_back, cached_out))
                if *cached_path == path && *cached_rev == revision =>
            {
                if backlinks {
                    *cached_back = Some(entries.clone());
                } else {
                    *cached_ver = doc_version;
                    *cached_out = Some(entries.clone());
                }
            }
            _ => {
                *cache = Some(if backlinks {
                    (path, revision, doc_version, Some(entries.clone()), None)
                } else {
                    (path, revision, doc_version, None, Some(entries.clone()))
                });
            }
        }
        entries
    }

    /// Image links of the active note, cached by `(doc.id, doc.version, attachments_folder, revision)`.
    pub(super) fn image_link_entries(&self) -> Vec<LinkEntry> {
        let Some(doc) = self.state.active_document() else {
            return Vec::new();
        };
        let folder = crate::images::folder();
        let revision = self.state.wiki_index.revision();

        if let Some((id, ver, cached_folder, cached_rev, items)) =
            self.outline.image_links.borrow().as_ref()
        {
            if *id == doc.id && *ver == doc.version && *cached_folder == folder && *cached_rev == revision {
                return items.clone();
            }
        }

        let path_changed = self
            .outline
            .image_links
            .borrow()
            .as_ref()
            .is_some_and(|(cached_id, _, _, _, _)| *cached_id != doc.id);
        if path_changed {
            self.set_right_sidebar_scroll_top(0.0);
        }
        let items = collect_image_link_entries(
            doc,
            self.state.workspace_path.as_deref(),
            &folder,
        );
        *self.outline.image_links.borrow_mut() =
            Some((doc.id, doc.version, folder, revision, items.clone()));
        items
    }

    fn render_link_row(
        &self,
        id_prefix: &'static str,
        kind: LinkSectionKind,
        index: usize,
        item: &LinkEntry,
        theme: &Theme,
        cx: &Context<Self>,
    ) -> AnyElement {
        let path = item.path.clone();
        let anchor = item.anchor.clone();
        let item_line = item.line;
        let exists = item.exists;
        let subtitle = match &item.anchor {
            Some(fragment) => format!("{} · #{fragment}", item.rel_path),
            None => item.rel_path.clone(),
        };
        let title_text = item.title.clone();
        let count = item.count;
        let title_color = if exists {
            theme.text_primary
        } else {
            theme.text_muted
        };
        let row_icon = if kind == LinkSectionKind::Images {
            icons::ICON_IMAGE
        } else {
            icons::ICON_FILE_TEXT
        };

        div()
            .id(gpui::ElementId::from(gpui::SharedString::from(format!(
                "link-item-{id_prefix}-{index}"
            ))))
            .flex()
            .flex_col()
            .flex_shrink_0()
            .justify_center()
            .gap(px(1.0))
            .h(px(LINK_ROW_H))
            .ml(px(16.0))
            .px_2()
            .rounded_md()
            .cursor_pointer()
            .hover(|h| h.bg(theme.bg_hover))
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                if kind == LinkSectionKind::Images {
                    if let Some(line) = item_line {
                        this.jump_to_doc_line(line, cx);
                    }
                    if event.click_count() >= 2 && exists {
                        if let Some(natural) = image_size(&path) {
                            this.open_image_viewer(path.clone(), natural, window, cx);
                            return;
                        }
                    }
                    window.focus(&this.focus_handle);
                    this.reset_editor_cursor_blink(cx);
                    cx.notify();
                    return;
                }
                if !exists {
                    this.state.ensure_linked_note_in_tree(&path);
                }
                this.select_note(path.clone(), false, window, cx);
                if let Some(ref fragment) = anchor {
                    let line = this
                        .state
                        .active_document()
                        .and_then(|doc| Self::heading_line_for_fragment(doc, fragment));
                    if let Some(line) = line {
                        this.jump_to_doc_line(line, cx);
                    }
                }
                window.focus(&this.focus_handle);
                this.reset_editor_cursor_blink(cx);
                cx.notify();
            }))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .w_full()
                    .gap_2()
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
                                row_icon,
                                13.0,
                                theme.text_muted,
                            ))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(title_color)
                                    .child(title_text),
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
                    .child(subtitle),
            )
            .into_any_element()
    }

    fn render_section_header(
        &self,
        section_id: &'static str,
        title: String,
        count: usize,
        collapsed: bool,
        kind: LinkSectionKind,
        theme: &Theme,
        cx: &Context<Self>,
    ) -> AnyElement {
        div()
            .id(gpui::ElementId::from(gpui::SharedString::from(format!(
                "{section_id}-section-header"
            ))))
            .h(px(SECTION_HEADER_H))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_between()
            .px_2()
            .rounded_sm()
            .cursor_pointer()
            .hover(|h| h.bg(theme.bg_hover))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.toggle_link_section(kind, cx);
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .min_w_0()
                    .child(icons::icon(
                        if collapsed {
                            icons::ICON_CHEVRON_RIGHT
                        } else {
                            icons::ICON_CHEVRON_DOWN
                        },
                        12.0,
                        theme.text_muted,
                    ))
                    .child(icons::icon(
                        kind.icon(),
                        13.0,
                        theme.accent,
                    ))
                    .child(
                        div()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_xs()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.accent)
                            .child(title),
                    ),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .text_xs()
                    .text_color(theme.text_muted)
                    .child(count.to_string()),
            )
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn push_virtualized_section(
        &self,
        section_id: &'static str,
        title: String,
        empty: String,
        items: &[LinkEntry],
        collapsed: bool,
        kind: LinkSectionKind,
        include_header: bool,
        view_top: f32,
        view_bottom: f32,
        y_cursor: &mut f32,
        pending_spacer: &mut f32,
        spacer_seq: &mut usize,
        out: &mut Vec<AnyElement>,
        theme: &Theme,
        cx: &Context<Self>,
    ) {
        if include_header {
            let item_top = *y_cursor;
            let item_bottom = item_top + SECTION_HEADER_STRIDE;
            *y_cursor = item_bottom;
            if item_bottom >= view_top && item_top <= view_bottom {
                flush_spacer(section_id, spacer_seq, pending_spacer, out);
                out.push(self.render_section_header(
                    section_id,
                    title,
                    items.len(),
                    collapsed,
                    kind,
                    theme,
                    cx,
                ));
            } else {
                *pending_spacer += SECTION_HEADER_STRIDE;
            }
        }

        if collapsed {
            return;
        }

        if items.is_empty() {
            let item_top = *y_cursor;
            let item_bottom = item_top + EMPTY_ROW_STRIDE;
            *y_cursor = item_bottom;
            if item_bottom >= view_top && item_top <= view_bottom {
                flush_spacer(section_id, spacer_seq, pending_spacer, out);
                out.push(
                    div()
                        .h(px(EMPTY_ROW_H))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .pl(px(24.0))
                        .pr_2()
                        .text_xs()
                        .text_color(theme.text_muted)
                        .child(empty)
                        .into_any_element(),
                );
            } else {
                *pending_spacer += EMPTY_ROW_STRIDE;
            }
            return;
        }

        let rows_top = *y_cursor;
        let total = items.len();
        let rows_bottom = rows_top + total as f32 * LINK_ROW_STRIDE;
        *y_cursor = rows_bottom;

        if rows_bottom < view_top || rows_top > view_bottom {
            *pending_spacer += total as f32 * LINK_ROW_STRIDE;
            return;
        }

        let rel_start = ((view_top - rows_top).max(0.0) / LINK_ROW_STRIDE).floor() as usize;
        let rel_end = ((view_bottom - rows_top).max(0.0) / LINK_ROW_STRIDE)
            .ceil()
            .min(total as f32) as usize;
        let start = rel_start.min(total);
        let end = rel_end.clamp(start, total);

        *pending_spacer += start as f32 * LINK_ROW_STRIDE;
        if start < end {
            flush_spacer(section_id, spacer_seq, pending_spacer, out);
            for (offset, item) in items[start..end].iter().enumerate() {
                out.push(self.render_link_row(section_id, kind, start + offset, item, theme, cx));
            }
        }
        *pending_spacer += (total - end) as f32 * LINK_ROW_STRIDE;
    }

    fn section_height(items_len: usize, collapsed: bool, include_header: bool) -> f32 {
        let mut h = if include_header { SECTION_HEADER_STRIDE } else { 0.0 };
        if !collapsed {
            h += if items_len == 0 {
                EMPTY_ROW_STRIDE
            } else {
                items_len as f32 * LINK_ROW_STRIDE
            };
        }
        h
    }

    fn scroll_window_range(&self, total_height: f32) -> (f32, f32) {
        let viewport_h =
            f32::from(self.right_sidebar_scroll_handle.bounds().size.height).max(400.0);
        let max_offset = (total_height - viewport_h).max(0.0);
        let current_scroll_y =
            (-f32::from(self.right_sidebar_scroll_handle.offset().y)).clamp(0.0, max_offset);
        (
            (current_scroll_y - OVERSCAN_PX).max(0.0),
            current_scroll_y + viewport_h + OVERSCAN_PX,
        )
    }

    /// Renders a single outgoing, backlinks or image-links panel with collapsible list and virtualization.
    pub(super) fn render_link_panel(
        &self,
        kind: LinkSectionKind,
        theme: &Theme,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let items = match kind {
            LinkSectionKind::Backlinks => self.link_entries(true),
            LinkSectionKind::Outgoing => self.link_entries(false),
            LinkSectionKind::Images => self.image_link_entries(),
        };
        let collapsed = match kind {
            LinkSectionKind::Backlinks => self.outline.backlinks_collapsed,
            LinkSectionKind::Outgoing => self.outline.outgoing_collapsed,
            LinkSectionKind::Images => self.outline.images_collapsed,
        };
        let title = match kind {
            LinkSectionKind::Backlinks => self.t("app.more_options.backlinks"),
            LinkSectionKind::Outgoing => self.t("app.more_options.outgoing_links"),
            LinkSectionKind::Images => self.t("app.right_sidebar.images"),
        };
        let empty = match kind {
            LinkSectionKind::Backlinks => self.t("app.right_sidebar.no_backlinks"),
            LinkSectionKind::Outgoing => self.t("app.right_sidebar.no_links"),
            LinkSectionKind::Images => self.t("app.right_sidebar.no_images"),
        };
        let (id, track_id) = match kind {
            LinkSectionKind::Backlinks => {
                ("right-sidebar-backlinks", "right-sidebar-backlinks-scrollbar")
            }
            LinkSectionKind::Outgoing => {
                ("right-sidebar-outgoing", "right-sidebar-outgoing-scrollbar")
            }
            LinkSectionKind::Images => ("right-sidebar-images", "right-sidebar-images-scrollbar"),
        };

        let total_height = Self::section_height(items.len(), collapsed, false);
        let (view_top, view_bottom) = self.scroll_window_range(total_height);
        let mut y_cursor = 0.0;
        let mut pending_spacer = 0.0;
        let mut spacer_seq = 0;
        let mut children = Vec::new();

        self.push_virtualized_section(
            id,
            title.clone(),
            empty,
            &items,
            collapsed,
            kind,
            false,
            view_top,
            view_bottom,
            &mut y_cursor,
            &mut pending_spacer,
            &mut spacer_seq,
            &mut children,
            theme,
            cx,
        );
        flush_spacer(id, &mut spacer_seq, &mut pending_spacer, &mut children);

        let list = div()
            .id(gpui::ElementId::from(gpui::SharedString::from(format!(
                "{id}-scroll"
            ))))
            .track_scroll(&self.right_sidebar_scroll_handle)
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .gap(px(ROW_GAP))
            .pr(px(RIGHT_SCROLL_PADDING))
            .children(children);

        self.wrap_right_sidebar_panel(
            id,
            track_id,
            title,
            Some(items.len()),
            Some((kind, collapsed)),
            list.into_any_element(),
            theme,
            cx,
        )
    }

    /// Renders backlinks, outgoing links and image links stacked in one scrollable block with collapsible headers.
    pub(super) fn render_combined_link_panel(
        &self,
        theme: &Theme,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let backlinks = self.link_entries(true);
        let outgoing = self.link_entries(false);
        let images = self.image_link_entries();

        // Optional: skip sections that have no entries at all.
        let hide_empty = self.config.ui.hide_empty_link_sections;
        let show_backlinks = !hide_empty || !backlinks.is_empty();
        let show_outgoing = !hide_empty || !outgoing.is_empty();
        let show_images = !hide_empty || !images.is_empty();
        let any_shown = show_backlinks || show_outgoing || show_images;

        let gap1_h = if show_backlinks
            && !self.outline.backlinks_collapsed
            && (show_outgoing || show_images)
        {
            6.0
        } else {
            0.0
        };
        let gap2_h = if show_outgoing && !self.outline.outgoing_collapsed && show_images {
            6.0
        } else {
            0.0
        };
        let mut total_height = 0.0;
        if show_backlinks {
            total_height +=
                Self::section_height(backlinks.len(), self.outline.backlinks_collapsed, true);
        }
        total_height += gap1_h;
        if show_outgoing {
            total_height +=
                Self::section_height(outgoing.len(), self.outline.outgoing_collapsed, true);
        }
        total_height += gap2_h;
        if show_images {
            total_height +=
                Self::section_height(images.len(), self.outline.images_collapsed, true);
        }
        if !any_shown {
            total_height = EMPTY_ROW_STRIDE;
        }
        let (view_top, view_bottom) = self.scroll_window_range(total_height);
        let mut y_cursor = 0.0;
        let mut pending_spacer = 0.0;
        let mut spacer_seq = 0;
        let mut children = Vec::new();

        if !any_shown {
            // Every section is hidden: keep a single muted placeholder instead of a blank panel.
            children.push(
                div()
                    .h(px(EMPTY_ROW_H))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .pl(px(24.0))
                    .pr_2()
                    .text_xs()
                    .text_color(theme.text_muted)
                    .child(self.t("app.right_sidebar.no_links"))
                    .into_any_element(),
            );
        } else {
            if show_backlinks {
                self.push_virtualized_section(
                    "right-sidebar-combined-backlinks",
                    self.t("app.more_options.backlinks"),
                    self.t("app.right_sidebar.no_backlinks"),
                    &backlinks,
                    self.outline.backlinks_collapsed,
                    LinkSectionKind::Backlinks,
                    true,
                    view_top,
                    view_bottom,
                    &mut y_cursor,
                    &mut pending_spacer,
                    &mut spacer_seq,
                    &mut children,
                    theme,
                    cx,
                );
            }

            // Small visual separation between sections.
            if show_backlinks && !self.outline.backlinks_collapsed {
                pending_spacer += 6.0;
                y_cursor += 6.0;
            }

            if show_outgoing {
                self.push_virtualized_section(
                    "right-sidebar-combined-outgoing",
                    self.t("app.more_options.outgoing_links"),
                    self.t("app.right_sidebar.no_links"),
                    &outgoing,
                    self.outline.outgoing_collapsed,
                    LinkSectionKind::Outgoing,
                    true,
                    view_top,
                    view_bottom,
                    &mut y_cursor,
                    &mut pending_spacer,
                    &mut spacer_seq,
                    &mut children,
                    theme,
                    cx,
                );
            }

            if show_outgoing && !self.outline.outgoing_collapsed {
                pending_spacer += 6.0;
                y_cursor += 6.0;
            }

            if show_images {
                self.push_virtualized_section(
                    "right-sidebar-combined-images",
                    self.t("app.right_sidebar.images"),
                    self.t("app.right_sidebar.no_images"),
                    &images,
                    self.outline.images_collapsed,
                    LinkSectionKind::Images,
                    true,
                    view_top,
                    view_bottom,
                    &mut y_cursor,
                    &mut pending_spacer,
                    &mut spacer_seq,
                    &mut children,
                    theme,
                    cx,
                );
            }
        }
        flush_spacer(
            "right-sidebar-combined",
            &mut spacer_seq,
            &mut pending_spacer,
            &mut children,
        );

        let list = div()
            .id("right-sidebar-combined-links-scroll")
            .track_scroll(&self.right_sidebar_scroll_handle)
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .gap(px(ROW_GAP))
            .pr(px(RIGHT_SCROLL_PADDING))
            .children(children);

        self.wrap_right_sidebar_panel(
            "right-sidebar-combined-links",
            "right-sidebar-combined-links-scrollbar",
            self.t("app.right_sidebar.links"),
            None,
            None,
            list.into_any_element(),
            theme,
            cx,
        )
    }
}
