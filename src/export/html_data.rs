//! HTML export data builders — node/edge JSON, stats, and utility functions.
//!
//! Builds the vis.js-compatible JSON arrays and computes graph statistics
//! for the HTML visualization template.

use crate::graph::{Confidence, KnowledgeGraph};
use std::collections::HashMap;

/// 10-color dark-theme community palette (shared with template for legend).
pub const COMMUNITY_PALETTE: &[&str] = &[
    "#4e79a7", "#f28e2b", "#e15759", "#76b7b2", "#59a14f",
    "#edc948", "#b07aa1", "#ff9da7", "#9c755f", "#bab0ac",
];

/// Maximum nodes before truncation.
pub const MAX_NODES_FOR_HTML: usize = 5000;

/// Computed graph statistics for the stats panel.
pub struct GraphStats {
    pub node_count: usize,
    pub edge_count: usize,
    pub community_count: usize,
    pub extracted_count: usize,
    pub inferred_count: usize,
    pub ambiguous_count: usize,
    pub truncated_from: Option<usize>,
}

/// Compute graph statistics for the stats panel.
/// Only counts edges between visible (non-truncated) nodes.
pub fn compute_stats(graph: &KnowledgeGraph, ids: &[&str], truncated_from: Option<usize>) -> GraphStats {
    let id_set: std::collections::HashSet<&str> = ids.iter().copied().collect();

    let mut communities = std::collections::HashSet::new();
    for &id in ids {
        if let Some(node) = graph.get_node(id) {
            if let Some(c) = node.community {
                communities.insert(c);
            }
        }
    }

    let mut extracted = 0usize;
    let mut inferred = 0usize;
    let mut ambiguous = 0usize;
    let mut visible_edge_count = 0usize;
    for (src, tgt, edge) in graph.edges() {
        if !id_set.contains(src) || !id_set.contains(tgt) {
            continue;
        }
        visible_edge_count += 1;
        match edge.confidence {
            Confidence::Extracted => extracted += 1,
            Confidence::Inferred => inferred += 1,
            Confidence::Ambiguous => ambiguous += 1,
        }
    }

    GraphStats {
        node_count: ids.len(),
        edge_count: visible_edge_count,
        community_count: communities.len(),
        extracted_count: extracted,
        inferred_count: inferred,
        ambiguous_count: ambiguous,
        truncated_from,
    }
}

/// Build vis.js nodes JSON array with degree-based sizing.
pub fn build_nodes_json(graph: &KnowledgeGraph, ids: &[&str]) -> String {
    // Pre-compute degree for each node.
    let degree_map = compute_degrees(graph, ids);
    let max_degree = degree_map.values().copied().max().unwrap_or(1).max(1);

    let mut items: Vec<String> = Vec::with_capacity(ids.len());
    for &id in ids {
        let node = match graph.get_node(id) {
            Some(n) => n,
            None => continue,
        };

        let color = node
            .community
            .map(|c| COMMUNITY_PALETTE[c as usize % COMMUNITY_PALETTE.len()])
            .unwrap_or("#888888");

        let kind = format!("{:?}", node.kind);
        let comm = node
            .community
            .map(|c| c.to_string())
            .unwrap_or_else(|| "none".into());

        let degree = degree_map.get(id).copied().unwrap_or(0);
        // Scale node size: min 10, max 40, proportional to degree.
        let size = 10 + (30.0 * degree as f64 / max_degree as f64) as u32;

        let meta_json = build_node_metadata_json(node, &kind, &comm, degree);
        let label_esc = json_escape(&node.label);
        let id_esc = json_escape(id);

        items.push(format!(
            r#"{{"id":"{id_esc}","label":"{label_esc}","color":"{color}","size":{size},"community":{comm_val},"kind":"{kind}","degree":{degree},{meta_json}}}"#,
            comm_val = node.community.map(|c| c.to_string()).unwrap_or_else(|| "null".into()),
        ));
    }
    format!("[{}]", items.join(","))
}

