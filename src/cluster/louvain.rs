//! Louvain community detection algorithm.
//!
//! Iteratively optimizes modularity by moving nodes between communities.
//! Deterministic: nodes processed in sorted ID order.

use super::common::{
    assign_isolated, build_adjacency, local_move_phase, renumber_by_size, sorted_node_ids,
    total_graph_weight, CommunityMap,
};
use crate::graph::KnowledgeGraph;

/// Maximum iterations for the outer Louvain loop (safety stop).
const MAX_OUTER_ITERATIONS: usize = 50;

/// Run Louvain community detection on the knowledge graph.
/// Returns a map of node_id → community_id (0-indexed, sorted by size desc).
pub fn louvain(graph: &KnowledgeGraph) -> CommunityMap {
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

    for _ in 0..MAX_OUTER_ITERATIONS {
        let moved = local_move_phase(&adj, &mut community, total_weight, n);
        if !moved {
            break;
        }
    }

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
        assert_eq!(result["a"], result["b"]);
    }

    #[test]
    fn test_disconnected_nodes() {
        let mut graph = KnowledgeGraph::new();
        graph.add_node(make_node("a"));
        graph.add_node(make_node("b"));
        let result = louvain(&graph);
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

        let r1 = louvain(&graph);
        let r2 = louvain(&graph);
        assert_eq!(r1, r2);
    }
}
