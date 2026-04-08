//! Community detection (Leiden + Louvain fallback) and graph clustering.
//!
//! Public API: `cluster_graph()` runs Leiden (primary) with Louvain fallback,
//! applies community IDs, and optionally splits oversized communities.

pub mod cohesion;
pub mod common;
pub mod leiden;
pub mod louvain;

use crate::graph::KnowledgeGraph;
use common::CommunityMap;
use leiden::{leiden as run_leiden, leiden_subgraph};
use louvain::{louvain as run_louvain, louvain_subgraph};
use std::collections::HashMap;

/// Oversized threshold: communities > max(10, 25% of total nodes) get split.
const MIN_OVERSIZED_THRESHOLD: usize = 10;
const OVERSIZED_FRACTION: f64 = 0.25;

/// Run community detection on the graph and apply community IDs to all nodes.
/// Uses Leiden as primary algorithm; falls back to Louvain if Leiden
/// produces a degenerate result (≤1 community on a multi-node graph).
/// Returns (community_count, modularity_score).
pub fn cluster_graph(graph: &mut KnowledgeGraph) -> (usize, f64) {
    let mut communities = run_leiden(graph);

    // Fallback: if Leiden collapses everything into one community, try Louvain.
    let comm_count = unique_community_count(&communities);
    if comm_count <= 1 && graph.node_count() > 1 {
        let louvain_comms = run_louvain(graph);
        if unique_community_count(&louvain_comms) > comm_count {
            communities = louvain_comms;
        }
    }

    if communities.is_empty() {
        return (0, 0.0);
    }

    // Split oversized communities.
    split_oversized(graph, &mut communities);

    // Apply community IDs to graph nodes
    for (node_id, comm_id) in &communities {
        graph.set_community(node_id, *comm_id);
    }

    // Compute metrics
    let community_count = unique_community_count(&communities);
    let q = cohesion::modularity(graph, &communities);

    (community_count, q)
}

/// Split communities that exceed the oversized threshold.
/// Runs Leiden recursively on the subgraph of each oversized community,
/// with Louvain as fallback if Leiden doesn't split.
fn split_oversized(graph: &KnowledgeGraph, communities: &mut CommunityMap) {
    let total_nodes = communities.len();
    let threshold = MIN_OVERSIZED_THRESHOLD.max((total_nodes as f64 * OVERSIZED_FRACTION) as usize);

    // Group nodes by community
    let mut comm_nodes: HashMap<u32, Vec<String>> = HashMap::new();
    for (node_id, &comm_id) in communities.iter() {
        comm_nodes.entry(comm_id).or_default().push(node_id.clone());
    }

    // Find the next available community ID
    let mut next_comm_id = communities.values().copied().max().unwrap_or(0) + 1;

    for nodes in comm_nodes.values() {
        if nodes.len() <= threshold {
            continue;
        }

        // Run Leiden on the subgraph (fallback to Louvain if no split).
        let sub_result = leiden_subgraph(graph, nodes);
        let sub_count = unique_community_count(&sub_result);

        let sub_result = if sub_count <= 1 {
            // Leiden didn't split — try Louvain as fallback.
            let fallback = louvain_subgraph(graph, nodes);
            let fb_count = unique_community_count(&fallback);
            if fb_count <= 1 {
                continue;
            }
            fallback
        } else {
            sub_result
        };

        // Remap sub-communities to new global IDs
        let mut sub_remap: HashMap<u32, u32> = HashMap::new();
        for (node_id, sub_comm) in &sub_result {
            let global_id = *sub_remap.entry(*sub_comm).or_insert_with(|| {
                let id = next_comm_id;
                next_comm_id += 1;
                id
            });
            communities.insert(node_id.clone(), global_id);
        }
    }

    // Final renumber: ensure communities are 0-indexed by size desc
    renumber_communities(communities);
}

/// Renumber communities so largest = 0, next = 1, etc.
fn renumber_communities(communities: &mut CommunityMap) {
    let mut sizes: HashMap<u32, usize> = HashMap::new();
    for &c in communities.values() {
        *sizes.entry(c).or_insert(0) += 1;
    }

    let mut sorted: Vec<u32> = sizes.keys().copied().collect();
    sorted.sort_by(|a, b| sizes[b].cmp(&sizes[a]).then_with(|| a.cmp(b)));

    let remap: HashMap<u32, u32> = sorted
        .into_iter()
        .enumerate()
        .map(|(new, old)| (old, new as u32))
        .collect();

    for v in communities.values_mut() {
        *v = remap[v];
    }
}

/// Count unique communities.
fn unique_community_count(communities: &CommunityMap) -> usize {
    let unique: std::collections::HashSet<u32> = communities.values().copied().collect();
    unique.len()
}
