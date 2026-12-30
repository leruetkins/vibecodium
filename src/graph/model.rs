//! Pure graph snapshot assembled from `WikiIndex` data.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use crate::graph::filter::{
    compile_exclude_queries, compile_filter_queries, FilterExpr, GraphFilterConfig,
};
use crate::search::wiki::GraphData;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NodeKind {
    Note,
    Unresolved,
    Tag,
    Attachment,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct GraphNode {
    /// Vault-relative path (`"notes/a.md"`) for notes, or `"unresolved:<key>"`.
    pub(crate) id: String,
    pub(crate) path: Option<PathBuf>,
    pub(crate) title: String,
    pub(crate) kind: NodeKind,
    pub(crate) degree: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct GraphEdge {
    pub(crate) a: u32,
    pub(crate) b: u32,
    /// `a` links to `b` (an arrow is drawn at `b`).
    pub(crate) a_to_b: bool,
    /// `b` links to `a` (an arrow is drawn at `a`).
    pub(crate) b_to_a: bool,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct GraphSnapshot {
    pub(crate) nodes: Vec<GraphNode>,
    pub(crate) edges: Vec<GraphEdge>,
    pub(crate) adjacency: Vec<Vec<u32>>,
}

fn is_note_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.ends_with(".md") || lower.ends_with(".markdown") || lower.ends_with(".txt")
}

fn note_title_from_rel(rel: &str) -> String {
    let p = Path::new(rel);
    p.file_stem()
        .or_else(|| p.file_name())
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| rel.to_string())
}

fn attachment_title_from_rel(rel: &str) -> String {
    Path::new(rel)
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| note_title_from_rel(rel))
}

fn note_matches_filter(
    id: &str,
    expr: Option<&FilterExpr>,
    exclude: Option<&FilterExpr>,
    note_tags: &HashMap<String, Vec<String>>,
) -> bool {
    let title = note_title_from_rel(id);
    let tags = note_tags.get(id).map(Vec::as_slice).unwrap_or(&[]);
    if exclude.is_some_and(|ex| ex.matches(id, &title, tags)) {
        return false;
    }
    expr.is_none_or(|e| e.matches(id, &title, tags))
}

fn note_is_excluded(
    id: &str,
    exclude: Option<&FilterExpr>,
    note_tags: &HashMap<String, Vec<String>>,
) -> bool {
    let Some(ex) = exclude else {
        return false;
    };
    let title = note_title_from_rel(id);
    let tags = note_tags.get(id).map(Vec::as_slice).unwrap_or(&[]);
    ex.matches(id, &title, tags)
}

fn unresolved_title(target_raw: &str, target_key: &str) -> String {
    let base = target_raw
        .split('|')
        .next()
        .unwrap_or(target_raw)
        .split('#')
        .next()
        .unwrap_or(target_raw)
        .trim();
    if !base.is_empty() {
        return note_title_from_rel(base);
    }
    if !target_key.is_empty() {
        return note_title_from_rel(target_key);
    }
    "Untitled".to_string()
}

impl GraphSnapshot {
    /// Builds a deterministic snapshot from indexed documents and links using
    /// default filter settings.
    #[cfg(test)]
    pub(crate) fn build(root: &Path, data: GraphData) -> Self {
        Self::build_filtered(root, data, &GraphFilterConfig::default(), &HashMap::new())
    }

