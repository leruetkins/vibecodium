//! Interactive modal view for building and removing bottom-up folder hierarchy links.
//!
//! Uses Aquilum's SQLite `WikiIndex` (`GraphData` + `all_backlinks`) and virtualized
//! row + GPUI canvas Git-Graph rendering so even large vaults open and scroll smoothly.

pub mod render;
pub mod tree_render;

#[cfg(test)]
mod tests;

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;

use gpui::{
    Context, FocusHandle, KeyDownEvent, MouseMoveEvent, ScrollHandle, Window,
};

use crate::i18n::{t, t_args};
use crate::plugins::folder_hierarchy::{
    apply_writes_to_journal, build_plan, build_tree_from_paths, build_undo_plan,
    collect_markdown_rel_paths, compute_links, count_categories, filter_paths, load_plugin_data,
    normalize_path, save_plugin_data, sync_journal_from_index, BuilderMode, BuilderSelection,
    Category, EdgeState, FolderHierarchySettings, FolderNode, Journal, LinkModel, Plan,
    PlanContext, COLOR_COUNT,
};
use crate::search::wiki::GraphData;
use crate::views::app_view::AppView;
use crate::views::scrollbar::ScrollbarDrag;
use crate::views::text_input::TextInput;

pub const ROW_HEIGHT: f32 = 28.0;
pub const ROW_SUBLINE_EXTRA: f32 = 16.0;
pub const LANE_STEP: f32 = 16.0;
pub const GRAPH_LEFT: f32 = 14.0;
pub const DOT_R: f32 = 3.2;
pub const RING_R: f32 = 5.0;
pub const DEFAULT_FILE_LIMIT: usize = 40;
pub const MODAL_W: f32 = 980.0;
pub const MODAL_H: f32 = 690.0;
pub const DEFAULT_RIGHT_PANEL_W: f32 = 330.0;
pub const MIN_RIGHT_PANEL_W: f32 = 220.0;
pub const MIN_LEFT_PANEL_W: f32 = 260.0;
pub const SPLIT_RESIZER_W: f32 = 8.0;
pub const PREVIEW_ROW_H: f32 = 58.0;
pub const PREVIEW_ROW_GAP: f32 = 6.0;
pub const PREVIEW_ROW_STRIDE: f32 = PREVIEW_ROW_H + PREVIEW_ROW_GAP;
pub const OVERSCAN_ROWS: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FolderCheckState {
    Checked,
    Partial,
    Unchecked,
}

#[derive(Debug, Clone)]
pub enum VisibleRowKind {
    Folder {
        path: String,
        name: String,
        note_path: String,
        expanded: bool,
        is_root: bool,
        check_state: FolderCheckState,
        files_total: usize,
        sel_folders: usize,
        total_folders: usize,
        sel_files: usize,
        total_files: usize,
        inside_new_notes: usize,
        inside_changed: usize,
        inside_removed: usize,
        inside_plus: usize,
        inside_minus: usize,
        manual_target: Option<String>,
        outside_new: usize,
        outside_kept: usize,
        outside_removed: usize,
    },
    File {
        folder_path: String,
        file_path: String,
        name: String,
        checked: bool,
        manual_target: Option<String>,
        outside_new: usize,
        outside_kept: usize,
        outside_removed: usize,
    },
    ShowMore {
        folder_path: String,
        hidden_count: usize,
    },
}

#[derive(Debug, Clone)]
pub struct VisibleRow {
    pub kind: VisibleRowKind,
    pub depth: usize,
    pub top_y: f32,
    pub height: f32,
    pub dot_x: f32,
    pub dot_y: f32,
    /// When this row is a link target, holds its palette color index.
    pub target_color_idx: Option<usize>,
    /// Own node highlight color index (when linked/selected).
    pub dot_color_idx: Option<usize>,
    pub row_highlight: bool,
    pub created_marker: bool,
    pub trash_marker: bool,
    pub conflict_msg: Option<String>,
    /// Primary link badge state (linked / partial / unlinked / create / new).
    pub is_linked: bool,
    pub has_planned_link: bool,
    pub will_trash: bool,
    pub will_create: bool,
    pub will_unlink: bool,
    pub was_linked_before: bool,
    pub linked_count_in_folder: usize,
    pub total_direct_items_in_folder: usize,
}

#[derive(Debug, Clone)]
pub struct ResolvedGraphEdge {
    pub source_x: f32,
    pub source_y: f32,
    pub target_x: f32,
    pub target_y: f32,
    pub state: EdgeState,
    pub color_idx: usize,
}

#[derive(Debug, Clone, Default)]
pub struct VisibleTree {
    pub rows: Vec<VisibleRow>,
    pub edges: Vec<ResolvedGraphEdge>,
    pub total_height: f32,
    pub max_depth: usize,
}

impl VisibleTree {
    /// Returns `(start_idx, end_idx)` of rows overlapping `[scroll_y - overscan, scroll_y + viewport_h + overscan]`.
    pub fn visible_range(&self, scroll_y: f32, viewport_h: f32) -> (usize, usize) {
        if self.rows.is_empty() {
            return (0, 0);
        }
        let min_y = (scroll_y - ROW_HEIGHT * 2.0).max(0.0);
        let max_y = scroll_y + viewport_h.max(200.0) + ROW_HEIGHT * 2.0;
        let first = self
            .rows
            .partition_point(|r| r.top_y + r.height < min_y)
            .saturating_sub(OVERSCAN_ROWS);
        let last = (self.rows.partition_point(|r| r.top_y <= max_y) + OVERSCAN_ROWS)
            .min(self.rows.len());
        (first.min(last), last)
    }

