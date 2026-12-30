//! 3D perspective trackball camera for the Graph View (unconstrained 360-degree
//! horizontal and vertical rotation without pole lock).

use super::ZOOM_SMOOTH_SPEED;

const DEFAULT_YAW: f32 = 0.55;
const DEFAULT_PITCH: f32 = 0.30;
const FOV_DEG: f32 = 55.0;
pub(crate) const NEAR_PLANE: f32 = 10.0;
pub(crate) const DISTANCE_MIN: f32 = 60.0;
pub(crate) const DISTANCE_MAX: f32 = 24_000.0;
const ORBIT_SENSITIVITY: f32 = 0.0065;
const CAMERA_DISTANCE2NODES_FACTOR: f32 = 210.0;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Projected3D {
    pub(crate) sx: f32,
    pub(crate) sy: f32,
    /// Camera-space forward depth (> `NEAR_PLANE`).
    pub(crate) depth: f32,
    /// Pixels per world unit at this depth (`focal / depth`).
    pub(crate) scale: f32,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct CameraBasis3D {
    pub(crate) eye: [f32; 3],
    pub(crate) right: [f32; 3],
    pub(crate) up: [f32; 3],
    pub(crate) forward: [f32; 3],
    pub(crate) focal: f32,
    pub(crate) half_w: f32,
    pub(crate) half_h: f32,
}

impl CameraBasis3D {
    pub(crate) fn project(&self, pos: (f32, f32, f32)) -> Option<Projected3D> {
        let cam = self.to_camera_space(pos);
        if cam[2] <= NEAR_PLANE {
            return None;
        }
        let scale = self.focal / cam[2];
        Some(Projected3D {
            sx: self.half_w + cam[0] * scale,
            sy: self.half_h - cam[1] * scale,
            depth: cam[2],
            scale,
        })
    }

    pub(crate) fn to_camera_space(self, pos: (f32, f32, f32)) -> [f32; 3] {
        let rx = pos.0 - self.eye[0];
        let ry = pos.1 - self.eye[1];
        let rz = pos.2 - self.eye[2];
        [
            rx * self.right[0] + ry * self.right[1] + rz * self.right[2],
            rx * self.up[0] + ry * self.up[1] + rz * self.up[2],
            rx * self.forward[0] + ry * self.forward[1] + rz * self.forward[2],
        ]
    }

    pub(crate) fn project_cam_space(&self, cam: [f32; 3]) -> Projected3D {
        let depth = cam[2].max(NEAR_PLANE);
        let scale = self.focal / depth;
        Projected3D {
            sx: self.half_w + cam[0] * scale,
            sy: self.half_h - cam[1] * scale,
            depth,
            scale,
        }
    }

    /// Clips a segment in camera space against `z = NEAR_PLANE` so lines
    /// crossing behind the camera never invert or explode.
    pub(crate) fn clip_segment_cam(
        &self,
        a: [f32; 3],
        b: [f32; 3],
    ) -> Option<([f32; 3], [f32; 3])> {
        if a[2] <= NEAR_PLANE && b[2] <= NEAR_PLANE {
            return None;
        }
        if a[2] > NEAR_PLANE && b[2] > NEAR_PLANE {
            return Some((a, b));
        }
        let t = (NEAR_PLANE - a[2]) / (b[2] - a[2]);
        let hit = [
            a[0] + (b[0] - a[0]) * t,
            a[1] + (b[1] - a[1]) * t,
            NEAR_PLANE,
        ];
        if a[2] <= NEAR_PLANE {
            Some((hit, b))
        } else {
            Some((a, hit))
        }
    }
}

/// Unit quaternion `[x, y, z, w]` helpers for pole-free 3D camera rotation.
fn quat_axis_angle(axis: [f32; 3], angle: f32) -> [f32; 4] {
    let half = angle * 0.5;
    let s = half.sin();
    let c = half.cos();
    [axis[0] * s, axis[1] * s, axis[2] * s, c]
}

fn quat_mul(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
        a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ]
}

fn quat_normalize(q: [f32; 4]) -> [f32; 4] {
    let len = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    if len <= 1e-6 {
        return [0.0, 0.0, 0.0, 1.0];
    }
    [q[0] / len, q[1] / len, q[2] / len, q[3] / len]
}

