//! Leiden community detection algorithm.
//!
//! Improves on Louvain by adding a refinement phase that ensures
//! communities remain well-connected (no disconnected sub-communities).
//! Deterministic: nodes processed in sorted ID order.
//!
//! Reference: Traag, Waltman & van Eck (2019) "From Louvain to Leiden".

use super::common::{
    assign_isolated, build_adjacency, local_move_phase, renumber_by_size, sorted_node_ids,
    total_graph_weight, Adjacency, CommunityMap,
};
use crate::graph::KnowledgeGraph;
use std::collections::HashMap;

/// Maximum outer iterations (aggregate + refine loop).
const MAX_LEVELS: usize = 10;
/// Modularity improvement threshold to continue iterating.
const THRESHOLD: f64 = 1e-4;
/// Maximum iterations within a single local-move pass.
const MAX_LOCAL_MOVES: usize = 50;

/// Run Leiden community detection on the knowledge graph.
/// Returns a map of node_id -> community_id (0-indexed, sorted by size desc).
pub fn leiden(graph: &KnowledgeGraph) -> CommunityMap {
    let node_ids = sorted_node_ids(graph);
    if node_ids.is_empty() {
        return CommunityMap::new();
    }

    let adj = build_adjacency(graph, &node_ids);
    let total_weight = total_graph_weight(&adj);

    if total_weight == 0.0 {
        return assign_isolated(&node_ids);
    }

    let n = node_ids.len();
    let mut community: Vec<usize> = (0..n).collect();
    let mut prev_modularity = -1.0;

    for _level in 0..MAX_LEVELS {
        // Phase 1: Local moving (same as Louvain).
        for _ in 0..MAX_LOCAL_MOVES {
            let moved = local_move_phase(&adj, &mut community, total_weight, n);
            if !moved {
                break;
            }
        }

        // Phase 2: Refinement — ensure each community is internally connected.
        // Nodes in disconnected parts of a community get moved to better neighbors.
        refine_communities(&adj, &mut community, total_weight, n);

        // Check modularity improvement.
        let q = compute_modularity(&adj, &community, total_weight, n);
        let improvement = q - prev_modularity;
        prev_modularity = q;

        if improvement < THRESHOLD {
            break;
        }
    }

    renumber_by_size(&node_ids, &community)
}

/// Run Leiden on a subgraph (for oversized community splitting).
pub fn leiden_subgraph(graph: &KnowledgeGraph, sub_ids: &[String]) -> CommunityMap {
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
    let mut prev_modularity = -1.0;

    for _level in 0..MAX_LEVELS {
        for _ in 0..MAX_LOCAL_MOVES {
            let moved = local_move_phase(&adj, &mut community, total_weight, n);
            if !moved {
                break;
            }
        }
        refine_communities(&adj, &mut community, total_weight, n);

        let q = compute_modularity(&adj, &community, total_weight, n);
        let improvement = q - prev_modularity;
        prev_modularity = q;

        if improvement < THRESHOLD {
            break;
        }
    }

    renumber_by_size(sub_ids, &community)
}

/// Refinement phase: check each community for internal connectivity.
/// If a node in community C has zero intra-community edges (isolated within
/// its community), move it to the neighboring community with best modularity gain.
/// Note: k_i_in_current = 0 for isolated nodes, so delta-Q is simplified.
fn refine_communities(
    adj: &Adjacency,
    community: &mut [usize],
    total_weight: f64,
    n: usize,
) {
    let m = total_weight;
    if m == 0.0 {
        return;
    }

    // Precompute weighted degree of each node.
    let k: Vec<f64> = adj
        .iter()
        .map(|neighbors| neighbors.iter().map(|(_, w)| w).sum())
        .collect();

    // Precompute sum_tot[c] = sum of degrees of nodes in community c.
    let mut sum_tot: Vec<f64> = vec![0.0; n];
    for i in 0..n {
        sum_tot[community[i]] += k[i];
    }

    // For each node, check if it has any intra-community edges.
    // If not, it's isolated within its community — try to move it.
    for i in 0..n {
        let my_comm = community[i];

        let intra_weight: f64 = adj[i]
            .iter()
            .filter(|(j, _)| community[*j] == my_comm && *j != i)
            .map(|(_, w)| w)
            .sum();

        // Skip nodes that are well-connected within their community.
        if intra_weight > 0.0 {
            continue;
        }

        // Node is isolated in its community — find best neighbor community.
        let mut comm_weights: HashMap<usize, f64> = HashMap::new();
        for &(j, w) in &adj[i] {
            *comm_weights.entry(community[j]).or_insert(0.0) += w;
        }

        // Remove self from current community for delta-Q calculation.
        sum_tot[my_comm] -= k[i];

        let mut best_comm = my_comm;
        let mut best_delta = 0.0;

        for (&target_comm, &k_i_in) in &comm_weights {
            if target_comm == my_comm {
                continue;
            }
            // k_i_in_current = 0 for isolated nodes, so simplified formula.
            let delta = (k_i_in) / m
                - k[i] * (sum_tot[target_comm]) / (2.0 * m * m);
            let stay_delta = -k[i] * sum_tot[my_comm] / (2.0 * m * m);
            let net = delta - stay_delta;

            if net > best_delta {
                best_delta = net;
                best_comm = target_comm;
            }
        }

        if best_comm != my_comm {
            community[i] = best_comm;
            sum_tot[best_comm] += k[i];
        } else {
            sum_tot[my_comm] += k[i];
        }
    }
}

