//! Damped d3-force-compatible live physics simulation for `GraphSnapshot`,
//! supporting both 2D (`Quadtree`) and 3D (`Octree`) layout modes.

use std::collections::HashMap;

use super::model::{GraphEdge, GraphSnapshot};
use super::octree::Octree;
use super::quad::Quadtree;
use super::{
    ALPHA_DECAY, ALPHA_MIN, ALPHA_START, ALPHA_TARGET, CENTER_STRENGTH, COLLIDE_RADIUS,
    COLLIDE_STRENGTH, LINK_DISTANCE, REHEAT_ALPHA, VELOCITY_DECAY,
};

const GOLDEN_ANGLE: f32 = 2.399_963_2;
/// `PI * 20 / (9 + sqrt(221))` used by `d3-force-3d` for 3D spherical seeding.
const MARKOV_YAW_ANGLE: f32 = 2.632_615;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) enum GraphDimension {
    #[default]
    TwoD,
    ThreeD,
}

#[derive(Clone, Debug)]
pub(crate) struct SimNode {
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) z: f32,
    pub(crate) vx: f32,
    pub(crate) vy: f32,
    pub(crate) vz: f32,
    pub(crate) size: f32,
    pub(crate) degree: u32,
    pub(crate) pinned: Option<(f32, f32, f32)>,
}

pub(crate) fn node_size_for_degree(degree: u32) -> f32 {
    (7.0 + 4.5 * (degree as f32).sqrt()).clamp(7.0, 36.0)
}

fn hash_str(s: &str) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325_u64;
    for b in s.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    if h == 0 { 1 } else { h }
}

fn next_unit(rng: &mut u64) -> f32 {
    let mut x = *rng;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    *rng = if x == 0 { 1 } else { x };
    ((x >> 40) as f32) / ((1_u32 << 24) as f32)
}

fn seed_position(i: usize, dim: GraphDimension) -> (f32, f32, f32) {
    let idx = i as f32;
    match dim {
        GraphDimension::TwoD => {
            let r = 10.0 * idx.sqrt();
            let angle = idx * GOLDEN_ANGLE;
            (r * angle.cos(), r * angle.sin(), 0.0)
        }
        GraphDimension::ThreeD => {
            let r = 10.0 * (0.5 + idx).cbrt();
            let roll = idx * GOLDEN_ANGLE;
            let yaw = idx * MARKOV_YAW_ANGLE;
            (
                r * roll.sin() * yaw.cos(),
                r * roll.cos(),
                r * roll.sin() * yaw.sin(),
            )
        }
    }
}

pub(crate) struct GraphSim {
    nodes: Vec<SimNode>,
    edges: Vec<GraphEdge>,
    dimension: GraphDimension,
    alpha: f32,
    alpha_target: f32,
    pub(crate) repulsion_scale: f32,
    pub(crate) link_distance_scale: f32,
    pub(crate) center_scale: f32,
    quad_coords: Vec<(f32, f32)>,
    oct_coords: Vec<(f32, f32, f32)>,
    tree_stack: Vec<u32>,
}

impl GraphSim {
    pub(crate) fn from_snapshot(snapshot: &GraphSnapshot) -> Self {
        Self::from_snapshot_with_dimension(snapshot, GraphDimension::TwoD)
    }

    pub(crate) fn from_snapshot_with_dimension(
        snapshot: &GraphSnapshot,
        dimension: GraphDimension,
    ) -> Self {
        let mut nodes = Vec::with_capacity(snapshot.nodes.len());
        for (i, node) in snapshot.nodes.iter().enumerate() {
            let (x, y, z) = seed_position(i, dimension);
            nodes.push(SimNode {
                x,
                y,
                z,
                vx: 0.0,
                vy: 0.0,
                vz: 0.0,
                size: node_size_for_degree(node.degree),
                degree: node.degree,
                pinned: None,
            });
        }
        Self {
            nodes,
            edges: snapshot.edges.clone(),
            dimension,
            alpha: if snapshot.nodes.is_empty() { 0.0 } else { ALPHA_START },
            alpha_target: ALPHA_TARGET,
            repulsion_scale: 1.0,
            link_distance_scale: 1.0,
            center_scale: 1.0,
            quad_coords: Vec::with_capacity(snapshot.nodes.len()),
            oct_coords: Vec::with_capacity(snapshot.nodes.len()),
            tree_stack: Vec::with_capacity(64),
        }
    }

    pub(crate) fn dimension(&self) -> GraphDimension {
        self.dimension
    }

