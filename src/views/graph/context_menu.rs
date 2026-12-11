//! Right-click context menu for graph nodes.

use std::path::{Path, PathBuf};
use std::time::Instant;

use gpui::{
    div, prelude::*, Context, CursorStyle, IntoElement, MouseButton, MouseDownEvent, Window,
};

use crate::document_buffer::DocumentId;
use crate::graph::{collect_link_removal_edits, NodeKind};
use crate::search::wiki::VaultTargets;
use crate::theme::Theme;
use crate::views::app_view::AppView;
use crate::views::editor_context_menu::{
    item, separator, submenu, ContextMenuItem, MenuOwner,
};
use crate::views::graph::{LinkNotice, LinkSnapshot, LinkUndo};
use crate::workspace::TabId;

/// What the graph context menu acts on.
#[derive(Clone, Debug)]
pub enum GraphMenuTarget {
    /// A note node: delete all of its incoming or outgoing links.
    Node {
        id: String,
        outgoing: usize,
        incoming: usize,
    },
    /// A single edge: delete one of its directed links. The endpoints are
    /// referred to as A (snapshot `a`) and B (snapshot `b`), matching the
    /// letters drawn on the selected edge.
    Edge {
        from: String,
        to: String,
        forward: bool,
        reverse: bool,
    },
}

/// State of the context menu opened by a right click on a graph node or edge.
///
/// The target is remembered by stable snapshot ids (vault-relative paths), so
/// the actions keep working if the snapshot is rebuilt while the menu is open.
#[derive(Clone, Debug)]
pub struct GraphContextMenuState {
    pub is_open: bool,
    pub tab_id: TabId,
    /// Node centre or edge midpoint in window coordinates.
    pub anchor_x: f32,
    pub anchor_y: f32,
    pub anchor_radius: f32,
    pub target: GraphMenuTarget,
    /// Menu tree of the current target, built once when the menu opens.
    pub items: Vec<ContextMenuItem>,
    /// Hovered path of item indices: which submenu is open at each depth.
    pub active_path: Vec<usize>,
}

impl Default for GraphContextMenuState {
    fn default() -> Self {
        Self {
            is_open: false,
            tab_id: TabId::default(),
            anchor_x: 0.0,
            anchor_y: 0.0,
            anchor_radius: 0.0,
            target: GraphMenuTarget::Node {
                id: String::new(),
                outgoing: 0,
                incoming: 0,
            },
            items: Vec::new(),
            active_path: Vec::new(),
        }
    }
}

/// Builds the cascading item tree of the graph menu for `target`.
///
/// Free function taking a translator so the shape of the tree can be asserted
/// in tests without a live `AppView`.
fn graph_menu_items(
    is_3d: bool,
    target: &GraphMenuTarget,
    t: &dyn Fn(&str) -> String,
) -> Vec<ContextMenuItem> {
    let mut items = Vec::new();
    match target {
        GraphMenuTarget::Node { outgoing, incoming, .. } => {
            if is_3d {
                items.push(item(
                    "graph-menu-focus-node",
                    t("graph.menu_focus_node"),
                    "eye",
                    false,
                ));
            }
            items.push(item(
                "graph-menu-new-link",
                t("graph.menu_new_link"),
                "link",
                false,
            ));
            items.push(separator("graph-menu-sep-panels"));
            // Grouped by panel: each submenu holds every action that panel
            // accepts, so "add" and "exclude" live next to each other.
            items.push(submenu(
                "graph-menu-filter",
                t("graph.menu_filter"),
                "filter",
                vec![
                    item("graph-menu-add-filter", t("graph.menu_add"), "plus", false),
                    item(
                        "graph-menu-exclude-filter",
                        t("graph.menu_exclude"),
                        "close",
                        false,
                    ),
                ],
            ));
            items.push(submenu(
                "graph-menu-handshake",
                t("graph.menu_handshake"),
                "handshake",
                vec![
                    item(
                        "graph-menu-add-handshake-a",
                        t("graph.menu_handshake_from"),
                        "plus",
                        false,
                    ),
                    item(
                        "graph-menu-add-handshake-b",
                        t("graph.menu_handshake_to"),
                        "plus",
                        false,
                    ),
                    item(
                        "graph-menu-exclude-handshake",
                        t("graph.menu_exclude"),
                        "close",
                        false,
                    ),
                ],
            ));
            items.push(separator("graph-menu-sep-delete"));
            items.push(item(
                "graph-menu-delete-outgoing",
                format!("{} ({})", t("graph.menu_delete_outgoing"), outgoing),
                "links-going-out",
                false,
            ));
            items.push(item(
                "graph-menu-delete-incoming",
                format!("{} ({})", t("graph.menu_delete_incoming"), incoming),
                "links-coming-in",
                false,
            ));
        }
        GraphMenuTarget::Edge {
            forward, reverse, ..
        } => {
            if *forward {
                items.push(item(
                    "graph-menu-delete-edge-forward",
                    format!("{}: A → B", t("graph.menu_delete_link")),
                    "links-going-out",
                    false,
                ));
            }
            if *reverse {
                items.push(item(
                    "graph-menu-delete-edge-reverse",
                    format!("{}: B → A", t("graph.menu_delete_link")),
                    "links-coming-in",
                    false,
                ));
            }
        }
    }
    items
}