/// Build per-node metadata JSON fragment for the info panel.
fn build_node_metadata_json(
    node: &crate::graph::Node,
    kind: &str,
    comm: &str,
    degree: usize,
) -> String {
    let source = node
        .source_file
        .as_deref()
        .unwrap_or("unknown");
    let loc = node
        .source_location
        .as_deref()
        .unwrap_or("");
    let title = format!("Kind: {kind} | Community: {comm} | Degree: {degree}");
    format!(
        r#""title":"{}","sourceFile":"{}","sourceLoc":"{}""#,
        json_escape(&title),
        json_escape(source),
        json_escape(loc),
    )
}

/// Compute degree (in + out) for each node.
fn compute_degrees(graph: &KnowledgeGraph, ids: &[&str]) -> HashMap<String, usize> {
    let id_set: std::collections::HashSet<&str> = ids.iter().copied().collect();
    let mut degrees: HashMap<String, usize> = HashMap::new();

    for (src, tgt, _) in graph.edges() {
        if id_set.contains(src) {
            *degrees.entry(src.to_string()).or_insert(0) += 1;
        }
        if id_set.contains(tgt) {
            *degrees.entry(tgt.to_string()).or_insert(0) += 1;
        }
    }
    degrees
}

/// Build vis.js edges JSON array with confidence-based styling.
pub fn build_edges_json(graph: &KnowledgeGraph, ids: &[&str]) -> String {
    let id_set: std::collections::HashSet<&str> = ids.iter().copied().collect();
    let mut items: Vec<String> = Vec::new();

    for (src, tgt, edge) in graph.edges() {
        if !id_set.contains(src) || !id_set.contains(tgt) {
            continue;
        }

        let label = format!("{:?}", edge.kind);
        let src_esc = json_escape(src);
        let tgt_esc = json_escape(tgt);
        let label_esc = json_escape(&label);

        // Edge styling by confidence level.
        let (dashes, width) = match edge.confidence {
            Confidence::Extracted => ("false", 2),
            Confidence::Inferred => ("[5,5]", 1),
            Confidence::Ambiguous => ("[2,2]", 1),
        };
        let confidence_label = format!("{:?}", edge.confidence);

        items.push(format!(
            r#"{{"from":"{src_esc}","to":"{tgt_esc}","label":"{label_esc}","dashes":{dashes},"width":{width},"confidence":"{confidence_label}","score":{score:.2}}}"#,
            score = edge.confidence_score,
        ));
    }
    format!("[{}]", items.join(","))
}

/// Build community legend data as JSON array for the legend panel.
pub fn build_legend_json(graph: &KnowledgeGraph, ids: &[&str]) -> String {
    let mut comm_counts: HashMap<u32, usize> = HashMap::new();
    for &id in ids {
        if let Some(node) = graph.get_node(id) {
            if let Some(c) = node.community {
                *comm_counts.entry(c).or_insert(0) += 1;
            }
        }
    }

    let mut sorted: Vec<(u32, usize)> = comm_counts.into_iter().collect();
    sorted.sort_by_key(|(c, _)| *c);

    let items: Vec<String> = sorted
        .iter()
        .map(|(c, count)| {
            let color = COMMUNITY_PALETTE[*c as usize % COMMUNITY_PALETTE.len()];
            let label = graph
                .community_labels
                .get(c)
                .map(|l| format!(r#","label":"{}""#, json_escape(l)))
                .unwrap_or_default();
            format!(r#"{{"id":{c},"color":"{color}","count":{count}{label}}}"#)
        })
        .collect();

    format!("[{}]", items.join(","))
}

/// Escape characters for JSON string values.
/// Also escapes `<` and `>` to prevent `</script>` injection in HTML context.
pub fn json_escape(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
        .replace('\t', "\\t")
        .replace('<', "\\u003c")
        .replace('>', "\\u003e")
}
