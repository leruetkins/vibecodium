//! Git-Graph canvas renderer and virtualized tree rows for `folder-hierarchy`.

use std::sync::Arc;

use gpui::{
    canvas, div, point, prelude::*, px, rgba, Context, MouseButton, PathBuilder, Pixels, Point,
    Rgba, SharedString, Window,
};

use crate::i18n::{t, t_args};
use crate::icons;
use crate::plugins::folder_hierarchy::{BuilderMode, EdgeState, COLOR_COUNT};
use crate::theme::Theme;
use crate::views::app_view::AppView;
use crate::views::scrollbar::{overlay_scrollbar, ScrollbarGeometry, ScrollbarStyle};

use super::{
    FolderCheckState, FolderDragLinkState, FolderHierarchyModalState, VisibleRow, VisibleRowKind,
    DOT_R, GRAPH_LEFT, LANE_STEP, RING_R, ROW_HEIGHT,
};

const LIGHT_GRAPH_COLORS: [u32; COLOR_COUNT] = [
    0xeab308ff, // Amber
    0x2563ebff, // Blue
    0xec4899ff, // Pink
    0x10b981ff, // Green
    0xf97316ff, // Orange
    0x14b8a6ff, // Teal
    0x8b5cf6ff, // Purple
];

const DARK_GRAPH_COLORS: [u32; COLOR_COUNT] = [
    0xfacc15ff, // Amber
    0x60a5faff, // Blue
    0xf472b6ff, // Pink
    0x34d399ff, // Green
    0xfb923cff, // Orange
    0x2dd4bfff, // Teal
    0xa78bfaff, // Purple
];

pub fn graph_lane_color(theme: &Theme, idx: usize) -> Rgba {
    let palette = if theme.is_dark {
        &DARK_GRAPH_COLORS
    } else {
        &LIGHT_GRAPH_COLORS
    };
    let hex = palette[idx % COLOR_COUNT];
    Rgba {
        r: ((hex >> 24) & 0xff) as f32 / 255.0,
        g: ((hex >> 16) & 0xff) as f32 / 255.0,
        b: ((hex >> 8) & 0xff) as f32 / 255.0,
        a: 1.0,
    }
}

pub fn removed_line_color(theme: &Theme) -> Rgba {
    if theme.is_dark {
        rgba(0xf87171ff)
    } else {
        rgba(0xef4444ff)
    }
}

pub fn status_new_bg(theme: &Theme) -> Rgba {
    if theme.is_dark {
        rgba(0x10b9812e)
    } else {
        rgba(0xdcfce7ff)
    }
}

pub fn status_new_fg(theme: &Theme) -> Rgba {
    if theme.is_dark {
        rgba(0x6ee7b7ff)
    } else {
        rgba(0x15803dff)
    }
}

pub fn status_linked_bg(theme: &Theme) -> Rgba {
    if theme.is_dark {
        rgba(0x3b82f62e)
    } else {
        rgba(0xdbeafeff)
    }
}

pub fn status_linked_fg(theme: &Theme) -> Rgba {
    if theme.is_dark {
        rgba(0x93c5fdff)
    } else {
        rgba(0x1d4ed8ff)
    }
}

pub fn status_part_bg(theme: &Theme) -> Rgba {
    if theme.is_dark {
        rgba(0xf973162e)
    } else {
        rgba(0xffedd5ff)
    }
}

pub fn status_part_fg(theme: &Theme) -> Rgba {
    if theme.is_dark {
        rgba(0xfdba74ff)
    } else {
        rgba(0xc2410cff)
    }
}

pub fn status_trash_bg(theme: &Theme) -> Rgba {
    if theme.is_dark {
        rgba(0xef44442e)
    } else {
        rgba(0xfee2e2ff)
    }
}

pub fn status_trash_fg(theme: &Theme) -> Rgba {
    if theme.is_dark {
        rgba(0xfca5a5ff)
    } else {
        rgba(0xb91c1cff)
    }
}

fn with_alpha(color: Rgba, alpha: f32) -> Rgba {
    Rgba {
        a: (color.a * alpha).clamp(0.0, 1.0),
        ..color
    }
}

fn append_circle(builder: &mut PathBuilder, center: Point<Pixels>, r: f32) {
    let r_px = px(r);
    let p0 = point(center.x + r_px, center.y);
    let p1 = point(center.x - r_px, center.y);
    builder.move_to(p0);
    builder.arc_to(point(r_px, r_px), px(0.0), false, true, p1);
    builder.arc_to(point(r_px, r_px), px(0.0), false, true, p0);
    builder.close();
}

fn sample_edge_polyline(sx: f32, sy: f32, tx: f32, ty: f32) -> Vec<(f32, f32)> {
    let dy = sy - ty;
    let curve_h = 12.0_f32.min((dy * 0.55).max(4.0));
    let knee_y = sy - curve_h;
    let mut pts = Vec::with_capacity(14);
    pts.push((tx, ty + RING_R * 0.75));
    if knee_y > ty + RING_R * 0.75 + 0.5 {
        pts.push((tx, knee_y));
    }
    let steps = 10usize;
    let p0 = (tx, knee_y);
    let p1 = (tx, sy);
    let p2 = (tx + (sx - tx) * 0.55, sy);
    let p3 = (sx, sy);
    for i in 1..=steps {
        let t = i as f32 / steps as f32;
        let u = 1.0 - t;
        let x = u * u * u * p0.0
            + 3.0 * u * u * t * p1.0
            + 3.0 * u * t * t * p2.0
            + t * t * t * p3.0;
        let y = u * u * u * p0.1
            + 3.0 * u * u * t * p1.1
            + 3.0 * u * t * t * p2.1
            + t * t * t * p3.1;
        pts.push((x, y));
    }
    pts
}

