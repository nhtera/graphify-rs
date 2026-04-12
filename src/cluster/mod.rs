//! Community detection (Leiden + Louvain fallback) and graph clustering.
//!
//! Public API: `cluster_graph()` runs Leiden (primary) with Louvain fallback,
//! applies community IDs, and optionally splits oversized communities.

pub mod cohesion;
pub mod common;
pub mod domain_detection;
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

/// Tiny threshold: communities < this size are merged into their best neighbor.
const MIN_MERGE_SIZE: usize = 3;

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

    // Merge tiny communities (< MIN_MERGE_SIZE) into their best-connected neighbor.
    // Symmetric counterpart to split_oversized — prevents docstring pairs and other
    // weakly-connected leaf nodes from forming micro-communities.
    merge_tiny_communities(graph, &mut communities);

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

/// Merge tiny communities (< MIN_MERGE_SIZE nodes) into their most-connected neighbor.
///
/// For each tiny community, sums edge weights from its nodes to each neighboring
/// community. Merges into the neighbor with the highest total weight. Communities
/// with no external edges (fully isolated) are left untouched.
///
/// Runs `renumber_communities()` at the end for deterministic ordering.
fn merge_tiny_communities(graph: &KnowledgeGraph, communities: &mut CommunityMap) {
    // Group nodes by community
    let mut comm_nodes: HashMap<u32, Vec<String>> = HashMap::new();
    for (node_id, &comm_id) in communities.iter() {
        comm_nodes.entry(comm_id).or_default().push(node_id.clone());
    }

    // Collect all edges with weights for neighbor-community lookups.
    let edges = graph.edges();

    // Size cap: don't merge into a community that would exceed the oversized threshold.
    let total_nodes = communities.len();
    let max_target_size =
        MIN_OVERSIZED_THRESHOLD.max((total_nodes as f64 * OVERSIZED_FRACTION) as usize);

    // Process tiny communities — iterate until no more merges happen.
    // A single pass suffices for most cases, but chained tiny merges
    // (tiny A → tiny B → large C) may need a second pass.
    for _round in 0..3 {
        let mut merged_any = false;

        // Rebuild comm_nodes each round (cheap relative to graph traversal).
        comm_nodes.clear();
        for (node_id, &comm_id) in communities.iter() {
            comm_nodes.entry(comm_id).or_default().push(node_id.clone());
        }

        // Track live sizes within this round (updated after each merge).
        let mut live_sizes: HashMap<u32, usize> = comm_nodes
            .iter()
            .map(|(cid, nodes)| (*cid, nodes.len()))
            .collect();

        // Identify tiny communities (sorted for determinism).
        let mut tiny_comms: Vec<u32> = comm_nodes
            .iter()
            .filter(|(_, nodes)| nodes.len() < MIN_MERGE_SIZE)
            .map(|(cid, _)| *cid)
            .collect();
        tiny_comms.sort();

        for tiny_id in &tiny_comms {
            let tiny_nodes = match comm_nodes.get(tiny_id) {
                Some(nodes) => nodes,
                None => continue,
            };

            // Skip if this community was already absorbed in this round.
            if tiny_nodes.len() >= MIN_MERGE_SIZE {
                continue;
            }

            let tiny_set: std::collections::HashSet<&str> =
                tiny_nodes.iter().map(|s| s.as_str()).collect();

            // Sum edge weights from tiny community nodes to each external community.
            let mut neighbor_weights: HashMap<u32, f64> = HashMap::new();
            for (src, tgt, edge) in &edges {
                let w = edge.confidence_score.max(0.1);

                if tiny_set.contains(src) {
                    let tgt_comm = communities.get(*tgt).copied().unwrap_or(*tiny_id);
                    if tgt_comm != *tiny_id {
                        *neighbor_weights.entry(tgt_comm).or_insert(0.0) += w;
                    }
                }
                if tiny_set.contains(tgt) {
                    let src_comm = communities.get(*src).copied().unwrap_or(*tiny_id);
                    if src_comm != *tiny_id {
                        *neighbor_weights.entry(src_comm).or_insert(0.0) += w;
                    }
                }
            }

            // Find the best neighbor that won't become oversized after absorbing.
            let tiny_size = tiny_nodes.len();
            let best = neighbor_weights
                .iter()
                .filter(|&(&cid, _)| {
                    let target_size = live_sizes.get(&cid).copied().unwrap_or(0);
                    target_size + tiny_size <= max_target_size
                })
                .max_by(|a, b| a.1.partial_cmp(b.1).unwrap().then_with(|| a.0.cmp(b.0)));

            if let Some((&best_comm, _)) = best {
                // Merge: reassign all tiny nodes to the best neighbor community.
                for node_id in tiny_nodes {
                    communities.insert(node_id.clone(), best_comm);
                }
                // Update live sizes so subsequent merges see the new size.
                *live_sizes.entry(best_comm).or_insert(0) += tiny_size;
                live_sizes.remove(tiny_id);
                merged_any = true;
            }
            // If no suitable neighbor (all oversized or no external edges), leave as-is.
        }

        if !merged_any {
            break;
        }
    }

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
