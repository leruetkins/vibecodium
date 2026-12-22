//! Depth-sorted 3D perspective renderer with shaded spheres for the Graph View.

use std::collections::{HashMap, HashSet};

use gpui::{point, px, Bounds, PathBuilder, Pixels, Point, Rgba, Window};

use crate::graph::{HOVER_DIM, MAX_LABELS, NodeKind};
use crate::theme::Theme;

use super::render::{
    build_arrow_head_path, build_circles_path, build_dash_segments, build_edges_path,
    build_handshake_labels, build_ring_path, build_search_labels, build_selected_labels,
    cached_label_width, lerp_color, push_direction_markers, quantize_label_font_size,
    rects_overlap, shape_or_cached_label, with_alpha,
};
use super::{DASH_GAP_PX, DASH_LENGTH_PX, GraphViewState};

const DEPTH_SLICES: usize = 24;
const VIS_BUCKETS_3D: usize = 5;

fn vis_bucket_3d(vis: f32) -> usize {
    let norm = ((vis - HOVER_DIM) / (1.0 - HOVER_DIM)).clamp(0.0, 1.0);
    (norm * (VIS_BUCKETS_3D - 1) as f32).round() as usize
}

fn vis_from_bucket_3d(bucket: usize) -> f32 {
    let t = bucket as f32 / (VIS_BUCKETS_3D - 1) as f32;
    HOVER_DIM + (1.0 - HOVER_DIM) * t
}

fn slice_for_depth(depth: f32, min_depth: f32, max_depth: f32) -> usize {
    let span = (max_depth - min_depth).max(1.0);
    let norm = ((max_depth - depth) / span).clamp(0.0, 1.0);
    ((norm * (DEPTH_SLICES - 1) as f32).round() as usize).min(DEPTH_SLICES - 1)
}

/// Depth attenuation factor in `[(1 - 0.85 * contrast), 1.0]` (farther = dimmer).
fn depth_shade(slice: usize, depth_contrast: f32) -> f32 {
    let t = slice as f32 / (DEPTH_SLICES - 1) as f32;
    let floor = (1.0 - 0.85 * depth_contrast).clamp(0.12, 1.0);
    floor + (1.0 - floor) * t
}

fn append_sphere_layers(
    base_circles: &mut Vec<(Point<Pixels>, f32)>,
    lit_circles: &mut Vec<(Point<Pixels>, f32)>,
    spec_circles: &mut Vec<(Point<Pixels>, f32)>,
    center: Point<Pixels>,
    r: f32,
) {
    base_circles.push((center, r));
    if r >= 2.4 {
        let cx: f32 = center.x.into();
        let cy: f32 = center.y.into();
        lit_circles.push((point(px(cx - r * 0.11), px(cy - r * 0.11)), r * 0.84));
        if r >= 3.4 {
            spec_circles.push((point(px(cx - r * 0.33), px(cy - r * 0.33)), r * 0.28));
        }
    }
}

fn paint_sphere_batch(
    circles: &[(Point<Pixels>, f32)],
    color: Rgba,
    highlight_white: Rgba,
    window: &mut Window,
) {
    if circles.is_empty() {
        return;
    }
    let mut base = Vec::with_capacity(circles.len());
    let mut lit = Vec::with_capacity(circles.len());
    let mut spec = Vec::with_capacity(circles.len());
    for &(center, r) in circles {
        append_sphere_layers(&mut base, &mut lit, &mut spec, center, r);
    }
    let shadow_color = lerp_color(color, Rgba { r: 0.0, g: 0.0, b: 0.0, a: color.a }, 0.42);
    if let Some(p) = build_circles_path(&base) {
        window.paint_path(p, shadow_color);
    }
    if let Some(p) = build_circles_path(&lit) {
        window.paint_path(p, color);
    }
    if let Some(p) = build_circles_path(&spec) {
        let spec_color = with_alpha(lerp_color(color, highlight_white, 0.65), color.a * 0.6);
        window.paint_path(p, spec_color);
    }
}

