//! Barnes–Hut quadtree for many-body repulsion, ported from Aquilum's
//! `core/src/search/graph/force.rs` onto `f32` and d3-force's `1/d` charge law.

use super::{CHARGE_DISTANCE_MIN, CHARGE_STRENGTH, CHARGE_THETA};

const NO_CELL: u32 = u32::MAX;
const MAX_DEPTH: u32 = 24;
const GOLDEN_ANGLE: f32 = 2.399_963_2;

struct Cell {
    mass: f32,
    sum_x: f32,
    sum_y: f32,
    origin_x: f32,
    origin_y: f32,
    size: f32,
    children: [u32; 4],
    point: u32,
}

impl Cell {
    fn has_children(&self) -> bool {
        self.children.iter().any(|child| *child != NO_CELL)
    }
}

pub(crate) struct Quadtree {
    cells: Vec<Cell>,
}

impl Quadtree {
    pub(crate) fn build(coords: &[(f32, f32)]) -> Self {
        if coords.is_empty() {
            return Self { cells: Vec::new() };
        }
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for &(x, y) in coords {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
        let size = (max_x - min_x).max(max_y - min_y).max(1.0) * 1.01;
        let mut tree = Self {
            cells: Vec::with_capacity(coords.len() * 2),
        };
        tree.push_cell(min_x, min_y, size);
        for node in 0..coords.len() {
            tree.insert(0, node as u32, coords, 0);
        }
        tree
    }

    fn push_cell(&mut self, origin_x: f32, origin_y: f32, size: f32) -> u32 {
        self.cells.push(Cell {
            mass: 0.0,
            sum_x: 0.0,
            sum_y: 0.0,
            origin_x,
            origin_y,
            size,
            children: [NO_CELL; 4],
            point: NO_CELL,
        });
        self.cells.len() as u32 - 1
    }

    fn insert(&mut self, cell: u32, node: u32, coords: &[(f32, f32)], depth: u32) {
        let index = cell as usize;
        let (x, y) = coords[node as usize];
        self.cells[index].mass += 1.0;
        self.cells[index].sum_x += x;
        self.cells[index].sum_y += y;
        if self.cells[index].mass == 1.0 {
            self.cells[index].point = node;
            return;
        }
        if depth >= MAX_DEPTH {
            return;
        }
        if let Some(resident) = self.take_point(index) {
            let quadrant = self.quadrant(index, coords[resident as usize]);
            let child = self.ensure_child(index, quadrant);
            self.insert(child, resident, coords, depth + 1);
        }
        let quadrant = self.quadrant(index, (x, y));
        let child = self.ensure_child(index, quadrant);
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

    fn quadrant(&self, index: usize, pos: (f32, f32)) -> usize {
        let cell = &self.cells[index];
        let middle = cell.size * 0.5;
        let right = pos.0 >= cell.origin_x + middle;
        let bottom = pos.1 >= cell.origin_y + middle;
        usize::from(right) + usize::from(bottom) * 2
    }

    fn ensure_child(&mut self, index: usize, quadrant: usize) -> u32 {
        let existing = self.cells[index].children[quadrant];
        if existing != NO_CELL {
            return existing;
        }
        let half = self.cells[index].size * 0.5;
        let origin_x = self.cells[index].origin_x + if quadrant % 2 == 1 { half } else { 0.0 };
        let origin_y = self.cells[index].origin_y + if quadrant >= 2 { half } else { 0.0 };
        let child = self.push_cell(origin_x, origin_y, half);
        self.cells[index].children[quadrant] = child;
        child
    }

    /// Accumulates d3-force many-body charge velocity delta for `node`.
    /// Note: `CHARGE_STRENGTH` is negative (`-1000.0`), so `(cell.cx - node.x) * strength`
    /// pushes `node` away from `cell`.
    pub(crate) fn apply_charge(
        &self,
        node: usize,
        pos: (f32, f32),
        alpha: f32,
        stack: &mut Vec<u32>,
    ) -> (f32, f32) {
        if self.cells.is_empty() {
            return (0.0, 0.0);
        }
        let theta_sq = CHARGE_THETA * CHARGE_THETA;
        let dist_min_sq = CHARGE_DISTANCE_MIN * CHARGE_DISTANCE_MIN;
        stack.clear();
        stack.push(0);
        let mut dvx = 0.0_f32;
        let mut dvy = 0.0_f32;

        while let Some(index) = stack.pop() {
            let cell = &self.cells[index as usize];
            if cell.mass == 0.0 || (!cell.has_children() && cell.point as usize == node) {
                continue;
            }
            let cx = cell.sum_x / cell.mass;
            let cy = cell.sum_y / cell.mass;
            let mut dx = cx - pos.0;
            let mut dy = cy - pos.1;
            let mut l = dx * dx + dy * dy;

            if !cell.has_children() || (cell.size * cell.size) / theta_sq < l {
                if l < 1e-6 {
                    let angle = (node as f32 + index as f32 * 0.37) * GOLDEN_ANGLE;
                    dx = angle.cos() * 1e-3;
                    dy = angle.sin() * 1e-3;
                    l = 1e-6;
                }
                let denom = l.max(dist_min_sq);
                let w = CHARGE_STRENGTH * cell.mass * alpha / denom;
                dvx += dx * w;
                dvy += dy * w;
                continue;
            }

            for child in cell.children {
                if child != NO_CELL {
                    stack.push(child);
                }
            }
        }

        (dvx, dvy)
    }
}
