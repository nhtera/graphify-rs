//! Louvain community detection algorithm.
//!
//! Iteratively optimizes modularity by moving nodes between communities.
//! Deterministic: nodes processed in sorted ID order.

use crate::graph::KnowledgeGraph;
use std::collections::HashMap;

/// Maximum iterations for the outer Louvain loop (safety stop).
const MAX_OUTER_ITERATIONS: usize = 50;
/// Result of Louvain clustering: maps node ID → community ID.
pub type CommunityMap = HashMap<String, u32>;

/// Run Louvain community detection on the knowledge graph.
/// Returns a map of node_id → community_id (0-indexed, sorted by size desc).
pub fn louvain(graph: &KnowledgeGraph) -> CommunityMap {
    let node_ids = sorted_node_ids(graph);
    if node_ids.is_empty() {
        return CommunityMap::new();
    }

    // Build undirected adjacency with weights
    let adj = build_adjacency(graph, &node_ids);
    let total_weight = total_graph_weight(&adj);

    if total_weight == 0.0 {
        // No edges: each node gets its own community
        return assign_isolated(&node_ids);
    }

    // Init: each node in its own community (index = community)
    let n = node_ids.len();
    let mut community: Vec<usize> = (0..n).collect();

    // Main Louvain loop
    for _ in 0..MAX_OUTER_ITERATIONS {
        let moved = local_move_phase(&adj, &mut community, total_weight, n);
        if !moved {
            break;
        }
    }

    // Post-process: renumber by size descending (largest community = 0)
    renumber_by_size(&node_ids, &community)
}

/// Run Louvain on a subgraph (for oversized splitting).
/// `sub_ids` are the node IDs in the oversized community.
pub fn louvain_subgraph(graph: &KnowledgeGraph, sub_ids: &[String]) -> CommunityMap {
    if sub_ids.is_empty() {
        return CommunityMap::new();
    }

    let adj = build_adjacency(graph, sub_ids);
    let total_weight = total_graph_weight(&adj);

    if total_weight == 0.0 {
        return assign_isolated(sub_ids);
    }

    let n = sub_ids.len();
    let mut community: Vec<usize> = (0..n).collect();

    for _ in 0..MAX_OUTER_ITERATIONS {
        let moved = local_move_phase(&adj, &mut community, total_weight, n);
        if !moved {
            break;
        }
    }

    renumber_by_size(sub_ids, &community)
}

/// Get node IDs sorted alphabetically for determinism.
fn sorted_node_ids(graph: &KnowledgeGraph) -> Vec<String> {
    let mut ids = graph.node_ids().iter().map(|s| s.to_string()).collect::<Vec<_>>();
    ids.sort();
    ids
}

/// Adjacency list: adj[i] = vec of (neighbor_index, weight).
/// Undirected: union of incoming + outgoing edges.
type Adjacency = Vec<Vec<(usize, f64)>>;

/// Build undirected adjacency for a set of node IDs.
/// Used for both full graph and subgraph clustering.
fn build_adjacency(graph: &KnowledgeGraph, node_ids: &[String]) -> Adjacency {
    let id_to_idx: HashMap<&str, usize> = node_ids
        .iter()
        .enumerate()
        .map(|(i, id)| (id.as_str(), i))
        .collect();

    let n = node_ids.len();
    let mut adj: Adjacency = vec![vec![]; n];

    for (src, tgt, edge) in graph.edges() {
        if let (Some(&si), Some(&ti)) = (id_to_idx.get(src), id_to_idx.get(tgt)) {
            let w = edge.confidence_score.max(0.1); // min weight to avoid zero
            adj[si].push((ti, w));
            adj[ti].push((si, w)); // undirected
        }
    }

    adj
}

/// Total edge weight in the graph (sum of all edge weights, undirected = each counted once).
fn total_graph_weight(adj: &Adjacency) -> f64 {
    let total: f64 = adj.iter().flat_map(|neighbors| neighbors.iter().map(|(_, w)| w)).sum();
    total / 2.0 // each edge counted twice in undirected adj
}