#[derive(Default)]
struct DepthSlice {
    edges_dim: [Vec<(Point<Pixels>, Point<Pixels>)>; VIS_BUCKETS_3D],
    edges_accent: [Vec<(Point<Pixels>, Point<Pixels>)>; VIS_BUCKETS_3D],
    edges_common: [Vec<(Point<Pixels>, Point<Pixels>)>; VIS_BUCKETS_3D],
    notes: [Vec<(Point<Pixels>, f32)>; VIS_BUCKETS_3D],
    unresolved: [Vec<(Point<Pixels>, f32)>; VIS_BUCKETS_3D],
    tags: [Vec<(Point<Pixels>, f32)>; VIS_BUCKETS_3D],
    attachments: [Vec<(Point<Pixels>, f32)>; VIS_BUCKETS_3D],
    /// `(depth, center, r, accent, ring, kind)`
    accent_nodes: Vec<(f32, Point<Pixels>, f32, f32, f32, NodeKind)>,
}

type LinkDraftGeometry = ((f32, f32), (f32, f32), Option<(f32, f32, f32)>);

pub(crate) struct GraphFrame3D {
    slices: Vec<DepthSlice>,
    depth_contrast: f32,
    dash_phase: f32,
    link_draft_line: Option<LinkDraftGeometry>,
    direction_markers: Vec<Vec<Point<Pixels>>>,
    selected_edge: Option<((f32, f32), (f32, f32))>,
    selected_labels: Vec<(Point<Pixels>, f32, gpui::ShapedLine)>,
    search_labels: Vec<(Point<Pixels>, f32, gpui::ShapedLine)>,
    handshake_labels: Vec<(Point<Pixels>, f32, gpui::ShapedLine)>,
    labels: Vec<(Point<Pixels>, f32, gpui::ShapedLine)>,
}

impl GraphFrame3D {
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
        let node_count = state.snapshot.nodes.len();
        state.camera_3d.ensure_initialized(node_count);

        if state.labels_color != Some(theme.text_secondary) {
            state.labels.clear();
            state.search.label_cache.clear();
            state.search.letter_cache.clear();
            state.labels_color = Some(theme.text_secondary);
        }

        let visible_mask = state.visible_node_mask();
        let basis = state.camera_3d.basis((width, height));
        let positions = state.sim.positions();

        let mut cam_pts: Vec<[f32; 3]> = Vec::with_capacity(node_count);
        let mut projected: Vec<Option<(Point<Pixels>, f32, f32)>> = Vec::with_capacity(node_count);
        let mut min_depth = f32::INFINITY;
        let mut max_depth = f32::NEG_INFINITY;

        let node_scale = state.params.node_scale;
        let label_scale = state.params.label_scale;
        let depth_contrast = state.params.depth_contrast;
        let fade_overlapping = state.params.fade_overlapping_labels;

        for (i, pos) in positions.iter().enumerate() {
            let cam = basis.to_camera_space((pos.x, pos.y, pos.z));
            cam_pts.push(cam);
            if visible_mask.as_ref().is_some_and(|m| !m[i]) {
                projected.push(None);
                continue;
            }
            if let Some(p) = basis.project((pos.x, pos.y, pos.z)) {
                let r = (pos.size * 0.5 * p.scale * node_scale).clamp(1.5, 96.0);
                min_depth = min_depth.min(p.depth);
                max_depth = max_depth.max(p.depth);
                projected.push(Some((point(px(origin_x + p.sx), px(origin_y + p.sy)), r, p.depth)));
            } else {
                projected.push(None);
            }
        }
        if !min_depth.is_finite() || !max_depth.is_finite() {
            min_depth = 100.0;
            max_depth = 2000.0;
        } else if (max_depth - min_depth).abs() < 10.0 {
            min_depth = (min_depth - 200.0).max(10.0);
            max_depth += 200.0;
        }

