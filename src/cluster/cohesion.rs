//! Cohesion and modularity scoring for community detection.

use crate::graph::KnowledgeGraph;
use std::collections::{HashMap, HashSet};

/// Cohesion score for a community: actual_edges / max_possible_edges (density).
/// Returns 1.0 for a complete subgraph, 0.0 for no edges.
/// Single node → 1.0 (trivially complete).
///
/// Iterates only community-node neighbors instead of the full edge list,
/// giving O(Σ degree_in_community) instead of O(E_total).
pub fn cohesion_score(graph: &KnowledgeGraph, community_node_ids: &[&str]) -> f64 {
    let n = community_node_ids.len();
    if n <= 1 {
        return 1.0;
    }

    let max_edges = n * (n - 1) / 2; // undirected
    let id_set: HashSet<&str> = community_node_ids.iter().copied().collect();

    let mut actual_edges = 0usize;
    let mut seen: HashSet<(&str, &str)> = HashSet::new();

    // Only iterate neighbors of community members (not the full edge list).
    for &node_id in community_node_ids {
        for (neighbor, _edge, _dir) in graph.neighbors_with_edges(node_id) {
            if id_set.contains(neighbor.id.as_str()) {
                let (a, b) = if node_id < neighbor.id.as_str() {
                    (node_id, neighbor.id.as_str())
                } else {
                    (neighbor.id.as_str(), node_id)
                };
                if seen.insert((a, b)) {
                    actual_edges += 1;
                }
            }
        }
    }

    actual_edges as f64 / max_edges as f64
}

/// Modularity Q score for a community assignment.
/// Q = (1/2m) * Σ_ij [A_ij - (k_i * k_j) / 2m] * δ(c_i, c_j)
/// where m = total edge weight, k_i = degree of node i.
/// For a single community with all edges, Q → 0.
/// For well-separated communities, Q → higher positive values.
pub fn modularity(graph: &KnowledgeGraph, communities: &HashMap<String, u32>) -> f64 {
    let edges = graph.edges();
    if edges.is_empty() {
        return 0.0;
    }

    // Compute total weight m (undirected: each edge counted once)
    let mut seen: HashSet<(&str, &str)> = HashSet::new();
    let mut m = 0.0;
    for (src, tgt, edge) in &edges {
        let pair = if src < tgt { (*src, *tgt) } else { (*tgt, *src) };
        if seen.insert(pair) {
            m += edge.confidence_score.max(0.1);
        }
    }

    if m == 0.0 {
        return 0.0;
    }

    let m2 = 2.0 * m;

    // Compute degree (sum of edge weights) for each node
    let mut degree: HashMap<&str, f64> = HashMap::new();
    seen.clear();
    for (src, tgt, edge) in &edges {
        let w = edge.confidence_score.max(0.1);
        let pair = if src < tgt { (*src, *tgt) } else { (*tgt, *src) };
        if seen.insert(pair) {
            *degree.entry(src).or_insert(0.0) += w;
            *degree.entry(tgt).or_insert(0.0) += w;
        }
    }

    // Q = (1/2m) * Σ_ij [A_ij - (k_i * k_j)/(2m)] * δ(c_i, c_j)
    // We iterate over edges (not all pairs), handling the A_ij term.
    // Then subtract the expected term for all same-community node pairs.
    let mut q = 0.0;

    // Add actual edge contributions for same-community pairs
    seen.clear();
    for (src, tgt, edge) in &edges {
        let pair = if src < tgt { (*src, *tgt) } else { (*tgt, *src) };
        if !seen.insert(pair) {
            continue;
        }
        let c_i = communities.get(*src);
        let c_j = communities.get(*tgt);
        if c_i.is_some() && c_i == c_j {
            let w = edge.confidence_score.max(0.1);
            q += 2.0 * w; // count both directions (i,j) and (j,i)
        }
    }

    // Subtract expected degree product for all same-community node pairs
    // Group nodes by community, then sum k_c^2 for each community
    let mut comm_degree_sum: HashMap<u32, f64> = HashMap::new();
    for (node_id, &comm_id) in communities {
        let k = degree.get(node_id.as_str()).unwrap_or(&0.0);
        *comm_degree_sum.entry(comm_id).or_insert(0.0) += k;
    }

    for &k_sum in comm_degree_sum.values() {
        q -= (k_sum * k_sum) / m2;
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
    fn test_cohesion_complete_subgraph() {
        let mut graph = KnowledgeGraph::new();
        graph.add_node(make_node("a"));
        graph.add_node(make_node("b"));
        graph.add_node(make_node("c"));
        graph.add_edge("a", "b", make_edge());
        graph.add_edge("b", "c", make_edge());
        graph.add_edge("a", "c", make_edge());
        let score = cohesion_score(&graph, &["a", "b", "c"]);
        assert!((score - 1.0).abs() < f64::EPSILON);
    }

    #[test]
    fn test_cohesion_no_edges() {
        let mut graph = KnowledgeGraph::new();
        graph.add_node(make_node("a"));
        graph.add_node(make_node("b"));
        let score = cohesion_score(&graph, &["a", "b"]);
        assert!((score - 0.0).abs() < f64::EPSILON);
    }

    #[test]
    fn test_cohesion_single_node() {
        let mut graph = KnowledgeGraph::new();
        graph.add_node(make_node("a"));
        let score = cohesion_score(&graph, &["a"]);
        assert!((score - 1.0).abs() < f64::EPSILON);
    }

    #[test]
    fn test_modularity_single_community() {
        let mut graph = KnowledgeGraph::new();
        graph.add_node(make_node("a"));
        graph.add_node(make_node("b"));
        graph.add_edge("a", "b", make_edge());
        let mut comms = HashMap::new();
        comms.insert("a".to_string(), 0);
        comms.insert("b".to_string(), 0);
        let q = modularity(&graph, &comms);
        // All nodes in one community, Q should be 0 (no inter vs intra distinction)
        assert!(q.abs() < 0.01, "Q={q} should be ~0 for single community");
    }
}