    /// Finds the folder row under a content-relative `y` coordinate.
    pub fn folder_at_y(&self, content_y: f32) -> Option<(&str, &str, f32, f32)> {
        let idx = self
            .rows
            .partition_point(|r| r.top_y + r.height <= content_y);
        let row = self.rows.get(idx)?;
        if content_y < row.top_y || content_y > row.top_y + row.height {
            return None;
        }
        match &row.kind {
            VisibleRowKind::Folder {
                path, note_path, ..
            } => Some((path.as_str(), note_path.as_str(), row.dot_x, row.dot_y)),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct FolderDragLinkState {
    pub source_folder: String,
    pub source_path: String,
    pub is_folder: bool,
    pub origin_x: f32,
    pub origin_y: f32,
    pub pointer_x: f32,
    pub pointer_y: f32,
    pub window_x: f32,
    pub window_y: f32,
    pub hovered_target_folder: Option<(String, f32, f32)>,
    pub autoscroll_spawned: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PreviewCardTooltip {
    pub idx: usize,
    pub path: String,
    pub lines: Vec<(String, gpui::Rgba)>,
    pub is_conflict: bool,
    pub x: f32,
    pub y: f32,
}

pub struct FolderHierarchyModalState {
    pub mode: BuilderMode,
    pub vault_root: PathBuf,
    pub vault_name: String,
    pub scope_rel: String,
    pub settings: FolderHierarchySettings,
    pub journal: Journal,
    pub has_saved_settings: bool,
    pub existing_files: HashSet<String>,
    pub all_rel_paths: Vec<String>,
    pub(crate) graph: GraphData,
    pub open_texts: HashMap<String, String>,
    pub selection: BuilderSelection,
    pub plan: Plan,
    pub link_model: LinkModel,
    pub counts: (usize, usize, usize),
    pub visible_tree: VisibleTree,
    pub search_input: TextInput,
    pub search_focus_handle: FocusHandle,
    pub focus_handle: FocusHandle,
    pub tree_scroll_handle: ScrollHandle,
    pub tree_scroll_drag: ScrollbarDrag,
    pub preview_scroll_handle: ScrollHandle,
    pub preview_scroll_drag: ScrollbarDrag,
    pub drag_link: Option<FolderDragLinkState>,
    pub tree_viewport_origin: Rc<Cell<(f32, f32)>>,
    pub right_panel_width: f32,
    pub hovering_split_resizer: bool,
    pub resizing_split: bool,
    pub split_drag_start_x: f32,
    pub split_drag_start_w: f32,
    pub body_bounds: Rc<Cell<(f32, f32)>>,
    pub preview_tooltip: Option<PreviewCardTooltip>,
    pub error_banner: Option<String>,
}

impl FolderHierarchyModalState {
    pub(crate) fn recompute(&mut self, wiki_index: Option<&crate::search::wiki::WikiIndex>, lang: &str) {
        self.preview_tooltip = None;
        let ctx = PlanContext {
            vault_root: &self.vault_root,
            vault_name: &self.vault_name,
            existing_files: &self.existing_files,
            all_rel_paths: &self.all_rel_paths,
            open_texts: &self.open_texts,
            graph: &self.graph,
            wiki_index,
            lang,
        };
        self.plan = match self.mode {
            BuilderMode::Build => {
                build_plan(&ctx, &self.selection, &self.settings, &self.journal)
            }
            BuilderMode::Remove => build_undo_plan(&ctx, &self.selection, &self.journal),
        };
        let in_scope = self.selection.all_note_paths();
        self.link_model =
            compute_links(&in_scope, &self.journal.links, &self.plan.writes);
        self.counts = count_categories(
            in_scope.iter().map(String::as_str),
            &self.link_model,
        );
        self.visible_tree = build_visible_tree(
            &self.selection,
            &self.link_model,
            &self.journal,
            &self.existing_files,
            &self.plan,
            &self.selection.graph_filter,
        );
    }

    pub fn update_drag_target(&mut self, window_x: f32, window_y: f32) {
        let (origin_x, origin_y) = self.tree_viewport_origin.get();
        let scroll_y = (-f32::from(self.tree_scroll_handle.offset().y)).max(0.0);
        let content_x = window_x - origin_x;
        let content_y = window_y - origin_y + scroll_y;
        let Some(ref drag) = self.drag_link else {
            return;
        };
        let source_path = drag.source_path.clone();
        let is_folder = drag.is_folder;

        let hovered = self.visible_tree.folder_at_y(content_y).and_then(
            |(folder_path, target_note, tx, ty)| {
                if crate::plugins::folder_hierarchy::is_ancestor_note(
                    &source_path,
                    target_note,
                    &self.vault_name,
                    is_folder,
                ) {
                    Some((folder_path.to_string(), tx, ty))
                } else {
                    None
                }
            },
        );

        if let Some(ref mut drag) = self.drag_link {
            drag.pointer_x = content_x;
            drag.pointer_y = content_y;
            drag.window_x = window_x;
            drag.window_y = window_y;
            drag.hovered_target_folder = hovered;
        }
    }

    /// Scrolls the tree smoothly when dragging a link dot near the top or bottom edge.
    pub(crate) fn step_drag_autoscroll(&mut self) -> bool {
        const EDGE_ZONE: f32 = 34.0;
        let Some((wx, wy)) = self.drag_link.as_ref().map(|d| (d.window_x, d.window_y)) else {
            return false;
        };
        let (_, origin_y) = self.tree_viewport_origin.get();
        let vp_h = f32::from(self.tree_scroll_handle.bounds().size.height);
        if vp_h <= 20.0 {
            return false;
        }
        let total_h = self.visible_tree.total_height.max(ROW_HEIGHT);
        let max_offset = (total_h - vp_h).max(0.0);
        if max_offset <= 0.0 {
            return false;
        }
        let sy = (-f32::from(self.tree_scroll_handle.offset().y)).clamp(0.0, max_offset);
        let next_sy = if wy < origin_y + EDGE_ZONE && sy > 0.0 {
            let depth = (origin_y + EDGE_ZONE - wy).clamp(1.0, 96.0);
            let step = (3.5 + depth * 0.22).min(20.0);
            (sy - step).max(0.0)
        } else if wy > origin_y + vp_h - EDGE_ZONE && sy < max_offset {
            let depth = (wy - (origin_y + vp_h - EDGE_ZONE)).clamp(1.0, 96.0);
            let step = (3.5 + depth * 0.22).min(20.0);
            (sy + step).min(max_offset)
        } else {
            return false;
        };
        if (next_sy - sy).abs() < 0.1 {
            return false;
        }
        self.tree_scroll_handle
            .set_offset(gpui::point(gpui::px(0.0), gpui::px(-next_sy)));
        self.update_drag_target(wx, wy);
        true
    }
}

fn folder_subtree_stats(
    node: &FolderNode,
    selected: &HashSet<String>,
    picked: &HashSet<String>,
) -> (usize, usize, usize, usize) {
    let mut sel_folders = usize::from(selected.contains(&node.path));
    let mut total_folders = 1;
    let direct_files: Vec<&String> = node.files.iter().filter(|f| *f != &node.note_path).collect();
    let mut sel_files = direct_files.iter().filter(|f| picked.contains(**f)).count();
    let mut total_files = direct_files.len();
    for child in &node.children {
        let (sf, tf, sfl, tfl) = folder_subtree_stats(child, selected, picked);
        sel_folders += sf;
        total_folders += tf;
        sel_files += sfl;
        total_files += tfl;
    }
    (sel_folders, total_folders, sel_files, total_files)
}

fn folder_check_state(
    node: &FolderNode,
    selection: &BuilderSelection,
    sel_folders: usize,
    total_folders: usize,
    sel_files: usize,
    total_files: usize,
) -> FolderCheckState {
    if !selection.selected.contains(&node.path) {
        if sel_folders > 0 || sel_files > 0 {
            return FolderCheckState::Partial;
        }
        return FolderCheckState::Unchecked;
    }
    let has_children_or_files = !node.children.is_empty() || total_files > 0;
    if !has_children_or_files {
        return FolderCheckState::Checked;
    }
    if sel_folders == total_folders && sel_files == total_files {
        FolderCheckState::Checked
    } else {
        FolderCheckState::Partial
    }
}

fn collapsed_summary_counts(
    node: &FolderNode,
    model: &LinkModel,
    direct_files: &[String],
) -> (usize, usize, usize, usize, usize) {
    let mut inside_paths: HashSet<String> = HashSet::new();
    inside_paths.insert(node.note_path.clone());
    for f in direct_files {
        inside_paths.insert(f.clone());
    }
    fn collect_desc(n: &FolderNode, out: &mut HashSet<String>) {
        out.insert(n.note_path.clone());
        for f in &n.files {
            out.insert(f.clone());
        }
        for c in &n.children {
            collect_desc(c, out);
        }
    }
    for c in &node.children {
        collect_desc(c, &mut inside_paths);
    }

    let mut new_notes = 0;
    let mut changed = 0;
    let mut removed = 0;
    for path in &inside_paths {
        if let Some(info) = model.nodes.get(path) {
            if info.categories.contains(&Category::New) {
                new_notes += 1;
            }
            if info.categories.contains(&Category::Changed) {
                changed += 1;
            }
            if info.categories.contains(&Category::Removed) {
                removed += 1;
            }
        }
    }

    let mut plus = 0;
    let mut minus = 0;
    for edge in &model.edges {
        if inside_paths.contains(&edge.source) {
            match edge.state {
                EdgeState::New => plus += 1,
                EdgeState::Removed => minus += 1,
                EdgeState::Kept => {}
            }
        }
    }
    (new_notes, changed, removed, plus, minus)
}

fn linked_direct_progress(
    node: &FolderNode,
    selection: &BuilderSelection,
    journal: &Journal,
    plan_writes: &HashMap<&str, &crate::plugins::folder_hierarchy::PlannedWrite>,
) -> (usize, usize, bool) {
    let direct_files: Vec<&String> = node.files.iter().filter(|f| *f != &node.note_path).collect();
    let total = direct_files.len() + node.children.len();
    let has_owned = journal.links.contains_key(&node.note_path)
        || plan_writes
            .get(node.note_path.as_str())
            .is_some_and(|w| !w.trash && !w.targets.is_empty());

    let after_targets = |path: &str| -> Vec<String> {
        if let Some(w) = plan_writes.get(path) {
            if w.trash {
                Vec::new()
            } else {
                w.owned.clone()
            }
        } else {
            journal.links.get(path).cloned().unwrap_or_default()
        }
    };

    let mut linked = 0;
    for f in &direct_files {
        if !after_targets(f).is_empty() && !selection.unlink.contains(*f) {
            linked += 1;
        }
    }
    for c in &node.children {
        if !after_targets(&c.note_path).is_empty() && !selection.unlink.contains(&c.note_path) {
            linked += 1;
        }
    }
    (linked, total, has_owned)
}

fn allowed_paths_for_tree(
    root: &FolderNode,
    model: &LinkModel,
    search_query: &str,
    graph_filter: &HashSet<Category>,
    sticky_rows: &HashSet<String>,
) -> Option<HashSet<String>> {
    let query = search_query.trim().to_lowercase();
    if query.is_empty() && graph_filter.is_empty() {
        return None;
    }
    let (_matched, cat_shown) = if !graph_filter.is_empty() {
        filter_paths(model, graph_filter)
    } else {
        (HashSet::new(), HashSet::new())
    };
    let cat_active = !graph_filter.is_empty();

    fn walk(
        node: &FolderNode,
        query: &str,
        cat_active: bool,
        cat_shown: &HashSet<String>,
        sticky: &HashSet<String>,
        out: &mut HashSet<String>,
    ) -> bool {
        let folder_q_match = query.is_empty()
            || node.name.to_lowercase().contains(query)
            || node.path.to_lowercase().contains(query);
        let folder_cat_match =
            !cat_active || cat_shown.contains(&node.note_path) || sticky.contains(&node.note_path);
        let mut any = folder_q_match && folder_cat_match;

        for f in &node.files {
            if *f == node.note_path {
                continue;
            }
            let fq = query.is_empty() || f.to_lowercase().contains(query);
            let fc = !cat_active || cat_shown.contains(f) || sticky.contains(f);
            if fq && fc {
                out.insert(f.clone());
                any = true;
            }
        }
        for child in &node.children {
            if walk(child, query, cat_active, cat_shown, sticky, out) {
                any = true;
            }
        }
        if any {
            out.insert(node.note_path.clone());
        }
        any
    }

    let mut allowed = HashSet::new();
    walk(root, &query, cat_active, &cat_shown, sticky_rows, &mut allowed);
    Some(allowed)
}

pub fn build_visible_tree(
    selection: &BuilderSelection,
    model: &LinkModel,
    journal: &Journal,
    existing_files: &HashSet<String>,
    plan: &Plan,
    graph_filter: &HashSet<Category>,
) -> VisibleTree {
    let filter = allowed_paths_for_tree(
        &selection.root,
        model,
        &selection.search_query,
        graph_filter,
        &selection.sticky_rows,
    );

    let write_by_path: HashMap<&str, &crate::plugins::folder_hierarchy::PlannedWrite> =
        plan.writes.iter().map(|w| (w.path.as_str(), w)).collect();
    let conflict_by_path: HashMap<&str, &str> = plan
        .conflicts
        .iter()
        .map(|c| (c.path.as_str(), c.reason.as_str()))
        .collect();

    let mut rows: Vec<VisibleRow> = Vec::new();
    let mut y = 0.0_f32;
    let mut max_depth = 0_usize;

    struct WalkCtx<'a> {
        selection: &'a BuilderSelection,
        model: &'a LinkModel,
        journal: &'a Journal,
        existing: &'a HashSet<String>,
        write_by_path: &'a HashMap<&'a str, &'a crate::plugins::folder_hierarchy::PlannedWrite>,
        conflict_by_path: &'a HashMap<&'a str, &'a str>,
        filter: &'a Option<HashSet<String>>,
        searching: bool,
    }

    #[allow(clippy::too_many_arguments)]
    fn visit(
        node: &FolderNode,
        depth: usize,
        is_root: bool,
        ctx: &WalkCtx<'_>,
        rows: &mut Vec<VisibleRow>,
        y: &mut f32,
        max_depth: &mut usize,
    ) {
        if let Some(allowed) = ctx.filter {
            if !allowed.contains(&node.note_path) && !ctx.selection.sticky_rows.contains(&node.note_path)
            {
                return;
            }
        }
        *max_depth = (*max_depth).max(depth + 1);

        let direct_files = BuilderSelection::files_of(node);
        let (sel_folders, total_folders, sel_files, total_files) =
            folder_subtree_stats(node, &ctx.selection.selected, &ctx.selection.picked_files);
        let check_state = folder_check_state(
            node,
            ctx.selection,
            sel_folders,
            total_folders,
            sel_files,
            total_files,
        );

        let (inside_new_notes, inside_changed, inside_removed, inside_plus, inside_minus) =
            if !node.expanded {
                collapsed_summary_counts(node, ctx.model, &direct_files)
            } else {
                (0, 0, 0, 0, 0)
            };

        let show_subline = !node.expanded
            && (inside_new_notes > 0
                || inside_changed > 0
                || inside_removed > 0
                || inside_plus > 0
                || inside_minus > 0);
        let height = if show_subline {
            ROW_HEIGHT + ROW_SUBLINE_EXTRA
        } else {
            ROW_HEIGHT
        };
        let dot_x = GRAPH_LEFT + (depth as f32) * LANE_STEP;
        let dot_y = *y + ROW_HEIGHT * 0.5;

        let write = ctx.write_by_path.get(node.note_path.as_str()).copied();
        let will_trash = write.is_some_and(|w| w.trash);
        let will_create = write.is_some_and(|w| w.created);
        let was_linked_before = ctx.journal.links.contains_key(&node.note_path);
        let is_note_existing = ctx.existing.contains(&node.note_path);
        let is_selected = ctx.selection.selected.contains(&node.path);
        let (linked_cnt, total_direct, has_owned) =
            linked_direct_progress(node, ctx.selection, ctx.journal, ctx.write_by_path);

        let manual_target = ctx
            .selection
            .overrides
            .get(&node.note_path)
            .or_else(|| ctx.journal.manual.get(&node.note_path))
            .filter(|_| !ctx.selection.unlink.contains(&node.note_path))
            .cloned();

        let expanded_effective = ctx.searching || node.expanded;

        rows.push(VisibleRow {
            kind: VisibleRowKind::Folder {
                path: node.path.clone(),
                name: node.name.clone(),
                note_path: node.note_path.clone(),
                expanded: expanded_effective,
                is_root,
                check_state,
                files_total: direct_files.len(),
                sel_folders,
                total_folders,
                sel_files,
                total_files,
                inside_new_notes,
                inside_changed,
                inside_removed,
                inside_plus,
                inside_minus,
                manual_target,
                outside_new: 0,
                outside_kept: 0,
                outside_removed: 0,
            },
            depth,
            top_y: *y,
            height,
            dot_x,
            dot_y,
            target_color_idx: None,
            dot_color_idx: None,
            row_highlight: is_selected
                && (check_state != FolderCheckState::Unchecked)
                && (ctx.selection.mode == BuilderMode::Remove || has_owned || is_note_existing),
            created_marker: will_create,
            trash_marker: will_trash,
            conflict_msg: ctx.conflict_by_path.get(node.note_path.as_str()).map(|s| (*s).to_string()),
            is_linked: is_note_existing && (has_owned || linked_cnt > 0),
            has_planned_link: write.is_some_and(|w| !w.targets.is_empty()),
            will_trash,
            will_create,
            will_unlink: ctx.selection.unlink.contains(&node.note_path),
            was_linked_before,
            linked_count_in_folder: linked_cnt,
            total_direct_items_in_folder: total_direct,
        });
        *y += height;

        if !expanded_effective {
            return;
        }

        for child in &node.children {
            visit(child, depth + 1, false, ctx, rows, y, max_depth);
        }

        let mut visible_files: Vec<String> = Vec::new();
        for f in &direct_files {
            if let Some(allowed) = ctx.filter {
                if !allowed.contains(f) && !ctx.selection.sticky_rows.contains(f) {
                    continue;
                }
            }
            visible_files.push(f.clone());
        }

        let limit = if ctx.searching {
            usize::MAX
        } else {
            ctx.selection
                .file_limits
                .get(&node.path)
                .copied()
                .unwrap_or(DEFAULT_FILE_LIMIT)
        };
        let shown_count = visible_files.len().min(limit);
        let file_depth = depth + 1;
        *max_depth = (*max_depth).max(file_depth + 1);

        for file_path in visible_files.iter().take(shown_count) {
            let name = file_path
                .rsplit('/')
                .next()
                .unwrap_or(file_path)
                .strip_suffix(".md")
                .unwrap_or_else(|| file_path.rsplit('/').next().unwrap_or(file_path))
                .to_string();
            let picked = ctx.selection.picked_files.contains(file_path);
            let write = ctx.write_by_path.get(file_path.as_str()).copied();
            let was_linked = ctx.journal.links.contains_key(file_path);
            let is_unlinked = ctx.selection.unlink.contains(file_path);
            let has_link_after = write
                .map(|w| !w.owned.is_empty() && !w.trash)
                .unwrap_or(was_linked && !is_unlinked);
            let manual = ctx
                .selection
                .overrides
                .get(file_path)
                .or_else(|| ctx.journal.manual.get(file_path))
                .filter(|_| !is_unlinked)
                .cloned();

            let fx = GRAPH_LEFT + (file_depth as f32) * LANE_STEP;
            let fy = *y + ROW_HEIGHT * 0.5;
            rows.push(VisibleRow {
                kind: VisibleRowKind::File {
                    folder_path: node.path.clone(),
                    file_path: file_path.clone(),
                    name,
                    checked: picked,
                    manual_target: manual,
                    outside_new: 0,
                    outside_kept: 0,
                    outside_removed: 0,
                },
                depth: file_depth,
                top_y: *y,
                height: ROW_HEIGHT,
                dot_x: fx,
                dot_y: fy,
                target_color_idx: None,
                dot_color_idx: None,
                row_highlight: picked,
                created_marker: false,
                trash_marker: false,
                conflict_msg: ctx.conflict_by_path.get(file_path.as_str()).map(|s| (*s).to_string()),
                is_linked: has_link_after,
                has_planned_link: write.is_some_and(|w| !w.targets.is_empty()),
                will_trash: false,
                will_create: false,
                will_unlink: is_unlinked,
                was_linked_before: was_linked,
                linked_count_in_folder: 0,
                total_direct_items_in_folder: 0,
            });
            *y += ROW_HEIGHT;
        }

        if visible_files.len() > shown_count {
            let remaining = visible_files.len() - shown_count;
            let sx = GRAPH_LEFT + (file_depth as f32) * LANE_STEP;
            let sy = *y + ROW_HEIGHT * 0.5;
            rows.push(VisibleRow {
                kind: VisibleRowKind::ShowMore {
                    folder_path: node.path.clone(),
                    hidden_count: remaining,
                },
                depth: file_depth,
                top_y: *y,
                height: ROW_HEIGHT,
                dot_x: sx,
                dot_y: sy,
                target_color_idx: None,
                dot_color_idx: None,
                row_highlight: false,
                created_marker: false,
                trash_marker: false,
                conflict_msg: None,
                is_linked: false,
                has_planned_link: false,
                will_trash: false,
                will_create: false,
                will_unlink: false,
                was_linked_before: false,
                linked_count_in_folder: 0,
                total_direct_items_in_folder: 0,
            });
            *y += ROW_HEIGHT;
        }
    }

    let walk_ctx = WalkCtx {
        selection,
        model,
        journal,
        existing: existing_files,
        write_by_path: &write_by_path,
        conflict_by_path: &conflict_by_path,
        filter: &filter,
        searching: !selection.search_query.trim().is_empty() || !graph_filter.is_empty(),
    };
    visit(
        &selection.root,
        0,
        true,
        &walk_ctx,
        &mut rows,
        &mut y,
        &mut max_depth,
    );

    // Map visible row coordinates by their note/file path.
    let mut coords: HashMap<String, usize> = HashMap::with_capacity(rows.len());
    for (idx, row) in rows.iter().enumerate() {
        match &row.kind {
            VisibleRowKind::Folder { note_path, .. } => {
                coords.insert(note_path.clone(), idx);
            }
            VisibleRowKind::File { file_path, .. } => {
                coords.insert(file_path.clone(), idx);
            }
            VisibleRowKind::ShowMore { .. } => {}
        }
    }

    // Assign palette color indices deterministically in top-to-bottom order of target folders.
    let mut incoming_targets: HashSet<&str> = HashSet::new();
    for edge in &model.edges {
        incoming_targets.insert(edge.target.as_str());
    }
    let mut target_color_map: HashMap<String, usize> = HashMap::new();
    let mut color_seq = 0_usize;
    for row in &mut rows {
        if let VisibleRowKind::Folder { note_path, .. } = &row.kind {
            if incoming_targets.contains(note_path.as_str()) {
                let c = color_seq % COLOR_COUNT;
                color_seq += 1;
                row.target_color_idx = Some(c);
                row.dot_color_idx = Some(c);
                target_color_map.insert(note_path.clone(), c);
            }
        }
    }

    let mut edges: Vec<ResolvedGraphEdge> = Vec::new();
    for edge in &model.edges {
        let src_idx = coords.get(&edge.source).copied();
        let tgt_idx = coords.get(&edge.target).copied();
        match (src_idx, tgt_idx) {
            (Some(s), Some(t)) => {
                let c = target_color_map.get(&edge.target).copied().unwrap_or(0);
                let sx = rows[s].dot_x;
                let sy = rows[s].dot_y;
                let tx = rows[t].dot_x;
                let ty = rows[t].dot_y;
                if rows[s].dot_color_idx.is_none() && edge.state != EdgeState::Removed {
                    rows[s].dot_color_idx = Some(c);
                }
                edges.push(ResolvedGraphEdge {
                    source_x: sx,
                    source_y: sy,
                    target_x: tx,
                    target_y: ty,
                    state: edge.state,
                    color_idx: c,
                });
            }
            (Some(s), None) => {
                // Edge points outside the currently visible rows (e.g., outside subtree scope).
                match &mut rows[s].kind {
                    VisibleRowKind::Folder {
                        outside_new,
                        outside_kept,
                        outside_removed,
                        ..
                    }
                    | VisibleRowKind::File {
                        outside_new,
                        outside_kept,
                        outside_removed,
                        ..
                    } => match edge.state {
                        EdgeState::New => *outside_new += 1,
                        EdgeState::Kept => *outside_kept += 1,
                        EdgeState::Removed => *outside_removed += 1,
                    },
                    VisibleRowKind::ShowMore { .. } => {}
                }
            }
            _ => {}
        }
    }

    VisibleTree {
        rows,
        edges,
        total_height: y + 8.0,
        max_depth,
    }
}

impl AppView {
    pub fn active_tab_is_folder_hierarchy(&self) -> bool {
        let active_leaf = self.state.workspace.active_leaf;
        self.state
            .leaves
            .get(&active_leaf)
            .and_then(|l| l.active_tab())
            .is_some_and(|t| matches!(t.content, crate::workspace::TabContent::FolderHierarchy))
    }

    pub fn active_folder_hierarchy_state(&self) -> Option<&FolderHierarchyModalState> {
        if self.folder_hierarchy_modal.is_some() {
            self.folder_hierarchy_modal.as_ref()
        } else if self.active_tab_is_folder_hierarchy() {
            self.folder_hierarchy_tab.as_ref()
        } else {
            None
        }
    }

    pub fn active_folder_hierarchy_state_mut(&mut self) -> Option<&mut FolderHierarchyModalState> {
        if self.folder_hierarchy_modal.is_some() {
            self.folder_hierarchy_modal.as_mut()
        } else if self.active_tab_is_folder_hierarchy() {
            self.folder_hierarchy_tab.as_mut()
        } else {
            None
        }
    }

    /// Runs `f` on the active folder hierarchy state along with disjoint borrows of `wiki_index` and language.
    pub(crate) fn with_folder_hierarchy_mut<R>(
        &mut self,
        f: impl FnOnce(&mut FolderHierarchyModalState, Option<&crate::search::wiki::WikiIndex>, &str) -> R,
    ) -> Option<R> {
        let lang = &self.config.ui.language;
        let wiki = Some(&self.state.wiki_index);
        let state = if let Some(ref mut modal) = self.folder_hierarchy_modal {
            Some(modal)
        } else if self
            .state
            .leaves
            .get(&self.state.workspace.active_leaf)
            .and_then(|l| l.active_tab())
            .is_some_and(|t| matches!(t.content, crate::workspace::TabContent::FolderHierarchy))
        {
            self.folder_hierarchy_tab.as_mut()
        } else {
            None
        };
        state.map(|s| f(s, wiki, lang))
    }

    pub fn reset_folder_hierarchy_views(&mut self, cx: &mut Context<Self>) {
        if let Some(mut modal) = self.folder_hierarchy_modal.take() {
            modal.search_input.disable_blink(cx);
        }
        if let Some(mut tab) = self.folder_hierarchy_tab.take() {
            tab.search_input.disable_blink(cx);
        }
    }

    pub fn prune_folder_hierarchy_tab(&mut self, cx: &mut Context<Self>) {
        let alive = self.state.leaves.values().any(|leaf| {
            leaf.tabs
                .iter()
                .any(|t| matches!(t.content, crate::workspace::TabContent::FolderHierarchy))
        });
        if !alive {
            if let Some(mut tab) = self.folder_hierarchy_tab.take() {
                tab.search_input.disable_blink(cx);
            }
        }
    }

    fn find_folder_hierarchy_tab(&self) -> Option<(crate::workspace::LeafId, usize)> {
        let active = self.state.workspace.active_leaf;
        if let Some(leaf) = self.state.leaves.get(&active) {
            if let Some(idx) = leaf
                .tabs
                .iter()
                .position(|t| matches!(t.content, crate::workspace::TabContent::FolderHierarchy))
            {
                return Some((active, idx));
            }
        }
        for (leaf_id, leaf) in &self.state.leaves {
            if let Some(idx) = leaf
                .tabs
                .iter()
                .position(|t| matches!(t.content, crate::workspace::TabContent::FolderHierarchy))
            {
                return Some((*leaf_id, idx));
            }
        }
        None
    }

    fn close_all_folder_hierarchy_tabs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        while let Some((leaf_id, tab_idx)) = self.find_folder_hierarchy_tab() {
            self.close_leaf_tab(leaf_id, tab_idx, window, cx);
        }
    }

    fn build_folder_hierarchy_state(
        &mut self,
        scope_folder: Option<PathBuf>,
        mode: BuilderMode,
        cx: &mut Context<Self>,
    ) -> Option<FolderHierarchyModalState> {
        let lang = &self.config.ui.language;
        let Some(vault) = self.state.vault.as_ref() else {
            self.state.status_text = t("folder_hierarchy.no_vault", lang);
            cx.notify();
            return None;
        };
        if !vault.is_core_plugin_enabled("folder-hierarchy") {
            self.state.status_text = t("folder_hierarchy.disabled", lang);
            cx.notify();
            return None;
        }

        let vault_root = vault.root.clone();
        let vault_name = vault_root
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("Vault")
            .to_string();

        let scope_rel = scope_folder
            .as_deref()
            .and_then(|p| p.strip_prefix(&vault_root).ok())
            .map(|rel| normalize_path(&rel.to_string_lossy()))
            .unwrap_or_default();

        let mut data = load_plugin_data(Some(&vault_root));

        // Gather open editor buffer contents so dirty edits are included alongside SQLite data.
        let mut open_texts: HashMap<String, String> = HashMap::new();
        for doc in self.state.documents.values() {
            if let Ok(rel) = doc.path.strip_prefix(&vault_root) {
                let norm = normalize_path(&rel.to_string_lossy());
                if norm.to_ascii_lowercase().ends_with(".md") {
                    open_texts.insert(norm, doc.to_string());
                }
            }
        }

        let graph = self.state.wiki_index.graph_data();
        let all_rel_paths = collect_markdown_rel_paths(
            &vault_root,
            &graph,
            open_texts.keys().cloned(),
        );
        let existing_files: HashSet<String> = all_rel_paths.iter().cloned().collect();

        // Build effective folder exclusions: user settings + Aquilum internal/attachment/template folders.
        let mut exclusions = data.settings.exclude_folders.clone();
        for extra in [
            ".vault",
            ".trash",
            self.config.files.folder.as_str(),
            self.config.templates.folder.as_str(),
        ] {
            let trimmed = extra.trim();
            if !trimmed.is_empty() && !exclusions.iter().any(|e| e.eq_ignore_ascii_case(trimmed)) {
                exclusions.push(trimmed.to_string());
            }
        }

        let Some(root_node) = build_tree_from_paths(
            &all_rel_paths,
            &vault_name,
            &exclusions,
            &scope_rel,
        ) else {
            self.state.status_text = t("folder_hierarchy.empty_tree", lang);
            cx.notify();
            return None;
        };

        let journal = sync_journal_from_index(
            &vault_root,
            &vault_name,
            &graph,
            &all_rel_paths,
            &open_texts,
            &data.journal,
            &mut data.settings,
            &mut data.has_saved_settings,
        );
        if journal != data.journal {
            data.journal = journal.clone();
            let _ = save_plugin_data(&vault_root, &data);
        }

        let selection = BuilderSelection::new(root_node, &journal, &existing_files, mode);
        let search_focus_handle = cx.focus_handle();
        let search_input = TextInput::new(search_focus_handle.clone());
        let focus_handle = cx.focus_handle();

        let mut modal = FolderHierarchyModalState {
            mode,
            vault_root,
            vault_name,
            scope_rel,
            settings: data.settings,
            journal,
            has_saved_settings: data.has_saved_settings,
            existing_files,
            all_rel_paths,
            graph,
            open_texts,
            selection,
            plan: Plan::default(),
            link_model: LinkModel::default(),
            counts: (0, 0, 0),
            visible_tree: VisibleTree::default(),
            search_input,
            search_focus_handle,
            focus_handle,
            tree_scroll_handle: ScrollHandle::new(),
            tree_scroll_drag: ScrollbarDrag::default(),
            preview_scroll_handle: ScrollHandle::new(),
            preview_scroll_drag: ScrollbarDrag::default(),
            drag_link: None,
            tree_viewport_origin: Rc::new(Cell::new((0.0, 0.0))),
            right_panel_width: DEFAULT_RIGHT_PANEL_W,
            hovering_split_resizer: false,
            resizing_split: false,
            split_drag_start_x: 0.0,
            split_drag_start_w: DEFAULT_RIGHT_PANEL_W,
            body_bounds: Rc::new(Cell::new((0.0, 0.0))),
            preview_tooltip: None,
            error_banner: None,
        };
        modal.recompute(Some(&self.state.wiki_index), lang);
        Some(modal)
    }

    pub fn ensure_folder_hierarchy_tab_state(&mut self, cx: &mut Context<Self>) {
        if self.folder_hierarchy_tab.is_some() {
            return;
        }
        if let Some(state) = self.build_folder_hierarchy_state(None, BuilderMode::Build, cx) {
            self.folder_hierarchy_tab = Some(state);
        }
    }

    /// Opens the interactive `folder-hierarchy` modal, scanning markdown links via
    /// the SQLite `WikiIndex` plus unsaved open editor buffers.
    pub fn open_folder_hierarchy_modal(
        &mut self,
        scope_folder: Option<PathBuf>,
        mode: BuilderMode,
        cx: &mut Context<Self>,
    ) {
        if let Some(modal) = self.build_folder_hierarchy_state(scope_folder, mode, cx) {
            self.folder_hierarchy_modal = Some(modal);
            cx.notify();
        }
    }

    /// Moves the open `folder-hierarchy` modal into a workspace tab in the tab bar.
    pub fn expand_folder_hierarchy_modal_to_tab(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(mut modal) = self.folder_hierarchy_modal.take() else {
            return;
        };
        modal.search_input.disable_blink(cx);
        modal.drag_link = None;
        modal.resizing_split = false;
        modal.hovering_split_resizer = false;
        modal.preview_tooltip = None;
        if let Some(mut prev) = self.folder_hierarchy_tab.take() {
            prev.search_input.disable_blink(cx);
        }
        self.folder_hierarchy_tab = Some(modal);

        if let Some((leaf_id, idx)) = self.find_folder_hierarchy_tab() {
            self.select_leaf_tab_forced(leaf_id, idx, window, cx);
        } else {
            let leaf_id = self.state.workspace.active_leaf;
            let target_idx = if let Some(leaf) = self.state.leaves.get_mut(&leaf_id) {
                let replace_empty = leaf
                    .active_tab()
                    .is_some_and(|t| matches!(t.content, crate::workspace::TabContent::Empty) && !t.pinned);
                if replace_empty {
                    let idx = leaf.active_tab_index;
                    leaf.tabs[idx].content = crate::workspace::TabContent::FolderHierarchy;
                    idx
                } else {
                    leaf.tabs.push(crate::workspace::Tab::new_folder_hierarchy());
                    let idx = leaf.tabs.len() - 1;
                    leaf.active_tab_index = idx;
                    idx
                }
            } else {
                return;
            };
            self.select_leaf_tab_forced(leaf_id, target_idx, window, cx);
            self.state.save_session_state();
        }
        cx.notify();
    }

    /// Collapses the `folder-hierarchy` tab back into a floating modal window.
    pub fn collapse_folder_hierarchy_tab_to_modal(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(mut tab_state) = self.folder_hierarchy_tab.take() else {
            return;
        };
        tab_state.search_input.disable_blink(cx);
        tab_state.drag_link = None;
        tab_state.resizing_split = false;
        tab_state.hovering_split_resizer = false;
        tab_state.preview_tooltip = None;
        let focus = tab_state.focus_handle.clone();
        self.close_all_folder_hierarchy_tabs(window, cx);
        self.folder_hierarchy_modal = Some(tab_state);
        window.focus(&focus);
        cx.notify();
    }

    pub fn close_folder_hierarchy_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(mut tab) = self.folder_hierarchy_tab.take() {
            tab.search_input.disable_blink(cx);
        }
        self.close_all_folder_hierarchy_tabs(window, cx);
        cx.notify();
    }

    pub fn close_folder_hierarchy_modal(&mut self, cx: &mut Context<Self>) {
        if let Some(mut modal) = self.folder_hierarchy_modal.take() {
            modal.search_input.disable_blink(cx);
        }
        cx.notify();
    }

    /// Opens an existing file referenced in the Changes / Conflicts preview in a new tab.
    pub fn open_folder_hierarchy_preview_file(
        &mut self,
        rel_path: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let from_modal = self.folder_hierarchy_modal.is_some();
        let Some(abs_path) = self
            .active_folder_hierarchy_state()
            .map(|modal| modal.vault_root.join(rel_path))
        else {
            return;
        };
        if !abs_path.is_file() {
            return;
        }
        if from_modal {
            self.close_folder_hierarchy_modal(cx);
        }
        self.select_note(abs_path, true, window, cx);
    }

    /// Recomputes `plan`, `link_model`, `counts`, and `visible_tree` after a UI change.
    pub fn refresh_folder_hierarchy_modal(&mut self, cx: &mut Context<Self>) {
        self.with_folder_hierarchy_mut(|modal, wiki, lang| {
            modal.error_banner = None;
            modal.recompute(wiki, lang);
        });
        cx.notify();
    }

    /// Executes the planned writes/trashes onto open editor buffers, disk, Trash, and plugin journal.
    fn execute_folder_hierarchy_writes(
        &mut self,
        modal: &FolderHierarchyModalState,
    ) -> (usize, HashSet<String>) {
        let vault_root = &modal.vault_root;
        let writes = &modal.plan.writes;

        let mut applied_count = 0usize;
        let mut failed_paths: HashSet<String> = HashSet::new();
        let mut touched_abs: Vec<PathBuf> = Vec::new();
        let mut structure_changed = false;

        for write in writes {
            let abs = vault_root.join(&write.path);
            if write.trash {
                self.state.close_tab(&abs);
                let ok = if let Some(ref vault) = self.state.vault {
                    vault.trash_file(&write.path).is_ok()
                } else {
                    crate::trash::trash_note(vault_root, &abs, &write.path).is_ok()
                };
                if ok {
                    applied_count += 1;
                    structure_changed = true;
                    touched_abs.push(abs);
                } else {
                    failed_paths.insert(write.path.clone());
                }
                continue;
            }

            // If this file is currently open in an editor document buffer, apply edit in-place.
            if !write.created {
                if let Some(doc_id) = self.state.find_document_by_path(&abs) {
                    if let Some((range, replacement)) =
                        self.state.documents.get(&doc_id).map(|doc| {
                            let current = doc.to_string();
                            let prefix = current
                                .bytes()
                                .zip(write.after.bytes())
                                .take_while(|(a, b)| a == b)
                                .count();
                            // Walk back to a char boundary.
                            let mut start = prefix;
                            while start > 0 && !current.is_char_boundary(start) {
                                start -= 1;
                            }
                            let cur_tail = &current[start..];
                            let new_tail = &write.after[start..];
                            let suffix = cur_tail
                                .bytes()
                                .rev()
                                .zip(new_tail.bytes().rev())
                                .take_while(|(a, b)| a == b)
                                .count();
                            let mut cur_end = current.len() - suffix;
                            while cur_end < current.len() && !current.is_char_boundary(cur_end) {
                                cur_end += 1;
                            }
                            let new_end = write.after.len().saturating_sub(current.len() - cur_end);
                            (start..cur_end, write.after[start..new_end.max(start)].to_string())
                        })
                    {
                        let range_start = range.start;
                        let range_end = range.end;
                        let repl_len = replacement.len();
                        let edit_res = self.state.documents.get_mut(&doc_id).map(|doc| {
                            let removed = doc.slice_to_string(range_start..range_end);
                            doc.record_change(
                                range_start,
                                removed,
                                replacement,
                                range_start,
                                range_start,
                                None,
                            )
                        });
                        if let Some((_, note_edit, edit_event)) = edit_res {
                            for view in self.state.views.values_mut() {
                                if view.doc_id == doc_id {
                                    view.visual_cache_dirty = true;
                                    if view.cursor_offset >= range_end {
                                        view.cursor_offset =
                                            view.cursor_offset - (range_end - range_start) + repl_len;
                                    }
                                }
                            }
                            self.state.dispatch_edit_event(&edit_event, &note_edit);
                            self.properties_state.doc_cache.borrow_mut().take();
                            self.state.save_document(doc_id);
                            applied_count += 1;
                            touched_abs.push(abs);
                            continue;
                        }
                    }
                }
            }

            if let Some(parent) = abs.parent() {
                if std::fs::create_dir_all(parent).is_err() {
                    failed_paths.insert(write.path.clone());
                    continue;
                }
            }
            if crate::save_manager::safe_write(&abs, &write.after).is_ok() {
                if write.created {
                    structure_changed = true;
                }
                applied_count += 1;
                touched_abs.push(abs);
            } else {
                failed_paths.insert(write.path.clone());
            }
        }

        let mut next_journal = modal.journal.clone();
        apply_writes_to_journal(&mut next_journal, writes, &failed_paths);
        let mut persisted = load_plugin_data(Some(vault_root));
        persisted.settings = modal.settings.clone();
        persisted.journal = next_journal;
        persisted.has_saved_settings = modal.has_saved_settings;
        let _ = save_plugin_data(vault_root, &persisted);

        if !touched_abs.is_empty() {
            self.state.wiki_index.update_paths(touched_abs);
        }
        if structure_changed {
            self.state.reload_file_tree();
        }

        (applied_count, failed_paths)
    }

    /// Writes planned hierarchy changes to open buffers / disk / Trash, updates the plugin
    /// journal, refreshes SQLite `WikiIndex`, and reloads the file tree if files were added/trashed.
    pub fn apply_folder_hierarchy_plan(&mut self, cx: &mut Context<Self>) {
        if let Some(mut modal) = self.folder_hierarchy_modal.take() {
            modal.search_input.disable_blink(cx);
            let (applied_count, failed_paths) = self.execute_folder_hierarchy_writes(&modal);
            let lang = &self.config.ui.language;
            self.state.status_text = if failed_paths.is_empty() {
                t_args(
                    "folder_hierarchy.applied",
                    lang,
                    &[("count", &applied_count.to_string())],
                )
            } else {
                t_args(
                    "folder_hierarchy.applied_partial",
                    lang,
                    &[
                        ("applied", &applied_count.to_string()),
                        ("failed", &failed_paths.len().to_string()),
                    ],
                )
            };
            cx.notify();
            return;
        }

        if self.active_tab_is_folder_hierarchy() {
            if let Some(mut tab_state) = self.folder_hierarchy_tab.take() {
                tab_state.search_input.disable_blink(cx);
                let (applied_count, failed_paths) =
                    self.execute_folder_hierarchy_writes(&tab_state);

                let scope_path = if tab_state.scope_rel.is_empty() {
                    None
                } else {
                    Some(tab_state.vault_root.join(&tab_state.scope_rel))
                };
                let prev_expanded = tab_state.selection.expanded_paths();
                if let Some(mut refreshed) =
                    self.build_folder_hierarchy_state(scope_path, tab_state.mode, cx)
                {
                    refreshed.selection.restore_expanded_paths(&prev_expanded);
                    refreshed.selection.search_query = tab_state.selection.search_query;
                    if !refreshed.selection.search_query.is_empty() {
                        refreshed
                            .search_input
                            .set_text(&refreshed.selection.search_query);
                    }
                    refreshed.selection.graph_filter = tab_state.selection.graph_filter;
                    refreshed.right_panel_width = tab_state.right_panel_width;
                    let lang = &self.config.ui.language;
                    refreshed.recompute(Some(&self.state.wiki_index), lang);
                    self.folder_hierarchy_tab = Some(refreshed);
                }

                let lang = &self.config.ui.language;
                self.state.status_text = if failed_paths.is_empty() {
                    t_args(
                        "folder_hierarchy.applied",
                        lang,
                        &[("count", &applied_count.to_string())],
                    )
                } else {
                    t_args(
                        "folder_hierarchy.applied_partial",
                        lang,
                        &[
                            ("applied", &applied_count.to_string()),
                            ("failed", &failed_paths.len().to_string()),
                        ],
                    )
                };
                cx.notify();
            }
        }
    }

    pub fn handle_folder_hierarchy_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let is_modal = self.folder_hierarchy_modal.is_some();
        if !is_modal && !self.active_tab_is_folder_hierarchy() {
            return false;
        }

        let key = event.keystroke.key.as_str();
        let ctrl = event.keystroke.modifiers.control || event.keystroke.modifiers.platform;
        if key == "escape" {
            let cancelled_drag = self
                .active_folder_hierarchy_state_mut()
                .is_some_and(|m| m.drag_link.take().is_some());
            if cancelled_drag {
                window.set_custom_drag_cursor_style(None, cx);
                cx.notify();
                return true;
            }
            let cleared_search = self.with_folder_hierarchy_mut(|modal, wiki, lang| {
                if modal.search_focus_handle.is_focused(window)
                    && !modal.search_input.text().is_empty()
                {
                    modal.search_input.clear();
                    modal.selection.search_query.clear();
                    modal.recompute(wiki, lang);
                    true
                } else {
                    false
                }
            });
            if cleared_search == Some(true) {
                cx.notify();
                return true;
            }
            if is_modal {
                self.close_folder_hierarchy_modal(cx);
                return true;
            }
            return false;
        }

        if ctrl && key == "enter" {
            self.apply_folder_hierarchy_plan(cx);
            return true;
        }

        let search_focused = self
            .active_folder_hierarchy_state()
            .is_some_and(|m| m.search_focus_handle.is_focused(window));
        if search_focused {
            if let Some(modal) = self.active_folder_hierarchy_state_mut() {
                if modal.search_input.handle_key_down(event, cx) {
                    modal
                        .search_input
                        .pause_and_show(folder_hierarchy_search_blink, cx);
                    let next_query = modal.search_input.text().to_string();
                    if modal.selection.search_query != next_query {
                        modal.selection.search_query = next_query;
                        modal
                            .tree_scroll_handle
                            .set_offset(gpui::point(gpui::px(0.0), gpui::px(0.0)));
                        self.with_folder_hierarchy_mut(|m, wiki, lang| {
                            m.recompute(wiki, lang);
                        });
                    }
                    cx.notify();
                    return true;
                }
            }
            if !is_modal {
                // In tab mode, let global Ctrl/Cmd shortcuts (Ctrl+W, Ctrl+P, ...) bubble,
                // while non-shortcut keys handled/navigated in the focused input stay local.
                return !ctrl;
            }
        }

        // Modal consumes all key events so the underlying editor stays untouched;
        // tab mode lets unrelated shortcuts fall through to the workspace handler.
        is_modal
    }