    /// Builds a deterministic snapshot filtered by Obsidian-style query and
    /// visibility toggles (`Tags`, `Attachments`, `Existing files only`,
    /// `Orphans`).
    pub(crate) fn build_filtered(
        root: &Path,
        data: GraphData,
        config: &GraphFilterConfig,
        note_tags: &HashMap<String, Vec<String>>,
    ) -> Self {
        // With the master switch off the whole panel is inert: not just the
        // queries but also the visibility toggles must stop changing the graph.
        let inactive;
        let config = if config.enabled {
            config
        } else {
            inactive = GraphFilterConfig::default();
            &inactive
        };
        let expr = if config.filters_enabled {
            compile_filter_queries(
                &config.queries,
                &config.query_exact,
                &config.query_enabled,
            )
        } else {
            None
        };
        let exclude = if config.exclude_filters_enabled {
            compile_exclude_queries(
                &config.exclude_queries,
                &config.exclude_exact,
                &config.exclude_enabled,
            )
        } else {
            None
        };
        let mut node_map: BTreeMap<String, GraphNode> = BTreeMap::new();
        let mut matched_notes: HashSet<String> = HashSet::new();

        let insert_note = |id: &str,
                           map: &mut BTreeMap<String, GraphNode>,
                           set: &mut HashSet<String>| {
            if id.is_empty() || set.contains(id) {
                return;
            }
            let owned = id.to_string();
            set.insert(owned.clone());
            map.entry(owned.clone()).or_insert_with(|| GraphNode {
                title: note_title_from_rel(id),
                path: Some(root.join(id)),
                id: owned,
                kind: NodeKind::Note,
                degree: 0,
            });
        };

        let register_if_matched = |id: &str,
                                   map: &mut BTreeMap<String, GraphNode>,
                                   matched: &mut HashSet<String>| {
            if id.is_empty() || matched.contains(id) {
                return;
            }
            if note_matches_filter(id, expr.as_ref(), exclude.as_ref(), note_tags) {
                insert_note(id, map, matched);
            }
        };

        for doc_rel in &data.documents {
            register_if_matched(doc_rel, &mut node_map, &mut matched_notes);
        }

        for link in &data.links {
            register_if_matched(&link.page, &mut node_map, &mut matched_notes);
            if !link.target_path.is_empty() && is_note_path(&link.target_path) {
                register_if_matched(&link.target_path, &mut node_map, &mut matched_notes);
            }
        }

        let mut kept_notes = matched_notes.clone();
        if let Some(expr_ref) = expr.as_ref().filter(|_| config.include_neighbors) {
            for link in &data.links {
                if link.page.is_empty() {
                    continue;
                }
                if link.target_path.is_empty() {
                    if !config.existing_files_only {
                        let key = link.target_key.trim();
                        if !key.is_empty() {
                            let title = unresolved_title(&link.target_raw, key);
                            if expr_ref.matches("", &title, &[])
                                && !exclude.as_ref().is_some_and(|ex| ex.matches("", &title, &[]))
                                && !note_is_excluded(&link.page, exclude.as_ref(), note_tags)
                            {
                                insert_note(&link.page, &mut node_map, &mut kept_notes);
                            }
                        }
                    }
                } else if is_note_path(&link.target_path) {
                    if matched_notes.contains(&link.page)
                        && !note_is_excluded(&link.target_path, exclude.as_ref(), note_tags)
                    {
                        insert_note(&link.target_path, &mut node_map, &mut kept_notes);
                    }
                    if matched_notes.contains(&link.target_path)
                        && !note_is_excluded(&link.page, exclude.as_ref(), note_tags)
                    {
                        insert_note(&link.page, &mut node_map, &mut kept_notes);
                    }
                } else if config.show_attachments {
                    let title = attachment_title_from_rel(&link.target_path);
                    if expr_ref.matches(&link.target_path, &title, &[])
                        && !exclude
                            .as_ref()
                            .is_some_and(|ex| ex.matches(&link.target_path, &title, &[]))
                        && !note_is_excluded(&link.page, exclude.as_ref(), note_tags)
                    {
                        insert_note(&link.page, &mut node_map, &mut kept_notes);
                    }
                }
            }
        }

        let mut raw_links: BTreeSet<(String, String)> = BTreeSet::new();

        for link in data.links {
            if !kept_notes.contains(&link.page) {
                continue;
            }
            let from_matched = matched_notes.contains(&link.page);
            let target_id = if link.target_path.is_empty() {
                if config.existing_files_only {
                    continue;
                }
                let key = link.target_key.trim();
                if key.is_empty() {
                    continue;
                }
                let title = unresolved_title(&link.target_raw, key);
                if exclude.as_ref().is_some_and(|ex| ex.matches("", &title, &[])) {
                    continue;
                }
                if expr.as_ref().is_some_and(|e| {
                    !e.matches("", &title, &[]) && !(config.include_neighbors && from_matched)
                }) {
                    continue;
                }
                let id = format!("unresolved:{key}");
                node_map.entry(id.clone()).or_insert_with(|| GraphNode {
                    title,
                    path: None,
                    id: id.clone(),
                    kind: NodeKind::Unresolved,
                    degree: 0,
                });
                id
            } else if is_note_path(&link.target_path) {
                if !kept_notes.contains(&link.page) || !kept_notes.contains(&link.target_path) {
                    continue;
                }
                link.target_path
            } else {
                if !config.show_attachments {
                    continue;
                }
                let id = link.target_path;
                let title = attachment_title_from_rel(&id);
                if exclude
                    .as_ref()
                    .is_some_and(|ex| ex.matches(&id, &title, &[]))
                {
                    continue;
                }
                if expr.as_ref().is_some_and(|e| {
                    !e.matches(&id, &title, &[]) && !(config.include_neighbors && from_matched)
                }) {
                    continue;
                }
                node_map.entry(id.clone()).or_insert_with(|| GraphNode {
                    title,
                    path: Some(root.join(&id)),
                    id: id.clone(),
                    kind: NodeKind::Attachment,
                    degree: 0,
                });
                id
            };

            if link.page == target_id {
                continue;
            }
            raw_links.insert((link.page, target_id));
        }

        if config.show_tags {
            let mut sorted_notes: Vec<&String> = kept_notes.iter().collect();
            sorted_notes.sort();
            for note_id in sorted_notes {
                let Some(tags) = note_tags.get(note_id) else {
                    continue;
                };
                for raw_tag in tags {
                    let clean = raw_tag.trim().trim_start_matches('#');
                    if clean.is_empty() {
                        continue;
                    }
                    let tag_title = format!("#{clean}");
                    if exclude
                        .as_ref()
                        .is_some_and(|ex| ex.matches("", &tag_title, &[clean.to_string()]))
                    {
                        continue;
                    }
                    let tag_id = format!("tag:{}", clean.to_lowercase());
                    node_map.entry(tag_id.clone()).or_insert_with(|| GraphNode {
                        title: tag_title,
                        path: None,
                        id: tag_id.clone(),
                        kind: NodeKind::Tag,
                        degree: 0,
                    });
                    raw_links.insert((note_id.clone(), tag_id));
                }
            }
        }

        let mut nodes: Vec<GraphNode> = node_map.into_values().collect();
        let mut index = HashMap::with_capacity(nodes.len());
        for (idx, node) in nodes.iter().enumerate() {
            index.insert(node.id.clone(), idx as u32);
        }

        // Merge both link directions into one undirected edge per pair while
        // remembering which ends carry an arrow.
        let mut edge_dirs: BTreeMap<(String, String), (bool, bool)> = BTreeMap::new();
        for (from, to) in raw_links {
            let forward = from < to;
            let pair = if forward {
                (from, to)
            } else {
                (to, from)
            };
            let dirs = edge_dirs.entry(pair).or_insert((false, false));
            if forward {
                dirs.0 = true;
            } else {
                dirs.1 = true;
            }
        }

        let mut edges = Vec::with_capacity(edge_dirs.len());
        let mut adjacency = vec![Vec::new(); nodes.len()];
        for ((a_id, b_id), (a_to_b, b_to_a)) in edge_dirs {
            if let (Some(&a), Some(&b)) = (index.get(&a_id), index.get(&b_id)) {
                edges.push(GraphEdge { a, b, a_to_b, b_to_a });
                nodes[a as usize].degree += 1;
                nodes[b as usize].degree += 1;
                adjacency[a as usize].push(b);
                adjacency[b as usize].push(a);
            }
        }

        if !config.show_orphans {
            let mut remap = vec![u32::MAX; nodes.len()];
            let mut filtered_nodes = Vec::with_capacity(nodes.len());
            for (old_idx, node) in nodes.into_iter().enumerate() {
                if node.degree > 0 {
                    remap[old_idx] = filtered_nodes.len() as u32;
                    filtered_nodes.push(node);
                }
            }
            let mut filtered_edges = Vec::with_capacity(edges.len());
            let mut filtered_adj = vec![Vec::new(); filtered_nodes.len()];
            for edge in edges {
                let a = remap[edge.a as usize];
                let b = remap[edge.b as usize];
                if a != u32::MAX && b != u32::MAX {
                    filtered_edges.push(GraphEdge {
                        a,
                        b,
                        a_to_b: edge.a_to_b,
                        b_to_a: edge.b_to_a,
                    });
                    filtered_adj[a as usize].push(b);
                    filtered_adj[b as usize].push(a);
                }
            }
            return Self {
                nodes: filtered_nodes,
                edges: filtered_edges,
                adjacency: filtered_adj,
            };
        }

        Self {
            nodes,
            edges,
            adjacency,
        }
    }