        let mut slices: Vec<DepthSlice> = (0..DEPTH_SLICES).map(|_| DepthSlice::default()).collect();

        for (e, edge) in state.snapshot.edges.iter().enumerate() {
            let ai = edge.a as usize;
            let bi = edge.b as usize;
            if visible_mask
                .as_ref()
                .is_some_and(|m| !m[ai] || !m[bi])
            {
                continue;
            }
            let (Some(&ca), Some(&cb)) = (cam_pts.get(ai), cam_pts.get(bi)) else {
                continue;
            };
            let Some((ca, cb)) = basis.clip_segment_cam(ca, cb) else {
                continue;
            };
            let pa = basis.project_cam_space(ca);
            let pb = basis.project_cam_space(cb);
            let pt_a = point(px(origin_x + pa.sx), px(origin_y + pa.sy));
            let pt_b = point(px(origin_x + pb.sx), px(origin_y + pb.sy));
            let mid_depth = (pa.depth + pb.depth) * 0.5;
            let s = slice_for_depth(mid_depth, min_depth, max_depth);

            let accent = state.edge_accent.get(e).copied().unwrap_or(0.0);
            if accent > 0.04 {
                let b = vis_bucket_3d(accent);
                if state.common_dash_enabled && state.edge_common.get(e).copied().unwrap_or(false) {
                    slices[s].edges_common[b].push((pt_a, pt_b));
                } else {
                    slices[s].edges_accent[b].push((pt_a, pt_b));
                }
            } else {
                let vis = state.edge_vis.get(e).copied().unwrap_or(1.0);
                let b = vis_bucket_3d(vis);
                slices[s].edges_dim[b].push((pt_a, pt_b));
            }
        }

        let selected_edge_nodes = state.selected_edge.and_then(|idx| {
            let edge = state.snapshot.edges.get(idx as usize)?;
            Some((edge.a, edge.b))
        });
        let selected_edge = state.selected_edge.and_then(|idx| {
            let edge = state.snapshot.edges.get(idx as usize)?;
            let ca = *cam_pts.get(edge.a as usize)?;
            let cb = *cam_pts.get(edge.b as usize)?;
            let (ca, cb) = basis.clip_segment_cam(ca, cb)?;
            let pa = basis.project_cam_space(ca);
            let pb = basis.project_cam_space(cb);
            Some((
                (origin_x + pa.sx, origin_y + pa.sy),
                (origin_x + pb.sx, origin_y + pb.sy),
            ))
        });

        for (i, node) in state.snapshot.nodes.iter().enumerate() {
            let Some((pt, base_r, depth)) = projected[i] else {
                continue;
            };
            let fade = state.fade.get(&node.id).copied().unwrap_or(1.0);
            let r = base_r * fade;
            if r <= 0.2 {
                continue;
            }
            let s = slice_for_depth(depth, min_depth, max_depth);
            let mut accent = state.node_accent.get(i).copied().unwrap_or(0.0);
            let mut ring = state.node_ring.get(i).copied().unwrap_or(0.0);
            if selected_edge_nodes.is_some_and(|(a, b)| a == i as u32 || b == i as u32) {
                accent = 1.0;
                ring = 1.0;
            }
            if accent > 0.02 {
                slices[s]
                    .accent_nodes
                    .push((depth, pt, r, accent, ring, node.kind));
            } else {
                let vis = state.node_vis.get(i).copied().unwrap_or(1.0);
                let b = vis_bucket_3d(vis);
                match node.kind {
                    NodeKind::Note => slices[s].notes[b].push((pt, r)),
                    NodeKind::Unresolved => slices[s].unresolved[b].push((pt, r)),
                    NodeKind::Tag => slices[s].tags[b].push((pt, r)),
                    NodeKind::Attachment => slices[s].attachments[b].push((pt, r)),
                }
            }
        }
        for slice in &mut slices {
            slice
                .accent_nodes
                .sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
        }

