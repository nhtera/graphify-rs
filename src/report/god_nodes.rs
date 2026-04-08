//! God node detection — top N most-connected meaningful nodes.

use crate::graph::{EdgeKind, KnowledgeGraph};
use std::collections::HashMap;

/// A high-connectivity node in the graph.
pub struct GodNode {
    pub id: String,
    pub label: String,
    pub degree: usize,
    pub community: Option<u32>,
}

/// Find the top `top_n` nodes by total degree (in + out).
/// Filters out pure structural hubs (nodes where ALL edges are `Contains`).
pub fn find_god_nodes(graph: &KnowledgeGraph, top_n: usize) -> Vec<GodNode> {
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

    // Collect nodes, filtering structural-only hubs.
    let mut candidates: Vec<GodNode> = degree
        .into_iter()
        .filter(|(id, _)| *has_non_contains.get(id).unwrap_or(&false))
        .filter_map(|(id, deg)| {
            let node = graph.get_node(id)?;
            Some(GodNode {
                id: id.to_string(),
                label: node.label.clone(),
                degree: deg,
                community: node.community,
            })
        })
        .collect();

    candidates.sort_by(|a, b| b.degree.cmp(&a.degree).then(a.id.cmp(&b.id)));
    candidates.truncate(top_n);
    candidates
}
