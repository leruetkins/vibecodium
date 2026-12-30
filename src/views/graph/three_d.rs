//! 3D interaction, hit-testing, and 2D/3D mode switching for `GraphViewState`.

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use gpui::{div, prelude::*, px, Context, CursorStyle, ElementId, IntoElement, MouseButton};

use crate::graph::{GraphDimension, NodeKind, ALPHA_TARGET, MAX_RENDER_NODES, REHEAT_ALPHA};
use crate::theme::Theme;
use crate::views::app_view::AppView;
use crate::workspace::TabId;

use super::{distance_to_segment, DragState, GraphAction, GraphViewState, LinkDraft, DRAG_THRESHOLD_PX};

impl GraphViewState {
    pub(crate) fn is_3d(&self) -> bool {
        self.sim.dimension() == GraphDimension::ThreeD
    }

    pub(crate) fn set_3d_mode(&mut self, enabled: bool) {
        let target_dim = if enabled {
            GraphDimension::ThreeD
        } else {
            GraphDimension::TwoD
        };
        if self.sim.dimension() == target_dim {
            return;
        }
        self.sim.set_dimension(target_dim);
        self.drag = None;
        self.link_draft = None;
        self.labels.clear();
        if enabled && !self.camera_3d.is_initialized() {
            self.camera_3d.snap_to_reset(self.snapshot.nodes.len());
        }
    }

    /// Returns a visibility mask matching the renderer's `MAX_RENDER_NODES` cap
    /// so hit-testing never picks culled nodes on huge vaults.
    pub(crate) fn visible_node_mask(&self) -> Option<Vec<bool>> {
        let node_count = self.snapshot.nodes.len();
        if node_count <= MAX_RENDER_NODES {
            return None;
        }
        let mut ranked: Vec<(usize, u32)> = self
            .snapshot
            .nodes
            .iter()
            .enumerate()
            .map(|(i, n)| (i, n.degree))
            .collect();
        ranked.sort_unstable_by_key(|a| std::cmp::Reverse(a.1));
        let mut mask = vec![false; node_count];
        for (idx, _) in ranked.into_iter().take(MAX_RENDER_NODES) {
            mask[idx] = true;
        }
        Some(mask)
    }

    /// Projected screen coordinates and screen radius for node `idx` in the
    /// active dimension (2D or 3D). Returns `None` if behind the 3D near plane.
    pub(crate) fn node_screen_pos_and_radius(
        &self,
        idx: usize,
    ) -> Option<((f32, f32), f32)> {
        let pos = self.sim.positions().get(idx)?;
        if !self.is_3d() {
            return Some((
                self.camera.graph_to_screen((pos.x, pos.y)),
                self.screen_radius(idx),
            ));
        }
        let basis = self.camera_3d.basis(self.viewport);
        let proj = basis.project((pos.x, pos.y, pos.z))?;
        let r = (pos.size * 0.5 * proj.scale * self.params.node_scale).clamp(1.5, 96.0);
        Some(((proj.sx, proj.sy), r))
    }

    /// Projected screen midpoint of an edge in the active dimension.
    pub(crate) fn edge_midpoint_screen(&self, a: u32, b: u32) -> Option<(f32, f32)> {
        let positions = self.sim.positions();
        let pa = positions.get(a as usize)?;
        let pb = positions.get(b as usize)?;
        if !self.is_3d() {
            let sa = self.camera.graph_to_screen((pa.x, pa.y));
            let sb = self.camera.graph_to_screen((pb.x, pb.y));
            return Some(((sa.0 + sb.0) * 0.5, (sa.1 + sb.1) * 0.5));
        }
        let basis = self.camera_3d.basis(self.viewport);
        let ca = basis.to_camera_space((pa.x, pa.y, pa.z));
        let cb = basis.to_camera_space((pb.x, pb.y, pb.z));
        let (ca, cb) = basis.clip_segment_cam(ca, cb)?;
        let sa = basis.project_cam_space(ca);
        let sb = basis.project_cam_space(cb);
        Some(((sa.sx + sb.sx) * 0.5, (sa.sy + sb.sy) * 0.5))
    }

    pub(crate) fn zoom_pct(&self) -> u32 {
        if self.is_3d() {
            self.camera_3d.zoom_pct()
        } else {
            (self.camera.scale * 100.0).round().max(1.0) as u32
        }
    }

