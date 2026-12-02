//! Why command — explain the relationship between two nodes in human-readable narrative.
//!
//! Combines direct edge lookup, shortest path, and common neighbor analysis
//! to answer "how are these two things related?"

use super::query_path::shortest_path_between;
use super::query_resolve::{resolve_one, Ambiguous, NodeLookup};
use crate::graph::KnowledgeGraph;
use petgraph::stable_graph::NodeIndex;
use petgraph::Direction;
use std::collections::HashSet;

/// A direct edge between the two queried nodes.
pub struct DirectEdge {
    pub kind: String,
    pub direction: &'static str,
    pub confidence: String,
    pub score: f64,
}

/// Summary of the shortest path when no direct edge exists.
pub struct PathSummary {
    pub hops: usize,
    pub narrative: String,
    pub intermediaries: Vec<String>,
}

/// Full result of a "why" analysis between two nodes.
pub struct WhyResult {
    pub from_label: String,
    pub to_label: String,
    pub from_community: Option<u32>,
    pub to_community: Option<u32>,
    pub from_community_label: Option<String>,
    pub to_community_label: Option<String>,
    pub direct_edges: Vec<DirectEdge>,
    pub path: Option<PathSummary>,
    pub common_neighbors: Vec<String>,
    pub same_community: bool,
}

/// Analyze the relationship between two nodes.
/// Errors with `Ambiguous` when either endpoint matches several nodes.
pub fn explain_why(
    graph: &KnowledgeGraph,
    lookup: &NodeLookup,
    from: &str,
    to: &str,
    from_file: Option<&str>,
    to_file: Option<&str>,
) -> Result<Option<WhyResult>, Ambiguous> {
    let (Some(from_idx), Some(to_idx)) = (
        resolve_one(graph, lookup, from, from_file)?,
        resolve_one(graph, lookup, to, to_file)?,
    ) else {
        return Ok(None);
    };
    Ok(why_between(graph, from_idx, to_idx))
}

fn why_between(graph: &KnowledgeGraph, from_idx: NodeIndex, to_idx: NodeIndex) -> Option<WhyResult> {

    let inner = graph.inner();
    let from_node = inner.node_weight(from_idx)?;
    let to_node = inner.node_weight(to_idx)?;

    let from_label = from_node.label.clone();
    let to_label = to_node.label.clone();
    let from_community = from_node.community;
    let to_community = to_node.community;

    let from_community_label = from_community.and_then(|c| graph.community_labels.get(&c).cloned());
    let to_community_label = to_community.and_then(|c| graph.community_labels.get(&c).cloned());

    let same_community = match (from_community, to_community) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    };

    // Check direct edges in both directions.
    let mut direct_edges = Vec::new();
    for edge_ref in inner.edges_connecting(from_idx, to_idx) {
        let e = edge_ref.weight();
        direct_edges.push(DirectEdge {
            kind: format!("{:?}", e.kind),
            direction: "\u{2192}",
            confidence: format!("{:?}", e.confidence),
            score: e.confidence_score,
        });
    }
    for edge_ref in inner.edges_connecting(to_idx, from_idx) {
        let e = edge_ref.weight();
        direct_edges.push(DirectEdge {
            kind: format!("{:?}", e.kind),
            direction: "\u{2190}",
            confidence: format!("{:?}", e.confidence),
            score: e.confidence_score,
        });
    }

    // Shortest path (only useful if no direct edge).
    let path = if direct_edges.is_empty() {
        shortest_path_between(graph, from_idx, to_idx).map(|pr| {
            let intermediaries: Vec<String> = pr
                .nodes
                .iter()
                .skip(1)
                .take(pr.nodes.len().saturating_sub(2))
                .filter_map(|id| graph.get_node(id).map(|n| n.label.clone()))
                .collect();

            // Build narrative: "A -> calls -> X -> imports -> B"
            let mut narrative = from_label.clone();
            for (i, node_id) in pr.nodes.iter().skip(1).enumerate() {
                if let Some(edge) = pr.edges.get(i) {
                    narrative.push_str(&format!(" \u{2192} {} \u{2192} ", edge.2));
                }
                let label = graph
                    .get_node(node_id)
                    .map(|n| n.label.as_str())
                    .unwrap_or(node_id);
                narrative.push_str(label);
            }

            PathSummary {
                hops: pr.edges.len(),
                narrative,
                intermediaries,
            }
        })
    } else {
        None
    };

    // Common neighbors: intersection of undirected neighbors.
    let from_neighbors: HashSet<_> = inner
        .neighbors_directed(from_idx, Direction::Outgoing)
        .chain(inner.neighbors_directed(from_idx, Direction::Incoming))
        .collect();
    let to_neighbors: HashSet<_> = inner
        .neighbors_directed(to_idx, Direction::Outgoing)
        .chain(inner.neighbors_directed(to_idx, Direction::Incoming))
        .collect();

    let common_neighbors: Vec<String> = from_neighbors
        .intersection(&to_neighbors)
        .filter_map(|&idx| inner.node_weight(idx).map(|n| n.label.clone()))
        .collect();

    Some(WhyResult {
        from_label,
        to_label,
        from_community,
        to_community,
        from_community_label,
        to_community_label,
        direct_edges,
        path,
        common_neighbors,
        same_community,
    })
}