    pub(crate) fn clear(&mut self) {
        self.nodes.clear();
        self.nodes.shrink_to_fit();
        self.edges.clear();
        self.edges.shrink_to_fit();
        self.quad_coords.clear();
        self.quad_coords.shrink_to_fit();
        self.oct_coords.clear();
        self.oct_coords.shrink_to_fit();
        self.tree_stack.clear();
        self.tree_stack.shrink_to_fit();
        self.alpha = 0.0;
    }

    /// Switches between 2D and 3D simulation while preserving `(x, y)`
    /// positions and smoothly unfolding into or collapsing from Z.
    pub(crate) fn set_dimension(&mut self, next: GraphDimension) {
        if self.dimension == next {
            return;
        }
        self.dimension = next;
        match next {
            GraphDimension::TwoD => {
                for node in &mut self.nodes {
                    node.z = 0.0;
                    node.vz = 0.0;
                    if let Some((fx, fy, _)) = node.pinned {
                        node.pinned = Some((fx, fy, 0.0));
                    }
                }
                if !self.nodes.is_empty() {
                    self.reheat(REHEAT_ALPHA);
                }
            }
            GraphDimension::ThreeD => {
                let max_r = self
                    .nodes
                    .iter()
                    .map(|n| n.x.hypot(n.y))
                    .fold(0.0_f32, f32::max);
                let spread_z = (max_r * 0.65).max(80.0);
                for (i, node) in self.nodes.iter_mut().enumerate() {
                    let mut rng = hash_str(&format!("z:{i}"));
                    node.z = (next_unit(&mut rng) - 0.5) * spread_z;
                    node.vx = 0.0;
                    node.vy = 0.0;
                    node.vz = 0.0;
                    node.pinned = None;
                }
                if !self.nodes.is_empty() {
                    self.reheat(0.6);
                }
            }
        }
    }

    /// Replaces the graph topology while preserving positions and velocities of
    /// existing nodes by `id` and spawning new nodes cleanly near neighbors or
    /// around the current cloud.
    pub(crate) fn replace(
        &mut self,
        prev_snapshot: &GraphSnapshot,
        next_snapshot: &GraphSnapshot,
    ) {
        let mut existing: HashMap<&str, SimNode> = HashMap::with_capacity(prev_snapshot.nodes.len());
        let mut max_radius = 0.0_f32;
        for (i, node) in prev_snapshot.nodes.iter().enumerate() {
            if let Some(sim_node) = self.nodes.get(i) {
                let r = match self.dimension {
                    GraphDimension::TwoD => sim_node.x.hypot(sim_node.y),
                    GraphDimension::ThreeD => {
                        (sim_node.x * sim_node.x + sim_node.y * sim_node.y + sim_node.z * sim_node.z)
                            .sqrt()
                    }
                };
                max_radius = max_radius.max(r);
                existing.insert(node.id.as_str(), sim_node.clone());
            }
        }

        let new_count = next_snapshot
            .nodes
            .iter()
            .filter(|n| !existing.contains_key(n.id.as_str()))
            .count();
        let spread = 60.0 * (new_count.max(1) as f32).sqrt();
        let ring_outer = (max_radius * max_radius
            + 3600.0 * (new_count.max(1) as f32) / std::f32::consts::PI)
            .sqrt();

        let mut next_nodes = Vec::with_capacity(next_snapshot.nodes.len());
        for (idx, node) in next_snapshot.nodes.iter().enumerate() {
            if let Some(old) = existing.get(node.id.as_str()) {
                let mut kept = old.clone();
                kept.degree = node.degree;
                kept.size = node_size_for_degree(node.degree);
                if self.dimension == GraphDimension::TwoD {
                    kept.z = 0.0;
                    kept.vz = 0.0;
                }
                next_nodes.push(kept);
                continue;
            }

            let mut rng = hash_str(&node.id);
            let mut sum_x = 0.0_f32;
            let mut sum_y = 0.0_f32;
            let mut sum_z = 0.0_f32;
            let mut placed_neighbors = 0usize;
            if let Some(neighbors) = next_snapshot.adjacency.get(idx) {
                for &nbr_idx in neighbors {
                    if let Some(nbr_id) = next_snapshot.nodes.get(nbr_idx as usize).map(|n| n.id.as_str()) {
                        if let Some(nbr) = existing.get(nbr_id) {
                            sum_x += nbr.x;
                            sum_y += nbr.y;
                            sum_z += nbr.z;
                            placed_neighbors += 1;
                        }
                    }
                }
            }

            let (x, y, z) = if placed_neighbors > 0 {
                let cx = sum_x / placed_neighbors as f32;
                let cy = sum_y / placed_neighbors as f32;
                let cz = sum_z / placed_neighbors as f32;
                let jx = (next_unit(&mut rng) - 0.5) * spread;
                let jy = (next_unit(&mut rng) - 0.5) * spread;
                let jz = if self.dimension == GraphDimension::ThreeD {
                    (next_unit(&mut rng) - 0.5) * spread
                } else {
                    0.0
                };
                (cx + jx, cy + jy, cz + jz)
            } else {
                let angle = next_unit(&mut rng) * std::f32::consts::TAU;
                let u = next_unit(&mut rng).sqrt();
                let r = max_radius + u * (ring_outer - max_radius);
                if self.dimension == GraphDimension::ThreeD {
                    let cos_phi = 2.0 * next_unit(&mut rng) - 1.0;
                    let sin_phi = (1.0 - cos_phi * cos_phi).max(0.0).sqrt();
                    (r * sin_phi * angle.cos(), r * cos_phi, r * sin_phi * angle.sin())
                } else {
                    (r * angle.cos(), r * angle.sin(), 0.0)
                }
            };

            next_nodes.push(SimNode {
                x,
                y,
                z,
                vx: 0.0,
                vy: 0.0,
                vz: 0.0,
                size: node_size_for_degree(node.degree),
                degree: node.degree,
                pinned: None,
            });
        }

        self.nodes = next_nodes;
        self.edges = next_snapshot.edges.clone();
        if !self.nodes.is_empty() {
            self.reheat(REHEAT_ALPHA);
        } else {
            self.alpha = 0.0;
        }
    }

