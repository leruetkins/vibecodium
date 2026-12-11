//! Pure search for indirect routes ("handshakes") between two sets of notes.

use std::collections::HashSet;

use super::model::GraphSnapshot;

/// Upper bound on visited route fragments while enumerating, so a dense graph
/// cannot stall the UI on every keystroke.
const MAX_ROUTE_STEPS: u32 = 100_000;

/// One indirect connection between a note matching field A and a note matching
/// field B: consecutive node indices joined by two or more links.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct HandshakeRoute {
    /// Node indices from the A note to the B note.
    pub(crate) nodes: Vec<u32>,
}

impl HandshakeRoute {
    /// Links in the route. The shortest indirect route has 2; a direct link
    /// (1) is never listed.
    pub(crate) fn handshakes(&self) -> usize {
        self.nodes.len() - 1
    }
}

/// Scratch state of one route enumeration.
struct RouteSearch<'a> {
    snapshot: &'a GraphSnapshot,
    sources: HashSet<u32>,
    targets: HashSet<u32>,
    /// Nodes barred from every route (neither endpoint nor intermediate).
    excluded: Vec<bool>,
    /// Links left to reach the nearest target, or `u32::MAX` when out of reach.
    dist: Vec<u32>,
    /// Length of the routes listed by the current pass.
    len: usize,
    max_routes: usize,
    path: Vec<u32>,
    on_path: Vec<bool>,
    routes: Vec<HandshakeRoute>,
    steps: u32,
}

impl RouteSearch<'_> {
    fn exhausted(&self) -> bool {
        self.steps == 0 || self.routes.len() >= self.max_routes
    }

    /// Depth-first extension of `path` by one link, pruned by the distance left.
    fn extend(&mut self) {
        if self.exhausted() {
            return;
        }
        self.steps -= 1;
        let v = *self.path.last().expect("path always holds its source");
        let left = self.len - (self.path.len() - 1);
        if self.targets.contains(&v) {
            // Shorter routes were listed by earlier passes; a target never
            // sits in the middle of a route.
            if left == 0 {
                self.routes.push(HandshakeRoute {
                    nodes: self.path.clone(),
                });
            }
            return;
        }
        for &n in &self.snapshot.adjacency[v as usize] {
            if self.on_path[n as usize]
                || self.excluded[n as usize]
                || self.sources.contains(&n)
                || self.dist[n as usize] as usize > left - 1
            {
                continue;
            }
            self.path.push(n);
            self.on_path[n as usize] = true;
            self.extend();
            self.on_path[n as usize] = false;
            self.path.pop();
            if self.exhausted() {
                return;
            }
        }
    }
}

impl GraphSnapshot {
    /// Lists simple routes from any node in `from` to any node in `to` that do
    /// not use the direct link, shortest first. Links are followed in both
    /// directions, and routes pass through other nodes only: no other `from`
    /// or `to` node appears in the middle of a route. Nodes in `excluded` are
    /// barred from every route: neither endpoint nor intermediate. At most
    /// `max_routes` routes of at most `max_handshakes` links are returned.
    pub(crate) fn handshake_routes(
        &self,
        from: &[u32],
        to: &[u32],
        excluded: &HashSet<u32>,
        max_handshakes: usize,
        max_routes: usize,
    ) -> Vec<HandshakeRoute> {
        if max_routes == 0 || max_handshakes < 2 {
            return Vec::new();
        }
        let mut excluded_mask = vec![false; self.nodes.len()];
        for &idx in excluded {
            if let Some(slot) = excluded_mask.get_mut(idx as usize) {
                *slot = true;
            }
        }
        let in_graph = |idx: u32| (idx as usize) < self.nodes.len();
        let is_excluded = |idx: u32| excluded_mask.get(idx as usize).copied().unwrap_or(false);
        let targets: HashSet<u32> = to
            .iter()
            .copied()
            .filter(|&idx| in_graph(idx) && !is_excluded(idx) && !from.contains(&idx))
            .collect();
        let sources: HashSet<u32> = from
            .iter()
            .copied()
            .filter(|&idx| in_graph(idx) && !is_excluded(idx) && !targets.contains(&idx))
            .collect();

        let mut search = RouteSearch {
            snapshot: self,
            sources,
            targets,
            excluded: excluded_mask,
            dist: vec![u32::MAX; self.nodes.len()],
            len: 0,
            max_routes,
            path: Vec::with_capacity(max_handshakes + 1),
            on_path: vec![false; self.nodes.len()],
            routes: Vec::new(),
            steps: MAX_ROUTE_STEPS,
        };

        // Breadth-first distances from the targets prune the depth-first passes.
        let mut queue: Vec<u32> = search.targets.iter().copied().collect();
        queue.sort_unstable();
        for &target in &queue {
            search.dist[target as usize] = 0;
        }
        let mut head = 0;
        while head < queue.len() {
            let v = queue[head];
            head += 1;
            let d = search.dist[v as usize];
            if d as usize >= max_handshakes {
                continue;
            }
            for &n in &self.adjacency[v as usize] {
                if search.excluded[n as usize] {
                    continue;
                }
                if search.dist[n as usize] == u32::MAX {
                    search.dist[n as usize] = d + 1;
                    queue.push(n);
                }
            }
        }

        let mut starts: Vec<u32> = search
            .sources
            .iter()
            .copied()
            .filter(|&idx| search.dist[idx as usize] != u32::MAX)
            .collect();
        starts.sort_unstable();

        // Shortest routes first: every pass lists routes of exactly `len` links.
        for len in 2..=max_handshakes {
            search.len = len;
            for &source in &starts {
                search.path.push(source);
                search.on_path[source as usize] = true;
                search.extend();
                search.on_path[source as usize] = false;
                search.path.pop();
                if search.exhausted() {
                    break;
                }
            }
            if search.exhausted() {
                break;
            }
        }
        search.routes.truncate(max_routes);
        search.routes
    }
}
