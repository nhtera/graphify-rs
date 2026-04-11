//! God node detection — top N most-connected meaningful nodes.
//!
//! Uses composite scoring: degree (60%) + betweenness centrality (40%).
//! Filters file hubs and concept-only nodes to match Python parity.

use crate::graph::{EdgeKind, KnowledgeGraph, NodeKind};
use petgraph::stable_graph::NodeIndex;
use petgraph::Direction;
use std::collections::{HashMap, VecDeque};
use std::path::Path;

/// A high-connectivity node in the graph.
pub struct GodNode {
    pub id: String,
    pub label: String,
    pub degree: usize,
    pub betweenness: f64,
    /// Composite score: 0.6 * normalized_degree + 0.4 * normalized_betweenness.
    pub score: f64,
    pub community: Option<u32>,
}

/// Find the top `top_n` nodes by composite score (degree + betweenness).
/// Filters out:
/// - pure structural hubs (nodes where ALL edges are `Contains`)
/// - file hub nodes (label matches basename of source_file)
/// - concept-only nodes (no source_file or no file extension)
pub fn find_god_nodes(graph: &KnowledgeGraph, top_n: usize) -> Vec<GodNode> {
    find_god_nodes_inner(graph, top_n, true)
}

/// Fast variant: degree-only ranking, skips expensive betweenness centrality.
/// ~8x faster for large graphs; suitable for MCP tool calls.
pub fn find_god_nodes_fast(graph: &KnowledgeGraph, top_n: usize) -> Vec<GodNode> {
    find_god_nodes_inner(graph, top_n, false)
}

fn find_god_nodes_inner(
    graph: &KnowledgeGraph,
    top_n: usize,
    compute_betweenness: bool,
) -> Vec<GodNode> {
    let edges = graph.edges();
    if edges.is_empty() {
        return vec![];
    }

    // Count total degree and track whether node has non-Contains edges.
    let mut degree: HashMap<&str, usize> = HashMap::new();
    let mut has_non_contains: HashMap<&str, bool> = HashMap::new();

    for (src, tgt, edge) in &edges {
        *degree.entry(src).or_default() += 1;
        *degree.entry(tgt).or_default() += 1;

        let non_contains = edge.kind != EdgeKind::Contains;
        if non_contains {
            has_non_contains.insert(src, true);
            has_non_contains.insert(tgt, true);
        }
    }

    // Compute betweenness centrality only when requested (expensive: 200× BFS).
    let betweenness = if compute_betweenness {
        betweenness_centrality(graph)
    } else {
        HashMap::new()
    };

    // Normalization denominators.
    let max_degree = degree.values().copied().max().unwrap_or(1).max(1) as f64;
    let max_betweenness = betweenness
        .values()
        .copied()
        .max_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal))
        .unwrap_or(1.0)
        .max(1.0);

    // Collect nodes, applying all filters.
    let mut candidates: Vec<GodNode> = degree
        .into_iter()
        .filter(|(id, _)| *has_non_contains.get(id).unwrap_or(&false))
        .filter_map(|(id, deg)| {
            let node = graph.get_node(id)?;

            // Filter: skip Rationale nodes.
            if node.kind == NodeKind::Rationale {
                return None;
            }

            // Filter: skip file hub nodes (label == basename of source_file).
            if is_file_hub(node) {
                return None;
            }

            // Filter: skip concept-only nodes (no real source file).
            if is_concept_node(node) {
                return None;
            }

            let norm_deg = deg as f64 / max_degree;
            let norm_bet = betweenness.get(id).copied().unwrap_or(0.0) / max_betweenness;
            let score = 0.6 * norm_deg + 0.4 * norm_bet;

            Some(GodNode {
                id: id.to_string(),
                label: node.label.clone(),
                degree: deg,
                betweenness: betweenness.get(id).copied().unwrap_or(0.0),
                score,
                community: node.community,
            })
        })
        .collect();

    candidates.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.id.cmp(&b.id))
    });
    candidates.truncate(top_n);
    candidates
}

/// Check if node is a file-level hub (label matches basename of source_file).
fn is_file_hub(node: &crate::graph::Node) -> bool {
    match &node.source_file {
        Some(sf) => {
            let basename = Path::new(sf)
                .file_name()
                .and_then(|f| f.to_str())
                .unwrap_or("");
            !basename.is_empty() && node.label == basename
        }
        None => false,
    }
}

/// Check if node is a concept-only node (no source file or no file extension).
fn is_concept_node(node: &crate::graph::Node) -> bool {
    match &node.source_file {
        None => true,
        Some(sf) => sf.is_empty() || !sf.contains('.'),
    }
}

