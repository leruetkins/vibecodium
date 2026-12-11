//! Live force-directed note graph model, physics simulation, camera, and
//! frontmatter link-creation helpers.

use serde::{Deserialize, Serialize};

pub(crate) mod camera;
pub(crate) mod camera3d;
pub(crate) mod filter;
pub(crate) mod handshake;
pub(crate) mod links;
pub(crate) mod model;
pub(crate) mod octree;
pub(crate) mod quad;
pub(crate) mod sim;

#[cfg(test)]
mod tests;

/// Live visual and force parameters adjustable from the graph settings panel.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GraphDisplayParams {
    pub node_scale: f32,
    pub label_scale: f32,
    pub depth_contrast: f32,
    pub fade_overlapping_labels: bool,
    pub repulsion_scale: f32,
    pub link_distance_scale: f32,
    pub center_scale: f32,
}

impl Default for GraphDisplayParams {
    fn default() -> Self {
        Self {
            node_scale: 1.0,
            label_scale: 1.0,
            depth_contrast: 0.65,
            fade_overlapping_labels: false,
            repulsion_scale: 1.0,
            link_distance_scale: 1.0,
            center_scale: 1.0,
        }
    }
}

impl GraphDisplayParams {
    pub fn clamped(self) -> Self {
        Self {
            node_scale: if self.node_scale.is_finite() {
                self.node_scale.clamp(0.4, 2.5)
            } else {
                1.0
            },
            label_scale: if self.label_scale.is_finite() {
                self.label_scale.clamp(0.5, 2.0)
            } else {
                1.0
            },
            depth_contrast: if self.depth_contrast.is_finite() {
                self.depth_contrast.clamp(0.0, 1.0)
            } else {
                0.65
            },
            fade_overlapping_labels: self.fade_overlapping_labels,
            repulsion_scale: if self.repulsion_scale.is_finite() {
                self.repulsion_scale.clamp(0.25, 2.5)
            } else {
                1.0
            },
            link_distance_scale: if self.link_distance_scale.is_finite() {
                self.link_distance_scale.clamp(0.35, 2.5)
            } else {
                1.0
            },
            center_scale: if self.center_scale.is_finite() {
                self.center_scale.clamp(0.15, 3.0)
            } else {
                1.0
            },
        }
    }
}

pub(crate) const ALPHA_START: f32 = 1.0;
pub(crate) const ALPHA_MIN: f32 = 0.001;
/// Matches d3-force default: `1.0 - 0.001_f32.powf(1.0 / 300.0)`.
pub(crate) const ALPHA_DECAY: f32 = 0.022_782_5;
pub(crate) const ALPHA_TARGET: f32 = 0.0;
pub(crate) const REHEAT_ALPHA: f32 = 0.3;
pub(crate) const VELOCITY_DECAY: f32 = 0.6;
pub(crate) const LINK_DISTANCE: f32 = 250.0;
pub(crate) const CHARGE_STRENGTH: f32 = -1000.0;
pub(crate) const CHARGE_THETA: f32 = 0.9;
pub(crate) const CHARGE_DISTANCE_MIN: f32 = 30.0;
pub(crate) const COLLIDE_RADIUS: f32 = 60.0;
pub(crate) const COLLIDE_STRENGTH: f32 = 0.5;
pub(crate) const CENTER_STRENGTH: f32 = 0.1;

pub(crate) const ZOOM_MIN: f32 = 1.0 / 128.0;
pub(crate) const ZOOM_MAX: f32 = 8.0;
/// Exponential smoothing speed (`1/s`) for frame-rate-independent zoom easing.
pub(crate) const ZOOM_SMOOTH_SPEED: f32 = 14.0;
pub(crate) const HOVER_DIM: f32 = 0.2;
pub(crate) const MAX_RENDER_NODES: usize = 2000;
pub(crate) const MAX_LABELS: usize = 1200;

pub(crate) use camera::GraphCamera;
pub(crate) use camera3d::OrbitCamera3D;
pub(crate) use filter::GraphFilterConfig;
pub(crate) use handshake::HandshakeRoute;
pub(crate) use links::{
    add_link_to_properties, collect_link_removal_edits, default_link_property_key,
};
pub(crate) use model::{GraphSnapshot, NodeKind};
pub(crate) use sim::{GraphDimension, GraphSim};