    /// Inserts an edge from `source` to `target` immediately (used for
    /// optimistic UI feedback right after linking two nodes before the
    /// background SQLite index catches up). Also records the arrow direction
    /// when the pair is already connected the other way around.
    pub(crate) fn add_edge_if_missing(&mut self, source: u32, target: u32) -> bool {
        if source == target
            || (source as usize) >= self.nodes.len()
            || (target as usize) >= self.nodes.len()
        {
            return false;
        }
        let (lo, hi) = if source < target {
            (source, target)
        } else {
            (target, source)
        };
        let forward = source == lo;
        if let Some(edge) = self
            .edges
            .iter_mut()
            .find(|edge| edge.a == lo && edge.b == hi)
        {
            // The pair is already connected; only fill in the missing arrow.
            let flag = if forward {
                &mut edge.a_to_b
            } else {
                &mut edge.b_to_a
            };
            *flag = true;
            return false;
        }
        let (a_to_b, b_to_a) = if forward {
            (true, false)
        } else {
            (false, true)
        };
        self.edges.push(GraphEdge {
            a: lo,
            b: hi,
            a_to_b,
            b_to_a,
        });
        self.nodes[lo as usize].degree += 1;
        self.nodes[hi as usize].degree += 1;
        self.adjacency[lo as usize].push(hi);
        self.adjacency[hi as usize].push(lo);
        true
    }
}