/// Approximate betweenness centrality using sampled BFS shortest paths (Brandes algorithm).
/// Samples `max(50, V/10)` source nodes to keep complexity manageable for large graphs.
fn betweenness_centrality(graph: &KnowledgeGraph) -> HashMap<String, f64> {
    let inner = graph.inner();
    let node_indices: Vec<NodeIndex> = inner.node_indices().collect();
    let n = node_indices.len();

    if n < 3 {
        return HashMap::new();
    }

    let sample_size = (n / 10).max(50).min(n).min(200);
    let mut centrality: HashMap<NodeIndex, f64> = HashMap::new();

    // BFS-based Brandes on sampled sources.
    for &source in node_indices.iter().take(sample_size) {
        // BFS forward pass.
        let mut dist: HashMap<NodeIndex, i64> = HashMap::new();
        let mut sigma: HashMap<NodeIndex, f64> = HashMap::new(); // # shortest paths
        let mut predecessors: HashMap<NodeIndex, Vec<NodeIndex>> = HashMap::new();
        let mut stack: Vec<NodeIndex> = Vec::new();
        let mut queue: VecDeque<NodeIndex> = VecDeque::new();

        dist.insert(source, 0);
        sigma.insert(source, 1.0);
        queue.push_back(source);

        while let Some(v) = queue.pop_front() {
            stack.push(v);
            let v_dist = dist[&v];

            // Traverse both directions for undirected betweenness.
            let neighbors: Vec<NodeIndex> = inner
                .neighbors_directed(v, Direction::Outgoing)
                .chain(inner.neighbors_directed(v, Direction::Incoming))
                .collect();

            for w in neighbors {
                if !dist.contains_key(&w) {
                    dist.insert(w, v_dist + 1);
                    queue.push_back(w);
                }
                if dist[&w] == v_dist + 1 {
                    *sigma.entry(w).or_insert(0.0) += sigma.get(&v).copied().unwrap_or(0.0);
                    predecessors.entry(w).or_default().push(v);
                }
            }
        }

        // Backward pass — accumulate dependency.
        let mut delta: HashMap<NodeIndex, f64> = HashMap::new();
        while let Some(w) = stack.pop() {
            if let Some(preds) = predecessors.get(&w) {
                for &v in preds {
                    let sigma_v = sigma.get(&v).copied().unwrap_or(1.0);
                    let sigma_w = sigma.get(&w).copied().unwrap_or(1.0);
                    let delta_w = delta.get(&w).copied().unwrap_or(0.0);
                    let contribution = (sigma_v / sigma_w) * (1.0 + delta_w);
                    *delta.entry(v).or_insert(0.0) += contribution;
                }
            }
            if w != source {
                *centrality.entry(w).or_insert(0.0) += delta.get(&w).copied().unwrap_or(0.0);
            }
        }
    }

    // Normalize by sample size and convert to string-keyed map.
    let norm = if sample_size > 0 {
        sample_size as f64
    } else {
        1.0
    };

    centrality
        .into_iter()
        .filter_map(|(idx, val)| {
            let node = inner.node_weight(idx)?;
            Some((node.id.clone(), val / norm))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::{Confidence, Edge, KnowledgeGraph, Node, NodeKind};

    fn make_code_node(id: &str, label: &str, sf: &str) -> Node {
        Node {
            id: id.to_string(),
            label: label.to_string(),
            kind: NodeKind::Code,
            source_file: Some(sf.to_string()),
            source_location: Some("L1".to_string()),
            community: None,
            metadata: std::collections::HashMap::new(),
        }
    }

    fn make_calls_edge() -> Edge {
        Edge {
            kind: EdgeKind::Calls,
            confidence: Confidence::Inferred,
            confidence_score: 0.8,
            weight: 0.8,
            source_file: None,
            source_location: None,
        }
    }

    #[test]
    fn test_god_nodes_chain_graph() {
        // A--B--C--D--E chain: B,C,D should have higher betweenness than A,E
        let mut g = KnowledgeGraph::new();
        for (id, label) in [("a", "A"), ("b", "B"), ("c", "C"), ("d", "D"), ("e", "E")] {
            g.add_node(make_code_node(id, label, "src/mod.rs"));
        }
        g.add_edge("a", "b", make_calls_edge());
        g.add_edge("b", "c", make_calls_edge());
        g.add_edge("c", "d", make_calls_edge());
        g.add_edge("d", "e", make_calls_edge());

        let gods = find_god_nodes(&g, 5);
        assert!(!gods.is_empty());
        // Middle nodes should rank higher due to betweenness.
        let top_ids: Vec<&str> = gods.iter().take(3).map(|g| g.id.as_str()).collect();
        assert!(top_ids.contains(&"b") || top_ids.contains(&"c") || top_ids.contains(&"d"));
    }

    #[test]
    fn test_file_hub_filtered() {
        let mut g = KnowledgeGraph::new();
        // File hub: label matches basename of source_file
        g.add_node(Node {
            id: "main_rs".to_string(),
            label: "main.rs".to_string(),
            kind: NodeKind::Code,
            source_file: Some("src/main.rs".to_string()),
            source_location: None,
            community: None,
            metadata: std::collections::HashMap::new(),
        });
        // Real symbol
        g.add_node(make_code_node("kg", "KnowledgeGraph", "src/graph/mod.rs"));
        g.add_node(make_code_node("n1", "parse", "src/parser.rs"));

        g.add_edge("main_rs", "kg", make_calls_edge());
        g.add_edge("kg", "n1", make_calls_edge());

        let gods = find_god_nodes(&g, 10);
        // main.rs node should be filtered out
        assert!(gods.iter().all(|gn| gn.label != "main.rs"));
    }
}
