//! Inspect command — rich node inspection with stats, confidence distribution,
//! top connections, and multiple output formats (tree, json, table).

use super::query_explain::{explain_node, EdgeEntry, NodeExplanation};
use super::query_resolve::{Ambiguous, NodeLookup};
use crate::graph::KnowledgeGraph;
use serde::Serialize;
use std::collections::BTreeMap;

/// Confidence distribution stats for a node's edges.
#[derive(Serialize)]
pub struct ConfidenceStats {
    pub extracted: usize,
    pub inferred: usize,
    pub ambiguous: usize,
    pub avg_score: f64,
}

/// A top connection by confidence score.
#[derive(Serialize)]
pub struct TopConnection {
    pub label: String,
    pub kind: String,
    pub direction: &'static str,
    pub score: f64,
}

/// Full inspection result with enriched stats beyond NodeExplanation.
#[derive(Serialize)]
pub struct InspectResult {
    pub id: String,
    pub label: String,
    pub kind: String,
    pub source_file: Option<String>,
    pub source_location: Option<String>,
    pub community: Option<u32>,
    pub community_label: Option<String>,
    pub hyperedge_count: usize,
    pub total_edges: usize,
    pub confidence: ConfidenceStats,
    pub top_connections: Vec<TopConnection>,
    pub outgoing: BTreeMap<String, Vec<EdgeSummary>>,
    pub incoming: BTreeMap<String, Vec<EdgeSummary>>,
}

/// Simplified edge entry for serialization.
#[derive(Serialize)]
pub struct EdgeSummary {
    pub node_label: String,
    pub confidence: String,
    pub score: f64,
}

/// Inspect a node — returns enriched result with stats and formatted data.
/// Errors with `Ambiguous` when the name matches several nodes.
pub fn inspect_node(
    graph: &KnowledgeGraph,
    lookup: &NodeLookup,
    label: &str,
    file: Option<&str>,
) -> Result<Option<InspectResult>, Ambiguous> {
    Ok(explain_node(graph, lookup, label, file)?.map(|e| inspect_explanation(graph, e)))
}

fn inspect_explanation(graph: &KnowledgeGraph, explanation: NodeExplanation) -> InspectResult {

    let community_label = explanation
        .community
        .and_then(|c| graph.community_labels.get(&c).cloned());

    // Count hyperedges this node participates in.
    let hyperedge_count = graph
        .hyperedges()
        .iter()
        .filter(|h| h.node_ids.contains(&explanation.id))
        .count();

    // Collect all edges for stats.
    let all_edges: Vec<(&str, &EdgeEntry)> = explanation
        .outgoing
        .iter()
        .flat_map(|(kind, entries)| entries.iter().map(move |e| (kind.as_str(), e)))
        .chain(
            explanation
                .incoming
                .iter()
                .flat_map(|(kind, entries)| entries.iter().map(move |e| (kind.as_str(), e))),
        )
        .collect();

    let total_edges = all_edges.len();
    let confidence = calculate_confidence_stats(&all_edges);

    // Top 5 connections by score.
    let top_connections = build_top_connections(&explanation, 5);

    // Build serializable edge maps.
    let outgoing = explanation
        .outgoing
        .iter()
        .map(|(kind, entries)| {
            let summaries = entries
                .iter()
                .map(|e| EdgeSummary {
                    node_label: e.node_label.clone(),
                    confidence: e.confidence.clone(),
                    score: e.score,
                })
                .collect();
            (kind.clone(), summaries)
        })
        .collect();

    let incoming = explanation
        .incoming
        .iter()
        .map(|(kind, entries)| {
            let summaries = entries
                .iter()
                .map(|e| EdgeSummary {
                    node_label: e.node_label.clone(),
                    confidence: e.confidence.clone(),
                    score: e.score,
                })
                .collect();
            (kind.clone(), summaries)
        })
        .collect();

    InspectResult {
        id: explanation.id,
        label: explanation.label,
        kind: explanation.kind,
        source_file: explanation.source_file,
        source_location: explanation.source_location,
        community: explanation.community,
        community_label,
        hyperedge_count,
        total_edges,
        confidence,
        top_connections,
        outgoing,
        incoming,
    }
}

fn calculate_confidence_stats(edges: &[(&str, &EdgeEntry)]) -> ConfidenceStats {
    let mut extracted = 0usize;
    let mut inferred = 0usize;
    let mut ambiguous = 0usize;
    let mut total_score = 0.0f64;

    for (_, e) in edges {
        match e.confidence.as_str() {
            "Extracted" => extracted += 1,
            "Inferred" => inferred += 1,
            _ => ambiguous += 1,
        }
        total_score += e.score;
    }

    let avg_score = if edges.is_empty() {
        0.0
    } else {
        total_score / edges.len() as f64
    };

    ConfidenceStats {
        extracted,
        inferred,
        ambiguous,
        avg_score,
    }
}

fn build_top_connections(explanation: &NodeExplanation, limit: usize) -> Vec<TopConnection> {
    let mut all: Vec<TopConnection> = Vec::new();

    for (kind, entries) in &explanation.outgoing {
        for e in entries {
            all.push(TopConnection {
                label: e.node_label.clone(),
                kind: kind.clone(),
                direction: "\u{2192}",
                score: e.score,
            });
        }
    }
    for (kind, entries) in &explanation.incoming {
        for e in entries {
            all.push(TopConnection {
                label: e.node_label.clone(),
                kind: kind.clone(),
                direction: "\u{2190}",
                score: e.score,
            });
        }
    }

    all.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
    all.truncate(limit);
    all
}

