//! Batched GPUI canvas renderer for the Graph View.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use gpui::{point, px, Bounds, PathBuilder, Pixels, Point, Rgba, SharedString, Styled, TextRun, Window};

use crate::graph::{HOVER_DIM, MAX_LABELS, MAX_RENDER_NODES, NodeKind};
use crate::theme::Theme;

use super::{DASH_GAP_PX, DASH_LENGTH_PX, GraphSearchState, GraphViewState};

pub(crate) fn label_alpha_for_scale(scale: f32) -> f32 {
    if scale <= 0.0 {
        return 0.0;
    }
    // Keep labels visible down to ~15% zoom, fading smoothly only when nodes become tiny dots.
    (scale.log2() + 2.8).clamp(0.0, 1.0)
}

pub(crate) fn label_font_metrics(node_size: f32, scale: f32) -> (f32, f32) {
    let font_scale = if scale < 1.0 {
        scale.sqrt().clamp(0.55, 1.0)
    } else {
        1.0
    };
    let font_size = (12.0 + node_size * 0.15) * font_scale;
    let gap = 5.0 * font_scale;
    (font_size, gap)
}

/// Native quarter-pixel label font sizes keep glyphs crisp at each step while
/// bounding the set of sizes the glyph atlas has to cache.
const LABEL_FONT_STEPS_PER_PX: f32 = 4.0;

/// Quantizes `desired` to a quarter-pixel font size and returns it together with
/// the `size_bucket` key used by the shaped-label cache.
pub(super) fn quantize_label_font_size(desired: f32, min: f32) -> (f32, u8) {
    let font_size =
        ((desired * LABEL_FONT_STEPS_PER_PX).round() / LABEL_FONT_STEPS_PER_PX).max(min);
    let size_bucket = (font_size * LABEL_FONT_STEPS_PER_PX)
        .round()
        .clamp(1.0, 255.0) as u8;
    (font_size, size_bucket)
}

const TRANSITION_BUCKETS: usize = 21;

fn edge_alpha_for_scale(scale: f32) -> f32 {
    if scale <= 0.0 {
        return 0.45;
    }
    (scale.log2() * 0.25 + 1.0).clamp(0.45, 1.0)
}

pub(super) fn with_alpha(color: Rgba, alpha: f32) -> Rgba {
    Rgba {
        a: (color.a * alpha).clamp(0.0, 1.0),
        ..color
    }
}

pub(super) fn lerp_color(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let t = t.clamp(0.0, 1.0);
    Rgba {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: a.a + (b.a - a.a) * t,
    }
}

fn bucket_for_vis(vis: f32) -> usize {
    let norm = ((vis - HOVER_DIM) / (1.0 - HOVER_DIM)).clamp(0.0, 1.0);
    (norm * (TRANSITION_BUCKETS - 1) as f32).round() as usize
}

