//! Community summary generation — per-community stats and labels.

use crate::cluster::cohesion::cohesion_score;
use crate::graph::KnowledgeGraph;
use std::collections::HashMap;

/// Summary for a single community.
pub struct CommunitySummary {
    pub id: u32,
    pub size: usize,
    pub cohesion: f64,
    pub top_nodes: Vec<String>,
    pub label: String,
}

/// Summarize all communities in the graph.
/// Returns empty vec if no communities are assigned.
pub fn summarize_communities(graph: &KnowledgeGraph) -> Vec<CommunitySummary> {
    // Group node IDs by community.
    let mut communities: HashMap<u32, Vec<String>> = HashMap::new();
    for id in graph.node_ids() {
        if let Some(node) = graph.get_node(id)
            && let Some(comm) = node.community
        {
            communities.entry(comm).or_default().push(id.to_string());
        }
    }

    if communities.is_empty() {
        return vec![];
    }

    // Compute degree for ranking nodes within community.
    let mut degree: HashMap<&str, usize> = HashMap::new();
    for (src, tgt, _) in graph.edges() {
        *degree.entry(src).or_default() += 1;
        *degree.entry(tgt).or_default() += 1;
    }

    let mut summaries: Vec<CommunitySummary> = Vec::new();

    for (comm_id, mut members) in communities {
        let size = members.len();

        // Sort members by degree (descending), then alphabetically.
        members.sort_by(|a, b| {
            let da = degree.get(a.as_str()).unwrap_or(&0);
            let db = degree.get(b.as_str()).unwrap_or(&0);
            db.cmp(da).then(a.cmp(b))
        });

        // Cohesion score.
        let member_refs: Vec<&str> = members.iter().map(|s| s.as_str()).collect();
        let cohesion = cohesion_score(graph, &member_refs);

        // Top 8 nodes by degree.
        let top_nodes: Vec<String> = members.iter().take(8).cloned().collect();

        // Label: prefer LLM-generated label if available, else deterministic.
        let label = graph
            .community_labels
            .get(&comm_id)
            .cloned()
            .unwrap_or_else(|| build_community_label(graph, &members));

        summaries.push(CommunitySummary {
            id: comm_id,
            size,
            cohesion,
            top_nodes,
            label,
        });
    }

    summaries.sort_by_key(|s| s.id);
    summaries
}

/// Build a human-readable label for a community.
/// Format: "Kind: top1, top2, top3"
fn build_community_label(graph: &KnowledgeGraph, members: &[String]) -> String {
    // Count NodeKind frequency.
    let mut kind_counts: HashMap<String, usize> = HashMap::new();
    for id in members {
        if let Some(node) = graph.get_node(id) {
            let kind_str = format!("{:?}", node.kind);
            *kind_counts.entry(kind_str).or_default() += 1;
        }
    }

    let dominant_kind = kind_counts
        .into_iter()
        .max_by_key(|(_, count)| *count)
        .map(|(kind, _)| kind)
        .unwrap_or_else(|| "Mixed".to_string());

    // Top 3 node labels.
    let top_labels: Vec<&str> = members
        .iter()
        .take(3)
        .filter_map(|id| graph.get_node(id).map(|n| n.label.as_str()))
        .collect();

    if top_labels.is_empty() {
        dominant_kind
    } else {
        format!("{}: {}", dominant_kind, top_labels.join(", "))
    }
}
