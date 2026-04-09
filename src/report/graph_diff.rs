//! Graph diff — compares two knowledge graph snapshots and reports
//! new/removed nodes and edges. Pure set-difference logic, no LLM needed.

use crate::graph::KnowledgeGraph;
use std::collections::HashSet;

/// Summary of a node for diff output.
#[derive(Debug, Clone)]
pub struct NodeSummary {
    pub id: String,
    pub label: String,
}

/// Summary of an edge for diff output.
#[derive(Debug, Clone)]
pub struct EdgeSummary {
    pub from: String,
    pub to: String,
    pub relation: String,
    pub confidence: String,
}

/// Result of comparing two graph snapshots.
#[derive(Debug)]
pub struct GraphDiff {
    pub new_nodes: Vec<NodeSummary>,
    pub removed_nodes: Vec<NodeSummary>,
    pub new_edges: Vec<EdgeSummary>,
    pub removed_edges: Vec<EdgeSummary>,
    pub summary: String,
}

/// Canonical edge key for undirected comparison: `(min(from,to), max(from,to), relation)`.
type EdgeKey = (String, String, String);

fn edge_key(from: &str, to: &str, relation: &str) -> EdgeKey {
    let (a, b) = if from <= to {
        (from.to_string(), to.to_string())
    } else {
        (to.to_string(), from.to_string())
    };
    (a, b, relation.to_string())
}

/// Compare two graph snapshots and return the diff.
pub fn graph_diff(old: &KnowledgeGraph, new: &KnowledgeGraph) -> GraphDiff {
    // Node sets
    let old_ids: HashSet<&str> = old.node_ids().into_iter().collect();
    let new_ids: HashSet<&str> = new.node_ids().into_iter().collect();

    let new_nodes: Vec<NodeSummary> = new_ids
        .difference(&old_ids)
        .filter_map(|id| {
            new.get_node(id).map(|n| NodeSummary {
                id: n.id.clone(),
                label: n.label.clone(),
            })
        })
        .collect();

    let removed_nodes: Vec<NodeSummary> = old_ids
        .difference(&new_ids)
        .filter_map(|id| {
            old.get_node(id).map(|n| NodeSummary {
                id: n.id.clone(),
                label: n.label.clone(),
            })
        })
        .collect();

    // Edge sets (canonical keys for undirected comparison)
    let old_edges = old.edges();
    let new_edges = new.edges();

    let old_edge_keys: HashSet<EdgeKey> = old_edges
        .iter()
        .map(|(s, t, e)| edge_key(s, t, &format!("{:?}", e.kind)))
        .collect();

    let new_edge_keys: HashSet<EdgeKey> = new_edges
        .iter()
        .map(|(s, t, e)| edge_key(s, t, &format!("{:?}", e.kind)))
        .collect();

    // Build lookup maps for edge details
    let new_edge_map: std::collections::HashMap<EdgeKey, (&str, &str, &crate::graph::Edge)> =
        new_edges
            .iter()
            .map(|&(s, t, e)| (edge_key(s, t, &format!("{:?}", e.kind)), (s, t, e)))
            .collect();

    let old_edge_map: std::collections::HashMap<EdgeKey, (&str, &str, &crate::graph::Edge)> =
        old_edges
            .iter()
            .map(|&(s, t, e)| (edge_key(s, t, &format!("{:?}", e.kind)), (s, t, e)))
            .collect();

    let added_edges: Vec<EdgeSummary> = new_edge_keys
        .difference(&old_edge_keys)
        .filter_map(|key| {
            let &(from, to, edge) = new_edge_map.get(key)?;
            Some(EdgeSummary {
                from: from.to_string(),
                to: to.to_string(),
                relation: format!("{:?}", edge.kind),
                confidence: format!("{:?}", edge.confidence),
            })
        })
        .collect();

    let removed_edge_summaries: Vec<EdgeSummary> = old_edge_keys
        .difference(&new_edge_keys)
        .filter_map(|key| {
            let &(from, to, edge) = old_edge_map.get(key)?;
            Some(EdgeSummary {
                from: from.to_string(),
                to: to.to_string(),
                relation: format!("{:?}", edge.kind),
                confidence: format!("{:?}", edge.confidence),
            })
        })
        .collect();

    let summary = format!(
        "{} new nodes, {} removed nodes, {} new edges, {} removed edges",
        new_nodes.len(),
        removed_nodes.len(),
        added_edges.len(),
        removed_edge_summaries.len()
    );

    GraphDiff {
        new_nodes,
        removed_nodes,
        new_edges: added_edges,
        removed_edges: removed_edge_summaries,
        summary,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::{Confidence, Edge, EdgeKind, Node, NodeKind};

    fn node(id: &str) -> Node {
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

    fn edge(kind: EdgeKind) -> Edge {
        Edge {
            kind,
            confidence: Confidence::Extracted,
            confidence_score: 1.0,
            weight: 1.0,
            source_file: None,
            source_location: None,
        }
    }

    #[test]
    fn test_identical_graphs_empty_diff() {
        let mut g = KnowledgeGraph::new();
        g.add_node(node("a"));
        g.add_node(node("b"));
        g.add_edge("a", "b", edge(EdgeKind::Calls));

        let diff = graph_diff(&g, &g);
        assert!(diff.new_nodes.is_empty());
        assert!(diff.removed_nodes.is_empty());
        assert!(diff.new_edges.is_empty());
        assert!(diff.removed_edges.is_empty());
    }

    #[test]
    fn test_new_node_detected() {
        let mut old = KnowledgeGraph::new();
        old.add_node(node("a"));

        let mut new = KnowledgeGraph::new();
        new.add_node(node("a"));
        new.add_node(node("b"));

        let diff = graph_diff(&old, &new);
        assert_eq!(diff.new_nodes.len(), 1);
        assert_eq!(diff.new_nodes[0].id, "b");
        assert!(diff.removed_nodes.is_empty());
    }

    #[test]
    fn test_removed_node_detected() {
        let mut old = KnowledgeGraph::new();
        old.add_node(node("a"));
        old.add_node(node("b"));

        let mut new = KnowledgeGraph::new();
        new.add_node(node("a"));

        let diff = graph_diff(&old, &new);
        assert!(diff.new_nodes.is_empty());
        assert_eq!(diff.removed_nodes.len(), 1);
        assert_eq!(diff.removed_nodes[0].id, "b");
    }

    #[test]
    fn test_edge_changes() {
        let mut old = KnowledgeGraph::new();
        old.add_node(node("a"));
        old.add_node(node("b"));
        old.add_node(node("c"));
        old.add_edge("a", "b", edge(EdgeKind::Calls));

        let mut new = KnowledgeGraph::new();
        new.add_node(node("a"));
        new.add_node(node("b"));
        new.add_node(node("c"));
        new.add_edge("a", "c", edge(EdgeKind::Imports));

        let diff = graph_diff(&old, &new);
        assert_eq!(diff.new_edges.len(), 1);
        assert_eq!(diff.removed_edges.len(), 1);
        assert!(diff.summary.contains("1 new edges"));
        assert!(diff.summary.contains("1 removed edges"));
    }

    #[test]
    fn test_empty_graphs() {
        let old = KnowledgeGraph::new();
        let new = KnowledgeGraph::new();
        let diff = graph_diff(&old, &new);
        assert_eq!(diff.summary, "0 new nodes, 0 removed nodes, 0 new edges, 0 removed edges");
    }
}