fn vis_for_bucket(bucket: usize) -> f32 {
    let t = bucket as f32 / (TRANSITION_BUCKETS - 1) as f32;
    HOVER_DIM + (1.0 - HOVER_DIM) * t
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

/// Vertex count for a filled circle. Nodes are tiny at typical graph zoom, so
/// a low-segment polygon looks identical to a curve but avoids lyon curve
/// flattening and fill tessellation for every node on every frame.
fn circle_segments(r: f32) -> usize {
    if r <= 2.0 {
        6
    } else if r <= 5.0 {
        8
    } else if r <= 10.0 {
        12
    } else if r <= 24.0 {
        16
    } else {
        24
    }
}

pub(super) fn build_circles_path(circles: &[(Point<Pixels>, f32)]) -> Option<gpui::Path<Pixels>> {
    let mut path: Option<gpui::Path<Pixels>> = None;
    for &(center, r) in circles {
        if r <= 0.1 {
            continue;
        }
        let cx: f32 = center.x.into();
        let cy: f32 = center.y.into();
        let segments = circle_segments(r);
        let step = std::f32::consts::TAU / segments as f32;
        let first = point(px(cx + r), px(cy));
        let path = path.get_or_insert_with(|| gpui::Path::new(first));
        let mut prev = first;
        for i in 1..=segments {
            let cur = if i == segments {
                first
            } else {
                let (sin, cos) = (step * i as f32).sin_cos();
                point(px(cx + r * cos), px(cy + r * sin))
            };
            path.push_triangle(
                (center, prev, cur),
                (point(0., 1.), point(0., 1.), point(0., 1.)),
            );
            prev = cur;
        }
    }
    path
}

pub(super) fn build_edges_path(
    edges: &[(Point<Pixels>, Point<Pixels>)],
    stroke_width: f32,
) -> Option<gpui::Path<Pixels>> {
    if edges.is_empty() || stroke_width <= 0.0 {
        return None;
    }
    let mut builder = PathBuilder::stroke(px(stroke_width));
    for &(a, b) in edges {
        builder.move_to(a);
        builder.line_to(b);
    }
    builder.build().ok()
}

/// Splits each edge into dash segments marching from `a` toward `b` as
/// `phase` advances, producing a "marching ants" animation.
pub(super) fn build_dash_segments(
    edges: &[(Point<Pixels>, Point<Pixels>)],
    dash: f32,
    gap: f32,
    phase: f32,
) -> Vec<(Point<Pixels>, Point<Pixels>)> {
    let period = (dash + gap).max(1.0);
    let mut segments = Vec::new();
    for &(a, b) in edges {
        let ax: f32 = a.x.into();
        let ay: f32 = a.y.into();
        let bx: f32 = b.x.into();
        let by: f32 = b.y.into();
        let dx = bx - ax;
        let dy = by - ay;
        let len = dx.hypot(dy);
        if len < 1.0 {
            continue;
        }
        let ux = dx / len;
        let uy = dy / len;
        let mut t = phase % period - period;
        while t < len {
            let s0 = t.max(0.0);
            let s1 = (t + dash).min(len);
            if s1 - s0 > 0.5 {
                segments.push((
                    point(px(ax + ux * s0), px(ay + uy * s0)),
                    point(px(ax + ux * s1), px(ay + uy * s1)),
                ));
            }
            t += period;
        }
    }
    segments
}

pub(super) fn build_ring_path(center: Point<Pixels>, radius: f32, stroke_width: f32) -> Option<gpui::Path<Pixels>> {
    if radius <= 0.1 {
        return None;
    }
    let mut builder = PathBuilder::stroke(px(stroke_width));
    append_circle(&mut builder, center, radius);
    builder.build().ok()
}

pub(super) fn build_arrow_head_path(from: (f32, f32), to: (f32, f32), size: f32) -> Option<gpui::Path<Pixels>> {
    let dx = to.0 - from.0;
    let dy = to.1 - from.1;
    let len = dx.hypot(dy);
    if len < 1.0 {
        return None;
    }
    let ux = dx / len;
    let uy = dy / len;
    let px_n = -uy;
    let py_n = ux;
    let back_x = to.0 - ux * size;
    let back_y = to.1 - uy * size;
    let half_w = size * 0.48;
    let mut builder = PathBuilder::fill();
    builder.move_to(point(px(to.0), px(to.1)));
    builder.line_to(point(px(back_x + px_n * half_w), px(back_y + py_n * half_w)));
    builder.line_to(point(px(back_x - px_n * half_w), px(back_y - py_n * half_w)));
    builder.close();
    builder.build().ok()
}

/// Pushes one filled arrow outline running parallel to edge `(a, b)`, offset
/// to the side of the line. A one-way link gets a head on the target end; a
/// two-way link gets heads on both ends of the same arrow.
pub(crate) fn push_direction_markers(
    out: &mut Vec<Vec<Point<Pixels>>>,
    screen_pts: &[Point<Pixels>],
    a: u32,
    b: u32,
    a_to_b: bool,
    b_to_a: bool,
) {
    let (Some(pa), Some(pb)) = (screen_pts.get(a as usize), screen_pts.get(b as usize)) else {
        return;
    };
    let ax = f32::from(pa.x);
    let ay = f32::from(pa.y);
    let bx = f32::from(pb.x);
    let by = f32::from(pb.y);
    let dx = bx - ax;
    let dy = by - ay;
    let len = dx.hypot(dy);
    if len < 28.0 {
        return;
    }
    let u = (dx / len, dy / len);
    let n = (-u.1, u.0);
    let offset = 6.0;
    let center = (
        (ax + bx) * 0.5 + n.0 * offset,
        (ay + by) * 0.5 + n.1 * offset,
    );
    let map = |along: f32, over: f32| {
        point(
            px(center.0 + u.0 * along + n.0 * over),
            px(center.1 + u.1 * along + n.1 * over),
        )
    };
    // Local frame: `along` runs from the tail (-7) to the head end (+7).
    let half_len = 7.0;
    let head_len = 4.5;
    let shaft = 0.8;
    let head_w = 2.4;
    let points = match (a_to_b, b_to_a) {
        (true, false) => vec![
            map(-half_len, -shaft),
            map(half_len - head_len, -shaft),
            map(half_len - head_len, -head_w),
            map(half_len, 0.0),
            map(half_len - head_len, head_w),
            map(half_len - head_len, shaft),
            map(-half_len, shaft),
        ],
        (false, true) => vec![
            map(half_len, -shaft),
            map(-half_len + head_len, -shaft),
            map(-half_len + head_len, -head_w),
            map(-half_len, 0.0),
            map(-half_len + head_len, head_w),
            map(-half_len + head_len, shaft),
            map(half_len, shaft),
        ],
        (true, true) => vec![
            map(-half_len, 0.0),
            map(-half_len + head_len, -head_w),
            map(-half_len + head_len, -shaft),
            map(half_len - head_len, -shaft),
            map(half_len - head_len, -head_w),
            map(half_len, 0.0),
            map(half_len - head_len, head_w),
            map(half_len - head_len, shaft),
            map(-half_len + head_len, shaft),
            map(-half_len + head_len, head_w),
        ],
        (false, false) => return,
    };
    out.push(points);
}

/// Clicked edge endpoints in window coordinates.
type SelectedEdgeGeometry = ((f32, f32), (f32, f32));

/// Case-insensitive `(start_byte, end_byte)` of `needle_lower` inside
/// `haystack`, mapped back onto the original (not lowercased) string.
pub(crate) fn find_case_insensitive(haystack: &str, needle_lower: &str) -> Option<(usize, usize)> {
    if needle_lower.is_empty() {
        return None;
    }
    let lower = haystack.to_lowercase();
    let start_lower = lower.find(needle_lower)?;
    let end_lower = start_lower + needle_lower.len();
    let mut lower_pos = 0usize;
    let mut start = None;
    let mut end = None;
    for (byte, ch) in haystack.char_indices() {
        let next = lower_pos + ch.to_lowercase().map(|c| c.len_utf8()).sum::<usize>();
        if start.is_none() && next > start_lower {
            start = Some(byte);
        }
        if start.is_some() && next >= end_lower {
            end = Some(byte + ch.len_utf8());
            break;
        }
        lower_pos = next;
    }
    Some((start?, end?))
}

/// Sorts and merges overlapping byte ranges.
pub(super) fn merge_ranges(mut ranges: Vec<(usize, usize)>) -> Vec<(usize, usize)> {
    ranges.sort_unstable();
    let mut merged: Vec<(usize, usize)> = Vec::with_capacity(ranges.len());
    for (start, end) in ranges {
        if let Some(last) = merged.last_mut() {
            if start <= last.1 {
                last.1 = last.1.max(end);
                continue;
            }
        }
        merged.push((start, end));
    }
    merged
}

/// Shapes a note title with `ranges` (already merged) in the accent color.
pub(super) fn shape_highlighted_ranges(
    window: &mut Window,
    title: &str,
    ranges: &[(usize, usize)],
    font_size: f32,
    font_family: &'static str,
    normal: gpui::Hsla,
    accent: gpui::Hsla,
) -> gpui::ShapedLine {
    let mut runs: Vec<TextRun> = Vec::with_capacity(ranges.len() * 2 + 1);
    let mut push = |start: usize, end: usize, color: gpui::Hsla| {
        if end > start {
            runs.push(TextRun {
                len: end - start,
                font: gpui::font(font_family),
                color,
                underline: Default::default(),
                strikethrough: None,
                background_color: None,
            });
        }
    };
    let mut cursor = 0usize;
    for &(start, end) in ranges {
        push(cursor, start.min(title.len()), normal);
        push(start, end.min(title.len()), accent);
        cursor = end.max(cursor);
    }
    push(cursor, title.len(), normal);
    window.text_system().shape_line(
        SharedString::from(title.to_string()),
        px(font_size),
        &runs,
        None,
    )
}

pub(crate) enum GraphFrame {
    TwoD(Box<GraphFrame2D>),
    ThreeD(Box<super::render_3d::GraphFrame3D>),
}

impl GraphFrame {
    pub(crate) fn build(
        state: &mut GraphViewState,
        bounds: Bounds<Pixels>,
        theme: &Theme,
        window: &mut Window,
    ) -> Self {
        if state.is_3d() {
            Self::ThreeD(Box::new(super::render_3d::GraphFrame3D::build(
                state, bounds, theme, window,
            )))
        } else {
            Self::TwoD(Box::new(GraphFrame2D::build(state, bounds, theme, window)))
        }
    }

    pub(crate) fn paint(self, theme: &Theme, window: &mut Window, cx: &mut gpui::App) {
        match self {
            Self::TwoD(frame) => frame.paint(theme, window, cx),
            Self::ThreeD(frame) => frame.paint(theme, window, cx),
        }
    }
}

pub(crate) struct GraphFrame2D {
    edges_dim: [Vec<(Point<Pixels>, Point<Pixels>)>; TRANSITION_BUCKETS],
    edges_accent: [Vec<(Point<Pixels>, Point<Pixels>)>; TRANSITION_BUCKETS],
    edges_common: [Vec<(Point<Pixels>, Point<Pixels>)>; TRANSITION_BUCKETS],
    dash_phase: f32,
    edge_alpha: f32,
    notes_buckets: [Vec<(Point<Pixels>, f32)>; TRANSITION_BUCKETS],
    unresolved_buckets: [Vec<(Point<Pixels>, f32)>; TRANSITION_BUCKETS],
    tag_buckets: [Vec<(Point<Pixels>, f32)>; TRANSITION_BUCKETS],
    attachment_buckets: [Vec<(Point<Pixels>, f32)>; TRANSITION_BUCKETS],
    accent_nodes: Vec<(Point<Pixels>, f32, f32, f32, NodeKind)>,
    link_draft_line: Option<((f32, f32), (f32, f32), Option<(f32, f32, f32)>)>,
    /// Filled direction arrows running beside the hovered node's edges; a
    /// bidirectional link gets a head on each end of its single arrow.
    direction_markers: Vec<Vec<Point<Pixels>>>,
    /// Clicked edge drawn thicker in the accent color.
    selected_edge: Option<SelectedEdgeGeometry>,
    /// Endpoint names and their A/B letters, always painted while an edge is
    /// selected (independent of zoom label fading and collision culling).
    selected_labels: Vec<(Point<Pixels>, f32, gpui::ShapedLine)>,
    /// Search-hit names, always visible with the matched substring accented.
    search_labels: Vec<(Point<Pixels>, f32, gpui::ShapedLine)>,
    /// Handshake-route names with A/B endpoint letters, always visible.
    handshake_labels: Vec<(Point<Pixels>, f32, gpui::ShapedLine)>,
    pub(crate) labels: Vec<(Point<Pixels>, f32, gpui::ShapedLine)>,
    label_alpha: f32,
}

pub(super) fn rects_overlap(a: (f32, f32, f32, f32), b: (f32, f32, f32, f32), pad_x: f32, pad_y: f32) -> bool {
    a.0 < b.0 + b.2 + pad_x
        && a.0 + a.2 + pad_x > b.0
        && a.1 < b.1 + b.3 + pad_y
        && a.1 + a.3 + pad_y > b.1
}

impl GraphFrame2D {
    pub(crate) fn build(
        state: &mut GraphViewState,
        bounds: Bounds<Pixels>,
        theme: &Theme,
        window: &mut Window,
    ) -> Self {
        let origin_x: f32 = bounds.origin.x.into();
        let origin_y: f32 = bounds.origin.y.into();
        let width: f32 = bounds.size.width.into();
        let height: f32 = bounds.size.height.into();
        state.origin = (origin_x, origin_y);
        state.viewport = (width, height);
        state.camera.ensure_initialized((width, height));

        if state.labels_color != Some(theme.text_secondary) {
            state.labels.clear();
            state.search.label_cache.clear();
            state.search.letter_cache.clear();
            state.labels_color = Some(theme.text_secondary);
        }

        let node_count = state.snapshot.nodes.len();
        let visible_mask: Option<Vec<bool>> = if node_count > MAX_RENDER_NODES {
            let mut ranked: Vec<(usize, u32)> = state
                .snapshot
                .nodes
                .iter()
                .enumerate()
                .map(|(i, n)| (i, n.degree))
                .collect();
            ranked.sort_unstable_by(|a, b| b.1.cmp(&a.1));
            let mut mask = vec![false; node_count];
            for (idx, _) in ranked.into_iter().take(MAX_RENDER_NODES) {
                mask[idx] = true;
            }
            Some(mask)
        } else {
            None
        };

        let hover_idx = state.effective_hover();
        let mut neighbor_set: HashSet<u32> = HashSet::new();
        if let Some(h) = hover_idx {
            neighbor_set.insert(h);
            if let Some(adj) = state.snapshot.adjacency.get(h as usize) {
                for &n in adj {
                    neighbor_set.insert(n);
                }
            }
        }
        // During a link draft, anchor the source node's label too so it stays
        // placed (not culled by collisions) while the cursor hovers the target.
        if let Some(s) = state.link_draft.map(|d| d.source) {
            neighbor_set.insert(s);
            if let Some(adj) = state.snapshot.adjacency.get(s as usize) {
                for &n in adj {
                    neighbor_set.insert(n);
                }
            }
        }
        let mut group_set: HashSet<u32> = HashSet::new();
        for &idx in &state.external_group {
            group_set.insert(idx);
        }
        let positions = state.sim.positions();
        let mut screen_pts = Vec::with_capacity(node_count);
        let mut screen_radii = Vec::with_capacity(node_count);
        for (i, pos) in positions.iter().enumerate() {
            let (sx, sy) = state.camera.graph_to_screen((pos.x, pos.y));
            screen_pts.push(point(px(origin_x + sx), px(origin_y + sy)));
            screen_radii.push(state.screen_radius(i));
        }

        let mut edges_dim: [Vec<(Point<Pixels>, Point<Pixels>)>; TRANSITION_BUCKETS] =
            Default::default();
        let mut edges_accent: [Vec<(Point<Pixels>, Point<Pixels>)>; TRANSITION_BUCKETS] =
            Default::default();
        let mut edges_common: [Vec<(Point<Pixels>, Point<Pixels>)>; TRANSITION_BUCKETS] =
            Default::default();
        let edge_alpha = edge_alpha_for_scale(state.camera.scale);
        if edge_alpha > 0.01 {
            for (e, edge) in state.snapshot.edges.iter().enumerate() {
                let ai = edge.a as usize;
                let bi = edge.b as usize;
                if let Some(mask) = &visible_mask {
                    if !mask[ai] || !mask[bi] {
                        continue;
                    }
                }
                let pa = screen_pts[ai];
                let pb = screen_pts[bi];
                let accent = state.edge_accent.get(e).copied().unwrap_or(0.0);
                if accent > 0.04 {
                    if state.common_dash_enabled
                        && state.edge_common.get(e).copied().unwrap_or(false)
                    {
                        let b = ((accent * (TRANSITION_BUCKETS - 1) as f32).round() as usize)
                            .min(TRANSITION_BUCKETS - 1);
                        edges_common[b].push((pa, pb));
                    } else {
                        let b = ((accent * (TRANSITION_BUCKETS - 1) as f32).round() as usize)
                            .min(TRANSITION_BUCKETS - 1);
                        edges_accent[b].push((pa, pb));
                    }
                } else {
                    let vis = state.edge_vis.get(e).copied().unwrap_or(1.0);
                    let b = bucket_for_vis(vis);
                    edges_dim[b].push((pa, pb));
                }
            }
        }

        // A clicked edge: its line is painted separately, its endpoint nodes
        // and labels take the accent color, and its direction markers stay in
        // the middle of the line.
        let selected_edge_nodes = state.selected_edge.and_then(|idx| {
            let edge = state.snapshot.edges.get(idx as usize)?;
            Some((edge.a, edge.b))
        });
        let selected_edge = state.selected_edge.and_then(|idx| {
            let edge = state.snapshot.edges.get(idx as usize)?;
            let pa = screen_pts.get(edge.a as usize)?;
            let pb = screen_pts.get(edge.b as usize)?;
            Some((
                (f32::from(pa.x), f32::from(pa.y)),
                (f32::from(pb.x), f32::from(pb.y)),
            ))
        });

        let mut notes_buckets: [Vec<(Point<Pixels>, f32)>; TRANSITION_BUCKETS] =
            Default::default();
        let mut unresolved_buckets: [Vec<(Point<Pixels>, f32)>; TRANSITION_BUCKETS] =
            Default::default();
        let mut tag_buckets: [Vec<(Point<Pixels>, f32)>; TRANSITION_BUCKETS] = Default::default();
        let mut attachment_buckets: [Vec<(Point<Pixels>, f32)>; TRANSITION_BUCKETS] =
            Default::default();
        let mut accent_nodes = Vec::new();

        for (i, node) in state.snapshot.nodes.iter().enumerate() {
            if let Some(mask) = &visible_mask {
                if !mask[i] {
                    continue;
                }
            }
            let pt = screen_pts[i];
            let fade = state.fade.get(&node.id).copied().unwrap_or(1.0);
            let r = screen_radii[i] * fade;
            if r <= 0.1 {
                continue;
            }
            let mut accent = state.node_accent.get(i).copied().unwrap_or(0.0);
            let mut ring = state.node_ring.get(i).copied().unwrap_or(0.0);
            // Both endpoints of the clicked edge glow with their names.
            if selected_edge_nodes.is_some_and(|(a, b)| a == i as u32 || b == i as u32) {
                accent = 1.0;
                ring = 1.0;
            }
            if accent > 0.02 {
                accent_nodes.push((pt, r, accent, ring, node.kind));
                continue;
            }
            let vis = state.node_vis.get(i).copied().unwrap_or(1.0);
            let b = bucket_for_vis(vis);
            match node.kind {
                NodeKind::Note => notes_buckets[b].push((pt, r)),
                NodeKind::Unresolved => unresolved_buckets[b].push((pt, r)),
                NodeKind::Tag => tag_buckets[b].push((pt, r)),
                NodeKind::Attachment => attachment_buckets[b].push((pt, r)),
            }
        }

        let link_draft_line = state.link_draft.and_then(|draft| {
            let si = draft.source as usize;
            let sp = screen_pts.get(si).copied()?;
            let from = (f32::from(sp.x), f32::from(sp.y));
            if let Some(ti) = draft.target {
                let tp = screen_pts.get(ti as usize).copied()?;
                let tr = screen_radii.get(ti as usize).copied().unwrap_or(8.0);
                let tx = f32::from(tp.x);
                let ty = f32::from(tp.y);
                let dx = tx - from.0;
                let dy = ty - from.1;
                let d = dx.hypot(dy).max(1.0);
                let stop_x = tx - (dx / d) * (tr + 4.0);
                let stop_y = ty - (dy / d) * (tr + 4.0);
                Some((from, (stop_x, stop_y), Some((tx, ty, tr + 4.0))))
            } else {
                Some((
                    from,
                    (origin_x + draft.cursor_screen.0, origin_y + draft.cursor_screen.1),
                    None,
                ))
            }
        });

        // Direction arrows beside the highlighted nodes' edges; the
        // `graph_link_direction_markers` setting can turn them off. While a
        // link is being drafted the source stays highlighted along with the
        // hovered target, so its arrows must stay visible too.
        let handshake_active = state.handshake_active();
        let handshake_hit_mask = if handshake_active {
            state.handshake_node_mask()
        } else {
            Vec::new()
        };
        let search_active = !handshake_active && state.search_active();
        let search_hit_mask = if search_active {
            state.search_hit_mask()
        } else {
            Vec::new()
        };
        let spotlight_mask: &[bool] = if handshake_active {
            &handshake_hit_mask
        } else {
            &search_hit_mask
        };
        let mut direction_anchors: Vec<u32> = Vec::with_capacity(2);
        // Hovering or drafting a note highlights it together with its links,
        // even while the search filter keeps the rest of the graph dimmed.
        if let Some(hovered) = hover_idx {
            direction_anchors.push(hovered);
        }
        if let Some(source) = state.link_draft.map(|draft| draft.source) {
            if !direction_anchors.contains(&source) {
                direction_anchors.push(source);
            }
        }
        let direction_markers = if state.link_direction_markers_enabled {
            let mut markers = Vec::new();
            if let Some(selected) = state.selected_edge {
                // Only the clicked edge keeps its direction arrow(s) for the
                // context menu; other connections are background.
                if let Some(edge) = state.snapshot.edges.get(selected as usize) {
                    let visible = visible_mask
                        .as_ref()
                        .is_none_or(|mask| mask[edge.a as usize] && mask[edge.b as usize]);
                    if visible {
                        push_direction_markers(
                            &mut markers,
                            &screen_pts,
                            edge.a,
                            edge.b,
                            edge.a_to_b,
                            edge.b_to_a,
                        );
                    }
                }
            } else {
                for edge in state.snapshot.edges.iter() {
                    if !direction_anchors.contains(&edge.a)
                        && !direction_anchors.contains(&edge.b)
                    {
                        continue;
                    }
                    if let Some(mask) = &visible_mask {
                        if !mask[edge.a as usize] || !mask[edge.b as usize] {
                            continue;
                        }
                    }
                    push_direction_markers(
                        &mut markers,
                        &screen_pts,
                        edge.a,
                        edge.b,
                        edge.a_to_b,
                        edge.b_to_a,
                    );
                }
            }
            markers
        } else {
            Vec::new()
        };

        let label_alpha = label_alpha_for_scale(state.camera.scale);
        let mut labels = Vec::new();
        if label_alpha > 0.02 {
            let margin = 320.0;
            let mut candidates: Vec<(usize, u32)> = state
                .snapshot
                .nodes
                .iter()
                .enumerate()
                .filter(|(i, _)| {
                    if let Some(mask) = &visible_mask {
                        if !mask[*i] {
                            return false;
                        }
                    }
                    let pt = screen_pts[*i];
                    let lx = f32::from(pt.x) - origin_x;
                    let ly = f32::from(pt.y) - origin_y;
                    lx >= -margin && lx <= width + margin && ly >= -margin && ly <= height + margin
                })
                .map(|(i, n)| (i, n.degree))
                .collect();
            candidates.sort_unstable_by(|a, b| {
                let a_idx = a.0 as u32;
                let b_idx = b.0 as u32;
                let a_prio = neighbor_set.contains(&a_idx) || group_set.contains(&a_idx);
                let b_prio = neighbor_set.contains(&b_idx) || group_set.contains(&b_idx);
                b_prio
                    .cmp(&a_prio)
                    .then_with(|| b.1.cmp(&a.1))
                    .then_with(|| a.0.cmp(&b.0))
            });

            // Collision boxes live in pan-invariant scaled graph space (`pos * scale`)
            // so panning the camera never flips labels across grid boundaries.
            // Spatial buckets keep overlap checks O(1) even with 1000+ visible labels.
            const BUCKET_W: f32 = 128.0;
            const BUCKET_H: f32 = 32.0;
            let mut placed_rects: Vec<(f32, f32, f32, f32)> = Vec::new();
            let mut rect_grid: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
            let font_family = crate::fonts::ui_font_family();
            let scale = state.camera.scale;
            let fade_overlapping = state.params.fade_overlapping_labels;
            let node_count = state.snapshot.nodes.len();
            if state.label_overlap_vis.len() != node_count {
                state.label_overlap_vis.resize(node_count, 1.0);
            }
            if state.label_overlap_target.len() != node_count {
                state.label_overlap_target.resize(node_count, 1.0);
            }
            if !fade_overlapping {
                state.label_overlap_vis.fill(1.0);
                state.label_overlap_target.fill(1.0);
            }
            for (i, _) in candidates {
                if labels.len() >= MAX_LABELS {
                    break;
                }
                let node = &state.snapshot.nodes[i];
                let idx_u32 = i as u32;
                // Selected edge endpoints use their own always-visible labels.
                if selected_edge_nodes
                    .is_some_and(|(a, b)| a == idx_u32 || b == idx_u32)
                {
                    continue;
                }
                // Filter hits get their own always-visible highlighted labels.
                if spotlight_mask.get(i).copied().unwrap_or(false) {
                    continue;
                }
                let fade = state.fade.get(&node.id).copied().unwrap_or(1.0);
                if fade < 0.1 {
                    continue;
                }

                let node_vis = state.node_vis.get(i).copied().unwrap_or(1.0);
                let eff_alpha = (label_alpha * fade * node_vis).clamp(0.0, 1.0);
                if eff_alpha <= 0.02 {
                    continue;
                }
                let size = positions.get(i).map(|p| p.size).unwrap_or(8.0);
                let (base_font_size, gap) = label_font_metrics(size, scale);
                let desired_font_size =
                    (base_font_size * state.params.label_scale).clamp(6.0, 32.0);
                let (font_size, size_bucket) = quantize_label_font_size(desired_font_size, 6.0);
                let font_scale = if scale < 1.0 { scale.sqrt().clamp(0.55, 1.0) } else { 1.0 };
                let in_group = group_set.contains(&idx_u32);
                let force_show = hover_idx == Some(idx_u32)
                    || neighbor_set.contains(&idx_u32)
                    || (in_group && group_set.len() <= 12);
                let overlap_vis = if force_show || !fade_overlapping {
                    1.0
                } else {
                    state.label_overlap_vis[i]
                };
                let render_alpha = if fade_overlapping {
                    (eff_alpha * overlap_vis).max(0.06)
                } else {
                    eff_alpha
                };
                let mut initial_shaped = None;
                let text_w = match cached_label_width(&state.labels, idx_u32, size_bucket) {
                    Some(w) => w,
                    None => {
                        let s = shape_or_cached_label(
                            &mut state.labels,
                            idx_u32,
                            &node.title,
                            font_size,
                            render_alpha,
                            size_bucket,
                            font_family,
                            theme.text_secondary,
                            window,
                        );
                        let w: f32 = s.width.into();
                        initial_shaped = Some(s);
                        w
                    }
                };
                let line_h = font_size * 1.3;
                let sx = f32::from(screen_pts[i].x) - text_w * 0.5;
                let sy = f32::from(screen_pts[i].y) + screen_radii[i] + gap;
                if sx + text_w < origin_x || sx > origin_x + width || sy + line_h < origin_y || sy > origin_y + height {
                    continue;
                }

                let pos = &positions[i];
                let inv_left = pos.x * scale - text_w * 0.5;
                let inv_top = pos.y * scale + screen_radii[i] + gap;
                let rect = (inv_left, inv_top, text_w, line_h);

                let pad_x = 8.0 * font_scale;
                let pad_y = 4.0 * font_scale;
                let bx0 = ((inv_left - pad_x) / BUCKET_W).floor() as i32;
                let bx1 = ((inv_left + text_w + pad_x) / BUCKET_W).floor() as i32;
                let by0 = ((inv_top - pad_y) / BUCKET_H).floor() as i32;
                let by1 = ((inv_top + line_h + pad_y) / BUCKET_H).floor() as i32;

                let mut overlaps = false;
                if !force_show {
                    'cells: for by in by0..=by1 {
                        for bx in bx0..=bx1 {
                            if let Some(bucket) = rect_grid.get(&(bx, by)) {
                                if bucket
                                    .iter()
                                    .any(|&idx| rects_overlap(rect, placed_rects[idx], pad_x, pad_y))
                                {
                                    overlaps = true;
                                    break 'cells;
                                }
                            }
                        }
                    }
                    if overlaps && !fade_overlapping {
                        continue;
                    }
                }

                if fade_overlapping {
                    if force_show {
                        state.label_overlap_vis[i] = 1.0;
                        state.label_overlap_target[i] = 1.0;
                    } else {
                        state.label_overlap_target[i] = if overlaps { 0.24 } else { 1.0 };
                    }
                }
                if !overlaps {
                    let rect_idx = placed_rects.len();
                    placed_rects.push(rect);
                    for by in by0..=by1 {
                        for bx in bx0..=bx1 {
                            rect_grid.entry((bx, by)).or_default().push(rect_idx);
                        }
                    }
                }
                let shaped = match initial_shaped {
                    Some(s) => s,
                    None => shape_or_cached_label(
                        &mut state.labels,
                        idx_u32,
                        &node.title,
                        font_size,
                        render_alpha,
                        size_bucket,
                        font_family,
                        theme.text_secondary,
                        window,
                    ),
                };

                labels.push((point(px(sx), px(sy)), line_h, shaped));
            }
        }

        let pts_for_labels: Vec<Option<(Point<Pixels>, f32)>> = screen_pts
            .iter()
            .zip(screen_radii.iter())
            .map(|(&pt, &r)| Some((pt, r)))
            .collect();
        let selected_labels = build_selected_labels(
            state,
            selected_edge_nodes,
            &pts_for_labels,
            theme,
            window,
        );
        let search_labels = build_search_labels(
            state,
            selected_edge_nodes.is_none() && search_active,
            &search_hit_mask,
            &pts_for_labels,
            theme,
            window,
        );
        let handshake_labels = build_handshake_labels(
            state,
            selected_edge_nodes.is_none() && handshake_active,
            &handshake_hit_mask,
            &pts_for_labels,
            theme,
            window,
        );

        Self {
            edges_dim,
            edges_accent,
            edges_common,
            dash_phase: state.dash_phase,
            edge_alpha,
            notes_buckets,
            unresolved_buckets,
            tag_buckets,
            attachment_buckets,
            accent_nodes,
            link_draft_line,
            direction_markers,
            selected_edge,
            selected_labels,
            search_labels,
            handshake_labels,
            labels,
            label_alpha,
        }
    }

    pub(crate) fn paint(self, theme: &Theme, window: &mut Window, cx: &mut gpui::App) {
        let base_edge_color = with_alpha(theme.text_muted, 0.54 * self.edge_alpha);
        let active_edge_color = with_alpha(theme.accent, 0.90 * self.edge_alpha.max(0.60));
        if self.edge_alpha > 0.01 {
            for (b, edges) in self.edges_dim.into_iter().enumerate() {
                if let Some(p) = build_edges_path(&edges, 1.0) {
                    let vis = vis_for_bucket(b);
                    window.paint_path(p, with_alpha(base_edge_color, vis));
                }
            }
            for (b, edges) in self.edges_accent.into_iter().enumerate() {
                let t = b as f32 / (TRANSITION_BUCKETS - 1) as f32;
                if let Some(p) = build_edges_path(&edges, 1.0 + 0.6 * t) {
                    window.paint_path(p, lerp_color(base_edge_color, active_edge_color, t));
                }
            }
            // Shared-node edges: marching dashes, colored like accent edges.
            for (b, edges) in self.edges_common.into_iter().enumerate() {
                let t = b as f32 / (TRANSITION_BUCKETS - 1) as f32;
                let segments = build_dash_segments(&edges, DASH_LENGTH_PX, DASH_GAP_PX, self.dash_phase);
                if let Some(p) = build_edges_path(&segments, 1.0 + 0.6 * t) {
                    window.paint_path(p, lerp_color(base_edge_color, active_edge_color, t));
                }
            }
        }

        if let Some((a, b)) = self.selected_edge {
            // Thicker accent line over the batched edge; the endpoint nodes
            // and their labels are accent-colored, and the direction marker
            // sits in the middle (see `direction_markers`).
            let mut line = PathBuilder::stroke(px(2.5));
            line.move_to(point(px(a.0), px(a.1)));
            line.line_to(point(px(b.0), px(b.1)));
            if let Ok(path) = line.build() {
                window.paint_path(path, with_alpha(theme.accent, 0.95));
            }
        }

        if !self.direction_markers.is_empty() {
            let mut builder = PathBuilder::fill();
            for polygon in &self.direction_markers {
                builder.add_polygon(polygon, true);
            }
            if let Ok(path) = builder.build() {
                window.paint_path(path, with_alpha(theme.accent, 0.95));
            }
        }

        if let Some((from, to, target_ring)) = self.link_draft_line {
            let mut line = PathBuilder::stroke(px(2.0));
            line.move_to(point(px(from.0), px(from.1)));
            line.line_to(point(px(to.0), px(to.1)));
            if let Ok(path) = line.build() {
                window.paint_path(path, with_alpha(theme.accent, 0.9));
            }
            if let Some(arrow) = build_arrow_head_path(from, to, 10.0) {
                window.paint_path(arrow, with_alpha(theme.accent, 0.95));
            }
            if let Some((tx, ty, tr)) = target_ring {
                if let Some(ring) = build_ring_path(point(px(tx), px(ty)), tr, 2.0) {
                    window.paint_path(ring, theme.accent);
                }
            }
        }

        for (b, nodes) in self.unresolved_buckets.into_iter().enumerate() {
            if let Some(p) = build_circles_path(&nodes) {
                let vis = vis_for_bucket(b);
                window.paint_path(p, with_alpha(theme.text_muted, 0.50 * vis));
            }
        }
        let attachment_base = with_alpha(theme.text_muted, 0.72);
        for (b, nodes) in self.attachment_buckets.into_iter().enumerate() {
            if let Some(p) = build_circles_path(&nodes) {
                let vis = vis_for_bucket(b);
                window.paint_path(p, with_alpha(attachment_base, 0.72 * vis));
            }
        }
        let tag_base = lerp_color(theme.text_secondary, theme.accent, 0.55);
        for (b, nodes) in self.tag_buckets.into_iter().enumerate() {
            if let Some(p) = build_circles_path(&nodes) {
                let vis = vis_for_bucket(b);
                window.paint_path(p, with_alpha(tag_base, 0.85 * vis));
            }
        }
        for (b, nodes) in self.notes_buckets.into_iter().enumerate() {
            if let Some(p) = build_circles_path(&nodes) {
                let vis = vis_for_bucket(b);
                window.paint_path(p, with_alpha(theme.text_secondary, 0.92 * vis));
            }
        }
        for (center, r, accent, ring, kind) in self.accent_nodes {
            let base = match kind {
                NodeKind::Note => with_alpha(theme.text_secondary, 0.92),
                NodeKind::Unresolved => with_alpha(theme.text_muted, 0.50),
                NodeKind::Tag => with_alpha(tag_base, 0.85),
                NodeKind::Attachment => attachment_base,
            };
            if let Some(p) = build_circles_path(&[(center, r)]) {
                window.paint_path(p, lerp_color(base, theme.accent, accent));
            }
            if ring > 0.02 {
                if let Some(ring_path) = build_ring_path(center, r + 3.0 * ring, 1.8) {
                    window.paint_path(ring_path, with_alpha(theme.accent, ring));
                }
            }
        }

        let label_bounds = Bounds {
            origin: point(px(0.), px(0.)),
            size: window.viewport_size(),
        };
        window.paint_layer(label_bounds, |window| {
            if self.label_alpha > 0.02 {
                for (origin, line_h, shaped) in self.labels.into_iter().rev() {
                    let _ = shaped.paint_without_layer(origin, px(line_h), window, cx);
                }
            }
            // Endpoint names and A/B letters always win over zoom-based fading.
            for (origin, line_h, shaped) in self.selected_labels {
                let _ = shaped.paint_without_layer(origin, px(line_h), window, cx);
            }
            // Filter hits are always visible with the match highlighted.
            for (origin, line_h, shaped) in self.search_labels {
                let _ = shaped.paint_without_layer(origin, px(line_h), window, cx);
            }
            // Handshake routes keep their titles and endpoint letters visible.
            for (origin, line_h, shaped) in self.handshake_labels {
                let _ = shaped.paint_without_layer(origin, px(line_h), window, cx);
            }
        });
    }
}

