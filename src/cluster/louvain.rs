//! Louvain community detection algorithm.
//!
//! Multilevel modularity optimisation: local moving, then aggregation of
//! communities into super-nodes, repeated until no node moves.
//! Deterministic: nodes processed in sorted ID order.

use super::common::{cluster_ids, sorted_node_ids, CommunityMap};
use crate::graph::KnowledgeGraph;

/// Run Louvain community detection on the knowledge graph.
/// Returns a map of node_id → community_id (0-indexed, sorted by size desc).
pub fn louvain(graph: &KnowledgeGraph) -> CommunityMap {
    cluster_ids(graph, &sorted_node_ids(graph), false)
}

/// Run Louvain on a subgraph (for oversized splitting).
/// `sub_ids` are the node IDs in the oversized community.
pub fn louvain_subgraph(graph: &KnowledgeGraph, sub_ids: &[String]) -> CommunityMap {
    cluster_ids(graph, sub_ids, false)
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
