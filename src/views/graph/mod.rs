//! Graph View state, mouse/keyboard interaction, and canvas rendering.

pub(crate) mod context_menu;
pub(crate) mod filter_panel;
pub(crate) mod handshake_panel;
pub(crate) mod render;
pub(crate) mod render_3d;
pub(crate) mod search_panel;
pub(crate) mod settings_panel;
pub(crate) mod three_d;
#[cfg(test)]
mod tests;

pub(crate) use context_menu::GraphContextMenuState;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use gpui::{CursorStyle, FocusHandle, MouseButton, Rgba, ShapedLine};

use crate::document_buffer::DocumentId;
use crate::markdown::NoteProperty;
use crate::graph::{
    GraphCamera, GraphDisplayParams, GraphSim, GraphSnapshot, NodeKind, OrbitCamera3D,
    ALPHA_TARGET, HOVER_DIM, REHEAT_ALPHA,
};
use filter_panel::GraphFilterPanelState;
use handshake_panel::GraphHandshakeState;
use settings_panel::GraphSettingsPanelState;
use crate::search::wiki::WikiIndex;
use crate::views::text_input::TextInput;

const DRAG_THRESHOLD_PX: f32 = 5.0;
const REBUILD_DEBOUNCE: Duration = Duration::from_millis(300);

/// How long the "link created/deleted" badge with its undo button stays visible.
pub(crate) const LINK_NOTICE_LIFETIME: Duration = Duration::from_secs(30);

/// Full-text snapshot of one note touched by a link deletion. Open documents
/// are restored through the buffer (so the change is saved like a normal
/// edit); closed files are written back directly.
pub(crate) struct LinkSnapshot {
    pub(crate) doc_id: Option<DocumentId>,
    pub(crate) path: PathBuf,
    pub(crate) original_text: String,
}

/// Undo payload for a graph link operation: restores the source note's
/// frontmatter (open document) or its full text (closed file on disk).
pub(crate) enum LinkUndo {
    Document {
        doc_id: DocumentId,
        path: PathBuf,
        original_props: Vec<NoteProperty>,
    },
    File {
        path: PathBuf,
        original_text: String,
    },
    /// Deleted links: every touched note, so all removed incoming/outgoing
    /// links come back at once.
    Restore(Vec<LinkSnapshot>),
}

/// Badge shown after a link is created or deleted from the graph, with undo
/// available for [`LINK_NOTICE_LIFETIME`].
pub(crate) struct LinkNotice {
    pub(crate) message: String,
    pub(crate) undo: LinkUndo,
    pub(crate) created_at: Instant,
}

impl LinkNotice {
    pub(crate) fn is_expired(&self, now: Instant) -> bool {
        now.duration_since(self.created_at) >= LINK_NOTICE_LIFETIME
    }

    /// Whole seconds left before expiry, shown in parentheses next to the
    /// undo button. Rounded up so it starts at 30 and shows 1 in the last second.
    pub(crate) fn seconds_left(&self, now: Instant) -> u64 {
        let remaining = LINK_NOTICE_LIFETIME.saturating_sub(now.duration_since(self.created_at));
        remaining.as_secs_f32().ceil().max(1.0) as u64
    }
}

/// Animated dash pattern for shared-node ("common") edges while link drafting.
pub(crate) const DASH_LENGTH_PX: f32 = 7.0;
pub(crate) const DASH_GAP_PX: f32 = 6.0;
pub(crate) const DASH_SPEED_PX_PER_S: f32 = 18.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum GraphAction {
    None,
    Open(PathBuf),
    CreateLink { source: u32, target: u32 },
    ResetCamera,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum DragState {
    Node {
        node: u32,
        start_pos: (f32, f32),
        moved: bool,
    },
    Node3D {
        node: u32,
        start_pos: (f32, f32),
        depth: f32,
        moved: bool,
    },
    Orbit {
        last_pos: (f32, f32),
    },
    Pan {
        last_pos: (f32, f32),
    },
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct LinkDraft {
    pub(crate) source: u32,
    pub(crate) cursor_screen: (f32, f32),
    pub(crate) target: Option<u32>,
}

/// Maximum number of stacked search fields (labelled A..J).
pub(crate) const MAX_GRAPH_SEARCH_FIELDS: usize = 10;

/// Side of the compact button that a closed graph panel collapses into.
///
/// The filter, handshake and search panels share one right-anchored row, so
/// opening a panel changes that row's width by `PANEL_W - BUTTON`. Every width
/// in the row must be a multiple of 4 logical px: at 125%/175% scaling any
/// other size lands on a half device pixel, the row's left edge (right edge
/// minus width) shifts by half a pixel, and the last button is rounded one
/// pixel the other way — a visible 1 px jump when a panel opens.
pub(crate) const GRAPH_PANEL_BUTTON: f32 = 32.0;

/// One text field of a graph panel persisted in the session.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct GraphPanelField {
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub exact: bool,
    /// Filter fields only: whether this field takes part in filtering.
    #[serde(default = "default_true")]
    pub enabled: bool,
}

impl Default for GraphPanelField {
    fn default() -> Self {
        Self {
            text: String::new(),
            exact: false,
            enabled: true,
        }
    }
}

fn default_true() -> bool {
    true
}

/// Filled search, filter and handshake fields, saved when the app closes and
/// restored when a graph tab is created on the next launch.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct GraphPanelState {
    #[serde(default)]
    pub search: Vec<GraphPanelField>,
    /// Search panel master switch.
    #[serde(default = "default_true")]
    pub search_enabled: bool,
    /// Whether the search panel itself was open when the app closed.
    #[serde(default = "default_true")]
    pub search_visible: bool,
    /// Whether the search panel was collapsed into its header.
    #[serde(default = "default_true")]
    pub search_collapsed: bool,
    #[serde(default)]
    pub filters: Vec<GraphPanelField>,
    /// Filter panel master switch; per-block switches are separate below.
    #[serde(default = "default_true")]
    pub filtering_enabled: bool,
    /// Include block enabled. Older files without the flag keep filtering.
    #[serde(default = "default_true")]
    pub filters_enabled: bool,
    #[serde(default)]
    pub filter_excludes: Vec<GraphPanelField>,
    /// Inverse-filter block enabled.
    #[serde(default = "default_true")]
    pub filter_excludes_enabled: bool,
    /// Handshake panel master switch.
    #[serde(default = "default_true")]
    pub handshake_enabled: bool,
    #[serde(default)]
    pub handshake_from: GraphPanelField,
    #[serde(default)]
    pub handshake_to: GraphPanelField,
    #[serde(default)]
    pub handshake_excludes: Vec<GraphPanelField>,
    /// Saved 2D zoom scale (`GraphCamera::target_scale`).
    #[serde(default)]
    pub scale: Option<f32>,
    /// Saved 3D zoom ratio (`default_distance / target_distance`).
    #[serde(default)]
    pub scale_3d: Option<f32>,
}

impl Default for GraphPanelState {
    fn default() -> Self {
        Self {
            search: Vec::new(),
            // Every panel starts switched on; derived `Default` would give
            // `false` here and silently disable search/filter/handshake.
            search_enabled: true,
            search_visible: true,
            search_collapsed: true,
            filters: Vec::new(),
            filtering_enabled: true,
            filters_enabled: true,
            filter_excludes: Vec::new(),
            filter_excludes_enabled: true,
            handshake_enabled: true,
            handshake_from: GraphPanelField::default(),
            handshake_to: GraphPanelField::default(),
            handshake_excludes: Vec::new(),
            scale: None,
            scale_3d: None,
        }
    }
}