/// Local move phase: try moving each node to its best neighbor community.
/// Returns true if any node moved.
///
/// Uses standard Louvain delta-Q formula:
/// ΔQ = [k_i_in / m - σ_tot * k_i / (2m²)] - [k_i_out / m - σ_own * k_i / (2m²)]
fn local_move_phase(
    adj: &Adjacency,
    community: &mut [usize],
    total_weight: f64,
    n: usize,
) -> bool {
    let mut moved = false;
    let m = total_weight;

    // Precompute: weighted degree of each node (k_i = sum of edge weights)
    let k: Vec<f64> = adj
        .iter()
        .map(|neighbors| neighbors.iter().map(|(_, w)| w).sum())
        .collect();

    // Precompute: sum_tot[c] = sum of degrees of all nodes in community c
    let mut sum_tot: Vec<f64> = vec![0.0; n];
    for i in 0..n {
        sum_tot[community[i]] += k[i];
    }

    // Process nodes in order (deterministic)
    for i in 0..n {
        let current_comm = community[i];

        // Compute weight of edges from node i to each neighboring community
        let mut comm_weights: HashMap<usize, f64> = HashMap::new();
        for &(j, w) in &adj[i] {
            *comm_weights.entry(community[j]).or_insert(0.0) += w;
        }

        // Temporarily remove node i from its current community
        sum_tot[current_comm] -= k[i];

        // Weight of edges from i to its current community (after removal)
        let k_i_in_current = *comm_weights.get(&current_comm).unwrap_or(&0.0);

        let mut best_comm = current_comm;
        let mut best_delta = 0.0;

        for (&target_comm, &k_i_in) in &comm_weights {
            if target_comm == current_comm {
                continue;
            }

            // ΔQ for moving from current → target:
            // gain_target - loss_current
            // gain = k_i_in_target / m - (sum_tot[target] * k_i) / (2m²)
            // loss = k_i_in_current / m - (sum_tot[current] * k_i) / (2m²)
            let delta = (k_i_in - k_i_in_current) / m
                - k[i] * (sum_tot[target_comm] - sum_tot[current_comm]) / (2.0 * m * m);

            if delta > best_delta {
                best_delta = delta;
                best_comm = target_comm;
            }
        }

        // Move node to best community if improvement found
        if best_comm != current_comm {
            community[i] = best_comm;
            sum_tot[best_comm] += k[i];
            moved = true;
        } else {
            // Restore node to current community
            sum_tot[current_comm] += k[i];
        }
    }

    moved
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
    // Count community sizes
    let mut sizes: HashMap<usize, usize> = HashMap::new();
    for &c in community {
        *sizes.entry(c).or_insert(0) += 1;
    }

    // Sort by size descending, then by community ID for determinism
    let mut sorted_comms: Vec<usize> = sizes.keys().copied().collect();
    sorted_comms.sort_by(|a, b| {
        sizes[b].cmp(&sizes[a]).then_with(|| a.cmp(b))
    });

    // Create remapping
    let remap: HashMap<usize, u32> = sorted_comms
        .into_iter()
        .enumerate()
        .map(|(new_id, old_id)| (old_id, new_id as u32))
        .collect();

    // Apply
    node_ids
        .iter()
        .zip(community.iter())
        .map(|(id, &c)| (id.clone(), remap[&c]))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::{Confidence, Edge, EdgeKind, KnowledgeGraph, Node, NodeKind};

    fn make_node(id: &str) -> Node {
        Node {
            id: id.to_string(),
            label: id.to_string(),
            kind: NodeKind::Code,
            source_file: None,
            source_location: None,
            community: None,
            metadata: Default::default(),
        }
    }

    fn make_edge() -> Edge {
        Edge {
            kind: EdgeKind::Contains,
            confidence: Confidence::Extracted,
            confidence_score: 1.0,
            weight: 1.0,
            source_file: None,
            source_location: None,
        }
    }

    #[test]
    fn test_empty_graph() {
        let graph = KnowledgeGraph::new();
        let result = louvain(&graph);
        assert!(result.is_empty());
    }

    #[test]
    fn test_single_node() {
        let mut graph = KnowledgeGraph::new();
        graph.add_node(make_node("a"));
        let result = louvain(&graph);
        assert_eq!(result.len(), 1);
        assert!(result.contains_key("a"));
    }

    #[test]
    fn test_two_connected_nodes() {
        let mut graph = KnowledgeGraph::new();
        graph.add_node(make_node("a"));
        graph.add_node(make_node("b"));
        graph.add_edge("a", "b", make_edge());
        let result = louvain(&graph);
        assert_eq!(result.len(), 2);
        // Connected nodes should be in the same community
        assert_eq!(result["a"], result["b"]);
    }

    #[test]
    fn test_disconnected_nodes() {
        let mut graph = KnowledgeGraph::new();
        graph.add_node(make_node("a"));
        graph.add_node(make_node("b"));
        // No edges
        let result = louvain(&graph);
        assert_eq!(result.len(), 2);
        // Each in own community
        assert_ne!(result["a"], result["b"]);
    }

    #[test]
    fn test_deterministic() {
        let mut graph = KnowledgeGraph::new();
        for id in &["a", "b", "c", "d"] {
            graph.add_node(make_node(id));
        }
        graph.add_edge("a", "b", make_edge());
        graph.add_edge("c", "d", make_edge());

        let r1 = louvain(&graph);
        let r2 = louvain(&graph);
        assert_eq!(r1, r2);
    }
}
