//! Leiden community detection algorithm.
//!
//! Multilevel local moving + aggregation (as in Louvain), with a refinement
//! step that splits every community into its connected components before
//! aggregation, so no community is internally disconnected.
//! Deterministic: nodes processed in sorted ID order.
//!
//! Reference: Traag, Waltman & van Eck (2019) "From Louvain to Leiden".

use super::common::{cluster_ids, sorted_node_ids, CommunityMap};
use crate::graph::KnowledgeGraph;

/// Run Leiden community detection on the knowledge graph.
/// Returns a map of node_id -> community_id (0-indexed, sorted by size desc).
pub fn leiden(graph: &KnowledgeGraph) -> CommunityMap {
    cluster_ids(graph, &sorted_node_ids(graph), true)
}

/// Run Leiden on a subgraph (for oversized community splitting).
pub fn leiden_subgraph(graph: &KnowledgeGraph, sub_ids: &[String]) -> CommunityMap {
    cluster_ids(graph, sub_ids, true)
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
