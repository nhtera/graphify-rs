//! Explain command — full node details + incident edges grouped by relation type.

use super::query_resolve::{resolve_nodes, resolve_one, Ambiguous, NodeLookup, Resolution};
use crate::graph::KnowledgeGraph;
use petgraph::stable_graph::NodeIndex;
use petgraph::Direction;
use std::collections::BTreeMap;

/// Full explanation of a node: details + all incident edges grouped by kind.
pub struct NodeExplanation {
    pub id: String,
    pub label: String,
    pub kind: String,
    pub source_file: Option<String>,
    pub source_location: Option<String>,
    pub community: Option<u32>,
    pub metadata: Vec<(String, String)>,
    /// Outgoing edges grouped by EdgeKind name.
    pub outgoing: BTreeMap<String, Vec<EdgeEntry>>,
    /// Incoming edges grouped by EdgeKind name.
    pub incoming: BTreeMap<String, Vec<EdgeEntry>>,
}

/// A single edge entry in the explanation.
pub struct EdgeEntry {
    pub node_id: String,
    pub node_label: String,
    pub confidence: String,
    pub score: f64,
    pub weight: f64,
}

/// Explain a node by label or ID — returns full details + all incident edges.
/// Errors with `Ambiguous` when the name matches several nodes.
pub fn explain_node(
    graph: &KnowledgeGraph,
    lookup: &NodeLookup,
    name: &str,
    file: Option<&str>,
) -> Result<Option<NodeExplanation>, Ambiguous> {
    Ok(resolve_one(graph, lookup, name, file)?.and_then(|idx| explain_index(graph, idx)))
}

/// Explain every node matching `name` (used by `explain --all`).
pub fn explain_all(
    graph: &KnowledgeGraph,
    lookup: &NodeLookup,
    name: &str,
    file: Option<&str>,
) -> Vec<NodeExplanation> {
    match resolve_nodes(graph, lookup, name, file) {
        Resolution::Unique(i) => vec![i],
        Resolution::Ambiguous(v) => v,
        Resolution::NotFound => vec![],
    }
    .into_iter()
    .filter_map(|i| explain_index(graph, i))
    .collect()
}

/// Explain a specific node by index.
pub fn explain_index(graph: &KnowledgeGraph, idx: NodeIndex) -> Option<NodeExplanation> {
    let node = graph.inner().node_weight(idx)?;

    let inner = graph.inner();

    // Collect outgoing edges grouped by kind.
    let mut outgoing: BTreeMap<String, Vec<EdgeEntry>> = BTreeMap::new();
    for neighbor in inner.neighbors_directed(idx, Direction::Outgoing) {
        if let Some(edge_idx) = inner.find_edge(idx, neighbor) {
            if let Some(edge) = inner.edge_weight(edge_idx) {
                let target = inner.node_weight(neighbor)?;
                let kind_name = format!("{:?}", edge.kind);
                outgoing.entry(kind_name).or_default().push(EdgeEntry {
                    node_id: target.id.clone(),
                    node_label: target.label.clone(),
                    confidence: format!("{:?}", edge.confidence),
                    score: edge.confidence_score,
                    weight: edge.weight,
                });
            }
        }
    }

    // Collect incoming edges grouped by kind.
    let mut incoming: BTreeMap<String, Vec<EdgeEntry>> = BTreeMap::new();
    for neighbor in inner.neighbors_directed(idx, Direction::Incoming) {
        if let Some(edge_idx) = inner.find_edge(neighbor, idx) {
            if let Some(edge) = inner.edge_weight(edge_idx) {
                let source = inner.node_weight(neighbor)?;
                let kind_name = format!("{:?}", edge.kind);
                incoming.entry(kind_name).or_default().push(EdgeEntry {
                    node_id: source.id.clone(),
                    node_label: source.label.clone(),
                    confidence: format!("{:?}", edge.confidence),
                    score: edge.confidence_score,
                    weight: edge.weight,
                });
            }
        }
    }

    let metadata: Vec<(String, String)> = node
        .metadata
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();

    Some(NodeExplanation {
        id: node.id.clone(),
        label: node.label.clone(),
        kind: format!("{:?}", node.kind),
        source_file: node.source_file.clone(),
        source_location: node.source_location.clone(),
        community: node.community,
        metadata,
        outgoing,
        incoming,
    })
}

/// Format a NodeExplanation as a human-readable string.
pub fn format_explanation(exp: &NodeExplanation) -> String {
    let mut lines = Vec::new();

    lines.push(format!("=== {} ===", exp.label));
    lines.push(format!("  ID:       {}", exp.id));
    lines.push(format!("  Kind:     {}", exp.kind));
    if let Some(ref f) = exp.source_file {
        lines.push(format!("  File:     {f}"));
    }
    if let Some(ref loc) = exp.source_location {
        lines.push(format!("  Location: {loc}"));
    }
    if let Some(c) = exp.community {
        lines.push(format!("  Community: {c}"));
    }
    for (k, v) in &exp.metadata {
        lines.push(format!("  {k}: {v}"));
    }

    if !exp.outgoing.is_empty() {
        lines.push(String::new());
        lines.push("Outgoing edges:".to_string());
        for (kind, entries) in &exp.outgoing {
            lines.push(format!("  [{kind}]"));
            for e in entries {
                lines.push(format!(
                    "    → {} ({}, {:.0}%, w={:.2})",
                    e.node_label,
                    e.confidence,
                    e.score * 100.0,
                    e.weight
                ));
            }
        }
    }

    if !exp.incoming.is_empty() {
        lines.push(String::new());
        lines.push("Incoming edges:".to_string());
        for (kind, entries) in &exp.incoming {
            lines.push(format!("  [{kind}]"));
            for e in entries {
                lines.push(format!(
                    "    ← {} ({}, {:.0}%, w={:.2})",
                    e.node_label,
                    e.confidence,
                    e.score * 100.0,
                    e.weight
                ));
            }
        }
    }

    if exp.outgoing.is_empty() && exp.incoming.is_empty() {
        lines.push(String::new());
        lines.push("No edges connected to this node.".to_string());
    }

    lines.join("\n")
}