fn quat_rotate_vec(q: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    let tx = 2.0 * (q[1] * v[2] - q[2] * v[1]);
    let ty = 2.0 * (q[2] * v[0] - q[0] * v[2]);
    let tz = 2.0 * (q[0] * v[1] - q[1] * v[0]);
    [
        v[0] + q[3] * tx + (q[1] * tz - q[2] * ty),
        v[1] + q[3] * ty + (q[2] * tx - q[0] * tz),
        v[2] + q[3] * tz + (q[0] * ty - q[1] * tx),
    ]
}

fn quat_nlerp(a: [f32; 4], mut b: [f32; 4], t: f32) -> [f32; 4] {
    let dot = a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3];
    if dot < 0.0 {
        b = [-b[0], -b[1], -b[2], -b[3]];
    }
    quat_normalize([
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
        a[3] + (b[3] - a[3]) * t,
    ])
}

fn quat_slerp(a: [f32; 4], mut b: [f32; 4], t: f32) -> [f32; 4] {
    let mut dot = a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3];
    if dot < 0.0 {
        b = [-b[0], -b[1], -b[2], -b[3]];
        dot = -dot;
    }
    if dot > 0.9995 {
        return quat_nlerp(a, b, t);
    }
    let theta_0 = dot.min(1.0).acos();
    let theta = theta_0 * t;
    let sin_theta = theta.sin();
    let sin_theta_0 = theta_0.sin().max(1e-6);
    let s0 = theta.cos() - dot * sin_theta / sin_theta_0;
    let s1 = sin_theta / sin_theta_0;
    quat_normalize([
        a[0] * s0 + b[0] * s1,
        a[1] * s0 + b[1] * s1,
        a[2] * s0 + b[2] * s1,
        a[3] * s0 + b[3] * s1,
    ])
}

fn default_orientation() -> [f32; 4] {
    let qy = quat_axis_angle([0.0, 1.0, 0.0], DEFAULT_YAW);
    let qx = quat_axis_angle([1.0, 0.0, 0.0], -DEFAULT_PITCH);
    quat_normalize(quat_mul(qy, qx))
}

#[derive(Clone, Debug)]
struct FocusTransition {
    start_target: [f32; 3],
    end_target: [f32; 3],
    start_orientation: [f32; 4],
    end_orientation: [f32; 4],
    start_distance: f32,
    end_distance: f32,
    elapsed: f32,
    duration: f32,
}

#[derive(Clone, Debug)]
pub(crate) struct OrbitCamera3D {
    pub(crate) target: [f32; 3],
    pub(crate) target_target: [f32; 3],
    pub(crate) orientation: [f32; 4],
    pub(crate) target_orientation: [f32; 4],
    pub(crate) distance: f32,
    pub(crate) target_distance: f32,
    pub(crate) default_distance: f32,
    zoom_anchor: Option<(f32, f32)>,
    focus_anim: Option<FocusTransition>,
    initialized: bool,
}

impl Default for OrbitCamera3D {
    fn default() -> Self {
        let d = 900.0;
        let q = default_orientation();
        Self {
            target: [0.0; 3],
            target_target: [0.0; 3],
            orientation: q,
            target_orientation: q,
            distance: d,
            target_distance: d,
            default_distance: d,
            zoom_anchor: None,
            focus_anim: None,
            initialized: false,
        }
    }
}

impl OrbitCamera3D {
    pub(crate) fn default_distance_for_nodes(node_count: usize) -> f32 {
        let n = node_count.max(1) as f32;
        (n.cbrt() * CAMERA_DISTANCE2NODES_FACTOR).clamp(760.0, 6000.0)
    }

    pub(crate) fn is_initialized(&self) -> bool {
        self.initialized
    }

    pub(crate) fn zoom_scale(&self) -> f32 {
        self.default_distance / self.target_distance.max(DISTANCE_MIN)
    }

