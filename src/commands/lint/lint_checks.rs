//! Lint checks — dangling edges, schema, isolated nodes, thin communities, ambiguity.

use crate::graph::{Confidence, KnowledgeGraph};
use petgraph::Direction;
use std::collections::HashMap;

use super::{LintIssue, Severity};

/// Count edges in raw JSON (before petgraph drops invalid ones).
pub fn count_raw_edges(path: &std::path::Path) -> anyhow::Result<usize> {
    #[derive(serde::Deserialize)]
    struct RawGraph {
        #[allow(dead_code)]
        nodes: Vec<serde_json::Value>,
        edges: Vec<serde_json::Value>,
    }
    let content = std::fs::read_to_string(path)?;
    let raw: RawGraph = serde_json::from_str(&content)?;
    Ok(raw.edges.len())
}

/// Report dangling edges (raw JSON had more edges than loaded graph).
pub fn check_dangling_edges(dangling_count: usize, issues: &mut Vec<LintIssue>) {
    if dangling_count > 0 {
        issues.push(LintIssue {
            severity: Severity::Error,
            message: format!(
                "{dangling_count} dangling edge(s) referencing non-existent nodes"
            ),
            fixable: true,
        });
    }
}

/// Validate node id/label non-empty and edge confidence_score in range.
pub fn check_schema(graph: &KnowledgeGraph, issues: &mut Vec<LintIssue>) {
    let inner = graph.inner();
    for node in inner.node_weights() {
        if node.id.is_empty() {
            issues.push(LintIssue {
                severity: Severity::Error,
                message: "Node with empty id found".to_string(),
                fixable: false,
            });
        }
        if node.label.is_empty() {
            issues.push(LintIssue {
                severity: Severity::Error,
                message: format!("Node '{}' has empty label", node.id),
                fixable: false,
            });
        }
    }
    for (src, tgt, edge) in graph.edges() {
        if !(0.0..=1.0).contains(&edge.confidence_score) {
            issues.push(LintIssue {
                severity: Severity::Error,
                message: format!(
                    "Edge '{src}' -> '{tgt}' has invalid confidence_score: {}",
                    edge.confidence_score
                ),
                fixable: false,
            });
        }
    }
}

/// Find nodes with zero edges (both in and out).
pub fn find_isolated_nodes(graph: &KnowledgeGraph) -> Vec<String> {
    let inner = graph.inner();
    let mut isolated = Vec::new();
    for idx in inner.node_indices() {
        let degree = inner.edges_directed(idx, Direction::Incoming).count()
            + inner.edges_directed(idx, Direction::Outgoing).count();
        if degree == 0
            && let Some(node) = inner.node_weight(idx)
        {
            isolated.push(node.id.clone());
        }
    }
    isolated
}

/// Flag communities with fewer than 3 nodes.
pub fn check_thin_communities(graph: &KnowledgeGraph, issues: &mut Vec<LintIssue>) {
    let inner = graph.inner();
    let mut counts: HashMap<u32, usize> = HashMap::new();
    for node in inner.node_weights() {
        if let Some(c) = node.community {
            *counts.entry(c).or_insert(0) += 1;
        }
    }
    let mut thin: Vec<_> = counts.iter().filter(|(_, c)| **c < 3).collect();
    thin.sort_by_key(|(id, _)| **id);
    for (comm_id, count) in &thin {
        issues.push(LintIssue {
            severity: Severity::Warn,
            message: format!(
                "Community {} has only {} node(s) — consider merging",
                comm_id, count
            ),
            fixable: false,
        });
    }
}

/// Warn if > 20% of edges have AMBIGUOUS confidence.
pub fn check_ambiguity(graph: &KnowledgeGraph, issues: &mut Vec<LintIssue>) {
    let total = graph.edge_count();
    if total == 0 {
        return;
    }
    let ambiguous = graph
        .edges()
        .iter()
        .filter(|(_, _, e)| e.confidence == Confidence::Ambiguous)
        .count();
    let pct = (ambiguous as f64 / total as f64) * 100.0;
    if pct > 20.0 {
        issues.push(LintIssue {
            severity: Severity::Warn,
            message: format!("High ambiguity: {pct:.0}% of edges are AMBIGUOUS"),
            fixable: false,
        });
    }
}