/// Format a WhyResult as human-readable output.
pub fn format_why(result: &WhyResult) -> String {
    let mut lines = Vec::new();

    lines.push(format!(
        "Why: {} \u{2194} {}",
        result.from_label, result.to_label
    ));
    lines.push(String::new());

    // Direct edges.
    if !result.direct_edges.is_empty() {
        lines.push("  Direct relationship:".to_string());
        for edge in &result.direct_edges {
            lines.push(format!(
                "    {} \u{2500}\u{2500}[{}]\u{2500}\u{2500}{} {}",
                if edge.direction == "\u{2192}" {
                    &result.from_label
                } else {
                    &result.to_label
                },
                edge.kind,
                edge.direction,
                if edge.direction == "\u{2192}" {
                    &result.to_label
                } else {
                    &result.from_label
                },
            ));
            lines.push(format!(
                "    Confidence: {} ({:.0}%)",
                edge.confidence,
                edge.score * 100.0
            ));
        }
    } else if let Some(ref path) = result.path {
        lines.push("  No direct edge found.".to_string());
        lines.push(String::new());
        lines.push(format!(
            "  Shortest path ({} hop{}):",
            path.hops,
            if path.hops == 1 { "" } else { "s" }
        ));
        lines.push(format!("    {}", path.narrative));
    } else {
        lines.push("  No path found \u{2014} these nodes are disconnected.".to_string());
    }

    // Community context.
    lines.push(String::new());
    if result.same_community {
        let comm_id = result.from_community.unwrap_or(0);
        let label_str = result
            .from_community_label
            .as_deref()
            .map(|l| format!(" \u{2014} \"{l}\""))
            .unwrap_or_default();
        lines.push(format!(
            "  Same community: Yes (community {comm_id}{label_str})"
        ));
    } else {
        match (result.from_community, result.to_community) {
            (Some(a), Some(b)) => {
                let a_label = result
                    .from_community_label
                    .as_deref()
                    .map(|l| format!(" (\"{l}\")"))
                    .unwrap_or_default();
                let b_label = result
                    .to_community_label
                    .as_deref()
                    .map(|l| format!(" (\"{l}\")"))
                    .unwrap_or_default();
                lines.push("  Different communities:".to_string());
                lines.push(format!(
                    "    {}: community {a}{a_label}",
                    result.from_label
                ));
                lines.push(format!(
                    "    {}: community {b}{b_label}",
                    result.to_label
                ));
            }
            _ => {
                lines.push("  Community info not available.".to_string());
            }
        }
    }

    // Common neighbors.
    lines.push(format!(
        "  Common neighbors: {}",
        result.common_neighbors.len()
    ));
    if !result.common_neighbors.is_empty() {
        let display: Vec<&str> = result.common_neighbors.iter().take(10).map(|s| s.as_str()).collect();
        lines.push(format!("    {}", display.join(", ")));
        if result.common_neighbors.len() > 10 {
            lines.push(format!(
                "    ... and {} more",
                result.common_neighbors.len() - 10
            ));
        }
    }

    // Suggestion for disconnected nodes.
    if result.direct_edges.is_empty() && result.path.is_none() {
        lines.push(String::new());
        lines.push(
            "  Suggestion: These may be related through an undiscovered concept.".to_string(),
        );
        lines.push(
            "  Run `graphify-rs build` with LLM extraction to find semantic connections."
                .to_string(),
        );
    }

    lines.join("\n")
}