    /// Initializes the 3D camera distance from a saved zoom ratio
    /// (`default_distance / target_distance`) without easing flicker.
    pub(crate) fn set_zoom_scale(&mut self, scale: f32, node_count: usize) {
        let default_d = Self::default_distance_for_nodes(node_count);
        let ratio = if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            1.0
        };
        let d = (default_d / ratio).clamp(DISTANCE_MIN, DISTANCE_MAX);
        self.default_distance = default_d;
        self.distance = d;
        self.target_distance = d;
        self.zoom_anchor = None;
        self.focus_anim = None;
        self.initialized = true;
    }

    pub(crate) fn ensure_initialized(&mut self, node_count: usize) {
        if !self.initialized {
            let d = Self::default_distance_for_nodes(node_count);
            self.distance = d;
            self.target_distance = d;
            self.default_distance = d;
            self.initialized = true;
        }
    }

    fn cancel_focus_anim(&mut self) {
        if self.focus_anim.take().is_some() {
            self.target_target = self.target;
            self.target_orientation = self.orientation;
            self.target_distance = self.distance;
        }
    }

    pub(crate) fn reset(&mut self, node_count: usize) {
        let d = Self::default_distance_for_nodes(node_count);
        self.default_distance = d;
        self.target_target = [0.0; 3];
        self.target_orientation = default_orientation();
        self.target_distance = d;
        self.zoom_anchor = None;
        self.focus_anim = None;
        self.initialized = true;
    }

    pub(crate) fn snap_to_reset(&mut self, node_count: usize) {
        self.reset(node_count);
        self.target = self.target_target;
        self.orientation = self.target_orientation;
        self.distance = self.target_distance;
    }

    /// Smoothly rotates the sphere around `center` so `point` swings onto the
    /// front-center foreground facing the camera and zooms cleanly to it.
    pub(crate) fn focus_point(&mut self, point: [f32; 3], center: [f32; 3]) {
        let vx = point[0] - center[0];
        let vy = point[1] - center[1];
        let vz = point[2] - center[2];
        let radius = (vx * vx + vy * vy + vz * vz).sqrt();
        let desired_depth = (self.default_distance * 0.28).clamp(220.0, 420.0);

        self.zoom_anchor = None;
        let (end_target, end_orientation, end_distance, angle) = if radius < 1.0 {
            (
                point,
                self.orientation,
                desired_depth.clamp(DISTANCE_MIN, DISTANCE_MAX),
                0.0,
            )
        } else {
            let dir = [vx / radius, vy / radius, vz / radius];
            let back = quat_rotate_vec(self.orientation, [0.0, 0.0, 1.0]);
            let dot = (back[0] * dir[0] + back[1] * dir[1] + back[2] * dir[2]).clamp(-1.0, 1.0);
            let q_delta = if dot > 0.999_99 {
                [0.0, 0.0, 0.0, 1.0]
            } else if dot < -0.999_99 {
                let up = quat_rotate_vec(self.orientation, [0.0, 1.0, 0.0]);
                quat_axis_angle(up, std::f32::consts::PI)
            } else {
                let cross = [
                    back[1] * dir[2] - back[2] * dir[1],
                    back[2] * dir[0] - back[0] * dir[2],
                    back[0] * dir[1] - back[1] * dir[0],
                ];
                let len =
                    (cross[0] * cross[0] + cross[1] * cross[1] + cross[2] * cross[2]).sqrt();
                if len <= 1e-6 {
                    [0.0, 0.0, 0.0, 1.0]
                } else {
                    quat_axis_angle([cross[0] / len, cross[1] / len, cross[2] / len], dot.acos())
                }
            };
            (
                center,
                quat_normalize(quat_mul(q_delta, self.orientation)),
                (radius + desired_depth).clamp(DISTANCE_MIN, DISTANCE_MAX),
                dot.acos(),
            )
        };

        let dist_log = (end_distance / self.distance.max(DISTANCE_MIN))
            .max(f32::EPSILON)
            .ln()
            .abs();
        let duration =
            (0.65 + (angle / std::f32::consts::PI) * 0.55 + dist_log * 0.14).clamp(0.65, 1.25);

        self.target_target = end_target;
        self.target_orientation = end_orientation;
        self.target_distance = end_distance;
        self.focus_anim = Some(FocusTransition {
            start_target: self.target,
            end_target,
            start_orientation: self.orientation,
            end_orientation,
            start_distance: self.distance,
            end_distance,
            elapsed: 0.0,
            duration,
        });
    }

    pub(crate) fn basis(&self, viewport: (f32, f32)) -> CameraBasis3D {
        let right = quat_rotate_vec(self.orientation, [1.0, 0.0, 0.0]);
        let up = quat_rotate_vec(self.orientation, [0.0, 1.0, 0.0]);
        let back = quat_rotate_vec(self.orientation, [0.0, 0.0, 1.0]);
        let forward = [-back[0], -back[1], -back[2]];
        let eye = [
            self.target[0] + back[0] * self.distance,
            self.target[1] + back[1] * self.distance,
            self.target[2] + back[2] * self.distance,
        ];
        let half_h = (viewport.1 * 0.5).max(1.0);
        let half_w = (viewport.0 * 0.5).max(1.0);
        let fov_rad = FOV_DEG.to_radians();
        let focal = half_h / (fov_rad * 0.5).tan();
        CameraBasis3D {
            eye,
            right,
            up,
            forward,
            focal,
            half_w,
            half_h,
        }
    }

    /// Rotates smoothly in camera-local space along any direction (including
    /// past the top/bottom poles with no gimbal clamp).
    pub(crate) fn orbit_by(&mut self, dx: f32, dy: f32) {
        let mag = dx.hypot(dy);
        if mag <= 1e-5 {
            return;
        }
        self.cancel_focus_anim();
        let axis = [-dy / mag, -dx / mag, 0.0];
        let delta = quat_axis_angle(axis, mag * ORBIT_SENSITIVITY);
        self.orientation = quat_normalize(quat_mul(self.orientation, delta));
        self.target_orientation = self.orientation;
        self.zoom_anchor = None;
    }

    pub(crate) fn pan_by(&mut self, dx: f32, dy: f32, viewport: (f32, f32)) {
        self.cancel_focus_anim();
        let basis = self.basis(viewport);
        let world_per_px = self.distance / basis.focal.max(1.0);
        let move_x = -dx * world_per_px;
        let move_y = dy * world_per_px;
        for i in 0..3 {
            let delta = basis.right[i] * move_x + basis.up[i] * move_y;
            self.target[i] += delta;
            self.target_target[i] += delta;
        }
        if let Some(anchor) = &mut self.zoom_anchor {
            anchor.0 += dx;
            anchor.1 += dy;
        }
    }

    /// Converts a screen-space point at a known camera `depth` back into 3D world coordinates.
    pub(crate) fn screen_to_world_at_depth(
        &self,
        local_pos: (f32, f32),
        depth: f32,
        viewport: (f32, f32),
    ) -> (f32, f32, f32) {
        let basis = self.basis(viewport);
        let scale = basis.focal / depth.max(NEAR_PLANE);
        let cx = (local_pos.0 - basis.half_w) / scale;
        let cy = (basis.half_h - local_pos.1) / scale;
        (
            basis.eye[0] + basis.right[0] * cx + basis.up[0] * cy + basis.forward[0] * depth,
            basis.eye[1] + basis.right[1] * cx + basis.up[1] * cy + basis.forward[1] * depth,
            basis.eye[2] + basis.right[2] * cx + basis.up[2] * cy + basis.forward[2] * depth,
        )
    }

    /// Schedules a smooth 3D zoom anchored along the ray through `cursor` so
    /// objects under the pointer do not drift laterally while zooming.
    pub(crate) fn zoom_at(&mut self, cursor: (f32, f32), factor: f32) {
        self.cancel_focus_anim();
        let next = (self.target_distance / factor.max(0.05)).clamp(DISTANCE_MIN, DISTANCE_MAX);
        if (next - self.target_distance).abs() <= f32::EPSILON {
            return;
        }
        self.target_distance = next;
        self.zoom_anchor = Some(cursor);
    }

    pub(crate) fn zoom_by_notches(&mut self, cursor: (f32, f32), notches: f32) {
        let clamped = notches.clamp(-4.0, 4.0);
        if clamped.abs() <= f32::EPSILON {
            return;
        }
        let factor = 1.12_f32.powf(clamped);
        self.zoom_at(cursor, factor);
    }

    pub(crate) fn zoom_pct(&self) -> u32 {
        ((self.default_distance / self.distance.max(DISTANCE_MIN)) * 100.0)
            .round()
            .clamp(1.0, 9999.0) as u32
    }

    fn apply_distance_at_anchor(&mut self, next_distance: f32, viewport: (f32, f32)) {
        let delta_d = self.distance - next_distance;
        if let Some(cursor) = self.zoom_anchor {
            if delta_d.abs() > f32::EPSILON {
                let basis = self.basis(viewport);
                let nx = (cursor.0 - basis.half_w) / basis.focal.max(1.0);
                let ny = (basis.half_h - cursor.1) / basis.focal.max(1.0);
                for i in 0..3 {
                    let shift = (basis.right[i] * nx + basis.up[i] * ny) * delta_d;
                    self.target[i] += shift;
                    self.target_target[i] += shift;
                }
            }
        }
        self.distance = next_distance;
    }

    pub(crate) fn ease_dt(&mut self, dt: f32, viewport: (f32, f32)) -> bool {
        if let Some(anim) = &mut self.focus_anim {
            let clamped_dt = dt.clamp(1.0 / 240.0, 0.1);
            anim.elapsed += clamped_dt;
            let u = (anim.elapsed / anim.duration).clamp(0.0, 1.0);
            // Quintic smootherstep gives zero initial jerk and a silky deceleration.
            let eased = u * u * u * (u * (u * 6.0 - 15.0) + 10.0);
            let ratio =
                (anim.end_distance / anim.start_distance.max(DISTANCE_MIN)).max(f32::EPSILON);
            self.distance =
                (anim.start_distance * ratio.powf(eased)).clamp(DISTANCE_MIN, DISTANCE_MAX);
            self.orientation = quat_slerp(anim.start_orientation, anim.end_orientation, eased);
            for i in 0..3 {
                self.target[i] =
                    anim.start_target[i] + (anim.end_target[i] - anim.start_target[i]) * eased;
            }
            if u >= 1.0 {
                self.distance = anim.end_distance;
                self.orientation = anim.end_orientation;
                self.target = anim.end_target;
                self.focus_anim = None;
                return false;
            }
            return true;
        }

        let dist_rel = (self.target_distance - self.distance).abs() / self.distance.max(DISTANCE_MIN);
        let dot = (self.orientation[0] * self.target_orientation[0]
            + self.orientation[1] * self.target_orientation[1]
            + self.orientation[2] * self.target_orientation[2]
            + self.orientation[3] * self.target_orientation[3])
            .abs()
            .min(1.0);
        let ori_diff = 1.0 - dot;
        let tgt_diff = (self.target_target[0] - self.target[0])
            .abs()
            .max((self.target_target[1] - self.target[1]).abs())
            .max((self.target_target[2] - self.target[2]).abs());

        if dist_rel < 0.0005 && ori_diff < 1e-6 && tgt_diff < 0.05 {
            self.apply_distance_at_anchor(self.target_distance, viewport);
            self.orientation = self.target_orientation;
            self.target = self.target_target;
            self.zoom_anchor = None;
            return false;
        }

        let clamped_dt = dt.clamp(1.0 / 240.0, 0.1);
        let t = 1.0 - (-clamped_dt * ZOOM_SMOOTH_SPEED).exp();
        let ratio = (self.target_distance / self.distance.max(DISTANCE_MIN)).max(f32::EPSILON);
        let next_distance = (self.distance * ratio.powf(t)).clamp(DISTANCE_MIN, DISTANCE_MAX);
        self.apply_distance_at_anchor(next_distance, viewport);
        self.orientation = quat_nlerp(self.orientation, self.target_orientation, t);
        for i in 0..3 {
            self.target[i] += (self.target_target[i] - self.target[i]) * t;
        }
        let next_dist_rel =
            (self.target_distance - self.distance).abs() / self.distance.max(DISTANCE_MIN);
        if next_dist_rel < 0.0005 {
            self.apply_distance_at_anchor(self.target_distance, viewport);
            self.zoom_anchor = None;
        }
        true
    }
}