fn paint_solid_polyline(
    pts: &[(f32, f32)],
    width: f32,
    color: Rgba,
    ox: f32,
    oy: f32,
    window: &mut Window,
) {
    if pts.len() < 2 {
        return;
    }
    let mut builder = PathBuilder::stroke(px(width));
    builder.move_to(point(px(ox + pts[0].0), px(oy + pts[0].1)));
    for &(x, y) in &pts[1..] {
        builder.line_to(point(px(ox + x), px(oy + y)));
    }
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
}

fn paint_dashed_polyline(
    pts: &[(f32, f32)],
    width: f32,
    dash: f32,
    gap: f32,
    color: Rgba,
    ox: f32,
    oy: f32,
    window: &mut Window,
) {
    if pts.len() < 2 {
        return;
    }
    let mut builder = PathBuilder::stroke(px(width));
    let mut draw = true;
    let mut rem = dash;
    for win in pts.windows(2) {
        let (ax, ay) = win[0];
        let (bx, by) = win[1];
        let dx = bx - ax;
        let dy = by - ay;
        let len = dx.hypot(dy);
        if len < 0.01 {
            continue;
        }
        let ux = dx / len;
        let uy = dy / len;
        let mut pos = 0.0_f32;
        while pos < len {
            let step = rem.min(len - pos);
            if draw {
                builder.move_to(point(px(ox + ax + ux * pos), px(oy + ay + uy * pos)));
                builder.line_to(point(
                    px(ox + ax + ux * (pos + step)),
                    px(oy + ay + uy * (pos + step)),
                ));
            }
            pos += step;
            rem -= step;
            if rem <= 0.01 {
                draw = !draw;
                rem = if draw { dash } else { gap };
            }
        }
    }
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
}

