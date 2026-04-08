//! Community detection (Louvain algorithm) and graph clustering.
//!
//! Public API: `cluster_graph()` runs Louvain, applies community IDs,
//! and optionally splits oversized communities.

pub mod cohesion;
pub mod louvain;

use crate::graph::KnowledgeGraph;
use louvain::{louvain as run_louvain, louvain_subgraph, CommunityMap};
use std::collections::HashMap;

/// Oversized threshold: communities > max(10, 25% of total nodes) get split.
const MIN_OVERSIZED_THRESHOLD: usize = 10;
const OVERSIZED_FRACTION: f64 = 0.25;

/// Run community detection on the graph and apply community IDs to all nodes.
/// Returns (community_count, modularity_score).
pub fn cluster_graph(graph: &mut KnowledgeGraph) -> (usize, f64) {
    let mut communities = run_louvain(graph);

    if communities.is_empty() {
        return (0, 0.0);
    }

    // Split oversized communities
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
/// Runs Louvain recursively on the subgraph of each oversized community.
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

        // Run Louvain on the subgraph
        let sub_result = louvain_subgraph(graph, nodes);

        // Check if it actually split (more than 1 sub-community)
        let sub_count = unique_community_count(&sub_result);
        if sub_count <= 1 {
            continue;
        }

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
