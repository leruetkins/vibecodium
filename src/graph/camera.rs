//! Graph viewport camera: pan, cursor-anchored zoom, and smooth easing.

use super::{ZOOM_MAX, ZOOM_MIN, ZOOM_SMOOTH_SPEED};

#[derive(Clone, Debug)]
pub(crate) struct GraphCamera {
    pub(crate) scale: f32,
    pub(crate) target_scale: f32,
    pub(crate) pan: (f32, f32),
    zoom_anchor: Option<(f32, f32)>,
    initialized: bool,
}

impl Default for GraphCamera {
    fn default() -> Self {
        Self {
            scale: 1.0,
            target_scale: 1.0,
            pan: (0.0, 0.0),
            zoom_anchor: None,
            initialized: false,
        }
    }
}

impl GraphCamera {
    /// Creates an uninitialized camera preset to a saved zoom scale.
    pub(crate) fn with_scale(scale: f32) -> Self {
        let clamped = if scale.is_finite() {
            scale.clamp(ZOOM_MIN, ZOOM_MAX)
        } else {
            1.0
        };
        Self {
            scale: clamped,
            target_scale: clamped,
            ..Self::default()
        }
    }

    pub(crate) fn ensure_initialized(&mut self, viewport: (f32, f32)) {
        if !self.initialized && viewport.0 > 0.0 && viewport.1 > 0.0 {
            self.pan = (viewport.0 * 0.5, viewport.1 * 0.5);
            self.initialized = true;
        }
    }

    pub(crate) fn reset(&mut self, viewport: (f32, f32)) {
        self.scale = 1.0;
        self.target_scale = 1.0;
        self.pan = (viewport.0 * 0.5, viewport.1 * 0.5);
        self.zoom_anchor = None;
        self.initialized = viewport.0 > 0.0 && viewport.1 > 0.0;
    }

    pub(crate) fn graph_to_screen(&self, pos: (f32, f32)) -> (f32, f32) {
        (
            self.pan.0 + pos.0 * self.scale,
            self.pan.1 + pos.1 * self.scale,
        )
    }

    pub(crate) fn screen_to_graph(&self, screen: (f32, f32)) -> (f32, f32) {
        (
            (screen.0 - self.pan.0) / self.scale,
            (screen.1 - self.pan.1) / self.scale,
        )
    }

    pub(crate) fn pan_by(&mut self, dx: f32, dy: f32) {
        self.pan.0 += dx;
        self.pan.1 += dy;
        if let Some(anchor) = &mut self.zoom_anchor {
            anchor.0 += dx;
            anchor.1 += dy;
        }
    }

    /// Schedules a smooth zoom toward `target_scale` anchored at `cursor`.
    /// `pan` is updated alongside `scale` inside `ease()` so the point under
    /// `cursor` never drifts on intermediate frames.
    pub(crate) fn zoom_at(&mut self, cursor: (f32, f32), factor: f32) {
        let next_target = (self.target_scale * factor).clamp(ZOOM_MIN, ZOOM_MAX);
        if (next_target - self.target_scale).abs() <= f32::EPSILON {
            return;
        }
        self.target_scale = next_target;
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

    pub(crate) fn is_easing(&self) -> bool {
        let rel = (self.target_scale - self.scale).abs() / self.scale.max(ZOOM_MIN);
        rel >= 0.0005
    }

    fn apply_scale_at_anchor(&mut self, next_scale: f32) {
        if let Some(anchor) = self.zoom_anchor {
            let anchor_g = self.screen_to_graph(anchor);
            self.scale = next_scale;
            self.pan = (
                anchor.0 - anchor_g.0 * next_scale,
                anchor.1 - anchor_g.1 * next_scale,
            );
        } else {
            self.scale = next_scale;
        }
    }

    pub(crate) fn ease_dt(&mut self, dt: f32) -> bool {
        if !self.is_easing() {
            if (self.scale - self.target_scale).abs() > f32::EPSILON {
                self.apply_scale_at_anchor(self.target_scale);
            }
            self.zoom_anchor = None;
            return false;
        }
        // Interpolate in log-scale space so zooming feels uniform across all magnifications.
        let clamped_dt = dt.clamp(1.0 / 240.0, 0.1);
        let t = 1.0 - (-clamped_dt * ZOOM_SMOOTH_SPEED).exp();
        let ratio = (self.target_scale / self.scale.max(ZOOM_MIN)).max(f32::EPSILON);
        let next_scale = (self.scale * ratio.powf(t)).clamp(ZOOM_MIN, ZOOM_MAX);
        self.apply_scale_at_anchor(next_scale);
        if !self.is_easing() {
            self.apply_scale_at_anchor(self.target_scale);
            self.zoom_anchor = None;
            return false;
        }
        true
    }
}