    pub(crate) fn update_edges_in_place(&mut self, snapshot: &GraphSnapshot) {
        self.edges = snapshot.edges.clone();
        for (i, node) in snapshot.nodes.iter().enumerate() {
            if let Some(sim_node) = self.nodes.get_mut(i) {
                sim_node.degree = node.degree;
                sim_node.size = node_size_for_degree(node.degree);
            }
        }
        self.reheat(REHEAT_ALPHA);
    }

    pub(crate) fn is_active(&self) -> bool {
        !self.nodes.is_empty()
            && (self.alpha > ALPHA_MIN
                || self.alpha_target > ALPHA_MIN
                || self.nodes.iter().any(|n| n.pinned.is_some()))
    }

    #[cfg(test)]
    pub(crate) fn alpha(&self) -> f32 {
        self.alpha
    }

    pub(crate) fn reheat(&mut self, min_alpha: f32) {
        if !self.nodes.is_empty() {
            self.alpha = self.alpha.max(min_alpha);
        }
    }

    pub(crate) fn set_alpha_target(&mut self, target: f32) {
        self.alpha_target = target;
    }

    pub(crate) fn set_pinned(&mut self, node: u32, pos: Option<(f32, f32)>) {
        let z = self.nodes.get(node as usize).map(|n| n.z).unwrap_or(0.0);
        self.set_pinned_3d(node, pos.map(|(x, y)| (x, y, z)));
    }

    pub(crate) fn set_pinned_3d(&mut self, node: u32, pos: Option<(f32, f32, f32)>) {
        if let Some(n) = self.nodes.get_mut(node as usize) {
            n.pinned = pos;
            if let Some((x, y, z)) = pos {
                n.x = x;
                n.y = y;
                n.z = z;
                n.vx = 0.0;
                n.vy = 0.0;
                n.vz = 0.0;
            }
        }
    }

    pub(crate) fn positions(&self) -> &[SimNode] {
        &self.nodes
    }

