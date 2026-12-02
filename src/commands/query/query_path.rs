//! Path finding — BFS shortest path between two named nodes.

use super::query_resolve::{resolve_one, Ambiguous, NodeLookup};
use crate::graph::KnowledgeGraph;
use petgraph::stable_graph::NodeIndex;
use std::collections::{HashMap, VecDeque};

/// Result of a path search between two nodes.
pub struct PathResult {
    /// Ordered node IDs from source to target.
    pub nodes: Vec<String>,
    /// Edge descriptions along the path: (from, to, edge_kind, confidence).
    pub edges: Vec<(String, String, String, f64)>,
}

/// Find the shortest path (BFS, undirected) between two nodes by label or ID.
/// Traverses both outgoing and incoming edges to find any connecting path.
/// Errors with `Ambiguous` when either endpoint matches several nodes.
pub fn find_shortest_path(
    graph: &KnowledgeGraph,
    lookup: &NodeLookup,
    from: &str,
    to: &str,
    from_file: Option<&str>,
    to_file: Option<&str>,
) -> Result<Option<PathResult>, Ambiguous> {
    let (Some(from_idx), Some(to_idx)) = (
        resolve_one(graph, lookup, from, from_file)?,
        resolve_one(graph, lookup, to, to_file)?,
    ) else {
        return Ok(None);
    };
    Ok(shortest_path_between(graph, from_idx, to_idx))
}

/// BFS shortest path between two resolved nodes.
pub fn shortest_path_between(
    graph: &KnowledgeGraph,
    from_idx: NodeIndex,
    to_idx: NodeIndex,
) -> Option<PathResult> {

    if from_idx == to_idx {
        let id = graph.node_id(from_idx)?.to_string();
        return Some(PathResult {
            nodes: vec![id],
            edges: vec![],
        });
    }

    // Undirected BFS — follow both outgoing and incoming edges.
    let inner = graph.inner();
    let mut parents: HashMap<NodeIndex, NodeIndex> = HashMap::new();
    let mut queue = VecDeque::new();
    queue.push_back(from_idx);
    parents.insert(from_idx, from_idx); // Self-parent for root.

    while let Some(current) = queue.pop_front() {
        for dir in [petgraph::Direction::Outgoing, petgraph::Direction::Incoming] {
            for neighbor in inner.neighbors_directed(current, dir) {
                if parents.contains_key(&neighbor) {
                    continue;
                }
                parents.insert(neighbor, current);
                if neighbor == to_idx {
                    return Some(reconstruct_path(graph, &parents, from_idx, to_idx));
                }
                queue.push_back(neighbor);
            }
        }
    }

    None // No path found.
}

/// Reconstruct path from BFS parent map.
fn reconstruct_path(
    graph: &KnowledgeGraph,
    parents: &HashMap<NodeIndex, NodeIndex>,
    from: NodeIndex,
    to: NodeIndex,
) -> PathResult {
    let mut path_indices: Vec<NodeIndex> = Vec::new();
    let mut current = to;
    while current != from {
        path_indices.push(current);
        current = parents[&current];
    }
    path_indices.push(from);
    path_indices.reverse();

    let nodes: Vec<String> = path_indices
        .iter()
        .filter_map(|&idx| graph.node_id(idx).map(String::from))
        .collect();

    let inner = graph.inner();
    let mut edges = Vec::new();
    for pair in path_indices.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let src_id = graph.node_id(a).unwrap_or("?").to_string();
        let tgt_id = graph.node_id(b).unwrap_or("?").to_string();

        // Try directed edge a→b first, then b→a.
        if let Some(edge_idx) = inner.find_edge(a, b) {
            if let Some(edge) = inner.edge_weight(edge_idx) {
                edges.push((
                    src_id,
                    tgt_id,
                    format!("{:?}", edge.kind),
                    edge.confidence_score,
                ));
                continue;
            }
        }
        if let Some(edge_idx) = inner.find_edge(b, a) {
            if let Some(edge) = inner.edge_weight(edge_idx) {
                edges.push((
                    tgt_id.clone(),
                    src_id.clone(),
                    format!("{:?}", edge.kind),
                    edge.confidence_score,
                ));
                continue;
            }
        }
        edges.push((src_id, tgt_id, "unknown".to_string(), 0.0));
    }

    PathResult { nodes, edges }
}