    /// Smoothly spins the 3D sphere so node `idx` rotates from anywhere on the
    /// cloud into the front-center foreground.
    pub(crate) fn focus_node_3d(&mut self, idx: usize) -> bool {
        if !self.is_3d() {
            return false;
        }
        let positions = self.sim.positions();
        let Some(node) = positions.get(idx) else {
            return false;
        };
        let point = [node.x, node.y, node.z];
        let mut sum = [0.0_f32; 3];
        for p in positions {
            sum[0] += p.x;
            sum[1] += p.y;
            sum[2] += p.z;
        }
        let inv = 1.0 / positions.len().max(1) as f32;
        let center = [sum[0] * inv, sum[1] * inv, sum[2] * inv];
        self.camera_3d.focus_point(point, center);
        self.hover = Some(idx as u32);
        true
    }

    /// Front-most node hit in 3D perspective space.
    pub(crate) fn hit_test_3d(&self, local_pos: (f32, f32)) -> Option<u32> {
        let basis = self.camera_3d.basis(self.viewport);
        let mask = self.visible_node_mask();
        let mut best: Option<(u32, f32, f32)> = None; // (idx, depth, dist)
        for (idx, pos) in self.sim.positions().iter().enumerate() {
            if mask.as_ref().is_some_and(|m| !m[idx]) {
                continue;
            }
            let Some(proj) = basis.project((pos.x, pos.y, pos.z)) else {
                continue;
            };
            let r = (pos.size * 0.5 * proj.scale * self.params.node_scale).clamp(1.5, 96.0);
            let dist = (local_pos.0 - proj.sx).hypot(local_pos.1 - proj.sy);
            if dist <= r + 4.0 {
                let better = best.is_none_or(|(_, best_depth, best_dist)| {
                    proj.depth < best_depth - 2.0
                        || ((proj.depth - best_depth).abs() <= 2.0 && dist < best_dist)
                });
                if better {
                    best = Some((idx as u32, proj.depth, dist));
                }
            }
        }
        best.map(|(idx, _, _)| idx)
    }

    pub(crate) fn hit_test_edge_3d(&self, local_pos: (f32, f32)) -> Option<u32> {
        let basis = self.camera_3d.basis(self.viewport);
        let positions = self.sim.positions();
        let mask = self.visible_node_mask();
        let mut best: Option<(u32, f32, f32)> = None; // (idx, depth, dist)
        for (idx, edge) in self.snapshot.edges.iter().enumerate() {
            if mask
                .as_ref()
                .is_some_and(|m| !m[edge.a as usize] || !m[edge.b as usize])
            {
                continue;
            }
            let (Some(pa), Some(pb)) = (
                positions.get(edge.a as usize),
                positions.get(edge.b as usize),
            ) else {
                continue;
            };
            let ca = basis.to_camera_space((pa.x, pa.y, pa.z));
            let cb = basis.to_camera_space((pb.x, pb.y, pb.z));
            let Some((ca, cb)) = basis.clip_segment_cam(ca, cb) else {
                continue;
            };
            let sa = basis.project_cam_space(ca);
            let sb = basis.project_cam_space(cb);
            let dist = distance_to_segment(local_pos, (sa.sx, sa.sy), (sb.sx, sb.sy));
            if dist <= 6.0 {
                let mid_depth = (sa.depth + sb.depth) * 0.5;
                let better = best.is_none_or(|(_, best_depth, best_dist)| {
                    dist < best_dist - 1.5
                        || ((dist - best_dist).abs() <= 1.5 && mid_depth < best_depth)
                });
                if better {
                    best = Some((idx as u32, mid_depth, dist));
                }
            }
        }
        best.map(|(idx, _, _)| idx)
    }