    pub(crate) fn tick(&mut self) {
        if self.nodes.is_empty() {
            return;
        }
        let alpha = self.alpha;
        if alpha <= ALPHA_MIN && self.alpha_target <= ALPHA_MIN {
            for n in &mut self.nodes {
                if let Some((fx, fy, fz)) = n.pinned {
                    n.x = fx;
                    n.y = fy;
                    n.z = if self.dimension == GraphDimension::ThreeD { fz } else { 0.0 };
                    n.vx = 0.0;
                    n.vy = 0.0;
                    n.vz = 0.0;
                }
            }
            return;
        }

        let is_3d = self.dimension == GraphDimension::ThreeD;
        let link_dist = LINK_DISTANCE * self.link_distance_scale;
        let repulsion = self.repulsion_scale;
        let center_k = CENTER_STRENGTH * self.center_scale * alpha;

        // 1. Link springs
        for edge in &self.edges {
            let si = edge.a as usize;
            let ti = edge.b as usize;
            if si >= self.nodes.len() || ti >= self.nodes.len() {
                continue;
            }
            let s_deg = self.nodes[si].degree.max(1) as f32;
            let t_deg = self.nodes[ti].degree.max(1) as f32;
            let mut dx = (self.nodes[ti].x + self.nodes[ti].vx) - (self.nodes[si].x + self.nodes[si].vx);
            let mut dy = (self.nodes[ti].y + self.nodes[ti].vy) - (self.nodes[si].y + self.nodes[si].vy);
            let mut dz = if is_3d {
                (self.nodes[ti].z + self.nodes[ti].vz) - (self.nodes[si].z + self.nodes[si].vz)
            } else {
                0.0
            };
            let mut d = (dx * dx + dy * dy + dz * dz).sqrt();
            if d < 1e-4 {
                let angle = ((si + ti) as f32 + 1.0) * GOLDEN_ANGLE;
                dx = angle.cos() * 1e-3;
                dy = angle.sin() * 1e-3;
                dz = if is_3d { ((si + ti) as f32 * 0.7).sin() * 1e-3 } else { 0.0 };
                d = (dx * dx + dy * dy + dz * dz).sqrt().max(1e-4);
            }
            let strength = 1.0 / s_deg.min(t_deg);
            let k = (d - link_dist) / d * alpha * strength;
            let bias = s_deg / (s_deg + t_deg);
            self.nodes[ti].vx -= dx * k * bias;
            self.nodes[ti].vy -= dy * k * bias;
            self.nodes[si].vx += dx * k * (1.0 - bias);
            self.nodes[si].vy += dy * k * (1.0 - bias);
            if is_3d {
                self.nodes[ti].vz -= dz * k * bias;
                self.nodes[si].vz += dz * k * (1.0 - bias);
            }
        }

        // 2. Barnes-Hut many-body charge + 3. Collisions
        if is_3d {
            self.oct_coords.clear();
            self.oct_coords
                .extend(self.nodes.iter().map(|n| (n.x, n.y, n.z)));
            let tree = Octree::build(&self.oct_coords);
            for (i, node) in self.nodes.iter_mut().enumerate() {
                let (dvx, dvy, dvz) =
                    tree.apply_charge(i, (node.x, node.y, node.z), alpha, &mut self.tree_stack);
                node.vx += dvx * repulsion;
                node.vy += dvy * repulsion;
                node.vz += dvz * repulsion;
            }
            self.apply_collisions_3d(alpha);
        } else {
            self.quad_coords.clear();
            self.quad_coords.extend(self.nodes.iter().map(|n| (n.x, n.y)));
            let tree = Quadtree::build(&self.quad_coords);
            for (i, node) in self.nodes.iter_mut().enumerate() {
                let (dvx, dvy) =
                    tree.apply_charge(i, (node.x, node.y), alpha, &mut self.tree_stack);
                node.vx += dvx * repulsion;
                node.vy += dvy * repulsion;
            }
            self.apply_collisions_2d(alpha);
        }

        // 4. Centering force + 5. Velocity decay + 6. Position integration
        for node in &mut self.nodes {
            node.vx += -node.x * center_k;
            node.vy += -node.y * center_k;
            node.vx *= VELOCITY_DECAY;
            node.vy *= VELOCITY_DECAY;
            if is_3d {
                node.vz += -node.z * center_k;
                node.vz *= VELOCITY_DECAY;
            } else {
                node.vz = 0.0;
            }
            if let Some((fx, fy, fz)) = node.pinned {
                node.x = fx;
                node.y = fy;
                node.z = if is_3d { fz } else { 0.0 };
                node.vx = 0.0;
                node.vy = 0.0;
                node.vz = 0.0;
            } else {
                node.x += node.vx;
                node.y += node.vy;
                if is_3d {
                    node.z += node.vz;
                } else {
                    node.z = 0.0;
                }
            }
        }

        // 7. Alpha cooling
        self.alpha += (self.alpha_target - self.alpha) * ALPHA_DECAY;
    }