pub fn render_tree_pane(
    state: &FolderHierarchyModalState,
    theme: &Theme,
    lang: &str,
    window: &Window,
    cx: &Context<AppView>,
) -> gpui::Stateful<gpui::Div> {
    let vp_h_raw = f32::from(state.tree_scroll_handle.bounds().size.height);
    let vp_h = if vp_h_raw > 20.0 { vp_h_raw } else { 520.0 };
    let total_h = state.visible_tree.total_height.max(ROW_HEIGHT);
    let max_offset = (total_h - vp_h).max(0.0);
    let scroll_y = (-f32::from(state.tree_scroll_handle.offset().y)).clamp(0.0, max_offset);
    let (visible_start, visible_end) = state.visible_tree.visible_range(scroll_y, vp_h);

    let top_spacer_h = visible_start
        .checked_sub(0)
        .and_then(|idx| state.visible_tree.rows.get(idx))
        .map(|r| r.top_y)
        .unwrap_or(0.0);
    let rendered_end_y = visible_end
        .checked_sub(1)
        .and_then(|idx| state.visible_tree.rows.get(idx))
        .map(|r| r.top_y + r.height)
        .unwrap_or(0.0);
    let bottom_spacer_h = (total_h - rendered_end_y).max(0.0);

    let mut list = div()
        .id("fh-tree-scroll-list")
        .track_scroll(&state.tree_scroll_handle)
        .flex()
        .flex_col()
        .w_full()
        .h_full()
        .overflow_y_scroll()
        .pr(px(14.0));

    if top_spacer_h > 0.0 {
        list = list.child(
            div()
                .id("fh-tree-top-spacer")
                .w_full()
                .h(px(top_spacer_h))
                .flex_shrink_0(),
        );
    }

    for (rel_idx, row) in state.visible_tree.rows[visible_start..visible_end]
        .iter()
        .enumerate()
    {
        let idx = visible_start + rel_idx;
        list = list.child(render_tree_row(idx, row, state, theme, lang, window, cx));
    }

    if bottom_spacer_h > 0.0 {
        list = list.child(
            div()
                .id("fh-tree-bottom-spacer")
                .w_full()
                .h(px(bottom_spacer_h))
                .flex_shrink_0(),
        );
    }

    // Arc-wrapped snapshot of visible graph geometry for the overlay canvas.
    let edges_arc = Arc::new(state.visible_tree.edges.clone());
    let rows_arc = Arc::new(
        state.visible_tree.rows[visible_start..visible_end]
            .iter()
            .map(|r| {
                let is_folder = matches!(r.kind, VisibleRowKind::Folder { .. });
                let is_show_more = matches!(r.kind, VisibleRowKind::ShowMore { .. });
                (
                    r.dot_x,
                    r.dot_y,
                    is_folder,
                    is_show_more,
                    r.target_color_idx,
                    r.dot_color_idx,
                    r.will_trash,
                )
            })
            .collect::<Vec<_>>(),
    );
    let mut highlight_spans: Vec<(f32, f32)> = Vec::new();
    for row in &state.visible_tree.rows[visible_start..visible_end] {
        if !row.row_highlight {
            continue;
        }
        let top = row.top_y;
        let bottom = row.top_y + row.height;
        if let Some((_, prev_bottom)) = highlight_spans.last_mut() {
            if (*prev_bottom - top).abs() < 0.5 {
                *prev_bottom = bottom;
                continue;
            }
        }
        highlight_spans.push((top, bottom));
    }
    let highlight_spans_arc = Arc::new(highlight_spans);
    let highlight_color = with_alpha(theme.accent, if theme.is_dark { 0.10 } else { 0.065 });
    let scroll_handle_for_bg = state.tree_scroll_handle.clone();

    let highlight_canvas = canvas(
        |_, _, _| {},
        move |bounds, _, window, _cx| {
            let list_bounds = scroll_handle_for_bg.bounds();
            let (ox, oy, vw, vh) = if f32::from(list_bounds.size.height) > 0.0 {
                (
                    f32::from(list_bounds.origin.x),
                    f32::from(list_bounds.origin.y),
                    f32::from(list_bounds.size.width),
                    f32::from(list_bounds.size.height),
                )
            } else {
                (
                    f32::from(bounds.origin.x),
                    f32::from(bounds.origin.y),
                    f32::from(bounds.size.width),
                    f32::from(bounds.size.height),
                )
            };
            let sy = (-f32::from(scroll_handle_for_bg.offset().y)).max(0.0);
            let scale = window.scale_factor().max(1.0);
            let snap = |val: f32| (val * scale).round() / scale;

            for &(top_y, bottom_y) in highlight_spans_arc.iter() {
                let y0 = (top_y - sy).max(0.0);
                let y1 = (bottom_y - sy).min(vh);
                if y1 <= y0 {
                    continue;
                }
                let py0 = snap(oy + y0);
                let py1 = snap(oy + y1);
                if py1 <= py0 {
                    continue;
                }
                window.paint_quad(gpui::fill(
                    gpui::Bounds::new(
                        point(px(ox), px(py0)),
                        gpui::size(px(vw), px(py1 - py0)),
                    ),
                    highlight_color,
                ));
            }
        },
    )
    .absolute()
    .inset_0();

    let drag_arc = Arc::new(state.drag_link.clone());
    let viewport_origin = state.tree_viewport_origin.clone();
    let scroll_handle_for_paint = state.tree_scroll_handle.clone();
    let theme_clone = theme.clone();

    let graph_canvas = canvas(
        |_, _, _| {},
        move |bounds, _, window, _cx| {
            let list_bounds = scroll_handle_for_paint.bounds();
            let (ox, oy) = if f32::from(list_bounds.size.height) > 0.0 {
                (
                    f32::from(list_bounds.origin.x),
                    f32::from(list_bounds.origin.y),
                )
            } else {
                (f32::from(bounds.origin.x), f32::from(bounds.origin.y))
            };
            let vh = f32::from(bounds.size.height);
            viewport_origin.set((ox, oy));

            let sy = (-f32::from(scroll_handle_for_paint.offset().y)).max(0.0);
            let clip_min = -40.0_f32;
            let clip_max = vh + 40.0;

            // Paint edges (Kept -> Removed -> New so new lines stay crisp on top).
            for pass in [EdgeState::Kept, EdgeState::Removed, EdgeState::New] {
                for edge in edges_arc.iter().filter(|e| e.state == pass) {
                    let y1 = edge.target_y - sy;
                    let y2 = edge.source_y - sy;
                    if y2.max(y1) < clip_min || y1.min(y2) > clip_max {
                        continue;
                    }
                    let pts = sample_edge_polyline(edge.source_x, y2, edge.target_x, y1);
                    match edge.state {
                        EdgeState::New => {
                            let col = graph_lane_color(&theme_clone, edge.color_idx);
                            paint_solid_polyline(&pts, 2.0, col, ox, oy, window);
                        }
                        EdgeState::Kept => {
                            let col = with_alpha(theme_clone.text_muted, 0.55);
                            paint_solid_polyline(&pts, 1.35, col, ox, oy, window);
                        }
                        EdgeState::Removed => {
                            let col = removed_line_color(&theme_clone);
                            paint_dashed_polyline(&pts, 1.75, 4.0, 3.0, col, ox, oy, window);
                        }
                    }
                }
            }

            // Paint folder rings and file dots for visible rows.
            let ring_bg = Rgba {
                a: 1.0,
                ..theme_clone.bg_card
            };
            for &(dx, dy, is_folder, is_show_more, target_col, dot_col, will_trash) in
                rows_arc.iter()
            {
                if is_show_more {
                    continue;
                }
                let cy = dy - sy;
                if cy < -16.0 || cy > vh + 16.0 {
                    continue;
                }
                let center = point(px(ox + dx), px(oy + cy));
                if is_folder {
                    let mut fill_b = PathBuilder::fill();
                    append_circle(&mut fill_b, center, RING_R - 1.0);
                    if let Ok(p) = fill_b.build() {
                        window.paint_path(p, ring_bg);
                    }
                    let stroke_col = if will_trash {
                        removed_line_color(&theme_clone)
                    } else if let Some(idx) = target_col.or(dot_col) {
                        graph_lane_color(&theme_clone, idx)
                    } else {
                        with_alpha(theme_clone.text_muted, 0.55)
                    };
                    let stroke_w = if target_col.is_some() || dot_col.is_some() || will_trash {
                        2.1
                    } else {
                        1.4
                    };
                    let mut ring_b = PathBuilder::stroke(px(stroke_w));
                    append_circle(&mut ring_b, center, RING_R);
                    if let Ok(p) = ring_b.build() {
                        window.paint_path(p, stroke_col);
                    }
                } else {
                    let col = if let Some(idx) = dot_col {
                        graph_lane_color(&theme_clone, idx)
                    } else {
                        with_alpha(theme_clone.text_muted, 0.5)
                    };
                    let mut dot_b = PathBuilder::fill();
                    append_circle(&mut dot_b, center, DOT_R);
                    if let Ok(p) = dot_b.build() {
                        window.paint_path(p, col);
                    }
                }
            }

            // Paint active drag-to-link preview line and highlighted drop ring.
            if let Some(ref drag) = *drag_arc {
                let sy0 = drag.origin_y - sy;
                let (end_x, end_y) = if let Some((_, tx, ty)) = drag.hovered_target_folder {
                    (tx, ty - sy)
                } else {
                    (drag.pointer_x, drag.pointer_y - sy)
                };
                let pts = vec![(drag.origin_x, sy0), (end_x, end_y)];
                paint_dashed_polyline(&pts, 2.2, 5.0, 3.0, theme_clone.accent, ox, oy, window);

                if let Some((_, tx, ty)) = drag.hovered_target_folder {
                    let mut ring_b = PathBuilder::stroke(px(2.4));
                    append_circle(&mut ring_b, point(px(ox + tx), px(oy + (ty - sy))), RING_R + 2.5);
                    if let Ok(p) = ring_b.build() {
                        window.paint_path(p, theme_clone.accent);
                    }
                }
            }
        },
    )
    .absolute()
    .inset_0();

    let style = ScrollbarStyle::default();
    let geom = ScrollbarGeometry::from_handle(&state.tree_scroll_handle, &style);

    div()
        .id("fh-tree-viewport-wrap")
        .relative()
        .flex_1()
        .min_h_0()
        .w_full()
        .bg(Rgba {
            a: 1.0,
            ..theme.bg_card
        })
        .border_1()
        .border_color(theme.border_subtle)
        .rounded_lg()
        .overflow_hidden()
        .when(state.drag_link.is_some(), |w| {
            w.cursor(gpui::CursorStyle::PointingHand)
        })
        .child(highlight_canvas)
        .child(list)
        .child(graph_canvas)
        .when_some(geom, |wrap, g| {
            let track_g = g;
            let thumb_g = g;
            wrap.child(overlay_scrollbar(
                "fh-tree-scrollbar",
                &g,
                &style,
                theme,
                state.tree_scroll_drag.active,
                cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    let pointer_y: f32 = event.position.y.into();
                    let target = track_g.offset_for_track_click(pointer_y);
                    if let Some(modal) = this.active_folder_hierarchy_state_mut() {
                        modal
                            .tree_scroll_handle
                            .set_offset(point(px(0.0), px(-target)));
                        modal.tree_scroll_drag.begin(pointer_y, target);
                    }
                    cx.notify();
                }),
                cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    if let Some(modal) = this.active_folder_hierarchy_state_mut() {
                        modal
                            .tree_scroll_drag
                            .begin(f32::from(event.position.y), thumb_g.scroll_y);
                    }
                    cx.notify();
                }),
            ))
        })
}