    pub fn handle_folder_hierarchy_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(modal) = self.active_folder_hierarchy_state_mut() else {
            return false;
        };
        let mut changed = false;

        if modal.search_input.is_mouse_selecting {
            modal
                .search_input
                .handle_mouse_move(event, window, 12.5, crate::fonts::ui_font_family());
            modal
                .search_input
                .pause_and_show(folder_hierarchy_search_blink, cx);
            changed = true;
        }

        if modal.resizing_split {
            let body_w = modal.body_bounds.get().1;
            let inner_w = if body_w > 100.0 {
                body_w - 40.0
            } else {
                MODAL_W - 40.0
            };
            let max_right = (inner_w - MIN_LEFT_PANEL_W - SPLIT_RESIZER_W).max(MIN_RIGHT_PANEL_W);
            let px = f32::from(event.position.x);
            let next_w =
                (modal.split_drag_start_w + (modal.split_drag_start_x - px)).clamp(MIN_RIGHT_PANEL_W, max_right);
            if (next_w - modal.right_panel_width).abs() > 0.1 {
                modal.right_panel_width = next_w;
                changed = true;
            }
            modal.preview_tooltip = None;
        }

        if modal.drag_link.is_some() {
            modal.update_drag_target(f32::from(event.position.x), f32::from(event.position.y));
            changed = true;
        }