impl AppView {
    /// Opens the node context menu under the node at `(anchor_x, anchor_y)`.
    pub fn open_graph_context_menu(
        &mut self,
        tab_id: TabId,
        node_id: String,
        anchor_x: f32,
        anchor_y: f32,
        anchor_radius: f32,
        cx: &mut Context<Self>,
    ) {
        let data = self.state.wiki_index.graph_data();
        let outgoing = data.links.iter().filter(|link| link.page == node_id).count();
        let incoming = data
            .links
            .iter()
            .filter(|link| link.target_path == node_id && link.page != node_id)
            .count();

        self.open_graph_menu(
            tab_id,
            GraphMenuTarget::Node {
                id: node_id,
                outgoing,
                incoming,
            },
            anchor_x,
            anchor_y,
            anchor_radius,
            cx,
        );
    }

    fn open_graph_menu(
        &mut self,
        tab_id: TabId,
        target: GraphMenuTarget,
        anchor_x: f32,
        anchor_y: f32,
        anchor_radius: f32,
        cx: &mut Context<Self>,
    ) {
        // Only one context menu at a time.
        self.file_context_menu.is_open = false;
        self.folder_context_menu.is_open = false;
        self.tab_context_menu.is_open = false;
        self.ribbon_context_menu.is_open = false;
        self.more_options_menu.is_open = false;
        self.close_tabs_popup(cx);
        self.close_editor_context_menu(cx);

        let is_3d = self
            .graph_views
            .borrow()
            .get(&tab_id)
            .is_some_and(|rc| rc.borrow().is_3d());

        let items = graph_menu_items(is_3d, &target, &|key| self.t(key));
        self.graph_context_menu = GraphContextMenuState {
            is_open: true,
            tab_id,
            anchor_x,
            anchor_y,
            anchor_radius,
            target,
            items,
            active_path: Vec::new(),
        };
        cx.notify();
    }