fn render_checkbox(
    checked: bool,
    partial: bool,
    theme: &Theme,
) -> gpui::Div {
    let filled = checked || partial;
    div()
        .w(px(15.0))
        .h(px(15.0))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(3.5))
        .border_1()
        .border_color(if filled { theme.accent } else { theme.border })
        .bg(if filled {
            theme.accent
        } else {
            rgba(0x00000000)
        })
        .when(checked, |b| {
            b.child(icons::icon(icons::ICON_CHECK, 10.5, theme.text_on_accent))
        })
        .when(!checked && partial, |b| {
            b.child(div().w(px(7.0)).h(px(1.8)).rounded_full().bg(theme.text_on_accent))
        })
}

fn render_pill(label: String, bg: Rgba, fg: Rgba) -> gpui::Div {
    div()
        .px(px(6.0))
        .py(px(1.0))
        .rounded(px(999.0))
        .bg(bg)
        .text_size(px(10.5))
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(fg)
        .whitespace_nowrap()
        .flex_shrink_0()
        .child(label)
}

#[allow(clippy::too_many_arguments)]
fn render_tree_row(
    idx: usize,
    row: &VisibleRow,
    state: &FolderHierarchyModalState,
    theme: &Theme,
    lang: &str,
    _window: &Window,
    cx: &Context<AppView>,
) -> gpui::Stateful<gpui::Div> {
    let row_id: SharedString = format!("fh-tree-row-{idx}").into();
    let is_drop_hovered = match (&state.drag_link, &row.kind) {
        (Some(drag), VisibleRowKind::Folder { path, .. }) => drag
            .hovered_target_folder
            .as_ref()
            .is_some_and(|(p, _, _)| p == path),
        _ => false,
    };
    let row_bg = if is_drop_hovered {
        with_alpha(theme.accent, 0.16)
    } else {
        rgba(0x00000000)
    };

    match &row.kind {
        VisibleRowKind::ShowMore {
            folder_path,
            hidden_count,
        } => {
            let f_path = folder_path.clone();
            let indent = (GRAPH_LEFT + (row.depth as f32) * LANE_STEP + 10.0).max(16.0);
            div()
                .id(row_id)
                .w_full()
                .h(px(row.height))
                .flex_shrink_0()
                .flex()
                .flex_row()
                .items_center()
                .pl(px(indent))
                .cursor_pointer()
                .hover(|h| h.bg(theme.bg_hover))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.with_folder_hierarchy_mut(|modal, wiki, lang| {
                            let cur = modal
                                .selection
                                .file_limits
                                .get(&f_path)
                                .copied()
                                .unwrap_or(super::DEFAULT_FILE_LIMIT);
                            modal.selection.file_limits.insert(f_path.clone(), cur + 80);
                            modal.recompute(wiki, lang);
                        });
                        cx.notify();
                    }),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(theme.accent)
                        .child(format!("+ {hidden_count} …")),
                )
        }
        VisibleRowKind::Folder {
            path,
            name,
            note_path,
            expanded,
            is_root,
            check_state,
            files_total,
            sel_folders,
            total_folders,
            sel_files,
            total_files,
            inside_new_notes,
            inside_changed,
            inside_removed,
            inside_plus,
            inside_minus,
            manual_target,
            outside_new,
            outside_kept,
            outside_removed,
        } => {
            let dot_pad = (row.dot_x - 9.0).max(2.0);
            let f_path_expand = path.clone();
            let f_path_row_expand = path.clone();
            let f_path_check = path.clone();
            let f_path_drag = path.clone();
            let f_note_drag = note_path.clone();
            let f_note_reset = note_path.clone();
            let f_note_unlink = note_path.clone();
            let f_path_unlink = path.clone();
            let drag_ox = row.dot_x;
            let drag_oy = row.dot_y;

            let can_drag = state.mode == BuilderMode::Build && !*is_root;
            let is_expanded = *expanded;
            let next_checked = *check_state != FolderCheckState::Checked;

            // Right-side metadata + status pill + unlink pill
            let mut right_meta = div().flex().flex_row().items_center().gap_1p5().flex_shrink_0();

            if *sel_folders > 0 || *sel_files > 0 {
                right_meta = right_meta.child(
                    div()
                        .text_size(px(10.5))
                        .text_color(theme.accent)
                        .whitespace_nowrap()
                        .child(t_args(
                            "folder_hierarchy.modal.meta_selected",
                            lang,
                            &[
                                ("folders", &sel_folders.to_string()),
                                ("total_folders", &total_folders.to_string()),
                                ("files", &sel_files.to_string()),
                                ("total_files", &total_files.to_string()),
                            ],
                        )),
                );
                if !state.selection.selected.contains(path)
                    || state.selection.open_targets.contains(path)
                {
                    right_meta = right_meta.child(
                        div()
                            .text_size(px(10.5))
                            .text_color(status_part_fg(theme))
                            .whitespace_nowrap()
                            .child(t("folder_hierarchy.modal.meta_folder_unchecked", lang)),
                    );
                }
            } else {
                right_meta = right_meta.child(
                    div()
                        .text_size(px(10.5))
                        .text_color(theme.text_muted)
                        .whitespace_nowrap()
                        .child(format!("{files_total}")),
                );
            }

            if let Some(ref man) = manual_target {
                let target_short = man.rsplit('/').next().unwrap_or(man);
                right_meta = right_meta.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_1()
                        .px(px(5.0))
                        .py(px(1.0))
                        .rounded(px(4.0))
                        .bg(with_alpha(theme.accent, 0.14))
                        .text_size(px(10.5))
                        .text_color(theme.accent)
                        .child(t_args(
                            "folder_hierarchy.modal.manual_target",
                            lang,
                            &[("target", target_short)],
                        ))
                        .child(
                            div()
                                .id(SharedString::from(format!("fh-reset-manual-f-{idx}")))
                                .cursor_pointer()
                                .px(px(2.0))
                                .hover(|h| h.text_color(theme.text_primary))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.with_folder_hierarchy_mut(|modal, wiki, lang| {
                                            modal.selection.overrides.remove(&f_note_reset);
                                            modal.recompute(wiki, lang);
                                        });
                                        cx.notify();
                                    }),
                                )
                                .child("×"),
                        ),
                );
            }

            if let Some(ref reason) = row.conflict_msg {
                let pill = render_pill(
                    t("folder_hierarchy.modal.pill_conflict", lang),
                    status_trash_bg(theme),
                    status_trash_fg(theme),
                );
                let _ = reason;
                right_meta = right_meta.child(pill);
            } else if row.will_trash {
                right_meta = right_meta.child(render_pill(
                    t("folder_hierarchy.modal.pill_trash", lang),
                    status_trash_bg(theme),
                    status_trash_fg(theme),
                ));
            } else if row.will_create {
                right_meta = right_meta.child(render_pill(
                    t("folder_hierarchy.modal.pill_will_create", lang),
                    status_new_bg(theme),
                    status_new_fg(theme),
                ));
            } else if !state.existing_files.contains(note_path) {
                right_meta = right_meta.child(render_pill(
                    t("folder_hierarchy.modal.pill_create_note", lang),
                    status_new_bg(theme),
                    status_new_fg(theme),
                ));
            } else if row.total_direct_items_in_folder == 0 && !row.was_linked_before {
                right_meta = right_meta.child(render_pill(
                    t("folder_hierarchy.modal.pill_unlinked", lang),
                    theme.bg_hover,
                    theme.text_muted,
                ));
            } else if row.linked_count_in_folder == row.total_direct_items_in_folder
                && (row.linked_count_in_folder > 0 || row.was_linked_before)
            {
                right_meta = right_meta.child(render_pill(
                    t("folder_hierarchy.modal.pill_linked", lang),
                    status_linked_bg(theme),
                    status_linked_fg(theme),
                ));
            } else if row.linked_count_in_folder > 0 {
                right_meta = right_meta.child(render_pill(
                    t_args(
                        "folder_hierarchy.modal.pill_linked_part",
                        lang,
                        &[
                            ("done", &row.linked_count_in_folder.to_string()),
                            ("total", &row.total_direct_items_in_folder.to_string()),
                        ],
                    ),
                    status_part_bg(theme),
                    status_part_fg(theme),
                ));
            } else {
                right_meta = right_meta.child(render_pill(
                    t("folder_hierarchy.modal.pill_unlinked", lang),
                    theme.bg_hover,
                    theme.text_muted,
                ));
            }

            if *outside_new > 0 {
                right_meta = right_meta.child(render_pill(
                    t_args(
                        "folder_hierarchy.modal.outside_new",
                        lang,
                        &[("count", &outside_new.to_string())],
                    ),
                    status_new_bg(theme),
                    status_new_fg(theme),
                ));
            }
            if *outside_kept > 0 {
                right_meta = right_meta.child(render_pill(
                    t_args(
                        "folder_hierarchy.modal.outside_kept",
                        lang,
                        &[("count", &outside_kept.to_string())],
                    ),
                    theme.bg_hover,
                    theme.text_muted,
                ));
            }
            if *outside_removed > 0 {
                right_meta = right_meta.child(render_pill(
                    t_args(
                        "folder_hierarchy.modal.outside_removed",
                        lang,
                        &[("count", &outside_removed.to_string())],
                    ),
                    status_trash_bg(theme),
                    status_trash_fg(theme),
                ));
            }

            // Unlink / keep action pill for folders with existing links (non-root)
            if state.mode == BuilderMode::Build && !*is_root && row.was_linked_before {
                let unlinked_now = row.will_unlink;
                let pill_label = if unlinked_now {
                    t("folder_hierarchy.modal.keep_btn", lang)
                } else {
                    t("folder_hierarchy.modal.unlink_btn", lang)
                };
                right_meta = right_meta.child(
                    div()
                        .id(SharedString::from(format!("fh-unlink-f-{idx}")))
                        .px(px(6.0))
                        .py(px(1.0))
                        .rounded(px(999.0))
                        .border_1()
                        .border_color(if unlinked_now {
                            theme.accent
                        } else {
                            theme.border
                        })
                        .bg(theme.bg_card)
                        .text_size(px(10.5))
                        .text_color(if unlinked_now {
                            theme.accent
                        } else {
                            theme.text_secondary
                        })
                        .cursor_pointer()
                        .hover(|h| h.bg(theme.bg_hover))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.with_folder_hierarchy_mut(|modal, wiki, lang| {
                                    if modal.selection.unlink.contains(&f_note_unlink) {
                                        modal.selection.unlink.remove(&f_note_unlink);
                                        modal.selection.set_folder(
                                            &f_path_unlink,
                                            true,
                                            &modal.journal,
                                            &modal.existing_files,
                                        );
                                    } else {
                                        modal.selection.set_folder(
                                            &f_path_unlink,
                                            false,
                                            &modal.journal,
                                            &modal.existing_files,
                                        );
                                    }
                                    modal.recompute(wiki, lang);
                                });
                                cx.notify();
                            }),
                        )
                        .child(pill_label),
                );
            }

            let top_line = div()
                .w_full()
                .h(px(ROW_HEIGHT))
                .flex_shrink_0()
                .flex()
                .flex_row()
                .items_center()
                .pl(px(dot_pad))
                .pr(px(6.0))
                .gap_0p5()
                // 1. Dot / drag handle hotspot
                .child(
                    div()
                        .id(SharedString::from(format!("fh-dot-f-{idx}")))
                        .w(px(18.0))
                        .h(px(24.0))
                        .flex_shrink_0()
                        .when(can_drag, |d| {
                            d.cursor(gpui::CursorStyle::PointingHand)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                                    cx.stop_propagation();
                                    let wx = f32::from(event.position.x);
                                    let wy = f32::from(event.position.y);
                                    if let Some(modal) = this.active_folder_hierarchy_state_mut() {
                                        modal.drag_link = Some(FolderDragLinkState {
                                            source_folder: f_path_drag.clone(),
                                            source_path: f_note_drag.clone(),
                                            is_folder: true,
                                            origin_x: drag_ox,
                                            origin_y: drag_oy,
                                            pointer_x: drag_ox,
                                            pointer_y: drag_oy,
                                            window_x: wx,
                                            window_y: wy,
                                            hovered_target_folder: None,
                                            autoscroll_spawned: false,
                                        });
                                        modal.update_drag_target(wx, wy);
                                    }
                                    window.set_custom_drag_cursor_style(
                                        Some(gpui::CursorStyle::PointingHand),
                                        cx,
                                    );
                                    this.start_folder_hierarchy_drag_autoscroll(cx);
                                    cx.notify();
                                }),
                            )
                        }),
                )
                // 2. Chevron toggle
                .child(
                    div()
                        .id(SharedString::from(format!("fh-exp-{idx}")))
                        .w(px(14.0))
                        .h(px(20.0))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.with_folder_hierarchy_mut(|modal, wiki, lang| {
                                    modal.selection.set_expanded(&f_path_expand, !is_expanded);
                                    modal.recompute(wiki, lang);
                                });
                                cx.notify();
                            }),
                        )
                        .child(icons::icon(
                            if *expanded {
                                icons::ICON_CHEVRON_DOWN
                            } else {
                                icons::ICON_CHEVRON_RIGHT
                            },
                            11.0,
                            theme.text_muted,
                        )),
                )
                // 3. Folder icon
                .child(icons::icon(
                    if *expanded {
                        icons::ICON_FOLDER_OPEN
                    } else {
                        icons::ICON_FOLDER
                    },
                    14.0,
                    theme.text_secondary,
                ))
                // 4. Tri-state Checkbox (Alt+click = folder + direct files only)
                .child(
                    div()
                        .id(SharedString::from(format!("fh-chk-f-{idx}")))
                        .p(px(2.0))
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                                cx.stop_propagation();
                                this.with_folder_hierarchy_mut(|modal, wiki, lang| {
                                    let deep = !event.modifiers.alt;
                                    modal.selection.set_branch(
                                        &f_path_check,
                                        next_checked,
                                        deep,
                                        &modal.journal,
                                        &modal.existing_files,
                                    );
                                    modal.recompute(wiki, lang);
                                });
                                cx.notify();
                            }),
                        )
                        .child(render_checkbox(
                            *check_state == FolderCheckState::Checked,
                            *check_state == FolderCheckState::Partial,
                            theme,
                        )),
                )
                // 5. Folder Name
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(px(12.5))
                        .font_weight(if *is_root {
                            gpui::FontWeight::SEMIBOLD
                        } else {
                            gpui::FontWeight::MEDIUM
                        })
                        .text_color(theme.text_primary)
                        .child(if *is_root && state.scope_rel.is_empty() {
                            String::new()
                        } else {
                            name.clone()
                        }),
                )
                .child(right_meta);

            let has_subline = row.height > ROW_HEIGHT + 1.0;

            div()
                .id(row_id)
                .w_full()
                .h(px(row.height))
                .flex_shrink_0()
                .flex()
                .flex_col()
                .bg(row_bg)
                .cursor(gpui::CursorStyle::PointingHand)
                .hover(|h| h.bg(theme.bg_hover))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.with_folder_hierarchy_mut(|modal, wiki, lang| {
                            modal
                                .selection
                                .set_expanded(&f_path_row_expand, !is_expanded);
                            modal.recompute(wiki, lang);
                        });
                        cx.notify();
                    }),
                )
                .child(top_line)
                .when(has_subline, |r| {
                    let mut parts: Vec<String> = Vec::new();
                    if *inside_new_notes > 0 {
                        parts.push(t_args(
                            "folder_hierarchy.modal.summary_new_notes",
                            lang,
                            &[("count", &inside_new_notes.to_string())],
                        ));
                    }
                    if *inside_changed > 0 {
                        parts.push(t_args(
                            "folder_hierarchy.modal.summary_changed",
                            lang,
                            &[("count", &inside_changed.to_string())],
                        ));
                    }
                    if *inside_removed > 0 {
                        parts.push(t_args(
                            "folder_hierarchy.modal.summary_removed",
                            lang,
                            &[("count", &inside_removed.to_string())],
                        ));
                    }
                    if *inside_plus > 0 {
                        parts.push(t_args(
                            "folder_hierarchy.modal.summary_edges_plus",
                            lang,
                            &[("count", &inside_plus.to_string())],
                        ));
                    }
                    if *inside_minus > 0 {
                        parts.push(t_args(
                            "folder_hierarchy.modal.summary_edges_minus",
                            lang,
                            &[("count", &inside_minus.to_string())],
                        ));
                    }
                    r.child(
                        div()
                            .h(px(row.height - ROW_HEIGHT))
                            .flex_shrink_0()
                            .pl(px(dot_pad + 34.0))
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1p5()
                            .text_size(px(10.5))
                            .text_color(theme.text_muted)
                            .child(t("folder_hierarchy.modal.summary_inside", lang))
                            .child(parts.join(" · ")),
                    )
                })
        }
        VisibleRowKind::File {
            folder_path,
            file_path,
            name,
            checked,
            manual_target,
            outside_new,
            outside_kept,
            outside_removed,
        } => {
            let dot_pad = (row.dot_x - 9.0).max(2.0);
            let fp_check = file_path.clone();
            let dir_check = folder_path.clone();
            let fp_drag = file_path.clone();
            let dir_drag = folder_path.clone();
            let fp_reset = file_path.clone();
            let fp_unlink = file_path.clone();
            let dir_unlink = folder_path.clone();
            let drag_ox = row.dot_x;
            let drag_oy = row.dot_y;
            let can_drag = state.mode == BuilderMode::Build;

            let mut right_meta = div().flex().flex_row().items_center().gap_1p5().flex_shrink_0();

            if let Some(ref man) = manual_target {
                let target_short = man.rsplit('/').next().unwrap_or(man);
                right_meta = right_meta.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_1()
                        .px(px(5.0))
                        .py(px(1.0))
                        .rounded(px(4.0))
                        .bg(with_alpha(theme.accent, 0.14))
                        .text_size(px(10.5))
                        .text_color(theme.accent)
                        .child(t_args(
                            "folder_hierarchy.modal.manual_target",
                            lang,
                            &[("target", target_short)],
                        ))
                        .child(
                            div()
                                .id(SharedString::from(format!("fh-reset-manual-n-{idx}")))
                                .cursor_pointer()
                                .px(px(2.0))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.with_folder_hierarchy_mut(|modal, wiki, lang| {
                                            modal.selection.overrides.remove(&fp_reset);
                                            modal.recompute(wiki, lang);
                                        });
                                        cx.notify();
                                    }),
                                )
                                .child("×"),
                        ),
                );
            }

            if row.conflict_msg.is_some() {
                right_meta = right_meta.child(render_pill(
                    t("folder_hierarchy.modal.pill_conflict", lang),
                    status_trash_bg(theme),
                    status_trash_fg(theme),
                ));
            } else if row.is_linked {
                right_meta = right_meta.child(render_pill(
                    t("folder_hierarchy.modal.pill_file_linked", lang),
                    status_linked_bg(theme),
                    status_linked_fg(theme),
                ));
            }

            if *outside_new > 0 {
                right_meta = right_meta.child(render_pill(
                    t_args(
                        "folder_hierarchy.modal.outside_new",
                        lang,
                        &[("count", &outside_new.to_string())],
                    ),
                    status_new_bg(theme),
                    status_new_fg(theme),
                ));
            }
            if *outside_kept > 0 {
                right_meta = right_meta.child(render_pill(
                    t_args(
                        "folder_hierarchy.modal.outside_kept",
                        lang,
                        &[("count", &outside_kept.to_string())],
                    ),
                    theme.bg_hover,
                    theme.text_muted,
                ));
            }
            if *outside_removed > 0 {
                right_meta = right_meta.child(render_pill(
                    t_args(
                        "folder_hierarchy.modal.outside_removed",
                        lang,
                        &[("count", &outside_removed.to_string())],
                    ),
                    status_trash_bg(theme),
                    status_trash_fg(theme),
                ));
            }

            if state.mode == BuilderMode::Build && row.was_linked_before {
                let unlinked_now = row.will_unlink;
                let pill_label = if unlinked_now {
                    t("folder_hierarchy.modal.keep_btn", lang)
                } else {
                    t("folder_hierarchy.modal.unlink_btn", lang)
                };
                right_meta = right_meta.child(
                    div()
                        .id(SharedString::from(format!("fh-unlink-n-{idx}")))
                        .px(px(6.0))
                        .py(px(1.0))
                        .rounded(px(999.0))
                        .border_1()
                        .border_color(if unlinked_now {
                            theme.accent
                        } else {
                            theme.border
                        })
                        .bg(theme.bg_card)
                        .text_size(px(10.5))
                        .text_color(if unlinked_now {
                            theme.accent
                        } else {
                            theme.text_secondary
                        })
                        .cursor_pointer()
                        .hover(|h| h.bg(theme.bg_hover))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.with_folder_hierarchy_mut(|modal, wiki, lang| {
                                    modal.selection.set_file(
                                        &dir_unlink,
                                        &fp_unlink,
                                        unlinked_now,
                                        &modal.journal,
                                        &modal.existing_files,
                                    );
                                    modal.recompute(wiki, lang);
                                });
                                cx.notify();
                            }),
                        )
                        .child(pill_label),
                );
            }

            let is_checked = *checked;
            let is_dragging = state.drag_link.is_some();
            div()
                .id(row_id)
                .w_full()
                .h(px(row.height))
                .flex_shrink_0()
                .flex()
                .flex_row()
                .items_center()
                .pl(px(dot_pad))
                .pr(px(6.0))
                .gap_0p5()
                .bg(row_bg)
                .when(is_dragging, |r| r.cursor(gpui::CursorStyle::PointingHand))
                .hover(|h| h.bg(theme.bg_hover))
                .child(
                    div()
                        .id(SharedString::from(format!("fh-dot-n-{idx}")))
                        .w(px(18.0))
                        .h(px(24.0))
                        .flex_shrink_0()
                        .when(can_drag, |d| {
                            d.cursor(gpui::CursorStyle::PointingHand)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                                    cx.stop_propagation();
                                    let wx = f32::from(event.position.x);
                                    let wy = f32::from(event.position.y);
                                    if let Some(modal) = this.active_folder_hierarchy_state_mut() {
                                        modal.drag_link = Some(FolderDragLinkState {
                                            source_folder: dir_drag.clone(),
                                            source_path: fp_drag.clone(),
                                            is_folder: false,
                                            origin_x: drag_ox,
                                            origin_y: drag_oy,
                                            pointer_x: drag_ox,
                                            pointer_y: drag_oy,
                                            window_x: wx,
                                            window_y: wy,
                                            hovered_target_folder: None,
                                            autoscroll_spawned: false,
                                        });
                                        modal.update_drag_target(wx, wy);
                                    }
                                    window.set_custom_drag_cursor_style(
                                        Some(gpui::CursorStyle::PointingHand),
                                        cx,
                                    );
                                    this.start_folder_hierarchy_drag_autoscroll(cx);
                                    cx.notify();
                                }),
                            )
                        }),
                )
                .child(icons::icon(icons::ICON_FILE_TEXT, 13.0, theme.text_muted))
                .child(
                    div()
                        .id(SharedString::from(format!("fh-chk-n-{idx}")))
                        .p(px(2.0))
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.with_folder_hierarchy_mut(|modal, wiki, lang| {
                                    modal.selection.set_file(
                                        &dir_check,
                                        &fp_check,
                                        !is_checked,
                                        &modal.journal,
                                        &modal.existing_files,
                                    );
                                    modal.recompute(wiki, lang);
                                });
                                cx.notify();
                            }),
                        )
                        .child(render_checkbox(is_checked, false, theme)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(px(12.5))
                        .text_color(theme.text_primary)
                        .child(name.clone()),
                )
                .child(right_meta)
        }
    }
}
