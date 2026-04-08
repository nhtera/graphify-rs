//! Node search — case-insensitive keyword matching on label + source_file,
//! plus shared node resolution by ID or label.

use crate::graph::{KnowledgeGraph, Node};
use petgraph::stable_graph::NodeIndex;

/// Max seed nodes to return from search (avoids wasted traversal on broad queries).
const MAX_SEEDS: usize = 10;

/// Search nodes by case-insensitive keyword match on label + source_file.
/// Returns top-K node indices sorted by match score (descending).
pub fn search_nodes(graph: &KnowledgeGraph, query: &str) -> Vec<NodeIndex> {
    let keywords: Vec<String> = query
        .to_lowercase()
        .split_whitespace()
        .map(String::from)
        .collect();

    if keywords.is_empty() {
        return vec![];
    }

    let mut scored: Vec<(NodeIndex, f64)> = graph
        .node_indices()
        .into_iter()
        .filter_map(|idx| {
            let node = graph.inner().node_weight(idx)?;
            let score = score_node(node, &keywords);
            if score > 0.0 { Some((idx, score)) } else { None }
        })
        .collect();

    scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    scored.truncate(MAX_SEEDS);
    scored.into_iter().map(|(idx, _)| idx).collect()
}

/// Score a node against query keywords.
/// Full label match = 1.0 per keyword, partial substring = 0.5 per keyword.
fn score_node(node: &Node, keywords: &[String]) -> f64 {
    let label = node.label.to_lowercase();
    let source = node
        .source_file
        .as_deref()
        .unwrap_or("")
        .to_lowercase();
    let haystack = format!("{label} {source}");

    let mut score = 0.0;
    for kw in keywords {
        if label == *kw || source == *kw {
            score += 1.0;
        } else if haystack.contains(kw.as_str()) {
            score += 0.5;
        }
    }
    score
}

/// Resolve a node by exact ID or case-insensitive label match.
/// Shared by path and explain subcommands.
pub fn resolve_node(graph: &KnowledgeGraph, name: &str) -> Option<NodeIndex> {
    // Try exact ID first.
    if let Some(idx) = graph.get_node_index(name) {
        return Some(idx);
    }

    // Case-insensitive label match.
    let lower = name.to_lowercase();
    for idx in graph.node_indices() {
        if let Some(node) = graph.inner().node_weight(idx) {
            if node.label.to_lowercase() == lower || node.id.to_lowercase() == lower {
                return Some(idx);
            }
        }
    }
    None
}