    /// Dispatches a clicked leaf of the graph context menu.
    pub(crate) fn handle_graph_menu_action(
        &mut self,
        item: &ContextMenuItem,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tab_id = self.graph_context_menu.tab_id;
        let target = self.graph_context_menu.target.clone();
        // Keep the click from reaching the graph: starting a link draft must
        // not be undone by the pane's own click handler.
        cx.stop_propagation();
        self.close_graph_context_menu(cx);
        match (item.id.as_str(), &target) {
            ("graph-menu-focus-node", GraphMenuTarget::Node { id, .. }) => {
                self.focus_graph_node_3d(tab_id, id, cx)
            }
            ("graph-menu-new-link", GraphMenuTarget::Node { id, .. }) => {
                self.start_graph_link_draft(tab_id, id, cx)
            }
            ("graph-menu-add-filter", GraphMenuTarget::Node { id, .. }) => {
                self.add_graph_node_to_filter(tab_id, id, false, cx)
            }
            ("graph-menu-exclude-filter", GraphMenuTarget::Node { id, .. }) => {
                self.add_graph_node_to_filter(tab_id, id, true, cx)
            }
            ("graph-menu-add-handshake-a", GraphMenuTarget::Node { id, .. }) => {
                self.add_graph_node_to_handshake(tab_id, id, true, cx)
            }
            ("graph-menu-add-handshake-b", GraphMenuTarget::Node { id, .. }) => {
                self.add_graph_node_to_handshake(tab_id, id, false, cx)
            }
            ("graph-menu-exclude-handshake", GraphMenuTarget::Node { id, .. }) => {
                self.add_graph_node_to_handshake_exclude(tab_id, id, cx)
            }
            ("graph-menu-delete-outgoing", GraphMenuTarget::Node { id, .. }) => {
                self.delete_graph_node_links(tab_id, id, false, cx)
            }
            ("graph-menu-delete-incoming", GraphMenuTarget::Node { id, .. }) => {
                self.delete_graph_node_links(tab_id, id, true, cx)
            }
            (
                "graph-menu-delete-edge-forward",
                GraphMenuTarget::Edge { from, to, .. },
            ) => self.delete_graph_edge_direction(tab_id, from, to, cx),
            (
                "graph-menu-delete-edge-reverse",
                GraphMenuTarget::Edge { from, to, .. },
            ) => self.delete_graph_edge_direction(tab_id, to, from, cx),
            _ => {}
        }
    }

    /// Opens the context menu for the note or the edge under window position
    /// `(x, y)` in the graph `tab_id`; does nothing over empty space.
    pub fn open_graph_context_menu_at(
        &mut self,
        tab_id: TabId,
        x: f32,
        y: f32,
        cx: &mut Context<Self>,
    ) {
        enum Found {
            Node {
                idx: u32,
                id: String,
                anchor_x: f32,
                anchor_y: f32,
                radius: f32,
            },
            Edge {
                idx: u32,
                from: String,
                to: String,
                forward: bool,
                reverse: bool,
                anchor_x: f32,
                anchor_y: f32,
            },
        }

        let found = {
            let rc = self.graph_views.borrow().get(&tab_id).cloned();
            rc.and_then(|rc| {
                let st = rc.borrow();
                let local = (x - st.origin.0, y - st.origin.1);
                if local.0 < 0.0
                    || local.1 < 0.0
                    || local.0 > st.viewport.0
                    || local.1 > st.viewport.1
                {
                    return None;
                }
                if let Some(idx) = st.hit_test(local) {
                    let node = st.snapshot.nodes.get(idx as usize)?;
                    if node.kind != NodeKind::Note {
                        return None;
                    }
                    let (screen, radius) = st.node_screen_pos_and_radius(idx as usize)?;
                    return Some(Found::Node {
                        idx,
                        id: node.id.clone(),
                        anchor_x: screen.0 + st.origin.0,
                        anchor_y: screen.1 + st.origin.1,
                        radius,
                    });
                }
                let edge_idx = st.hit_test_edge(local)?;
                let edge = st.snapshot.edges.get(edge_idx as usize)?;
                let a_node = st.snapshot.nodes.get(edge.a as usize)?;
                let b_node = st.snapshot.nodes.get(edge.b as usize)?;
                let mid = st.edge_midpoint_screen(edge.a, edge.b)?;
                Some(Found::Edge {
                    idx: edge_idx,
                    from: a_node.id.clone(),
                    to: b_node.id.clone(),
                    forward: edge.a_to_b,
                    reverse: edge.b_to_a,
                    anchor_x: mid.0 + st.origin.0,
                    anchor_y: mid.1 + st.origin.1,
                })
            })
        };

        match found {
            Some(Found::Node {
                idx,
                id,
                anchor_x,
                anchor_y,
                radius,
            }) => {
                // Highlight the point the menu belongs to; the menu backdrop
                // freezes regular hover updates while it is open.
                if let Some(rc) = self.graph_views.borrow().get(&tab_id).cloned() {
                    let mut st = rc.borrow_mut();
                    st.hover = Some(idx);
                    st.selected_edge = None;
                }
                self.open_graph_context_menu(tab_id, id, anchor_x, anchor_y, radius, cx);
            }
            Some(Found::Edge {
                idx,
                from,
                to,
                forward,
                reverse,
                anchor_x,
                anchor_y,
            }) => {
                if let Some(rc) = self.graph_views.borrow().get(&tab_id).cloned() {
                    let mut st = rc.borrow_mut();
                    st.selected_edge = Some(idx);
                    st.hover = None;
                }
                self.open_graph_menu(
                    tab_id,
                    GraphMenuTarget::Edge {
                        from,
                        to,
                        forward,
                        reverse,
                    },
                    anchor_x,
                    anchor_y,
                    0.0,
                    cx,
                );
            }
            None => {}
        }
    }