    fn apply_collisions_2d(&mut self, alpha: f32) {
        let cell_size = COLLIDE_RADIUS;
        let min_dist = COLLIDE_RADIUS * 2.0;
        let min_dist_sq = min_dist * min_dist;
        let mut grid: HashMap<(i32, i32), Vec<usize>> = HashMap::with_capacity(self.nodes.len());

        for (i, node) in self.nodes.iter().enumerate() {
            let x = node.x + node.vx;
            let y = node.y + node.vy;
            let gx = (x / cell_size).floor() as i32;
            let gy = (y / cell_size).floor() as i32;
            grid.entry((gx, gy)).or_default().push(i);
        }

        for i in 0..self.nodes.len() {
            let xi = self.nodes[i].x + self.nodes[i].vx;
            let yi = self.nodes[i].y + self.nodes[i].vy;
            let gx = (xi / cell_size).floor() as i32;
            let gy = (yi / cell_size).floor() as i32;

            for oy in -1..=1 {
                for ox in -1..=1 {
                    let Some(bucket) = grid.get(&(gx + ox, gy + oy)) else {
                        continue;
                    };
                    for &j in bucket {
                        if j <= i {
                            continue;
                        }
                        let xj = self.nodes[j].x + self.nodes[j].vx;
                        let yj = self.nodes[j].y + self.nodes[j].vy;
                        let mut dx = xi - xj;
                        let mut dy = yi - yj;
                        let mut l = dx * dx + dy * dy;
                        if l >= min_dist_sq {
                            continue;
                        }
                        if l < 1e-6 {
                            let angle = ((i + j) as f32 + 0.5) * GOLDEN_ANGLE;
                            dx = angle.cos() * 1e-3;
                            dy = angle.sin() * 1e-3;
                            l = 1e-6;
                        }
                        let d = l.sqrt();
                        let shift = (min_dist - d) / d * 0.5 * COLLIDE_STRENGTH * alpha;
                        let sx = dx * shift;
                        let sy = dy * shift;
                        self.nodes[i].vx += sx;
                        self.nodes[i].vy += sy;
                        self.nodes[j].vx -= sx;
                        self.nodes[j].vy -= sy;
                    }
                }
            }
        }
    }

    fn apply_collisions_3d(&mut self, alpha: f32) {
        let cell_size = COLLIDE_RADIUS;
        let min_dist = COLLIDE_RADIUS * 2.0;
        let min_dist_sq = min_dist * min_dist;
        let mut grid: HashMap<(i32, i32, i32), Vec<usize>> =
            HashMap::with_capacity(self.nodes.len());

        for (i, node) in self.nodes.iter().enumerate() {
            let x = node.x + node.vx;
            let y = node.y + node.vy;
            let z = node.z + node.vz;
            let gx = (x / cell_size).floor() as i32;
            let gy = (y / cell_size).floor() as i32;
            let gz = (z / cell_size).floor() as i32;
            grid.entry((gx, gy, gz)).or_default().push(i);
        }

        for i in 0..self.nodes.len() {
            let xi = self.nodes[i].x + self.nodes[i].vx;
            let yi = self.nodes[i].y + self.nodes[i].vy;
            let zi = self.nodes[i].z + self.nodes[i].vz;
            let gx = (xi / cell_size).floor() as i32;
            let gy = (yi / cell_size).floor() as i32;
            let gz = (zi / cell_size).floor() as i32;

            for oz in -1..=1 {
                for oy in -1..=1 {
                    for ox in -1..=1 {
                        let Some(bucket) = grid.get(&(gx + ox, gy + oy, gz + oz)) else {
                            continue;
                        };
                        for &j in bucket {
                            if j <= i {
                                continue;
                            }
                            let xj = self.nodes[j].x + self.nodes[j].vx;
                            let yj = self.nodes[j].y + self.nodes[j].vy;
                            let zj = self.nodes[j].z + self.nodes[j].vz;
                            let mut dx = xi - xj;
                            let mut dy = yi - yj;
                            let mut dz = zi - zj;
                            let mut l = dx * dx + dy * dy + dz * dz;
                            if l >= min_dist_sq {
                                continue;
                            }
                            if l < 1e-6 {
                                let angle = ((i + j) as f32 + 0.5) * GOLDEN_ANGLE;
                                dx = angle.cos() * 1e-3;
                                dy = angle.sin() * 1e-3;
                                dz = ((i + j) as f32 * 0.7).cos() * 1e-3;
                                l = (dx * dx + dy * dy + dz * dz).max(1e-6);
                            }
                            let d = l.sqrt();
                            let shift = (min_dist - d) / d * 0.5 * COLLIDE_STRENGTH * alpha;
                            let sx = dx * shift;
                            let sy = dy * shift;
                            let sz = dz * shift;
                            self.nodes[i].vx += sx;
                            self.nodes[i].vy += sy;
                            self.nodes[i].vz += sz;
                            self.nodes[j].vx -= sx;
                            self.nodes[j].vy -= sy;
                            self.nodes[j].vz -= sz;
                        }
                    }
                }
            }
        }
    }
}