    pub(crate) fn on_mouse_down_3d(
        &mut self,
        local_pos: (f32, f32),
        button: MouseButton,
        shift: bool,
        alt: bool,
    ) {
        if button == MouseButton::Middle {
            self.drag = Some(DragState::Pan {
                last_pos: local_pos,
            });
            return;
        }
        if button == MouseButton::Right {
            // Context menu opens on node/edge; background right-drag pans 3D camera.
            if self.hit_test_3d(local_pos).is_none() && self.hit_test_edge_3d(local_pos).is_none() {
                self.drag = Some(DragState::Pan {
                    last_pos: local_pos,
                });
            }
            return;
        }
        if button != MouseButton::Left || self.link_draft.is_some() {
            return;
        }
        if let Some(node_idx) = self.hit_test_3d(local_pos) {
            if shift
                && self
                    .snapshot
                    .nodes
                    .get(node_idx as usize)
                    .is_some_and(|n| n.kind == NodeKind::Note)
            {
                self.link_notice = None;
                self.link_draft = Some(LinkDraft {
                    source: node_idx,
                    cursor_screen: local_pos,
                    target: None,
                });
                self.drag = None;
                return;
            }
            let depth = self
                .sim
                .positions()
                .get(node_idx as usize)
                .map(|p| self.camera_3d.basis(self.viewport).to_camera_space((p.x, p.y, p.z))[2])
                .unwrap_or(self.camera_3d.distance);
            self.selected_edge = None;
            self.drag = Some(DragState::Node3D {
                node: node_idx,
                start_pos: local_pos,
                depth,
                moved: false,
            });
        } else if !alt && self.hit_test_edge_3d(local_pos).is_some() {
            let edge_idx = self.hit_test_edge_3d(local_pos).expect("checked above");
            self.selected_edge = Some(edge_idx);
            self.drag = Some(DragState::Orbit {
                last_pos: local_pos,
            });
        } else if alt {
            self.selected_edge = None;
            self.drag = Some(DragState::Pan {
                last_pos: local_pos,
            });
        } else {
            self.selected_edge = None;
            self.drag = Some(DragState::Orbit {
                last_pos: local_pos,
            });
        }
    }

    pub(crate) fn on_mouse_move_3d(&mut self, local_pos: (f32, f32)) -> bool {
        if let Some(mut draft) = self.link_draft {
            draft.cursor_screen = local_pos;
            draft.target = self.hit_test_link_target(local_pos, draft.source);
            self.hover = draft.target.or(Some(draft.source));
            self.link_draft = Some(draft);
            return true;
        }

        if let Some(drag) = self.drag {
            match drag {
                DragState::Node3D {
                    node,
                    start_pos,
                    depth,
                    mut moved,
                } => {
                    if !moved {
                        let d = (local_pos.0 - start_pos.0).hypot(local_pos.1 - start_pos.1);
                        if d > DRAG_THRESHOLD_PX {
                            moved = true;
                            self.sim.set_alpha_target(REHEAT_ALPHA);
                            self.sim.reheat(REHEAT_ALPHA);
                        }
                    }
                    if moved {
                        let world =
                            self.camera_3d
                                .screen_to_world_at_depth(local_pos, depth, self.viewport);
                        self.sim.set_pinned_3d(node, Some(world));
                        self.sim.reheat(REHEAT_ALPHA);
                    }
                    self.drag = Some(DragState::Node3D {
                        node,
                        start_pos,
                        depth,
                        moved,
                    });
                    self.hover = Some(node);
                    return true;
                }
                DragState::Orbit { last_pos } => {
                    self.camera_3d
                        .orbit_by(local_pos.0 - last_pos.0, local_pos.1 - last_pos.1);
                    self.drag = Some(DragState::Orbit {
                        last_pos: local_pos,
                    });
                    return true;
                }
                DragState::Pan { last_pos } => {
                    self.camera_3d.pan_by(
                        local_pos.0 - last_pos.0,
                        local_pos.1 - last_pos.1,
                        self.viewport,
                    );
                    self.drag = Some(DragState::Pan {
                        last_pos: local_pos,
                    });
                    return true;
                }
                DragState::Node { .. } => {}
            }
        }

        let next_hover = self.hit_test_3d(local_pos);
        if next_hover != self.hover {
            self.hover = next_hover;
            return true;
        }
        false
    }

