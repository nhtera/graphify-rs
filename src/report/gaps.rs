//! Gaps and hyperedge detection — isolated nodes, thin communities, ambiguity.

use crate::graph::{Confidence, EdgeKind, KnowledgeGraph};
use super::community_summary::CommunitySummary;
use std::collections::HashMap;

/// Gap analysis results.
pub struct GapAnalysis {
    pub isolated_nodes: Vec<String>,
    pub thin_communities: Vec<u32>,
    pub ambiguity_ratio: f64,
}

/// Compute gap metrics: isolated nodes, thin communities, ambiguity ratio.
pub fn compute_gaps(graph: &KnowledgeGraph, communities: &[CommunitySummary]) -> GapAnalysis {
    let mut degree: HashMap<&str, usize> = HashMap::new();
    let mut ambiguous_count = 0usize;
    let total_edges = graph.edge_count();

    for (src, tgt, edge) in graph.edges() {
        *degree.entry(src).or_default() += 1;
        *degree.entry(tgt).or_default() += 1;
        if edge.confidence == Confidence::Ambiguous {
            ambiguous_count += 1;
        }
    }

    let mut isolated_nodes: Vec<String> = graph
        .node_ids()
        .into_iter()
        .filter(|id| *degree.get(id).unwrap_or(&0) <= 1)
        .map(|s| s.to_string())
        .collect();
    isolated_nodes.sort();

    let thin_communities: Vec<u32> = communities
        .iter()
        .filter(|c| c.size < 3)
        .map(|c| c.id)
        .collect();

    let ambiguity_ratio = if total_edges > 0 {
        ambiguous_count as f64 / total_edges as f64
    } else {
        0.0
    };

    GapAnalysis {
        isolated_nodes,
        thin_communities,
        ambiguity_ratio,
    }
}

/// Find hyperedge patterns: nodes connected by 3+ edges of the same kind to a common target.
pub fn find_hyperedges(graph: &KnowledgeGraph) -> Vec<(String, Vec<String>, EdgeKind)> {
    let mut target_groups: HashMap<(&str, &EdgeKind), Vec<&str>> = HashMap::new();

    for (src, tgt, edge) in graph.edges() {
        target_groups
            .entry((tgt, &edge.kind))
            .or_default()
            .push(src);
    }

    let mut results: Vec<(String, Vec<String>, EdgeKind)> = target_groups
        .into_iter()
        .filter(|(_, sources)| sources.len() >= 3)
        .map(|((target, kind), mut sources)| {
            sources.sort();
            (
                target.to_string(),
                sources.iter().map(|s| s.to_string()).collect(),
                kind.clone(),
            )
        })
        .collect();

    results.sort_by(|a, b| a.0.cmp(&b.0));
    results
}