pub(super) fn cached_label_width(
    cache: &HashMap<u32, (u8, u8, bool, gpui::ShapedLine)>,
    idx: u32,
    size_bucket: u8,
) -> Option<f32> {
    cache
        .get(&idx)
        .and_then(|(_, s_b, is_accent, line)| (!is_accent && *s_b == size_bucket).then(|| f32::from(line.width)))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn shape_or_cached_label(
    cache: &mut HashMap<u32, (u8, u8, bool, gpui::ShapedLine)>,
    idx: u32,
    title: &str,
    font_size: f32,
    alpha: f32,
    size_bucket: u8,
    font_family: &'static str,
    base_color: Rgba,
    window: &mut Window,
) -> gpui::ShapedLine {
    let alpha_bucket = (alpha * 32.0).round().clamp(0.0, 32.0) as u8;
    if let Some((a_b, s_b, false, cached)) = cache.get(&idx) {
        if *a_b == alpha_bucket && *s_b == size_bucket {
            return cached.clone();
        }
    }
    if cache.len() >= MAX_LABELS * 2 && !cache.contains_key(&idx) {
        cache.clear();
        cache.shrink_to(MAX_LABELS);
    }
    let run = TextRun {
        len: title.len(),
        font: gpui::font(font_family),
        color: with_alpha(base_color, alpha).into(),
        underline: Default::default(),
        strikethrough: None,
        background_color: None,
    };
    let shaped = window.text_system().shape_line(
        SharedString::from(title.to_string()),
        px(font_size),
        &[run],
        None,
    );
    cache.insert(idx, (alpha_bucket, size_bucket, false, shaped.clone()));
    shaped
}

pub(super) fn build_selected_labels(
    state: &GraphViewState,
    selected_edge_nodes: Option<(u32, u32)>,
    pts: &[Option<(Point<Pixels>, f32)>],
    theme: &Theme,
    window: &mut Window,
) -> Vec<(Point<Pixels>, f32, gpui::ShapedLine)> {
    let mut selected_labels = Vec::new();
    let Some((end_a, end_b)) = selected_edge_nodes else {
        return selected_labels;
    };
    let font_family = crate::fonts::ui_font_family();
    let letter_side = match (
        pts.get(end_a as usize).copied().flatten(),
        pts.get(end_b as usize).copied().flatten(),
    ) {
        (Some((pa, _)), Some((pb, _))) => {
            let dx = f32::from(pb.x) - f32::from(pa.x);
            let dy = f32::from(pb.y) - f32::from(pa.y);
            let len = dx.hypot(dy).max(1.0);
            let mut n = (-dy / len, dx / len);
            if n.1 > 0.0 {
                n = (-n.0, -n.1);
            }
            n
        }
        _ => (0.0, -1.0),
    };
    for (node_idx, letter) in [(end_a, "A"), (end_b, "B")] {
        let i = node_idx as usize;
        let (Some(node), Some((pt, radius))) = (
            state.snapshot.nodes.get(i),
            pts.get(i).copied().flatten(),
        ) else {
            continue;
        };
        let x = f32::from(pt.x);
        let y = f32::from(pt.y);
        let accent: gpui::Hsla = theme.accent.into();
        let name_run = TextRun {
            len: node.title.len(),
            font: gpui::font(font_family),
            color: accent,
            underline: Default::default(),
            strikethrough: None,
            background_color: None,
        };
        let name_size = 12.0;
        let shaped_name = window.text_system().shape_line(
            SharedString::from(node.title.clone()),
            px(name_size),
            &[name_run],
            None,
        );
        let name_w: f32 = shaped_name.width.into();
        selected_labels.push((
            point(px(x - name_w * 0.5), px(y + radius + 5.0)),
            name_size * 1.3,
            shaped_name,
        ));

        let letter_run = TextRun {
            len: letter.len(),
            font: gpui::font(font_family),
            color: accent,
            underline: Default::default(),
            strikethrough: None,
            background_color: None,
        };
        let letter_size = 11.0;
        let shaped_letter = window.text_system().shape_line(
            SharedString::from(letter.to_string()),
            px(letter_size),
            &[letter_run],
            None,
        );
        let letter_w: f32 = shaped_letter.width.into();
        let letter_h = letter_size * 1.3;
        let side = radius + 9.0;
        selected_labels.push((
            point(
                px(x + letter_side.0 * side - letter_w * 0.5),
                px(y + letter_side.1 * side - letter_h * 0.5),
            ),
            letter_h,
            shaped_letter,
        ));
    }
    selected_labels
}

/// One always-visible label of a spotlighted node.
pub(super) struct HitLabel {
    idx: u32,
    title: String,
    ranges: Vec<(usize, usize)>,
    letters: String,
    x: f32,
    y: f32,
    radius: f32,
}

/// Shapes and positions the given labels, caching the shaped runs.
pub(super) fn build_highlight_labels(
    label_cache: &mut HashMap<u32, gpui::ShapedLine>,
    letter_cache: &mut HashMap<u32, gpui::ShapedLine>,
    show_letters: bool,
    hit_labels: Vec<HitLabel>,
    theme: &Theme,
    window: &mut Window,
) -> Vec<(Point<Pixels>, f32, gpui::ShapedLine)> {
    let mut labels = Vec::new();
    let font_family = crate::fonts::ui_font_family();
    let normal: gpui::Hsla = theme.text_secondary.into();
    let accent: gpui::Hsla = theme.accent.into();
    let font_size = 12.0;
    let line_h = font_size * 1.3;
    let letter_size = 11.0;
    let letter_line_h = letter_size * 1.3;

    for hit in hit_labels {
        let shaped = match label_cache.get(&hit.idx).cloned() {
            Some(cached) => cached,
            None => {
                let shaped = shape_highlighted_ranges(
                    window,
                    &hit.title,
                    &hit.ranges,
                    font_size,
                    font_family,
                    normal,
                    accent,
                );
                label_cache.insert(hit.idx, shaped.clone());
                shaped
            }
        };
        let text_w: f32 = shaped.width.into();
        labels.push((
            point(px(hit.x - text_w * 0.5), px(hit.y + hit.radius + 5.0)),
            line_h,
            shaped,
        ));
        if show_letters && !hit.letters.is_empty() {
            let shaped_letters = match letter_cache.get(&hit.idx).cloned() {
                Some(cached) => cached,
                None => {
                    let run = TextRun {
                        len: hit.letters.len(),
                        font: gpui::font(font_family),
                        color: accent,
                        underline: Default::default(),
                        strikethrough: None,
                        background_color: None,
                    };
                    let shaped = window.text_system().shape_line(
                        SharedString::from(hit.letters.clone()),
                        px(letter_size),
                        &[run],
                        None,
                    );
                    letter_cache.insert(hit.idx, shaped.clone());
                    shaped
                }
            };
            let letters_w: f32 = shaped_letters.width.into();
            labels.push((
                point(px(hit.x - letters_w * 0.5), px(hit.y - hit.radius - 16.0)),
                letter_line_h,
                shaped_letters,
            ));
        }
    }
    labels
}

pub(super) fn build_search_labels(
    state: &mut GraphViewState,
    enabled: bool,
    search_hit_mask: &[bool],
    pts: &[Option<(Point<Pixels>, f32)>],
    theme: &Theme,
    window: &mut Window,
) -> Vec<(Point<Pixels>, f32, gpui::ShapedLine)> {
    let mut hit_labels: Vec<HitLabel> = Vec::new();
    if !enabled {
        return Vec::new();
    }
    for (i, hit) in search_hit_mask.iter().enumerate() {
        if !hit {
            continue;
        }
        let (Some(node), Some((pt, radius))) = (
            state.snapshot.nodes.get(i),
            pts.get(i).copied().flatten(),
        ) else {
            continue;
        };
        let mut ranges = Vec::new();
        let mut letters = String::new();
        for (field_idx, field) in state.search.fields.iter().enumerate() {
            let query = field.input.text().trim().to_lowercase();
            if query.is_empty() {
                continue;
            }
            if let Some(range) = find_case_insensitive(&node.title, &query) {
                ranges.push(range);
            }
            if field.hits.contains(&(i as u32)) {
                letters.push(GraphSearchState::field_letter(field_idx));
            }
        }
        hit_labels.push(HitLabel {
            idx: i as u32,
            title: node.title.clone(),
            ranges: merge_ranges(ranges),
            letters,
            x: f32::from(pt.x),
            y: f32::from(pt.y),
            radius,
        });
    }
    let show_letters = state.search.fields.len() > 1;
    build_highlight_labels(
        &mut state.search.label_cache,
        &mut state.search.letter_cache,
        show_letters,
        hit_labels,
        theme,
        window,
    )
}

pub(super) fn build_handshake_labels(
    state: &mut GraphViewState,
    enabled: bool,
    hit_mask: &[bool],
    pts: &[Option<(Point<Pixels>, f32)>],
    theme: &Theme,
    window: &mut Window,
) -> Vec<(Point<Pixels>, f32, gpui::ShapedLine)> {
    let mut hit_labels: Vec<HitLabel> = Vec::new();
    if !enabled {
        return Vec::new();
    }
    for (i, hit) in hit_mask.iter().enumerate() {
        if !hit {
            continue;
        }
        let (Some(node), Some((pt, radius))) = (
            state.snapshot.nodes.get(i),
            pts.get(i).copied().flatten(),
        ) else {
            continue;
        };
        let mut ranges = Vec::new();
        let mut letters = String::new();
        let idx = i as u32;
        for (letter, field) in [
            ('A', state.handshake.from.as_ref()),
            ('B', state.handshake.to.as_ref()),
        ] {
            let Some(field) = field else {
                continue;
            };
            let query = field.input.text().trim().to_owned();
            if query.is_empty() {
                continue;
            }
            let range = if field.exact_title {
                super::whole_word_range(&node.title, &query)
            } else {
                find_case_insensitive(&node.title, &query.to_lowercase())
            };
            if let Some(range) = range {
                ranges.push(range);
            }
            if field.hits.contains(&idx) {
                letters.push(letter);
            }
        }
        hit_labels.push(HitLabel {
            idx,
            title: node.title.clone(),
            ranges: merge_ranges(ranges),
            letters,
            x: f32::from(pt.x),
            y: f32::from(pt.y),
            radius,
        });
    }
    build_highlight_labels(
        &mut state.handshake.label_cache,
        &mut state.handshake.letter_cache,
        true,
        hit_labels,
        theme,
        window,
    )
}

pub(crate) fn graph_canvas(
    state: Rc<RefCell<GraphViewState>>,
    theme: Theme,
) -> impl gpui::IntoElement {
    let prepaint_state = state;
    let prepaint_theme = theme.clone();
    gpui::canvas(
        move |bounds, window, _cx| {
            let mut guard = prepaint_state.borrow_mut();
            let frame = GraphFrame::build(&mut guard, bounds, &prepaint_theme, window);
            if !guard.was_animating && guard.has_pending_label_fades() {
                window.request_animation_frame();
            }
            frame
        },
        move |_bounds, frame, window, cx| {
            frame.paint(&theme, window, cx);
        },
    )
    .absolute()
    .size_full()
}