// --- Output formatters ---

/// Tree format (default) — rich ASCII box with stats and grouped edges.
pub fn format_inspect_tree(result: &InspectResult) -> String {
    let mut lines = Vec::new();
    let header_w = 44;

    // Header box.
    lines.push(format!("\u{2554}{}\u{2557}", "\u{2550}".repeat(header_w)));
    lines.push(format!(
        "\u{2551}  {} [{}]{}  \u{2551}",
        result.label,
        result.kind,
        " ".repeat(
            header_w
                .saturating_sub(result.label.len() + result.kind.len() + 7)
        )
    ));

    let loc_line = format!(
        "{}  \u{00B7}  Community {}",
        result
            .source_file
            .as_deref()
            .unwrap_or("(no file)"),
        result
            .community
            .map(|c| c.to_string())
            .unwrap_or_else(|| "?".to_string())
    );
    lines.push(format!(
        "\u{2551}  {}{}\u{2551}",
        loc_line,
        " ".repeat(header_w.saturating_sub(loc_line.len() + 2))
    ));

    if let Some(ref cl) = result.community_label {
        let label_line = format!("\"{cl}\"");
        lines.push(format!(
            "\u{2551}  {}{}\u{2551}",
            label_line,
            " ".repeat(header_w.saturating_sub(label_line.len() + 2))
        ));
    }
    lines.push(format!("\u{255A}{}\u{255D}", "\u{2550}".repeat(header_w)));

    // Stats.
    lines.push(String::new());
    lines.push(format!(
        "  Stats: {} edges ({} extracted, {} inferred, {} ambiguous)",
        result.total_edges,
        result.confidence.extracted,
        result.confidence.inferred,
        result.confidence.ambiguous
    ));
    lines.push(format!(
        "         avg confidence: {:.0}%  \u{00B7}  {} hyperedges",
        result.confidence.avg_score * 100.0,
        result.hyperedge_count
    ));

    // Top connections.
    if !result.top_connections.is_empty() {
        lines.push(String::new());
        lines.push("  Top connections:".to_string());
        for tc in &result.top_connections {
            lines.push(format!(
                "    {} {:<20} [{:<12}] {:.0}%",
                tc.direction,
                tc.label,
                tc.kind,
                tc.score * 100.0
            ));
        }
    }

    // Grouped edges.
    if !result.outgoing.is_empty() {
        lines.push(String::new());
        let out_count: usize = result.outgoing.values().map(|v| v.len()).sum();
        lines.push(format!("  Outgoing ({out_count}):"));
        for (kind, entries) in &result.outgoing {
            let labels: Vec<&str> = entries.iter().take(8).map(|e| e.node_label.as_str()).collect();
            let suffix = if entries.len() > 8 {
                format!(" ... +{}", entries.len() - 8)
            } else {
                String::new()
            };
            lines.push(format!("    [{kind}] {}{suffix}", labels.join(", ")));
        }
    }

    if !result.incoming.is_empty() {
        lines.push(String::new());
        let in_count: usize = result.incoming.values().map(|v| v.len()).sum();
        lines.push(format!("  Incoming ({in_count}):"));
        for (kind, entries) in &result.incoming {
            let labels: Vec<&str> = entries.iter().take(8).map(|e| e.node_label.as_str()).collect();
            let suffix = if entries.len() > 8 {
                format!(" ... +{}", entries.len() - 8)
            } else {
                String::new()
            };
            lines.push(format!("    [{kind}] {}{suffix}", labels.join(", ")));
        }
    }

    lines.join("\n")
}

/// JSON format — valid JSON for piping to jq.
pub fn format_inspect_json(result: &InspectResult) -> String {
    serde_json::to_string_pretty(result).unwrap_or_else(|_| "{}".to_string())
}

/// Table format — aligned edge table.
pub fn format_inspect_table(result: &InspectResult) -> String {
    let mut lines = Vec::new();

    lines.push(format!(
        "{:<10} | {:<14} | {:<20} | {:<10} | {:>5}",
        "Direction", "Kind", "Target", "Confidence", "Score"
    ));
    lines.push(format!(
        "{}\u{253C}{}\u{253C}{}\u{253C}{}\u{253C}{}",
        "\u{2500}".repeat(11),
        "\u{2500}".repeat(16),
        "\u{2500}".repeat(22),
        "\u{2500}".repeat(12),
        "\u{2500}".repeat(6)
    ));

    for (kind, entries) in &result.outgoing {
        for e in entries {
            lines.push(format!(
                "\u{2192}          | {:<14} | {:<20} | {:<10} | {:>5.2}",
                kind, e.node_label, e.confidence, e.score
            ));
        }
    }
    for (kind, entries) in &result.incoming {
        for e in entries {
            lines.push(format!(
                "\u{2190}          | {:<14} | {:<20} | {:<10} | {:>5.2}",
                kind, e.node_label, e.confidence, e.score
            ));
        }
    }

    lines.join("\n")
}