        if modal.tree_scroll_drag.active {
            let style = crate::views::scrollbar::ScrollbarStyle::default();
            if let Some(geom) =
                crate::views::scrollbar::ScrollbarGeometry::from_handle(&modal.tree_scroll_handle, &style)
            {
                if geom.apply_drag(
                    &modal.tree_scroll_handle,
                    &modal.tree_scroll_drag,
                    f32::from(event.position.y),
                ) {
                    changed = true;
                }
            }
        }

        if modal.preview_scroll_drag.active {
            let style = crate::views::scrollbar::ScrollbarStyle::default();
            if let Some(geom) = crate::views::scrollbar::ScrollbarGeometry::from_handle(
                &modal.preview_scroll_handle,
                &style,
            ) {
                if geom.apply_drag(
                    &modal.preview_scroll_handle,
                    &modal.preview_scroll_drag,
                    f32::from(event.position.y),
                ) {
                    changed = true;
                }
            }
        }

        if changed {
            cx.notify();
        }
        changed
    }

    pub fn start_folder_hierarchy_drag_autoscroll(&mut self, cx: &mut Context<Self>) {
        let Some(modal) = self.active_folder_hierarchy_state_mut() else {
            return;
        };
        let Some(ref mut drag) = modal.drag_link else {
            return;
        };
        if drag.autoscroll_spawned {
            return;
        }
        drag.autoscroll_spawned = true;
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(16))
                    .await;
                let keep_going = this.update(cx, |app, cx| {
                    let Some(modal) = app.active_folder_hierarchy_state_mut() else {
                        return false;
                    };
                    if modal.drag_link.is_none() {
                        return false;
                    }
                    if modal.step_drag_autoscroll() {
                        cx.notify();
                    }
                    true
                });
                if !matches!(keep_going, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
    }

    pub fn handle_folder_hierarchy_mouse_up(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(modal) = self.active_folder_hierarchy_state_mut() else {
            return false;
        };
        let mut changed = false;

        if modal.search_input.is_mouse_selecting {
            modal.search_input.handle_mouse_up();
            changed = true;
        }
        if modal.tree_scroll_drag.active {
            modal.tree_scroll_drag.end();
            changed = true;
        }
        if modal.preview_scroll_drag.active {
            modal.preview_scroll_drag.end();
            changed = true;
        }
        if modal.resizing_split {
            modal.resizing_split = false;
            window.set_custom_drag_cursor_style(None, cx);
            changed = true;
        }
        if let Some(drag) = modal.drag_link.take() {
            window.set_custom_drag_cursor_style(None, cx);
            if let Some((target_folder, _, _)) = drag.hovered_target_folder {
                self.with_folder_hierarchy_mut(|m, wiki, lang| {
                    m.selection.link_to(
                        &drag.source_folder,
                        &drag.source_path,
                        drag.is_folder,
                        &target_folder,
                        &m.journal,
                        &m.existing_files,
                    );
                    m.recompute(wiki, lang);
                });
            }
            changed = true;
        }

        if changed {
            cx.notify();
        }
        changed
    }
}

pub fn folder_hierarchy_search_blink(view: &mut AppView) -> &mut crate::blink_manager::BlinkManager {
    if let Some(ref mut modal) = view.folder_hierarchy_modal {
        &mut modal.search_input.blink
    } else if let Some(ref mut tab) = view.folder_hierarchy_tab {
        &mut tab.search_input.blink
    } else {
        &mut view.folder_hierarchy_fallback_blink
    }
}