/// Path of the per-vault graph panel state file.
pub(crate) fn panels_path(root: &Path) -> PathBuf {
    root.join(".vault").join("graph-panels.json")
}

/// Loads the vault's saved graph panels, falling back to empty fields when
/// the file is missing or unreadable.
pub(crate) fn load_panels(root: Option<&Path>) -> GraphPanelState {
    let Some(root) = root else {
        return GraphPanelState::default();
    };
    std::fs::read_to_string(panels_path(root))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

/// Persists the filled graph panels into the vault's `.vault` folder.
pub(crate) fn save_panels(root: &Path, panels: &GraphPanelState) {
    let path = panels_path(root);
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(panels) {
        let _ = std::fs::write(path, json);
    }
}

/// One search field of the graph search panel.
pub(crate) struct GraphSearchField {
    pub(crate) focus: Option<FocusHandle>,
    pub(crate) input: TextInput,
    pub(crate) hits: HashSet<u32>,
    /// Match the query against the whole note title instead of any substring.
    pub(crate) exact_title: bool,
}

impl GraphSearchField {
    /// Builds an empty field bound to `focus`.
    pub(crate) fn new(focus: FocusHandle) -> Self {
        Self {
            input: TextInput::new(focus.clone()),
            focus: Some(focus),
            hits: HashSet::new(),
            exact_title: false,
        }
    }

    /// Builds a field from a persisted value.
    pub(crate) fn from_panel_field(focus: FocusHandle, value: GraphPanelField) -> Self {
        let mut field = Self::new(focus);
        field.input.set_text(value.text);
        field.exact_title = value.exact;
        field
    }

    /// Field value for the session file.
    pub(crate) fn to_panel_field(&self) -> GraphPanelField {
        GraphPanelField {
            text: self.input.text().to_string(),
            exact: self.exact_title,
            enabled: true,
        }
    }
}

/// Search panel state of one graph tab: visibility, stacked search fields and
/// the node indices matching their queries.
pub(crate) struct GraphSearchState {
    pub(crate) visible: bool,
    pub(crate) collapsed: bool,
    /// When enabled, edges connected to matching notes (and their endpoints)
    /// are highlighted instead of staying dimmed during search.
    pub(crate) show_links: bool,
    /// Master switch for the panel's effect on the graph. Turning it off keeps
    /// the queries but stops the fade/highlighting.
    pub(crate) enabled: bool,
    pub(crate) fields: Vec<GraphSearchField>,
    /// Fields loaded from the session, applied when the first field is
    /// created (creating fields needs a focus handle from the view).
    pub(crate) pending: Option<Vec<GraphPanelField>>,
    /// Shaped always-visible labels of the hits, keyed by node index. Cleared
    /// whenever a query or the theme changes.
    pub(crate) label_cache: HashMap<u32, ShapedLine>,
    /// Shaped field letters shown above hit nodes when several fields exist.
    pub(crate) letter_cache: HashMap<u32, ShapedLine>,
    /// Disables the shared caret blink when a field loses focus.
    pub(crate) blur_subscription: Option<gpui::Subscription>,
}

impl Default for GraphSearchState {
    fn default() -> Self {
        Self {
            visible: true,
            // The search panel starts collapsed so it does not cover the graph
            // right after the tab is opened.
            collapsed: true,
            show_links: false,
            enabled: true,
            fields: Vec::new(),
            pending: None,
            label_cache: HashMap::new(),
            letter_cache: HashMap::new(),
            blur_subscription: None,
        }
    }
}

impl GraphSearchState {
    /// Letter label of the field at `index` (A, B, ..., J).
    pub(crate) fn field_letter(index: usize) -> char {
        (b'A' + index.min(25) as u8) as char
    }

    /// Whether any field holds a non-empty query.
    pub(crate) fn has_query(&self) -> bool {
        self.fields
            .iter()
            .any(|field| !field.input.text().trim().is_empty())
    }

    /// Union of all fields' hits.
    pub(crate) fn total_hits(&self) -> usize {
        self.all_hits().len()
    }

    /// Node indices matched by at least one field.
    pub(crate) fn all_hits(&self) -> HashSet<u32> {
        let mut hits = HashSet::new();
        for field in &self.fields {
            hits.extend(field.hits.iter().copied());
        }
        hits
    }
}

pub(crate) struct GraphViewState {
    pub(crate) snapshot: GraphSnapshot,
    pub(crate) sim: GraphSim,
    pub(crate) camera: GraphCamera,
    pub(crate) camera_3d: OrbitCamera3D,
    pub(crate) hover: Option<u32>,
    /// Node highlighted from an external UI surface (e.g. hovering a file in
    /// the sidebar explorer while a graph tab is open).
    pub(crate) external_hover: Option<u32>,
    /// Multi-node spotlight from hovering a folder in the sidebar explorer
    /// (every note inside that folder and its subfolders).
    pub(crate) external_group: Vec<u32>,
    /// Edge selected by a click on its line; highlighted with its endpoints
    /// and direction, and right-clickable for its own context menu.
    pub(crate) selected_edge: Option<u32>,
    /// Collapsible search panel: matching notes stay lit, the rest fades.
    pub(crate) search: GraphSearchState,
    /// Collapsible display & force settings panel in the top-left corner.
    pub(crate) settings_panel: GraphSettingsPanelState,
    /// Collapsible Obsidian-style filters panel beside the settings panel.
    pub(crate) filter_panel: GraphFilterPanelState,
    /// Collapsible handshake panel: indirect routes between two notes.
    pub(crate) handshake: GraphHandshakeState,
    /// Lazily cached note tags (`note_id -> display_tags`) when tag filtering or
    /// tag nodes are enabled.
    pub(crate) note_tags: HashMap<String, Vec<String>>,
    /// Index revision matching `note_tags`.
    pub(crate) tags_rev: Option<u64>,
    pub(crate) params: GraphDisplayParams,
    pub(crate) drag: Option<DragState>,
    pub(crate) link_draft: Option<LinkDraft>,
    /// "Link created/deleted" badge with undo; survives snapshot rebuilds.
    pub(crate) link_notice: Option<LinkNotice>,
    pub(crate) fade: HashMap<String, f32>,
    pub(crate) node_vis: Vec<f32>,
    pub(crate) node_accent: Vec<f32>,
    /// Ring highlight strength; separate from `node_accent` so shared nodes
    /// can glow with the accent color without drawing a focus ring.
    pub(crate) node_ring: Vec<f32>,
    pub(crate) edge_vis: Vec<f32>,
    pub(crate) edge_accent: Vec<f32>,
    /// Edges touching a shared node; drawn as marching dashes when
    /// `common_dash_enabled` is on.
    pub(crate) edge_common: Vec<bool>,
    /// Setting toggle mirrored from `ui.graph_animate_common_links`.
    pub(crate) common_dash_enabled: bool,
    /// Setting toggle mirrored from `ui.graph_link_direction_markers`.
    pub(crate) link_direction_markers_enabled: bool,
    pub(crate) has_common_edges: bool,
    /// Marching offset (px) for the shared-node dash pattern.
    pub(crate) dash_phase: f32,
    /// Shaped node labels: `(alpha bucket, size bucket, accent color, line)`.
    pub(crate) labels: HashMap<u32, (u8, u8, bool, ShapedLine)>,
    /// Per-node smooth opacity multiplier for overlapping labels (`0.24..=1.0`).
    pub(crate) label_overlap_vis: Vec<f32>,
    /// Target per-node overlap opacity written during frame layout.
    pub(crate) label_overlap_target: Vec<f32>,
    pub(crate) labels_color: Option<Rgba>,
    pub(crate) revision: u64,
    pub(crate) pending_since: Option<(u64, Instant)>,
    pub(crate) last_tick: Instant,
    pub(crate) was_animating: bool,
    pub(crate) accum: f32,
    pub(crate) viewport: (f32, f32),
    pub(crate) origin: (f32, f32),
}

impl GraphViewState {
    #[cfg(test)]
    pub(crate) fn new(index: &WikiIndex, root: &Path) -> Self {
        Self::new_with_panels(index, root, &GraphPanelState::default())
    }

    /// Builds graph state with persisted panel settings applied before the
    /// initial snapshot, avoiding a throwaway full-graph build when filters exist.
    pub(crate) fn new_with_panels(
        index: &WikiIndex,
        root: &Path,
        panels: &GraphPanelState,
    ) -> Self {
        let rev = index.revision();
        let data = index.graph_data();
        let mut state = Self {
            snapshot: GraphSnapshot::default(),
            sim: GraphSim::from_snapshot(&GraphSnapshot::default()),
            camera: GraphCamera::default(),
            camera_3d: OrbitCamera3D::default(),
            hover: None,
            external_hover: None,
            external_group: Vec::new(),
            selected_edge: None,
            search: GraphSearchState::default(),
            settings_panel: GraphSettingsPanelState::default(),
            filter_panel: GraphFilterPanelState::default(),
            handshake: GraphHandshakeState::default(),
            note_tags: HashMap::new(),
            tags_rev: None,
            params: GraphDisplayParams::default(),
            drag: None,
            link_draft: None,
            link_notice: None,
            fade: HashMap::new(),
            node_vis: Vec::new(),
            node_accent: Vec::new(),
            node_ring: Vec::new(),
            edge_vis: Vec::new(),
            edge_accent: Vec::new(),
            edge_common: Vec::new(),
            common_dash_enabled: true,
            link_direction_markers_enabled: true,
            has_common_edges: false,
            dash_phase: 0.0,
            labels: HashMap::new(),
            label_overlap_vis: Vec::new(),
            label_overlap_target: Vec::new(),
            labels_color: None,
            revision: rev,
            pending_since: None,
            last_tick: Instant::now(),
            was_animating: false,
            accum: 0.0,
            viewport: (0.0, 0.0),
            origin: (0.0, 0.0),
        };
        state.apply_panel_state(panels);
        state.ensure_tags_loaded(&data.documents, rev, root);
        let snapshot = GraphSnapshot::build_filtered(
            root,
            data,
            &state.filter_panel.config,
            &state.note_tags,
        );
        let node_count = snapshot.nodes.len();
        let edge_count = snapshot.edges.len();
        state.sim = GraphSim::from_snapshot(&snapshot);
        state.fade = snapshot
            .nodes
            .iter()
            .map(|n| (n.id.clone(), 1.0_f32))
            .collect();
        state.snapshot = snapshot;
        if let Some(scale_3d) = panels.scale_3d {
            state.camera_3d.set_zoom_scale(scale_3d, node_count);
        }
        state.node_vis = vec![1.0; node_count];
        state.node_accent = vec![0.0; node_count];
        state.node_ring = vec![0.0; node_count];
        state.edge_vis = vec![1.0; edge_count];
        state.edge_accent = vec![0.0; edge_count];
        state.edge_common = vec![false; edge_count];
        state.label_overlap_vis = vec![1.0; node_count];
        state.label_overlap_target = vec![1.0; node_count];
        state.was_animating = node_count > 0;
        state
    }

    fn apply_panel_state(&mut self, panels: &GraphPanelState) {
        let config = &mut self.filter_panel.config;
        config.queries = panels.filters.iter().map(|f| f.text.clone()).collect();
        config.query_exact = panels.filters.iter().map(|f| f.exact).collect();
        config.query_enabled = panels.filters.iter().map(|f| f.enabled).collect();
        config.exclude_queries = panels
            .filter_excludes
            .iter()
            .map(|f| f.text.clone())
            .collect();
        config.exclude_exact = panels.filter_excludes.iter().map(|f| f.exact).collect();
        config.exclude_enabled = panels.filter_excludes.iter().map(|f| f.enabled).collect();
        config.filters_enabled = panels.filters_enabled;
        config.exclude_filters_enabled = panels.filter_excludes_enabled;
        config.enabled = panels.filtering_enabled;
        self.search.enabled = panels.search_enabled;
        self.search.visible = panels.search_visible;
        self.search.collapsed = panels.search_collapsed;
        self.handshake.enabled = panels.handshake_enabled;
        if let Some(scale) = panels.scale {
            self.camera = GraphCamera::with_scale(scale);
        }

        if !panels.search.is_empty() {
            self.search.pending = Some(panels.search.clone());
        }
        if !panels.filters.is_empty() {
            self.filter_panel.pending_include = Some(panels.filters.clone());
        }
        if !panels.filter_excludes.is_empty() {
            self.filter_panel.pending_exclude = Some(panels.filter_excludes.clone());
        }
        if !panels.handshake_from.text.trim().is_empty() || panels.handshake_from.exact {
            self.handshake.pending_from = Some(panels.handshake_from.clone());
        }
        if !panels.handshake_to.text.trim().is_empty() || panels.handshake_to.exact {
            self.handshake.pending_to = Some(panels.handshake_to.clone());
        }
        if !panels.handshake_excludes.is_empty() {
            self.handshake.pending_excludes = Some(panels.handshake_excludes.clone());
        }
    }

    /// Snapshots the current search, filter and handshake panel state for
    /// persistence, keeping unmaterialized `pending_*` values intact so
    /// closing a tab whose panel was never opened does not erase them.
    pub(crate) fn to_panel_state(&self) -> GraphPanelState {
        let filter_fields = |queries: &[String], exact: &[bool], enabled: &[bool]| {
            queries
                .iter()
                .enumerate()
                .map(|(i, text)| GraphPanelField {
                    text: text.clone(),
                    exact: exact.get(i).copied().unwrap_or(false),
                    enabled: enabled.get(i).copied().unwrap_or(true),
                })
                .collect::<Vec<_>>()
        };

        let search = if !self.search.fields.is_empty() {
            self.search
                .fields
                .iter()
                .map(GraphSearchField::to_panel_field)
                .collect()
        } else {
            self.search.pending.clone().unwrap_or_default()
        };

        let handshake_from = self
            .handshake
            .from
            .as_ref()
            .map(GraphSearchField::to_panel_field)
            .or_else(|| self.handshake.pending_from.clone())
            .unwrap_or_default();
        let handshake_to = self
            .handshake
            .to
            .as_ref()
            .map(GraphSearchField::to_panel_field)
            .or_else(|| self.handshake.pending_to.clone())
            .unwrap_or_default();
        let handshake_excludes = if !self.handshake.exclude_fields.is_empty() {
            self.handshake
                .exclude_fields
                .iter()
                .map(GraphSearchField::to_panel_field)
                .collect()
        } else {
            self.handshake.pending_excludes.clone().unwrap_or_default()
        };

        GraphPanelState {
            search,
            search_enabled: self.search.enabled,
            search_visible: self.search.visible,
            search_collapsed: self.search.collapsed,
            filters: filter_fields(
                &self.filter_panel.config.queries,
                &self.filter_panel.config.query_exact,
                &self.filter_panel.config.query_enabled,
            ),
            filtering_enabled: self.filter_panel.config.enabled,
            filters_enabled: self.filter_panel.config.filters_enabled,
            filter_excludes: filter_fields(
                &self.filter_panel.config.exclude_queries,
                &self.filter_panel.config.exclude_exact,
                &self.filter_panel.config.exclude_enabled,
            ),
            filter_excludes_enabled: self.filter_panel.config.exclude_filters_enabled,
            handshake_enabled: self.handshake.enabled,
            handshake_from,
            handshake_to,
            handshake_excludes,
            scale: Some(self.camera.target_scale),
            scale_3d: self
                .camera_3d
                .is_initialized()
                .then(|| self.camera_3d.zoom_scale()),
        }
    }

    /// Applies panel values saved in the session. Filter queries are set
    /// before the first filtered rebuild; search and handshake text waits for
    /// focus handles, so it is stored until the first render creates fields.
    #[cfg(test)]
    pub(crate) fn restore_panels(
        &mut self,
        index: &WikiIndex,
        root: &Path,
        panels: &GraphPanelState,
    ) {
        self.apply_panel_state(panels);

        if !self.filter_panel.config.is_default() {
            self.rebuild_filtered(index, root);
        }
        if let Some(scale_3d) = panels.scale_3d {
            self.camera_3d
                .set_zoom_scale(scale_3d, self.snapshot.nodes.len());
        }
    }

    pub(crate) fn effective_hover(&self) -> Option<u32> {
        self.hover.or(self.external_hover)
    }

    pub(crate) fn release_memory(&mut self) {
        self.snapshot = GraphSnapshot::default();
        self.sim.clear();
        self.fade.clear();
        self.fade.shrink_to_fit();
        self.node_vis.clear();
        self.node_vis.shrink_to_fit();
        self.node_accent.clear();
        self.node_accent.shrink_to_fit();
        self.node_ring.clear();
        self.node_ring.shrink_to_fit();
        self.edge_vis.clear();
        self.edge_vis.shrink_to_fit();
        self.edge_accent.clear();
        self.edge_accent.shrink_to_fit();
        self.edge_common.clear();
        self.edge_common.shrink_to_fit();
        self.labels.clear();
        self.labels.shrink_to_fit();
        self.label_overlap_vis.clear();
        self.label_overlap_vis.shrink_to_fit();
        self.label_overlap_target.clear();
        self.label_overlap_target.shrink_to_fit();
        self.external_group.clear();
        self.external_group.shrink_to_fit();
        self.hover = None;
        self.external_hover = None;
        self.selected_edge = None;
        self.drag = None;
        self.link_draft = None;
        self.link_notice = None;
        self.search.label_cache.clear();
        self.search.label_cache.shrink_to_fit();
        self.search.letter_cache.clear();
        self.search.letter_cache.shrink_to_fit();
        for field in &mut self.search.fields {
            field.hits.clear();
            field.hits.shrink_to_fit();
        }
        self.handshake.release_memory();
        self.note_tags.clear();
        self.note_tags.shrink_to_fit();
        self.tags_rev = None;
        self.filter_panel.blur_subscription = None;
        self.filter_panel.exclude_blur_subscription = None;
    }

    pub(crate) fn set_hovered_sidebar_entry(&mut self, entry: Option<(&Path, bool)>) {
        match entry {
            Some((folder_path, true)) => {
                self.external_hover = None;
                self.external_group = self
                    .snapshot
                    .nodes
                    .iter()
                    .enumerate()
                    .filter_map(|(i, n)| {
                        n.path
                            .as_deref()
                            .is_some_and(|p| p.starts_with(folder_path))
                            .then_some(i as u32)
                    })
                    .collect();
            }
            Some((file_path, false)) => {
                self.external_group.clear();
                self.external_hover = self
                    .snapshot
                    .nodes
                    .iter()
                    .position(|n| n.path.as_deref() == Some(file_path))
                    .map(|i| i as u32);
            }
            None => {
                self.external_hover = None;
                self.external_group.clear();
            }
        }
    }

    pub(crate) fn screen_radius(&self, node_idx: usize) -> f32 {
        let size = self
            .sim
            .positions()
            .get(node_idx)
            .map(|n| n.size)
            .unwrap_or(8.0);
        0.5 * size * self.camera.scale.sqrt() * self.params.node_scale
    }

    pub(crate) fn hit_test(&self, local_pos: (f32, f32)) -> Option<u32> {
        if self.is_3d() {
            return self.hit_test_3d(local_pos);
        }
        let positions = self.sim.positions();
        let mut best: Option<(u32, f32)> = None;
        for (idx, pos) in positions.iter().enumerate() {
            let screen = self.camera.graph_to_screen((pos.x, pos.y));
            let r = self.screen_radius(idx);
            let dist = (local_pos.0 - screen.0).hypot(local_pos.1 - screen.1);
            if dist <= r + 4.0 {
                if best.is_none_or(|(_, best_d)| dist < best_d) {
                    best = Some((idx as u32, dist));
                }
            }
        }
        best.map(|(idx, _)| idx)
    }

    pub(crate) fn hit_test_link_target(&self, local_pos: (f32, f32), source: u32) -> Option<u32> {
        let candidate = self.hit_test(local_pos)?;
        if candidate == source {
            return None;
        }
        let node = self.snapshot.nodes.get(candidate as usize)?;
        (node.kind == NodeKind::Note).then_some(candidate)
    }

    /// Edge under `local_pos`: the closest line segment within a few pixels.
    /// Nodes win over edges — callers hit-test nodes first.
    pub(crate) fn hit_test_edge(&self, local_pos: (f32, f32)) -> Option<u32> {
        if self.is_3d() {
            return self.hit_test_edge_3d(local_pos);
        }
        let positions = self.sim.positions();
        let mut best: Option<(u32, f32)> = None;
        for (idx, edge) in self.snapshot.edges.iter().enumerate() {
            let (Some(pa), Some(pb)) = (
                positions.get(edge.a as usize),
                positions.get(edge.b as usize),
            ) else {
                continue;
            };
            let a = self.camera.graph_to_screen((pa.x, pa.y));
            let b = self.camera.graph_to_screen((pb.x, pb.y));
            let dist = distance_to_segment(local_pos, a, b);
            if dist <= 6.0 && best.is_none_or(|(_, best_d)| dist < best_d) {
                best = Some((idx as u32, dist));
            }
        }
        best.map(|(idx, _)| idx)
    }

    fn ensure_tags_loaded(&mut self, documents: &[String], rev: u64, root: &Path) {
        if !self.filter_panel.config.needs_tags() {
            if self.tags_rev.is_some_and(|cached_rev| cached_rev != rev) {
                self.note_tags.clear();
                self.tags_rev = None;
            }
            return;
        }
        if self.tags_rev == Some(rev) {
            return;
        }
        self.note_tags.clear();
        for doc_rel in documents {
            if doc_rel.is_empty() {
                continue;
            }
            if let Ok(text) = std::fs::read_to_string(root.join(doc_rel)) {
                let tags = crate::views::properties_panel::tags::extract_note_tags(&text);
                if !tags.is_empty() {
                    self.note_tags.insert(doc_rel.clone(), tags);
                }
            }
        }
        self.tags_rev = Some(rev);
    }

    pub(crate) fn rebuild_filtered(&mut self, index: &WikiIndex, root: &Path) {
        let rev = index.revision();
        let data = index.graph_data();
        self.ensure_tags_loaded(&data.documents, rev, root);
        let next =
            GraphSnapshot::build_filtered(root, data, &self.filter_panel.config, &self.note_tags);
        self.apply_snapshot(next, rev);
        self.pending_since = None;
    }

    pub(crate) fn apply_filter(&mut self, index: &WikiIndex, root: &Path) {
        self.rebuild_filtered(index, root);
    }

    /// Synchronizes snapshot with `WikiIndex` using a 300 ms debounce so batch
    /// index updates settle before replacing simulation nodes.
    pub(crate) fn sync(&mut self, index: &WikiIndex, root: &Path, now: Instant) -> bool {
        let rev = index.revision();
        if rev == self.revision {
            self.pending_since = None;
            return false;
        }
        match self.pending_since {
            Some((pending_rev, since)) if pending_rev == rev => {
                if now.duration_since(since) < REBUILD_DEBOUNCE {
                    return false;
                }
            }
            _ => {
                self.pending_since = Some((rev, now));
                return false;
            }
        }
        self.rebuild_filtered(index, root);
        true
    }

    pub(crate) fn apply_snapshot(&mut self, next: GraphSnapshot, rev: u64) {
        let prev_ids: HashSet<String> = self
            .snapshot
            .nodes
            .iter()
            .map(|n| n.id.clone())
            .collect();
        let mut next_fade = HashMap::with_capacity(next.nodes.len());
        for node in &next.nodes {
            let alpha = if prev_ids.contains(&node.id) {
                self.fade.get(&node.id).copied().unwrap_or(1.0)
            } else {
                0.0
            };
            next_fade.insert(node.id.clone(), alpha);
        }
        self.sim.replace(&self.snapshot, &next);
        let next_nodes = next.nodes.len();
        let next_edges = next.edges.len();
        self.snapshot = next;
        self.fade = next_fade;
        self.node_vis = vec![1.0; next_nodes];
        self.node_accent = vec![0.0; next_nodes];
        self.node_ring = vec![0.0; next_nodes];
        self.edge_vis = vec![1.0; next_edges];
        self.edge_accent = vec![0.0; next_edges];
        self.edge_common = vec![false; next_edges];
        self.has_common_edges = false;
        self.labels.clear();
        self.label_overlap_vis = vec![1.0; next_nodes];
        self.label_overlap_target = vec![1.0; next_nodes];
        self.hover = None;
        self.external_hover = None;
        self.external_group.clear();
        self.selected_edge = None;
        self.drag = None;
        self.link_draft = None;
        self.revision = rev;
        self.pending_since = None;
        self.refresh_search();
        self.refresh_handshake();
    }

    /// True while the search panel highlights matching notes. A link draft does
    /// not suspend it: matches stay highlighted, and the draft's source and
    /// hovered target are lit on top of the search.
    pub(crate) fn search_active(&self) -> bool {
        self.search.enabled && self.search_has_query()
    }

    /// Whether any search field has text, regardless of the master switch.
    /// The panel header uses it so the match count stays visible when the
    /// effect is switched off.
    pub(crate) fn search_has_query(&self) -> bool {
        self.search.has_query()
    }

    /// Node mask of all search fields' hits. An empty mask while the master
    /// switch is off keeps every graph renderer on its normal highlight path.
    pub(crate) fn search_hit_mask(&self) -> Vec<bool> {
        let mut mask = vec![false; self.snapshot.nodes.len()];
        if !self.search.enabled {
            return mask;
        }
        for field in &self.search.fields {
            for &idx in &field.hits {
                if let Some(slot) = mask.get_mut(idx as usize) {
                    *slot = true;
                }
            }
        }
        mask
    }

    /// Recomputes each search field's matching nodes.
    pub(crate) fn refresh_search(&mut self) {
        self.search.label_cache.clear();
        self.search.letter_cache.clear();
        let titles: Vec<String> = self
            .snapshot
            .nodes
            .iter()
            .map(|node| node.title.to_lowercase())
            .collect();
        for field in self.search.fields.iter_mut() {
            field.hits = matching_nodes(&titles, field.input.text(), field.exact_title);
        }
    }

    /// Optimistically displays a newly created edge immediately in the graph
    /// before the background SQLite worker finishes re-indexing the edited file.
    pub(crate) fn add_edge_optimistic(&mut self, source: u32, target: u32) {
        if self.snapshot.add_edge_if_missing(source, target) {
            self.edge_vis.push(1.0);
            self.edge_accent.push(0.0);
            self.edge_common.push(false);
            self.sim.update_edges_in_place(&self.snapshot);
        }
    }

    pub(crate) fn step(&mut self, now: Instant) -> bool {
        // When waking from an idle frame, avoid jumping by the full idle clamp
        // so hover-in and hover-out transitions always start from a single 60 Hz step.
        let dt = if self.was_animating {
            now.saturating_duration_since(self.last_tick)
                .min(Duration::from_millis(100))
                .as_secs_f32()
        } else {
            self.accum = 0.0;
            1.0 / 60.0
        };
        self.last_tick = now;
        self.accum += dt;

        const STEP: f32 = 1.0 / 60.0;
        let mut steps = 0usize;
        while self.accum >= STEP && steps < 3 {
            self.sim.tick();
            self.accum -= STEP;
            steps += 1;
        }

        let camera_moving = if self.is_3d() {
            self.camera_3d.ease_dt(dt, self.viewport)
        } else {
            self.camera.ease_dt(dt)
        };
        let mut fading = false;
        let fade_rate = 1.0 - (-dt * 10.0).exp();
        for alpha in self.fade.values_mut() {
            if *alpha < 0.999 {
                *alpha += (1.0 - *alpha) * fade_rate.max(0.08);
                if *alpha >= 0.999 {
                    *alpha = 1.0;
                } else {
                    fading = true;
                }
            }
        }

        let enter_rate = 1.0 - (-dt * 8.0).exp();
        let leave_rate = 1.0 - (-dt * 5.0).exp();
        let hover_active = self.step_hover_transitions(enter_rate, leave_rate);
        let label_fade_active = self.step_label_overlap_transitions(dt);

        if self.has_common_edges {
            // Keep requesting frames and march the dash pattern forward while
            // shared-node edges are highlighted.
            self.dash_phase = (self.dash_phase + dt * DASH_SPEED_PX_PER_S)
                % (DASH_LENGTH_PX + DASH_GAP_PX);
        }

        let active = self.sim.is_active() || camera_moving || fading || hover_active
            || label_fade_active || self.has_common_edges;
        self.was_animating = active;
        active
    }

    pub(crate) fn has_pending_label_fades(&self) -> bool {
        self.params.fade_overlapping_labels
            && self
                .label_overlap_vis
                .iter()
                .zip(self.label_overlap_target.iter())
                .any(|(vis, target)| (target - vis).abs() > 0.004)
    }

    pub(crate) fn step_label_overlap_transitions(&mut self, dt: f32) -> bool {
        let node_count = self.snapshot.nodes.len();
        if self.label_overlap_vis.len() != node_count {
            self.label_overlap_vis.resize(node_count, 1.0);
        }
        if self.label_overlap_target.len() != node_count {
            self.label_overlap_target.resize(node_count, 1.0);
        }
        if !self.params.fade_overlapping_labels {
            self.label_overlap_vis.fill(1.0);
            self.label_overlap_target.fill(1.0);
            return false;
        }
        let clamped_dt = dt.clamp(1.0 / 240.0, 0.1);
        let out_rate = 1.0 - (-clamped_dt * 6.5).exp();
        let in_rate = 1.0 - (-clamped_dt * 5.5).exp();
        let mut active = false;
        for (vis, target) in self
            .label_overlap_vis
            .iter_mut()
            .zip(self.label_overlap_target.iter().copied())
        {
            let diff = target - *vis;
            if diff.abs() > 0.004 {
                let rate = if diff < 0.0 { out_rate } else { in_rate };
                *vis += diff * rate;
                if (target - *vis).abs() <= 0.004 {
                    *vis = target;
                } else {
                    active = true;
                }
            } else {
                *vis = target;
            }
        }
        active
    }

    fn step_hover_transitions(&mut self, enter_rate: f32, leave_rate: f32) -> bool {
        let node_count = self.snapshot.nodes.len();
        let edge_count = self.snapshot.edges.len();
        if self.node_vis.len() != node_count {
            self.node_vis.resize(node_count, 1.0);
        }
        if self.node_accent.len() != node_count {
            self.node_accent.resize(node_count, 0.0);
        }
        if self.node_ring.len() != node_count {
            self.node_ring.resize(node_count, 0.0);
        }
        if self.edge_vis.len() != edge_count {
            self.edge_vis.resize(edge_count, 1.0);
        }
        if self.edge_accent.len() != edge_count {
            self.edge_accent.resize(edge_count, 0.0);
        }
        if self.edge_common.len() != edge_count {
            self.edge_common.resize(edge_count, false);
        }

        // Anchored nodes keep full visibility: the hovered node plus, during a
        // link draft, the draft source so its focus ring and label survive
        // while the cursor hovers over the target node.
        let hover_idx = self.effective_hover();
        let draft_source = self.link_draft.map(|d| d.source);
        let draft_target = self.link_draft.and_then(|d| d.target);
        let mut anchors: Vec<u32> = Vec::with_capacity(4);
        if let Some(h) = hover_idx {
            anchors.push(h);
        }
        if let Some(s) = draft_source {
            if !anchors.contains(&s) {
                anchors.push(s);
            }
        }
        // A clicked edge anchors both of its endpoints, so the rest of the
        // graph dims exactly like it does around a hovered node.
        if let Some(edge) = self
            .selected_edge
            .and_then(|idx| self.snapshot.edges.get(idx as usize))
        {
            for node in [edge.a, edge.b] {
                if !anchors.contains(&node) {
                    anchors.push(node);
                }
            }
        }

        let mut neighbor_mask = vec![false; node_count];
        for anchor in anchors.iter().copied() {
            if (anchor as usize) < node_count {
                neighbor_mask[anchor as usize] = true;
                if let Some(adj) = self.snapshot.adjacency.get(anchor as usize) {
                    for &n in adj {
                        if (n as usize) < node_count {
                            neighbor_mask[n as usize] = true;
                        }
                    }
                }
            }
        }

        // Nodes shared by two or more hover/draft anchors — e.g. notes linked
        // to both the link-draft source and the hovered target — are
        // highlighted too. A selected edge only dims the surroundings like a
        // single node does, so its endpoints do not trigger shared-node dashes.
        let mut common_anchors: Vec<u32> = Vec::with_capacity(2);
        if let Some(h) = hover_idx {
            common_anchors.push(h);
        }
        if let Some(s) = draft_source {
            if !common_anchors.contains(&s) {
                common_anchors.push(s);
            }
        }
        let mut common_mask = vec![false; node_count];
        if common_anchors.len() >= 2 {
            let mut shared_count = vec![0u32; node_count];
            for anchor in common_anchors.iter().copied() {
                if let Some(adj) = self.snapshot.adjacency.get(anchor as usize) {
                    for &n in adj {
                        if (n as usize) < node_count {
                            shared_count[n as usize] += 1;
                        }
                    }
                }
            }
            for (i, count) in shared_count.iter().enumerate() {
                common_mask[i] = *count >= 2;
            }
        }

        let handshake_active = self.handshake_active();
        let handshake_mask = if handshake_active {
            self.handshake_node_mask()
        } else {
            Vec::new()
        };
        let handshake_edges = if handshake_active {
            self.handshake_route_edges()
        } else {
            HashSet::new()
        };
        let search_active = !handshake_active && self.search_active();
        let show_search_links = search_active && self.search.show_links;
        let search_mask = if search_active {
            self.search_hit_mask()
        } else {
            Vec::new()
        };
        let mut search_neighbor_mask = Vec::new();
        if show_search_links {
            search_neighbor_mask.resize(node_count, false);
            for (idx, is_hit) in search_mask.iter().copied().enumerate() {
                if is_hit {
                    if let Some(adj) = self.snapshot.adjacency.get(idx) {
                        for &n in adj {
                            if (n as usize) < node_count {
                                search_neighbor_mask[n as usize] = true;
                            }
                        }
                    }
                }
            }
        }
        let group_active = !self.external_group.is_empty();
        let mut group_mask = Vec::new();
        if group_active {
            group_mask.resize(node_count, false);
            for &idx in &self.external_group {
                if let Some(slot) = group_mask.get_mut(idx as usize) {
                    *slot = true;
                }
            }
        }
        let rate = if anchors.is_empty() && !search_active && !handshake_active && !group_active {
            leave_rate
        } else {
            enter_rate
        };
        let mut active = false;
        let step_towards = |val: &mut f32, target: f32, animating: &mut bool| {
            let diff = target - *val;
            if diff.abs() <= 0.002 {
                *val = target;
            } else {
                *val += diff * rate;
                *animating = true;
            }
        };

        // A selected edge is a spotlight: only its two endpoint nodes stay in
        // the foreground together with the line itself.
        let selected_endpoints = self
            .selected_edge
            .and_then(|idx| self.snapshot.edges.get(idx as usize))
            .map(|edge| (edge.a, edge.b));

        for i in 0..node_count {
            let (target_vis, target_accent, target_ring) = if let Some((a, b)) =
                selected_endpoints
            {
                let is_endpoint = i as u32 == a || i as u32 == b;
                (
                    if is_endpoint { 1.0 } else { HOVER_DIM },
                    if is_endpoint { 1.0 } else { 0.0 },
                    if is_endpoint { 1.0 } else { 0.0 },
                )
            } else if group_active {
                let in_group = group_mask.get(i).copied().unwrap_or(false);
                if in_group {
                    (1.0, 1.0, 1.0)
                } else {
                    (HOVER_DIM, 0.0, 0.0)
                }
            } else if handshake_active {
                // The handshake panel keeps every note on a listed route lit
                // and dims the rest; hovering or drafting still reveals the
                // hovered note with its connections.
                let on_route = handshake_mask.get(i).copied().unwrap_or(false);
                let is_anchor = anchors.contains(&(i as u32)) || draft_target == Some(i as u32);
                let is_neighbor = neighbor_mask[i];
                if on_route && !is_anchor {
                    (1.0, 1.0, 1.0)
                } else if is_anchor || is_neighbor {
                    (
                        1.0,
                        if is_anchor || common_mask[i] { 1.0 } else { 0.0 },
                        if is_anchor { 1.0 } else { 0.0 },
                    )
                } else {
                    (HOVER_DIM, 0.0, 0.0)
                }
            } else if search_active {
                // The search panel keeps matching notes in the light, and when
                // `show_links` is toggled on, reveals their incident links and
                // linked neighbors too. Hovering or drafting over any note still
                // reveals that note with its connections.
                let is_hit = search_mask.get(i).copied().unwrap_or(false);
                let is_anchor = anchors.contains(&(i as u32)) || draft_target == Some(i as u32);
                let is_neighbor = neighbor_mask[i];
                let is_search_neighbor = show_search_links
                    && search_neighbor_mask.get(i).copied().unwrap_or(false);
                if is_hit && !is_anchor {
                    (1.0, 1.0, 1.0)
                } else if is_anchor || is_neighbor {
                    (
                        1.0,
                        if is_anchor || common_mask[i] { 1.0 } else { 0.0 },
                        if is_anchor { 1.0 } else { 0.0 },
                    )
                } else if is_search_neighbor {
                    (1.0, 0.0, 0.0)
                } else {
                    (HOVER_DIM, 0.0, 0.0)
                }
            } else {
                let is_anchored = anchors.contains(&(i as u32));
                (
                    if anchors.is_empty() || neighbor_mask[i] {
                        1.0
                    } else {
                        HOVER_DIM
                    },
                    if is_anchored || common_mask[i] { 1.0 } else { 0.0 },
                    if is_anchored { 1.0 } else { 0.0 },
                )
            };
            step_towards(&mut self.node_vis[i], target_vis, &mut active);
            step_towards(&mut self.node_accent[i], target_accent, &mut active);
            step_towards(&mut self.node_ring[i], target_ring, &mut active);
        }

        let mut has_common_edges = false;
        let selected_edge = self.selected_edge.map(|idx| idx as usize);
        for (e, edge) in self.snapshot.edges.iter().enumerate() {
            // A selected edge is the only connection kept in the foreground;
            // every other line (even one touching its endpoints) fades out.
            let (target_vis, target_accent) = if selected_edge.is_some() {
                if selected_edge == Some(e) {
                    (1.0, 1.0)
                } else {
                    (HOVER_DIM, 0.0)
                }
            } else if group_active {
                let both = group_mask.get(edge.a as usize).copied().unwrap_or(false)
                    && group_mask.get(edge.b as usize).copied().unwrap_or(false);
                if both {
                    (1.0, 1.0)
                } else {
                    (HOVER_DIM, 0.0)
                }
            } else if handshake_active {
                // Only the links that belong to a listed route stay in the
                // foreground, plus the hovered note's own connections.
                let key = (edge.a.min(edge.b), edge.a.max(edge.b));
                let incident = anchors.iter().any(|&a| edge.a == a || edge.b == a);
                if handshake_edges.contains(&key) || incident {
                    (1.0, 1.0)
                } else {
                    (HOVER_DIM, 0.0)
                }
            } else if search_active {
                // When `show_links` is on, edges touching any matched note light
                // up alongside hovered/drafted edges; otherwise only the hovered
                // neighborhood is lit and search edges stay dimmed.
                let hit_a = search_mask.get(edge.a as usize).copied().unwrap_or(false);
                let hit_b = search_mask.get(edge.b as usize).copied().unwrap_or(false);
                let incident = anchors.iter().any(|&a| edge.a == a || edge.b == a);
                if incident || (show_search_links && (hit_a || hit_b)) {
                    (1.0, 1.0)
                } else {
                    (HOVER_DIM, 0.0)
                }
            } else {
                let is_incident = anchors
                    .iter()
                    .any(|&a| edge.a == a || edge.b == a);
                let vis = if anchors.is_empty() || is_incident {
                    1.0
                } else {
                    HOVER_DIM
                };
                (vis, if is_incident { 1.0 } else { 0.0 })
            };
            step_towards(&mut self.edge_vis[e], target_vis, &mut active);
            step_towards(&mut self.edge_accent[e], target_accent, &mut active);
            // A "common" edge touches a shared node; both of its endpoints must
            // also be fully lit so dashes only cover the highlighted subgraph.
            let common = selected_edge.is_none()
                && !search_active
                && !handshake_active
                && self.common_dash_enabled
                && (common_mask.get(edge.a as usize).copied().unwrap_or(false)
                    || common_mask.get(edge.b as usize).copied().unwrap_or(false))
                && neighbor_mask.get(edge.a as usize).copied().unwrap_or(false)
                && neighbor_mask.get(edge.b as usize).copied().unwrap_or(false);
            self.edge_common[e] = common;
            has_common_edges |= common;
        }
        self.has_common_edges = has_common_edges;

        active
    }

    #[cfg(test)]
    pub(crate) fn on_mouse_down(
        &mut self,
        local_pos: (f32, f32),
        button: MouseButton,
        shift: bool,
    ) {
        self.on_mouse_down_with_alt(local_pos, button, shift, false);
    }

    pub(crate) fn on_mouse_down_with_alt(
        &mut self,
        local_pos: (f32, f32),
        button: MouseButton,
        shift: bool,
        alt: bool,
    ) {
        if self.is_3d() {
            self.on_mouse_down_3d(local_pos, button, shift, alt);
            return;
        }
        if button == MouseButton::Middle {
            self.drag = Some(DragState::Pan {
                last_pos: local_pos,
            });
            return;
        }
        if button != MouseButton::Left {
            return;
        }
        // A menu-started draft is completed by the next click; don't begin a
        // node drag on that press.
        if self.link_draft.is_some() {
            return;
        }
        if let Some(node_idx) = self.hit_test(local_pos) {
            if shift {
                if self
                    .snapshot
                    .nodes
                    .get(node_idx as usize)
                    .is_some_and(|n| n.kind == NodeKind::Note)
                {
                    // A new draft replaces any pending "link created" notice so
                    // the two top badges never overlap.
                    self.link_notice = None;
                    self.link_draft = Some(LinkDraft {
                        source: node_idx,
                        cursor_screen: local_pos,
                        target: None,
                    });
                    self.drag = None;
                    return;
                }
            }
            self.selected_edge = None;
            self.drag = Some(DragState::Node {
                node: node_idx,
                start_pos: local_pos,
                moved: false,
            });
        } else if let Some(edge_idx) = self.hit_test_edge(local_pos) {
            // A click on a line selects it; dragging still pans the view.
            self.selected_edge = Some(edge_idx);
            self.drag = Some(DragState::Pan {
                last_pos: local_pos,
            });
        } else {
            self.selected_edge = None;
            self.drag = Some(DragState::Pan {
                last_pos: local_pos,
            });
        }
    }

    /// Starts a link draft from `node`, the same gesture as Shift + left-click
    /// on the node. Used by the node context menu.
    pub(crate) fn start_link_draft(&mut self, node: u32) -> bool {
        if self
            .snapshot
            .nodes
            .get(node as usize)
            .is_none_or(|n| n.kind != NodeKind::Note)
        {
            return false;
        }
        // Start the draft visibly below the node (where the menu opens): a
        // zero-length line at the node centre would be invisible until the
        // pointer moves.
        let cursor_screen = self
            .node_screen_pos_and_radius(node as usize)
            .map(|(screen, r)| (screen.0, screen.1 + r + 28.0))
            .unwrap_or((0.0, 28.0));
        // A new draft replaces any pending "link created" notice so the two
        // top badges never overlap.
        self.link_notice = None;
        self.drag = None;
        self.link_draft = Some(LinkDraft {
            source: node,
            cursor_screen,
            target: None,
        });
        self.hover = Some(node);
        true
    }

    /// Cancels an active link draft (Escape). Clears the source highlight too,
    /// so the graph visibly returns to its normal state.
    pub(crate) fn cancel_link_draft(&mut self) -> bool {
        if self.link_draft.take().is_none() {
            return false;
        }
        self.hover = None;
        true
    }

    pub(crate) fn on_mouse_move(&mut self, local_pos: (f32, f32)) -> bool {
        if self.is_3d() {
            return self.on_mouse_move_3d(local_pos);
        }
        if let Some(mut draft) = self.link_draft {
            draft.cursor_screen = local_pos;
            draft.target = self.hit_test_link_target(local_pos, draft.source);
            self.hover = draft.target.or(Some(draft.source));
            self.link_draft = Some(draft);
            return true;
        }

        if let Some(drag) = self.drag {
            match drag {
                DragState::Node {
                    node,
                    start_pos,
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
                        let graph_pos = self.camera.screen_to_graph(local_pos);
                        self.sim.set_pinned(node, Some(graph_pos));
                        self.sim.reheat(REHEAT_ALPHA);
                    }
                    self.drag = Some(DragState::Node {
                        node,
                        start_pos,
                        moved,
                    });
                    self.hover = Some(node);
                    return true;
                }
                DragState::Pan { last_pos } => {
                    self.camera
                        .pan_by(local_pos.0 - last_pos.0, local_pos.1 - last_pos.1);
                    self.drag = Some(DragState::Pan {
                        last_pos: local_pos,
                    });
                    return true;
                }
                DragState::Node3D { .. } | DragState::Orbit { .. } => {}
            }
        }

        let next_hover = self.hit_test(local_pos);
        if next_hover != self.hover {
            self.hover = next_hover;
            return true;
        }
        false
    }

    pub(crate) fn on_mouse_up(
        &mut self,
        local_pos: (f32, f32),
        button: MouseButton,
    ) -> GraphAction {
        if self.is_3d() {
            return self.on_mouse_up_3d(local_pos, button);
        }
        if button == MouseButton::Middle {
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
            self.hover = self.hit_test(local_pos);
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
            DragState::Node { node, moved, .. } => {
                self.sim.set_pinned(node, None);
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
            DragState::Pan { .. }
            | DragState::Node3D { .. }
            | DragState::Orbit { .. } => GraphAction::None,
        }
    }

    pub(crate) fn on_double_click(&mut self, local_pos: (f32, f32)) -> GraphAction {
        if self.hit_test(local_pos).is_some() || self.hit_test_edge(local_pos).is_some() {
            return GraphAction::None;
        }
        if self.is_3d() {
            self.camera_3d.reset(self.snapshot.nodes.len());
        } else {
            self.camera.reset(self.viewport);
        }
        GraphAction::ResetCamera
    }

    pub(crate) fn on_scroll_wheel(&mut self, local_pos: (f32, f32), notches: f32) {
        if self.is_3d() {
            self.camera_3d.zoom_by_notches(local_pos, notches);
        } else {
            self.camera.zoom_by_notches(local_pos, notches);
        }
    }

    pub(crate) fn on_mouse_leave(&mut self) -> bool {
        if self.drag.is_none() && self.link_draft.is_none() && self.hover.take().is_some() {
            return true;
        }
        false
    }

    pub(crate) fn cursor_style(&self) -> CursorStyle {
        if self.link_draft.is_some() {
            CursorStyle::Crosshair
        } else if self.drag.is_some() {
            CursorStyle::ClosedHand
        } else if self.hover.is_some() {
            CursorStyle::PointingHand
        } else {
            CursorStyle::OpenHand
        }
    }
}

/// Node indices whose title contains the trimmed `query`. With `exact_title`,
/// only a title equal to the query matches: `Роберт` must not light
/// `Роберт Неаполь` or `Хродоберт-Роберт 1 Робертин`.
///
/// `titles` are lowercased by the callers (`refresh_search`,
/// `refresh_handshake`), so only the query is folded here.
fn matching_nodes(titles: &[String], query: &str, exact_title: bool) -> HashSet<u32> {
    use crate::search::fold::{self, Fold, Mode};

    let query = query.trim();
    if query.is_empty() {
        return HashSet::new();
    }
    let lowered = query.to_lowercase();
    titles
        .iter()
        .enumerate()
        .filter(|(_, title)| {
            if exact_title {
                title.trim() == lowered
            } else {
                fold::contains(title, query, Fold::Lower, Mode::Substring)
            }
        })
        .map(|(idx, _)| idx as u32)
        .collect()
}

/// Range of the first standalone occurrence of `query` in `title`.
///
/// Stricter than [`crate::search::fold::Mode::WholeWord`]: a hyphen glues word
/// parts together, so `Роберт` does not match inside `Хродоберт-Роберт`.
fn whole_word_range(title: &str, query: &str) -> Option<(usize, usize)> {
    let ranges = crate::search::fold::ranges_mode(
        title,
        &[query],
        crate::search::fold::Fold::Lower,
        crate::search::fold::Mode::Substring,
        usize::MAX,
    );
    ranges.into_iter().find_map(|range| {
        let before_ok = title[..range.start]
            .chars()
            .next_back()
            .map_or(true, |c| !is_title_word_char(c));
        let after_ok = title[range.end..]
            .chars()
            .next()
            .map_or(true, |c| !is_title_word_char(c));
        (before_ok && after_ok).then_some((range.start, range.end))
    })
}

/// Word characters for graph title whole-word matching: a hyphen joins parts
/// of a hyphenated name instead of separating them.
fn is_title_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '-'
}

/// Distance from `point` to the segment `a..b` in screen coordinates.
fn distance_to_segment(point: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let abx = b.0 - a.0;
    let aby = b.1 - a.1;
    let len_sq = abx * abx + aby * aby;
    if len_sq <= f32::EPSILON {
        return (point.0 - a.0).hypot(point.1 - a.1);
    }
    let t = (((point.0 - a.0) * abx + (point.1 - a.1) * aby) / len_sq).clamp(0.0, 1.0);
    let cx = a.0 + abx * t;
    let cy = a.1 + aby * t;
    (point.0 - cx).hypot(point.1 - cy)
}