        let link_draft_line = state.link_draft.and_then(|draft| {
            let (sp, _, _) = projected.get(draft.source as usize).copied()??;
            let from = (f32::from(sp.x), f32::from(sp.y));
            if let Some(ti) = draft.target {
                let (tp, tr, _) = projected.get(ti as usize).copied()??;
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

        let screen_pts_for_arrows: Vec<Point<Pixels>> = projected
            .iter()
            .map(|p| p.map(|(pt, _, _)| pt).unwrap_or_else(|| point(px(-1e6), px(-1e6))))
            .collect();

        let mut direction_anchors: Vec<u32> = Vec::with_capacity(2);
        if let Some(h) = state.effective_hover() {
            direction_anchors.push(h);
        }
        if let Some(source) = state.link_draft.map(|d| d.source) {
            if !direction_anchors.contains(&source) {
                direction_anchors.push(source);
            }
        }

        let direction_markers = if state.link_direction_markers_enabled {
            let mut markers = Vec::new();
            if let Some(selected) = state.selected_edge {
                if let Some(edge) = state.snapshot.edges.get(selected as usize) {
                    if projected.get(edge.a as usize).is_some_and(Option::is_some)
                        && projected.get(edge.b as usize).is_some_and(Option::is_some)
                    {
                        push_direction_markers(
                            &mut markers,
                            &screen_pts_for_arrows,
                            edge.a,
                            edge.b,
                            edge.a_to_b,
                            edge.b_to_a,
                        );
                    }
                }
            } else {
                for edge in &state.snapshot.edges {
                    if !direction_anchors.contains(&edge.a) && !direction_anchors.contains(&edge.b) {
                        continue;
                    }
                    if projected.get(edge.a as usize).is_some_and(Option::is_some)
                        && projected.get(edge.b as usize).is_some_and(Option::is_some)
                    {
                        push_direction_markers(
                            &mut markers,
                            &screen_pts_for_arrows,
                            edge.a,
                            edge.b,
                            edge.a_to_b,
                            edge.b_to_a,
                        );
                    }
                }
            }
            markers
        } else {
            Vec::new()
        };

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
        let neighbor_set = state.collect_3d_search_anchor_set();
        let group_set: HashSet<u32> = state.external_group.iter().copied().collect();

        // Build depth-sorted / degree-prioritized labels.
        let mut label_candidates: Vec<(usize, f32, u32)> = (0..node_count)
            .filter_map(|i| {
                let (pt, _, depth) = projected[i]?;
                let lx = f32::from(pt.x) - origin_x;
                let ly = f32::from(pt.y) - origin_y;
                if lx < -200.0 || lx > width + 200.0 || ly < -200.0 || ly > height + 200.0 {
                    return None;
                }
                Some((i, depth, state.snapshot.nodes[i].degree))
            })
            .collect();
        label_candidates.sort_unstable_by(|a, b| {
            let a_idx = a.0 as u32;
            let b_idx = b.0 as u32;
            let a_force = neighbor_set.contains(&a_idx) || group_set.contains(&a_idx);
            let b_force = neighbor_set.contains(&b_idx) || group_set.contains(&b_idx);
            b_force
                .cmp(&a_force)
                .then_with(|| a.1.total_cmp(&b.1))
                .then_with(|| b.2.cmp(&a.2))
        });

        let mut labels = Vec::new();
        const BUCKET_W: f32 = 128.0;
        const BUCKET_H: f32 = 32.0;
        let mut placed_rects: Vec<(f32, f32, f32, f32)> = Vec::new();
        let mut rect_grid: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
        let font_family = crate::fonts::ui_font_family();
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

        for (i, depth, _) in label_candidates {
            if labels.len() >= MAX_LABELS {
                break;
            }
            let idx_u32 = i as u32;
            if selected_edge_nodes.is_some_and(|(a, b)| a == idx_u32 || b == idx_u32) {
                continue;
            }
            if spotlight_mask.get(i).copied().unwrap_or(false) {
                continue;
            }
            let Some((pt, r, _)) = projected[i] else {
                continue;
            };
            let node = &state.snapshot.nodes[i];
            let fade = state.fade.get(&node.id).copied().unwrap_or(1.0);
            if fade < 0.1 {
                continue;
            }
            let slice = slice_for_depth(depth, min_depth, max_depth);
            let depth_t = slice as f32 / (DEPTH_SLICES - 1) as f32;
            let node_vis = state.node_vis.get(i).copied().unwrap_or(1.0);
            let in_group = group_set.contains(&idx_u32);
            let is_anchored = state.effective_hover() == Some(idx_u32) || neighbor_set.contains(&idx_u32);
            let force_show = is_anchored || (in_group && group_set.len() <= 12);
            let depth_alpha = if is_anchored || in_group {
                1.0
            } else {
                depth_shade(slice, depth_contrast)
            };
            let eff_alpha = (depth_alpha * fade * node_vis).clamp(0.0, 1.0);
            if eff_alpha <= 0.08 {
                continue;
            }
            let min_fs = (10.0 - 3.0 * depth_contrast) * label_scale;
            let max_fs = (14.5 + 5.0 * depth_contrast) * label_scale;
            let desired_font_size =
                ((7.5 + r * 0.42 + depth_t * 4.5 * depth_contrast) * label_scale)
                    .clamp(min_fs, max_fs)
                    .max(5.0);
            let (font_size, size_bucket) = quantize_label_font_size(desired_font_size, 5.0);
            let gap = (r * 0.2).clamp(3.0, 6.0);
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
            let sx = f32::from(pt.x) - text_w * 0.5;
            let sy = f32::from(pt.y) + r + gap;
            if sx + text_w < origin_x || sx > origin_x + width || sy + line_h < origin_y || sy > origin_y + height {
                continue;
            }
            let rect = (sx, sy, text_w, line_h);
            let pad_x = 8.0;
            let pad_y = 4.0;
            let bx0 = ((sx - pad_x) / BUCKET_W).floor() as i32;
            let bx1 = ((sx + text_w + pad_x) / BUCKET_W).floor() as i32;
            let by0 = ((sy - pad_y) / BUCKET_H).floor() as i32;
            let by1 = ((sy + line_h + pad_y) / BUCKET_H).floor() as i32;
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

        let pts_for_labels: Vec<Option<(Point<Pixels>, f32)>> = projected
            .iter()
            .map(|p| p.map(|(pt, r, _)| (pt, r)))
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
            slices,
            depth_contrast,
            dash_phase: state.dash_phase,
            link_draft_line,
            direction_markers,
            selected_edge,
            selected_labels,
            search_labels,
            handshake_labels,
            labels,
        }
    }

    pub(crate) fn paint(self, theme: &Theme, window: &mut Window, cx: &mut gpui::App) {
        let base_edge = with_alpha(theme.text_muted, 0.56);
        let active_edge = with_alpha(theme.accent, 0.92);
        let highlight_white = Rgba {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: 1.0,
        };

        for (s, slice) in self.slices.into_iter().enumerate() {
            let depth_factor = depth_shade(s, self.depth_contrast);
            let fog_t = (1.0 - depth_factor) * 0.65 * self.depth_contrast;
            for (b, edges) in slice.edges_dim.into_iter().enumerate() {
                if let Some(p) = build_edges_path(&edges, 0.95) {
                    let vis = vis_from_bucket_3d(b);
                    window.paint_path(p, with_alpha(base_edge, vis * depth_factor));
                }
            }
            for (b, edges) in slice.edges_accent.into_iter().enumerate() {
                let t = b as f32 / (VIS_BUCKETS_3D - 1) as f32;
                if let Some(p) = build_edges_path(&edges, 1.0 + 0.65 * t) {
                    let col = lerp_color(base_edge, active_edge, t);
                    window.paint_path(p, with_alpha(col, 0.55 + 0.45 * depth_factor));
                }
            }
            for (b, edges) in slice.edges_common.into_iter().enumerate() {
                let t = b as f32 / (VIS_BUCKETS_3D - 1) as f32;
                let segs =
                    build_dash_segments(&edges, DASH_LENGTH_PX, DASH_GAP_PX, self.dash_phase);
                if let Some(p) = build_edges_path(&segs, 1.0 + 0.65 * t) {
                    let col = lerp_color(base_edge, active_edge, t);
                    window.paint_path(p, with_alpha(col, 0.55 + 0.45 * depth_factor));
                }
            }

            for (b, nodes) in slice.unresolved.into_iter().enumerate() {
                let vis = vis_from_bucket_3d(b);
                let col = lerp_color(
                    with_alpha(theme.text_muted, 0.55 * vis * depth_factor),
                    theme.bg_editor,
                    fog_t,
                );
                paint_sphere_batch(&nodes, col, highlight_white, window);
            }
            let attachment_base = theme.text_muted;
            for (b, nodes) in slice.attachments.into_iter().enumerate() {
                let vis = vis_from_bucket_3d(b);
                let col = lerp_color(
                    with_alpha(attachment_base, 0.74 * vis * depth_factor),
                    theme.bg_editor,
                    fog_t,
                );
                paint_sphere_batch(&nodes, col, highlight_white, window);
            }
            let tag_base = lerp_color(theme.text_secondary, theme.accent, 0.55);
            for (b, nodes) in slice.tags.into_iter().enumerate() {
                let vis = vis_from_bucket_3d(b);
                let col = lerp_color(
                    with_alpha(tag_base, 0.88 * vis * depth_factor),
                    theme.bg_editor,
                    fog_t,
                );
                paint_sphere_batch(&nodes, col, highlight_white, window);
            }
            for (b, nodes) in slice.notes.into_iter().enumerate() {
                let vis = vis_from_bucket_3d(b);
                let col = lerp_color(
                    with_alpha(theme.text_secondary, 0.94 * vis * depth_factor),
                    theme.bg_editor,
                    fog_t,
                );
                paint_sphere_batch(&nodes, col, highlight_white, window);
            }
            for (_, center, r, accent, ring, kind) in slice.accent_nodes {
                let base = match kind {
                    NodeKind::Note => with_alpha(theme.text_secondary, 0.95),
                    NodeKind::Unresolved => with_alpha(theme.text_muted, 0.55),
                    NodeKind::Tag => with_alpha(tag_base, 0.88),
                    NodeKind::Attachment => with_alpha(attachment_base, 0.74),
                };
                let col = lerp_color(base, theme.accent, accent);
                paint_sphere_batch(&[(center, r)], col, highlight_white, window);
                if ring > 0.02 {
                    if let Some(ring_path) = build_ring_path(center, r + 3.0 * ring, 1.8) {
                        window.paint_path(ring_path, with_alpha(theme.accent, ring));
                    }
                }
            }
        }

        if let Some((a, b)) = self.selected_edge {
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

        let label_bounds = gpui::Bounds {
            origin: point(px(0.), px(0.)),
            size: window.viewport_size(),
        };
        window.paint_layer(label_bounds, |window| {
            for (origin, line_h, shaped) in self.labels.into_iter().rev() {
                let _ = shaped.paint_without_layer(origin, px(line_h), window, cx);
            }
            for (origin, line_h, shaped) in self.selected_labels {
                let _ = shaped.paint_without_layer(origin, px(line_h), window, cx);
            }
            for (origin, line_h, shaped) in self.search_labels {
                let _ = shaped.paint_without_layer(origin, px(line_h), window, cx);
            }
            for (origin, line_h, shaped) in self.handshake_labels {
                let _ = shaped.paint_without_layer(origin, px(line_h), window, cx);
            }
        });
    }
}