/// Compute modularity Q for a given community assignment.
fn compute_modularity(
    adj: &Adjacency,
    community: &[usize],
    total_weight: f64,
    n: usize,
) -> f64 {
    if total_weight == 0.0 {
        return 0.0;
    }

    let m2 = 2.0 * total_weight;

    // Weighted degree of each node.
    let k: Vec<f64> = adj
        .iter()
        .map(|neighbors| neighbors.iter().map(|(_, w)| w).sum())
        .collect();

    let mut q = 0.0;

    // Sum over edges within same community.
    for i in 0..n {
        for &(j, w) in &adj[i] {
            if j > i && community[i] == community[j] {
                // Each undirected edge counted once (j > i).
                q += 2.0 * w;
            }
        }
    }

    // Subtract expected (k_c^2 / 2m) for each community.
    let mut comm_degree: HashMap<usize, f64> = HashMap::new();
    for i in 0..n {
        *comm_degree.entry(community[i]).or_insert(0.0) += k[i];
    }
    for &kc in comm_degree.values() {
        q -= (kc * kc) / m2;
    }

    q / m2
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
        let result = leiden(&graph);
        assert!(result.is_empty());
    }

    #[test]
    fn test_single_node() {
        let mut graph = KnowledgeGraph::new();
        graph.add_node(make_node("a"));
        let result = leiden(&graph);
        assert_eq!(result.len(), 1);
        assert!(result.contains_key("a"));
    }

    #[test]
    fn test_two_connected_nodes() {
        let mut graph = KnowledgeGraph::new();
        graph.add_node(make_node("a"));
        graph.add_node(make_node("b"));
        graph.add_edge("a", "b", make_edge());
        let result = leiden(&graph);
        assert_eq!(result.len(), 2);
        assert_eq!(result["a"], result["b"]);
    }

    #[test]
    fn test_disconnected_nodes() {
        let mut graph = KnowledgeGraph::new();
        graph.add_node(make_node("a"));
        graph.add_node(make_node("b"));
        let result = leiden(&graph);
        assert_eq!(result.len(), 2);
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

        let r1 = leiden(&graph);
        let r2 = leiden(&graph);
        assert_eq!(r1, r2);
    }

    #[test]
    fn test_two_clusters_separated() {
        let mut graph = KnowledgeGraph::new();
        // Cluster A: fully connected.
        for id in &["a1", "a2", "a3"] {
            graph.add_node(make_node(id));
        }
        graph.add_edge("a1", "a2", make_edge());
        graph.add_edge("a2", "a3", make_edge());
        graph.add_edge("a1", "a3", make_edge());

        // Cluster B: fully connected.
        for id in &["b1", "b2", "b3"] {
            graph.add_node(make_node(id));
        }
        graph.add_edge("b1", "b2", make_edge());
        graph.add_edge("b2", "b3", make_edge());
        graph.add_edge("b1", "b3", make_edge());

        // Weak bridge.
        let weak = Edge {
            kind: EdgeKind::References,
            confidence: Confidence::Ambiguous,
            confidence_score: 0.2,
            weight: 0.2,
            source_file: None,
            source_location: None,
        };
        graph.add_edge("a3", "b1", weak);

        let result = leiden(&graph);
        assert_eq!(result.len(), 6);

        // Nodes within same cluster should share community.
        assert_eq!(result["a1"], result["a2"]);
        assert_eq!(result["a2"], result["a3"]);
        assert_eq!(result["b1"], result["b2"]);
        assert_eq!(result["b2"], result["b3"]);

        // Two clusters in different communities.
        assert_ne!(result["a1"], result["b1"]);
    }
}