    /// Closes the node context menu.
    pub fn close_graph_context_menu(&mut self, cx: &mut Context<Self>) {
        if self.graph_context_menu.is_open {
            self.graph_context_menu.is_open = false;
            cx.notify();
        }
    }

    /// Renders the graph context menu (node or edge) overlay.
    pub fn render_graph_context_menu(
        &self,
        theme: &Theme,
        window: &Window,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let anchor_x = self.graph_context_menu.anchor_x;
        let anchor_y = self.graph_context_menu.anchor_y;
        let anchor_r = self.graph_context_menu.anchor_radius;
        let active_path = self.graph_context_menu.active_path.clone();

        // Left-align the panel with the target and open it downwards, so the
        // node stays visible and highlighted. The shared panel renderer clamps
        // itself to the window and cascades submenus sideways.
        let menu_x = anchor_x - anchor_r;
        let menu_y = anchor_y + anchor_r + 8.0;

        let panel = self.render_menu_panel(
            &self.graph_context_menu.items,
            menu_x,
            menu_y,
            Vec::new(),
            &active_path,
            MenuOwner::Graph,
            false,
            theme,
            window,
            cx,
        );

        div()
            .id("graph-context-menu-overlay")
            .absolute()
            .inset_0()
            .cursor(CursorStyle::Arrow)
            .on_mouse_move(|_, _, cx| {
                cx.stop_propagation();
            })
            .on_scroll_wheel(|_, _, cx| {
                cx.stop_propagation();
            })
            // Invisible full-screen backdrop to dismiss the menu on click.
            .child(
                div()
                    .id("graph-context-backdrop")
                    .absolute()
                    .inset_0()
                    .cursor(CursorStyle::Arrow)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            cx.stop_propagation();
                            this.close_graph_context_menu(cx);
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(|this, event: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            // A second right click re-targets the menu to the
                            // node or edge under the pointer.
                            let tab_id = this.graph_context_menu.tab_id;
                            this.close_graph_context_menu(cx);
                            this.open_graph_context_menu_at(
                                tab_id,
                                f32::from(event.position.x),
                                f32::from(event.position.y),
                                cx,
                            );
                        }),
                    )
                    .on_mouse_move(|_, _, cx| {
                        cx.stop_propagation();
                    })
                    .on_scroll_wheel(|_, _, cx| {
                        cx.stop_propagation();
                    }),
            )
            .child(panel)
    }

    /// Starts the same link draft as Shift + left-click on a note node.
    /// Smoothly rotates the 3D sphere to bring `node_id` to the front center.
    fn focus_graph_node_3d(&mut self, tab_id: TabId, node_id: &str, cx: &mut Context<Self>) {
        let rc = self.graph_views.borrow().get(&tab_id).cloned();
        let Some(rc) = rc else {
            return;
        };
        let mut st = rc.borrow_mut();
        let Some(idx) = st.snapshot.nodes.iter().position(|n| n.id == node_id) else {
            return;
        };
        if st.focus_node_3d(idx) {
            drop(st);
            cx.notify();
        }
    }

    fn start_graph_link_draft(&mut self, tab_id: TabId, node_id: &str, cx: &mut Context<Self>) {
        let rc = self.graph_views.borrow().get(&tab_id).cloned();
        let Some(rc) = rc else {
            return;
        };
        let mut st = rc.borrow_mut();
        let Some(idx) = st.snapshot.nodes.iter().position(|n| n.id == node_id) else {
            return;
        };
        if st.start_link_draft(idx as u32) {
            drop(st);
            cx.notify();
        }
    }

    /// Removes every link of the node: outgoing ones from its own note, or
    /// incoming ones from the notes that reference it.
    fn delete_graph_node_links(
        &mut self,
        tab_id: TabId,
        node_id: &str,
        incoming: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(root) = self.state.workspace_path.clone() else {
            return;
        };
        let targets = self.state.wiki_index.vault_targets();
        let mut refresh: Vec<PathBuf> = Vec::new();
        let mut snapshots: Vec<LinkSnapshot> = Vec::new();

        let removed = if incoming {
            let data = self.state.wiki_index.graph_data();
            let mut pages: Vec<String> = data
                .links
                .into_iter()
                .filter(|link| link.target_path == node_id && link.page != node_id)
                .map(|link| link.page)
                .collect();
            pages.sort();
            pages.dedup();
            let mut total = 0usize;
            for page in pages {
                total += self.remove_note_links(
                    &root.join(&page),
                    &page,
                    Some(node_id),
                    &targets,
                    &mut refresh,
                    &mut snapshots,
                );
            }
            total
        } else {
            self.remove_note_links(
                &root.join(node_id),
                node_id,
                None,
                &targets,
                &mut refresh,
                &mut snapshots,
            )
        };

        if !refresh.is_empty() {
            self.state.wiki_index.update_paths(refresh);
        }
        if removed > 0 && !snapshots.is_empty() {
            self.show_graph_link_notice(
                tab_id,
                self.t_fmt("graph.links_removed", &[&removed.to_string()]),
                LinkUndo::Restore(snapshots),
            );
        }
        self.state.status_text = self.t_fmt("graph.links_removed", &[&removed.to_string()]);
        cx.notify();
    }

    /// Removes the single directed link `from → to` from the source note.
    fn delete_graph_edge_direction(
        &mut self,
        tab_id: TabId,
        from: &str,
        to: &str,
        cx: &mut Context<Self>,
    ) {
        let Some(root) = self.state.workspace_path.clone() else {
            return;
        };
        let targets = self.state.wiki_index.vault_targets();
        let mut refresh: Vec<PathBuf> = Vec::new();
        let mut snapshots: Vec<LinkSnapshot> = Vec::new();
        let removed = self.remove_note_links(
            &root.join(from),
            from,
            Some(to),
            &targets,
            &mut refresh,
            &mut snapshots,
        );
        if !refresh.is_empty() {
            self.state.wiki_index.update_paths(refresh);
        }
        if let Some(rc) = self.graph_views.borrow().get(&tab_id).cloned() {
            rc.borrow_mut().selected_edge = None;
        }
        if removed > 0 && !snapshots.is_empty() {
            self.show_graph_link_notice(
                tab_id,
                format!("{}: {from} → {to}", self.t("graph.link_removed")),
                LinkUndo::Restore(snapshots),
            );
        }
        self.state.status_text = self.t_fmt("graph.links_removed", &[&removed.to_string()]);
        cx.notify();
    }

    /// Shows the undo badge for a link deletion.
    fn show_graph_link_notice(&self, tab_id: TabId, message: String, undo: LinkUndo) {
        if let Some(rc) = self.graph_views.borrow().get(&tab_id).cloned() {
            rc.borrow_mut().link_notice = Some(LinkNotice {
                message,
                undo,
                created_at: Instant::now(),
            });
        }
    }

    /// Applies link-removal edits to one note (open buffer or closed file) and
    /// returns the number of removed link occurrences. Also records a full-text
    /// snapshot of the note before it changes, for the undo badge.
    fn remove_note_links(
        &mut self,
        path: &Path,
        source_rel: &str,
        target_rel: Option<&str>,
        targets: &VaultTargets,
        refresh: &mut Vec<PathBuf>,
        snapshots: &mut Vec<LinkSnapshot>,
    ) -> usize {
        if let Some(doc_id) = self
            .state
            .find_document_by_path(path)
            .filter(|id| self.state.documents.contains_key(id))
        {
            return self.remove_document_links(
                doc_id, path, source_rel, target_rel, targets, refresh, snapshots,
            );
        }
        let Ok(text) = std::fs::read_to_string(path) else {
            return 0;
        };
        let edits = collect_link_removal_edits(&text, source_rel, target_rel, targets);
        if edits.is_empty() {
            return 0;
        }
        let updated = crate::search::wiki::apply_link_rewrite_edits(&text, &edits);
        if crate::save_manager::safe_write(path, &updated).is_ok() {
            snapshots.push(LinkSnapshot {
                doc_id: None,
                path: path.to_path_buf(),
                original_text: text,
            });
            refresh.push(path.to_path_buf());
            edits.len()
        } else {
            0
        }
    }

    fn remove_document_links(
        &mut self,
        doc_id: DocumentId,
        path: &Path,
        source_rel: &str,
        target_rel: Option<&str>,
        targets: &VaultTargets,
        refresh: &mut Vec<PathBuf>,
        snapshots: &mut Vec<LinkSnapshot>,
    ) -> usize {
        let text = match self.state.documents.get(&doc_id) {
            Some(doc) => doc.content(),
            None => return 0,
        };
        let edits = collect_link_removal_edits(&text, source_rel, target_rel, targets);
        if edits.is_empty() {
            return 0;
        }
        let count = edits.len();
        snapshots.push(LinkSnapshot {
            doc_id: Some(doc_id),
            path: path.to_path_buf(),
            original_text: text,
        });
        let mut events = Vec::with_capacity(count);
        if let Some(doc) = self.state.documents.get_mut(&doc_id) {
            for (start, end, replacement) in edits.into_iter().rev() {
                let removed = doc.slice_to_string(start..end);
                let (_, note_edit, edit_event) =
                    doc.record_change(start, removed, replacement, start, start, None);
                events.push((edit_event, note_edit));
            }
        }
        for (edit_event, note_edit) in events {
            self.state.dispatch_edit_event(&edit_event, &note_edit);
        }
        for view in self.state.views.values_mut() {
            if view.doc_id == doc_id {
                view.visual_cache_dirty = true;
            }
        }
        self.properties_state.doc_cache.borrow_mut().take();
        self.state.save_document(doc_id);
        refresh.push(path.to_path_buf());
        count
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Identity translator: the tree shape is what matters here, not the text.
    fn t(key: &str) -> String {
        key.to_string()
    }

    fn node_target(outgoing: usize, incoming: usize) -> GraphMenuTarget {
        GraphMenuTarget::Node {
            id: "note.md".to_string(),
            outgoing,
            incoming,
        }
    }

    /// Depth-first list of every item id in the tree.
    fn ids(items: &[ContextMenuItem]) -> Vec<String> {
        let mut out = Vec::new();
        for it in items {
            out.push(it.id.clone());
            if let Some(sub) = &it.submenu {
                out.extend(ids(sub));
            }
        }
        out
    }

    fn child<'a>(items: &'a [ContextMenuItem], id: &str) -> &'a ContextMenuItem {
        items
            .iter()
            .find(|it| it.id == id)
            .unwrap_or_else(|| panic!("missing menu item {id}"))
    }

    #[test]
    fn node_menu_groups_actions_by_panel() {
        let items = graph_menu_items(true, &node_target(3, 2), &t);
        let all = ids(&items);

        // "Фильтр" → "Добавить" / "Исключить".
        let filter = child(&items, "graph-menu-filter");
        let filter_sub = filter.submenu.as_ref().expect("filter must cascade");
        assert_eq!(
            ids(filter_sub),
            vec![
                "graph-menu-add-filter".to_string(),
                "graph-menu-exclude-filter".to_string(),
            ]
        );
        assert_eq!(filter_sub[0].title, "graph.menu_add");
        assert_eq!(filter_sub[1].title, "graph.menu_exclude");

        // "Рукопожатие" → "Добавить в поле A" / "Добавить в поле B" / "Исключить".
        let handshake = child(&items, "graph-menu-handshake");
        let handshake_sub = handshake.submenu.as_ref().expect("handshake must cascade");
        assert_eq!(
            ids(handshake_sub),
            vec![
                "graph-menu-add-handshake-a".to_string(),
                "graph-menu-add-handshake-b".to_string(),
                "graph-menu-exclude-handshake".to_string(),
            ]
        );
        assert_eq!(handshake_sub[2].title, "graph.menu_exclude");

        // Delete entries carry the link counts.
        assert!(all.contains(&"graph-menu-delete-outgoing".to_string()));
        assert_eq!(
            child(&items, "graph-menu-delete-outgoing").title,
            "graph.menu_delete_outgoing (3)"
        );
        assert_eq!(
            child(&items, "graph-menu-delete-incoming").title,
            "graph.menu_delete_incoming (2)"
        );
        // Focus is a 3D-only entry.
        assert!(all.contains(&"graph-menu-focus-node".to_string()));
    }

    #[test]
    fn node_menu_has_no_focus_in_2d() {
        let items = graph_menu_items(false, &node_target(0, 0), &t);
        assert!(!ids(&items).contains(&"graph-menu-focus-node".to_string()));
    }

    /// Every leaf that the dispatcher reacts to must exist in the node tree,
    /// otherwise a click would silently do nothing.
    #[test]
    fn every_handled_node_leaf_is_in_the_tree() {
        let all = ids(&graph_menu_items(false, &node_target(1, 1), &t));
        for id in [
            "graph-menu-new-link",
            "graph-menu-add-filter",
            "graph-menu-exclude-filter",
            "graph-menu-add-handshake-a",
            "graph-menu-add-handshake-b",
            "graph-menu-exclude-handshake",
            "graph-menu-delete-outgoing",
            "graph-menu-delete-incoming",
        ] {
            assert!(all.contains(&id.to_string()), "menu is missing {id}");
        }
    }

    #[test]
    fn edge_menu_lists_only_existing_directions() {
        let forward_only = graph_menu_items(
            false,
            &GraphMenuTarget::Edge {
                from: "a.md".to_string(),
                to: "b.md".to_string(),
                forward: true,
                reverse: false,
            },
            &t,
        );
        assert_eq!(ids(&forward_only), vec!["graph-menu-delete-edge-forward"]);
        assert_eq!(forward_only[0].title, "graph.menu_delete_link: A → B");

        let both = graph_menu_items(
            false,
            &GraphMenuTarget::Edge {
                from: "a.md".to_string(),
                to: "b.md".to_string(),
                forward: true,
                reverse: true,
            },
            &t,
        );
        assert_eq!(
            ids(&both),
            vec![
                "graph-menu-delete-edge-forward".to_string(),
                "graph-menu-delete-edge-reverse".to_string(),
            ]
        );
        assert_eq!(both[1].title, "graph.menu_delete_link: B → A");
    }
}