    pub(crate) fn on_mouse_up_3d(
        &mut self,
        local_pos: (f32, f32),
        button: MouseButton,
    ) -> GraphAction {
        if matches!(button, MouseButton::Right | MouseButton::Middle) {
            if matches!(self.drag, Some(DragState::Pan { .. })) {
                self.drag = None;
            }
            return GraphAction::None;
        }
        if button != MouseButton::Left {
            return GraphAction::None;
        }
        if let Some(draft) = self.link_draft.take() {
            let target = self.hit_test_link_target(local_pos, draft.source);
            self.hover = self.hit_test_3d(local_pos);
            if let Some(target_idx) = target {
                return GraphAction::CreateLink {
                    source: draft.source,
                    target: target_idx,
                };
            }
            return GraphAction::None;
        }

        let Some(drag) = self.drag.take() else {
            return GraphAction::None;
        };

        match drag {
            DragState::Node3D { node, moved, .. } => {
                self.sim.set_pinned_3d(node, None);
                self.sim.set_alpha_target(ALPHA_TARGET);
                if moved {
                    self.sim.reheat(0.1);
                    return GraphAction::None;
                }
                if let Some(graph_node) = self.snapshot.nodes.get(node as usize) {
                    if let Some(path) = &graph_node.path {
                        return GraphAction::Open(path.clone());
                    }
                }
                GraphAction::None
            }
            DragState::Orbit { .. } | DragState::Pan { .. } | DragState::Node { .. } => {
                GraphAction::None
            }
        }
    }

    pub(crate) fn collect_3d_search_anchor_set(&self) -> HashSet<u32> {
        let mut set = HashSet::new();
        if let Some(h) = self.effective_hover() {
            set.insert(h);
            if let Some(adj) = self.snapshot.adjacency.get(h as usize) {
                set.extend(adj.iter().copied());
            }
        }
        if let Some(s) = self.link_draft.map(|d| d.source) {
            set.insert(s);
            if let Some(adj) = self.snapshot.adjacency.get(s as usize) {
                set.extend(adj.iter().copied());
            }
        }
        set
    }
}

impl AppView {
    /// Renders the bottom-right graph pills: the 2D/3D mode toggle and the zoom
    /// percentage / camera-reset button.
    pub(crate) fn render_graph_bottom_pills(
        &self,
        tab_id: TabId,
        state_rc: Rc<RefCell<GraphViewState>>,
        is_3d: bool,
        zoom_pct: u32,
        theme: &Theme,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let mode_rc = Rc::clone(&state_rc);
        let reset_rc = state_rc;
        let mode_label = if is_3d {
            self.t("graph.mode_3d")
        } else {
            self.t("graph.mode_2d")
        };

        div()
            .absolute()
            .right(px(12.0))
            .bottom(px(12.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .child(
                div()
                    .id(ElementId::Name(format!("graph-mode-pill-{}", tab_id.0).into()))
                    .px(px(8.0))
                    .py(px(3.0))
                    .rounded_md()
                    .bg(theme.bg_card)
                    .border_1()
                    .border_color(if is_3d { theme.accent } else { theme.border })
                    .text_xs()
                    .text_color(if is_3d {
                        theme.accent
                    } else {
                        theme.text_secondary
                    })
                    .cursor(CursorStyle::PointingHand)
                    .hover(|s| s.bg(theme.bg_hover).text_color(theme.text_primary))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let next = !this.config.ui.graph_3d_mode;
                        this.config.ui.graph_3d_mode = next;
                        mode_rc.borrow_mut().set_3d_mode(next);
                        this.settings_model.update(cx, |settings, cx| {
                            settings.config.ui.graph_3d_mode = next;
                            settings.save(cx);
                        });
                        cx.notify();
                    }))
                    .child(mode_label),
            )
            .child(
                div()
                    .id(ElementId::Name(format!("graph-zoom-pill-{}", tab_id.0).into()))
                    .px(px(8.0))
                    .py(px(3.0))
                    .rounded_md()
                    .bg(theme.bg_card)
                    .border_1()
                    .border_color(theme.border)
                    .text_xs()
                    .text_color(theme.text_secondary)
                    .cursor(CursorStyle::PointingHand)
                    .hover(|s| s.bg(theme.bg_hover).text_color(theme.text_primary))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    .on_click(cx.listener(move |this, _, _window, cx| {
                        let was_3d = {
                            let mut st = reset_rc.borrow_mut();
                            if st.is_3d() {
                                let count = st.snapshot.nodes.len();
                                st.camera_3d.reset(count);
                                true
                            } else {
                                let vp = st.viewport;
                                st.camera.reset(vp);
                                false
                            }
                        };
                        if !was_3d {
                            this.state.session.graph_scale = 1.0;
                        }
                        cx.notify();
                    }))
                    .child(format!("{zoom_pct}%")),
            )
    }
}
