//! Barnes-Hut octree for 3D many-body repulsion, matching the 2D `Quadtree`
//! law (`CHARGE_STRENGTH * mass * alpha / max(dist_sq, CHARGE_DISTANCE_MIN^2)`).

use super::{CHARGE_DISTANCE_MIN, CHARGE_STRENGTH, CHARGE_THETA};

const NO_CELL: u32 = u32::MAX;
const MAX_DEPTH: u32 = 24;
const GOLDEN_ANGLE: f32 = 2.399_963_2;

struct Cell {
    mass: f32,
    sum_x: f32,
    sum_y: f32,
    sum_z: f32,
    origin_x: f32,
    origin_y: f32,
    origin_z: f32,
    size: f32,
    children: [u32; 8],
    point: u32,
}

impl Cell {
    fn has_children(&self) -> bool {
        self.children.iter().any(|child| *child != NO_CELL)
    }
}

pub(crate) struct Octree {
    cells: Vec<Cell>,
}

impl Octree {
    pub(crate) fn build(coords: &[(f32, f32, f32)]) -> Self {
        if coords.is_empty() {
            return Self { cells: Vec::new() };
        }
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut min_z = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        let mut max_z = f32::NEG_INFINITY;
        for &(x, y, z) in coords {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            min_z = min_z.min(z);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
            max_z = max_z.max(z);
        }
        let size = (max_x - min_x)
            .max(max_y - min_y)
            .max(max_z - min_z)
            .max(1.0)
            * 1.01;
        let mut tree = Self {
            cells: Vec::with_capacity(coords.len() * 2),
        };
        tree.push_cell(min_x, min_y, min_z, size);
        for node in 0..coords.len() {
            tree.insert(0, node as u32, coords, 0);
        }
        tree
    }

    fn push_cell(&mut self, origin_x: f32, origin_y: f32, origin_z: f32, size: f32) -> u32 {
        self.cells.push(Cell {
            mass: 0.0,
            sum_x: 0.0,
            sum_y: 0.0,
            sum_z: 0.0,
            origin_x,
            origin_y,
            origin_z,
            size,
            children: [NO_CELL; 8],
            point: NO_CELL,
        });
        self.cells.len() as u32 - 1
    }

    fn insert(&mut self, cell: u32, node: u32, coords: &[(f32, f32, f32)], depth: u32) {
        let index = cell as usize;
        let (x, y, z) = coords[node as usize];
        self.cells[index].mass += 1.0;
        self.cells[index].sum_x += x;
        self.cells[index].sum_y += y;
        self.cells[index].sum_z += z;
        if self.cells[index].mass == 1.0 {
            self.cells[index].point = node;
            return;
        }
        if depth >= MAX_DEPTH {
            return;
        }
        if let Some(resident) = self.take_point(index) {
            let octant = self.octant(index, coords[resident as usize]);
            let child = self.ensure_child(index, octant);
            self.insert(child, resident, coords, depth + 1);
        }
        let octant = self.octant(index, (x, y, z));
        let child = self.ensure_child(index, octant);
        self.insert(child, node, coords, depth + 1);
    }

    fn take_point(&mut self, index: usize) -> Option<u32> {
        let resident = self.cells[index].point;
        if resident == NO_CELL {
            return None;
        }
        self.cells[index].point = NO_CELL;
        Some(resident)
    }

    fn octant(&self, index: usize, pos: (f32, f32, f32)) -> usize {
        let cell = &self.cells[index];
        let middle = cell.size * 0.5;
        let right = pos.0 >= cell.origin_x + middle;
        let bottom = pos.1 >= cell.origin_y + middle;
        let back = pos.2 >= cell.origin_z + middle;
        usize::from(right) + usize::from(bottom) * 2 + usize::from(back) * 4
    }

    fn ensure_child(&mut self, index: usize, octant: usize) -> u32 {
        let existing = self.cells[index].children[octant];
        if existing != NO_CELL {
            return existing;
        }
        let half = self.cells[index].size * 0.5;
        let origin_x = self.cells[index].origin_x + if octant & 1 != 0 { half } else { 0.0 };
        let origin_y = self.cells[index].origin_y + if octant & 2 != 0 { half } else { 0.0 };
        let origin_z = self.cells[index].origin_z + if octant & 4 != 0 { half } else { 0.0 };
        let child = self.push_cell(origin_x, origin_y, origin_z, half);
        self.cells[index].children[octant] = child;
        child
    }

    /// Accumulates d3-force-3d many-body charge velocity delta for `node`.
    pub(crate) fn apply_charge(
        &self,
        node: usize,
        pos: (f32, f32, f32),
        alpha: f32,
        stack: &mut Vec<u32>,
    ) -> (f32, f32, f32) {
        if self.cells.is_empty() {
            return (0.0, 0.0, 0.0);
        }
        let theta_sq = CHARGE_THETA * CHARGE_THETA;
        let dist_min_sq = CHARGE_DISTANCE_MIN * CHARGE_DISTANCE_MIN;
        stack.clear();
        stack.push(0);
        let mut dvx = 0.0_f32;
        let mut dvy = 0.0_f32;
        let mut dvz = 0.0_f32;

        while let Some(index) = stack.pop() {
            let cell = &self.cells[index as usize];
            if cell.mass == 0.0 || (!cell.has_children() && cell.point as usize == node) {
                continue;
            }
            let cx = cell.sum_x / cell.mass;
            let cy = cell.sum_y / cell.mass;
            let cz = cell.sum_z / cell.mass;
            let mut dx = cx - pos.0;
            let mut dy = cy - pos.1;
            let mut dz = cz - pos.2;
            let mut l = dx * dx + dy * dy + dz * dz;

            if !cell.has_children() || (cell.size * cell.size) / theta_sq < l {
                if l < 1e-6 {
                    let yaw = (node as f32 + index as f32 * 0.37) * GOLDEN_ANGLE;
                    let pitch = (node as f32 * 0.61 + index as f32) * 1.13;
                    dx = yaw.cos() * pitch.cos() * 1e-3;
                    dy = pitch.sin() * 1e-3;
                    dz = yaw.sin() * pitch.cos() * 1e-3;
                    l = 1e-6;
                }
                let denom = l.max(dist_min_sq);
                let w = CHARGE_STRENGTH * cell.mass * alpha / denom;
                dvx += dx * w;
                dvy += dy * w;
                dvz += dz * w;
                continue;
            }

            for child in cell.children {
                if child != NO_CELL {
                    stack.push(child);
                }
            }
        }

        (dvx, dvy, dvz)
    }
}
