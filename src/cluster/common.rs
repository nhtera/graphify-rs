//! Shared community-detection core used by both Leiden and Louvain.
//!
//! The algorithm is the standard multilevel scheme:
//! 1. local moving — each node joins the neighbouring community with the
//!    best modularity gain, repeated until no node moves;
//! 2. (Leiden only) refinement — every community is split into its
//!    connected components so no community is internally disconnected;
//! 3. aggregation — communities collapse into super-nodes and the next level
//!    runs on that much smaller graph.
//!
//! All per-node work uses dense `Vec` scratch buffers indexed by community
//! (no per-node hash-map allocation), so a level costs O(V + E).

use crate::graph::KnowledgeGraph;
use petgraph::Direction;
use petgraph::visit::{EdgeRef, NodeIndexable};
use std::collections::HashMap;

/// Result of clustering: maps node ID → community ID.
pub type CommunityMap = HashMap<String, u32>;

/// Adjacency list: `adj[i]` = vec of (neighbor_index, weight), sorted by
/// neighbor index. Undirected: union of incoming + outgoing edges.
pub type Adjacency = Vec<Vec<(usize, f64)>>;

/// Upper bound on aggregation levels.
const MAX_LEVELS: usize = 32;
/// Upper bound on local-moving sweeps per level.
const MAX_SWEEPS: usize = 64;
/// Minimum modularity gain (in units of edge weight) for a move to count.
const GAIN_EPSILON: f64 = 1e-10;
/// Floor on an edge's clustering weight, so zero-confidence edges still count.
const MIN_EDGE_WEIGHT: f64 = 0.1;

/// Clustering weight of an edge: its confidence score, floored.
pub(super) fn edge_weight(e: &crate::graph::Edge) -> f64 {
    e.confidence_score.max(MIN_EDGE_WEIGHT)
}

/// `pos[node_index] = position of the node in node_ids` (`usize::MAX` for
/// nodes not in the set), indexed by petgraph node index.
pub(super) fn node_positions(graph: &KnowledgeGraph, node_ids: &[String]) -> Vec<usize> {
    let mut pos = vec![usize::MAX; graph.inner().node_bound()];
    for (i, id) in node_ids.iter().enumerate() {
        if let Some(idx) = graph.get_node_index(id) {
            pos[idx.index()] = i;
        }
    }
    pos
}

/// Get node IDs sorted alphabetically for determinism.
pub fn sorted_node_ids(graph: &KnowledgeGraph) -> Vec<String> {
    let mut ids: Vec<String> = graph.node_ids().iter().map(|s| s.to_string()).collect();
    ids.sort_unstable();
    ids
}

/// Build undirected adjacency for a set of node IDs (full graph or subgraph).
/// Edges leaving the set and self-loops are ignored. Parallel edges between
/// the same pair (e.g. `calls` + `imports`) are summed.
fn build_adjacency(graph: &KnowledgeGraph, node_ids: &[String]) -> Adjacency {
    let inner = graph.inner();
    let pos = node_positions(graph, node_ids);
    let indices: Vec<(usize, petgraph::stable_graph::NodeIndex)> = node_ids
        .iter()
        .enumerate()
        .filter_map(|(i, id)| Some((i, graph.get_node_index(id)?)))
        .collect();

    let mut adj: Adjacency = vec![Vec::new(); node_ids.len()];
    for (si, idx) in indices {
        for e in inner.edges_directed(idx, Direction::Outgoing) {
            let ti = pos[e.target().index()];
            if ti == usize::MAX || ti == si {
                continue;
            }
            let w = edge_weight(e.weight());
            adj[si].push((ti, w));
            adj[ti].push((si, w));
        }
    }

    for list in &mut adj {
        list.sort_unstable_by_key(|&(j, _)| j);
        list.dedup_by(|b, a| {
            if a.0 == b.0 {
                a.1 += b.1;
                true
            } else {
                false
            }
        });
    }
    adj
}

/// Total edge weight in the graph (each undirected edge counted once).
fn total_graph_weight(adj: &Adjacency) -> f64 {
    let total: f64 = adj.iter().flat_map(|neighbors| neighbors.iter().map(|(_, w)| w)).sum();
    total / 2.0
}

/// Weighted undirected graph for one level of the hierarchy.
struct LevelGraph {
    adj: Adjacency,
    /// Weight of edges internal to a super-node (counted from both ends).
    self_weight: Vec<f64>,
    /// Weighted degree, including `self_weight`.
    degree: Vec<f64>,
}

impl LevelGraph {
    fn new(adj: Adjacency, self_weight: Vec<f64>) -> Self {
        let degree = adj
            .iter()
            .zip(&self_weight)
            .map(|(list, sw)| list.iter().map(|(_, w)| w).sum::<f64>() + sw)
            .collect();
        Self { adj, self_weight, degree }
    }

    fn len(&self) -> usize {
        self.adj.len()
    }
}

/// Run multilevel community detection on an adjacency list.
/// `refine` enables the Leiden connectivity refinement.
/// Returns a community index per node (not renumbered by size).
fn multilevel(adj: Adjacency, refine: bool) -> Vec<usize> {
    let n0 = adj.len();
    let mut g = LevelGraph::new(adj, vec![0.0; n0]);
    let m2: f64 = g.degree.iter().sum();
    let mut assignment: Vec<usize> = (0..n0).collect();
    if m2 == 0.0 {
        return assignment;
    }

    for _level in 0..MAX_LEVELS {
        let n = g.len();
        let mut comm: Vec<usize> = (0..n).collect();
        let moved = local_moving(&g, &mut comm, m2);
        if refine {
            comm = split_disconnected(&g, &comm);
        }
        let k = renumber_in_place(&mut comm);

        for a in assignment.iter_mut() {
            *a = comm[*a];
        }

        if !moved || k == n {
            break;
        }
        g = aggregate(&g, &comm, k);
    }

    assignment
}

/// Local moving phase. Returns true if any node changed community.
fn local_moving(g: &LevelGraph, comm: &mut [usize], m2: f64) -> bool {
    let n = g.len();
    let mut tot = vec![0.0f64; n];
    for i in 0..n {
        tot[comm[i]] += g.degree[i];
    }

    let mut weight_to = vec![0.0f64; n];
    let mut seen = vec![false; n];
    let mut touched: Vec<usize> = Vec::new();
    let mut any_moved = false;

    for _sweep in 0..MAX_SWEEPS {
        let mut moved = 0usize;
        for i in 0..n {
            let ci = comm[i];
            let ki = g.degree[i];

            for &(j, w) in &g.adj[i] {
                let cj = comm[j];
                if !seen[cj] {
                    seen[cj] = true;
                    touched.push(cj);
                }
                weight_to[cj] += w;
            }

            // Remove i from its community, then pick the best one to (re)join.
            tot[ci] -= ki;
            let mut best = ci;
            let mut best_gain = weight_to[ci] - ki * tot[ci] / m2;
            for &c in &touched {
                if c == ci {
                    continue;
                }
                let gain = weight_to[c] - ki * tot[c] / m2;
                if gain > best_gain + GAIN_EPSILON {
                    best_gain = gain;
                    best = c;
                }
            }
            tot[best] += ki;
            if best != ci {
                comm[i] = best;
                moved += 1;
            }

            for &c in &touched {
                weight_to[c] = 0.0;
                seen[c] = false;
            }
            touched.clear();
        }

        if moved == 0 {
            break;
        }
        any_moved = true;
    }

    any_moved
}

/// Leiden refinement: split every community into its connected components,
/// so each community is internally connected. Returns new community labels.
fn split_disconnected(g: &LevelGraph, comm: &[usize]) -> Vec<usize> {
    let n = g.len();
    let mut out = vec![usize::MAX; n];
    let mut next = 0usize;
    let mut stack: Vec<usize> = Vec::new();

    for start in 0..n {
        if out[start] != usize::MAX {
            continue;
        }
        let c = comm[start];
        out[start] = next;
        stack.push(start);
        while let Some(u) = stack.pop() {
            for &(v, _) in &g.adj[u] {
                if out[v] == usize::MAX && comm[v] == c {
                    out[v] = next;
                    stack.push(v);
                }
            }
        }
        next += 1;
    }
    out
}

/// Renumber community labels to 0..k in order of first appearance.
/// Returns k (the number of communities).
fn renumber_in_place(comm: &mut [usize]) -> usize {
    let mut remap = vec![usize::MAX; comm.len()];
    let mut next = 0usize;
    for c in comm.iter_mut() {
        if remap[*c] == usize::MAX {
            remap[*c] = next;
            next += 1;
        }
        *c = remap[*c];
    }
    next
}

/// Collapse communities (labels 0..k) into super-nodes.
fn aggregate(g: &LevelGraph, comm: &[usize], k: usize) -> LevelGraph {
    let mut members: Vec<Vec<usize>> = vec![Vec::new(); k];
    for (i, &c) in comm.iter().enumerate() {
        members[c].push(i);
    }

    let mut adj: Adjacency = Vec::with_capacity(k);
    let mut self_weight = vec![0.0f64; k];
    let mut weight_to = vec![0.0f64; k];
    let mut seen = vec![false; k];
    let mut touched: Vec<usize> = Vec::new();

    for (c, nodes) in members.iter().enumerate() {
        for &i in nodes {
            self_weight[c] += g.self_weight[i];
            for &(j, w) in &g.adj[i] {
                let cj = comm[j];
                if cj == c {
                    self_weight[c] += w;
                    continue;
                }
                if !seen[cj] {
                    seen[cj] = true;
                    touched.push(cj);
                }
                weight_to[cj] += w;
            }
        }
        touched.sort_unstable();
        let list: Vec<(usize, f64)> = touched.iter().map(|&cj| (cj, weight_to[cj])).collect();
        for &cj in &touched {
            weight_to[cj] = 0.0;
            seen[cj] = false;
        }
        touched.clear();
        adj.push(list);
    }

    LevelGraph::new(adj, self_weight)
}

/// Modularity Q of a partition over an adjacency list (tests).
#[cfg(test)]
fn modularity_of(adj: &Adjacency, community: &[usize]) -> f64 {
    let m2: f64 = adj.iter().flat_map(|l| l.iter().map(|(_, w)| w)).sum();
    if m2 == 0.0 {
        return 0.0;
    }
    let k = community.iter().copied().max().map_or(0, |m| m + 1);
    let mut tot = vec![0.0f64; k];
    let mut internal = 0.0;
    for (i, list) in adj.iter().enumerate() {
        for &(j, w) in list {
            tot[community[i]] += w;
            if community[i] == community[j] {
                internal += w;
            }
        }
    }
    let expected: f64 = tot.iter().map(|t| t * t).sum::<f64>() / m2;
    (internal - expected) / m2
}

/// Assign each isolated node its own community (0, 1, 2, ...).
fn assign_isolated(node_ids: &[String]) -> CommunityMap {
    node_ids
        .iter()
        .enumerate()
        .map(|(i, id)| (id.clone(), i as u32))
        .collect()
}

/// Renumber communities by size descending (largest = 0).
fn renumber_by_size(node_ids: &[String], community: &[usize]) -> CommunityMap {
    let k = community.iter().copied().max().map_or(0, |m| m + 1);
    let mut sizes = vec![0usize; k];
    for &c in community {
        sizes[c] += 1;
    }

    // Sort by size descending, then by community index for determinism.
    let mut order: Vec<usize> = (0..k).filter(|&c| sizes[c] > 0).collect();
    order.sort_by(|&a, &b| sizes[b].cmp(&sizes[a]).then(a.cmp(&b)));
    let mut remap = vec![0u32; k];
    for (new_id, &old) in order.iter().enumerate() {
        remap[old] = new_id as u32;
    }

    node_ids
        .iter()
        .zip(community.iter())
        .map(|(id, &c)| (id.clone(), remap[c]))
        .collect()
}

/// Cluster a set of node IDs (whole graph or a subgraph).
pub fn cluster_ids(graph: &KnowledgeGraph, node_ids: &[String], refine: bool) -> CommunityMap {
    if node_ids.is_empty() {
        return CommunityMap::new();
    }
    let adj = build_adjacency(graph, node_ids);
    if total_graph_weight(&adj) == 0.0 {
        return assign_isolated(node_ids);
    }
    let community = multilevel(adj, refine);
    renumber_by_size(node_ids, &community)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two 4-cliques joined by one weak edge.
    fn two_cliques() -> Adjacency {
        let mut adj: Adjacency = vec![Vec::new(); 8];
        let mut add = |a: usize, b: usize, w: f64| {
            adj[a].push((b, w));
            adj[b].push((a, w));
        };
        for base in [0, 4] {
            for i in 0..4 {
                for j in (i + 1)..4 {
                    add(base + i, base + j, 1.0);
                }
            }
        }
        add(3, 4, 0.1);
        for l in &mut adj {
            l.sort_unstable_by_key(|&(j, _)| j);
        }
        adj
    }

    #[test]
    fn test_multilevel_separates_cliques() {
        for refine in [false, true] {
            let c = multilevel(two_cliques(), refine);
            assert!(c[0..4].iter().all(|&x| x == c[0]));
            assert!(c[4..8].iter().all(|&x| x == c[4]));
            assert_ne!(c[0], c[4]);
        }
    }

    #[test]
    fn test_modularity_of_matches_partition_quality() {
        let adj = two_cliques();
        let good = vec![0, 0, 0, 0, 1, 1, 1, 1];
        let one = vec![0; 8];
        assert!(modularity_of(&adj, &good) > 0.4);
        assert!(modularity_of(&adj, &one).abs() < 1e-9);
    }

    #[test]
    fn test_multilevel_ring_of_cliques_aggregates() {
        // 30 triangles connected in a ring: optimum groups each triangle.
        let n = 90;
        let mut adj: Adjacency = vec![Vec::new(); n];
        let mut add = |a: usize, b: usize| {
            adj[a].push((b, 1.0));
            adj[b].push((a, 1.0));
        };
        for t in 0..30 {
            let b = t * 3;
            add(b, b + 1);
            add(b + 1, b + 2);
            add(b, b + 2);
            add(b + 2, (b + 3) % n);
        }
        for l in &mut adj {
            l.sort_unstable_by_key(|&(j, _)| j);
        }
        let c = multilevel(adj.clone(), true);
        let q = modularity_of(&adj, &c);
        assert!(q > 0.7, "modularity {q} too low");
    }
}
