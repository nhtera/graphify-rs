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
use std::collections::{BTreeMap, HashMap};

/// Oversized threshold: communities > max(10, 25% of total nodes) get split.
const MIN_OVERSIZED_THRESHOLD: usize = 10;
const OVERSIZED_FRACTION: f64 = 0.25;

/// Tiny threshold: communities < this size are merged into their best neighbor.
const MIN_MERGE_SIZE: usize = 3;
/// Rounds of tiny-community merging; a merged community can itself still be
/// tiny and be absorbed in the next round.
const MAX_MERGE_ROUNDS: usize = 3;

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
/// Runs Leiden on the subgraph of each oversized community (in parallel),
/// with Louvain as fallback if Leiden doesn't split.
fn split_oversized(graph: &KnowledgeGraph, communities: &mut CommunityMap) {
    use rayon::prelude::*;

    let total_nodes = communities.len();
    let threshold = MIN_OVERSIZED_THRESHOLD.max((total_nodes as f64 * OVERSIZED_FRACTION) as usize);

    // Count sizes first; only oversized communities need their node lists.
    let mut sizes: HashMap<u32, usize> = HashMap::new();
    for &comm_id in communities.values() {
        *sizes.entry(comm_id).or_insert(0) += 1;
    }
    let mut oversized_ids: Vec<u32> =
        sizes.into_iter().filter(|&(_, n)| n > threshold).map(|(c, _)| c).collect();
    if oversized_ids.is_empty() {
        return;
    }
    oversized_ids.sort_unstable();
    let mut comm_nodes: HashMap<u32, Vec<String>> =
        oversized_ids.iter().map(|&c| (c, Vec::new())).collect();
    for (node_id, comm_id) in communities.iter() {
        if let Some(nodes) = comm_nodes.get_mut(comm_id) {
            nodes.push(node_id.clone());
        }
    }
    // Sorted for determinism.
    let oversized: Vec<(u32, Vec<String>)> = oversized_ids
        .into_iter()
        .map(|c| {
            let mut nodes = comm_nodes.remove(&c).unwrap_or_default();
            nodes.sort_unstable();
            (c, nodes)
        })
        .collect();

    let splits: Vec<Option<CommunityMap>> = oversized
        .par_iter()
        .map(|(_, nodes)| {
            let sub = leiden_subgraph(graph, nodes);
            if unique_community_count(&sub) > 1 {
                return Some(sub);
            }
            // Leiden didn't split — try Louvain as fallback.
            let fallback = louvain_subgraph(graph, nodes);
            (unique_community_count(&fallback) > 1).then_some(fallback)
        })
        .collect();

    // Remap sub-communities to new global IDs, in a deterministic order.
    let mut next_comm_id = communities.values().copied().max().unwrap_or(0) + 1;
    for ((_, nodes), split) in oversized.iter().zip(splits) {
        let Some(sub_result) = split else { continue };
        let mut sub_remap: HashMap<u32, u32> = HashMap::new();
        for node_id in nodes {
            let sub_comm = sub_result[node_id];
            let global_id = *sub_remap.entry(sub_comm).or_insert_with(|| {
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
/// Each round makes one pass over the edges (O(V + E)); merges made earlier in
/// a round are followed through a redirect table so chains resolve correctly.
/// Runs `renumber_communities()` at the end for deterministic ordering.
fn merge_tiny_communities(graph: &KnowledgeGraph, communities: &mut CommunityMap) {
    use petgraph::visit::{EdgeRef, IntoEdgeReferences};

    let mut ids: Vec<String> = communities.keys().cloned().collect();
    ids.sort_unstable();
    let pos = common::node_positions(graph, &ids);
    let edges: Vec<(usize, usize, f64)> = graph
        .inner()
        .edge_references()
        .filter_map(|e| {
            let a = pos[e.source().index()];
            let b = pos[e.target().index()];
            (a != usize::MAX && b != usize::MAX && a != b)
                .then(|| (a, b, common::edge_weight(e.weight())))
        })
        .collect();

    let mut comm: Vec<u32> = ids.iter().map(|id| communities[id]).collect();
    let k = comm.iter().copied().max().map_or(0, |m| m as usize + 1);

    // Size cap: don't merge into a community that would exceed the oversized threshold.
    let max_target_size =
        MIN_OVERSIZED_THRESHOLD.max((ids.len() as f64 * OVERSIZED_FRACTION) as usize);

    for _round in 0..MAX_MERGE_ROUNDS {
        let mut size = vec![0usize; k];
        for &c in &comm {
            size[c as usize] += 1;
        }

        // Neighbor weights for tiny communities, one pass over all edges.
        // Ordered maps: the per-target sums below are then added in a fixed
        // order, so float rounding (and tie-breaking) is reproducible.
        let mut neighbor_weights: BTreeMap<u32, BTreeMap<u32, f64>> = BTreeMap::new();
        for &(a, b, w) in &edges {
            let (ca, cb) = (comm[a], comm[b]);
            if ca == cb {
                continue;
            }
            if size[ca as usize] < MIN_MERGE_SIZE {
                *neighbor_weights.entry(ca).or_default().entry(cb).or_insert(0.0) += w;
            }
            if size[cb as usize] < MIN_MERGE_SIZE {
                *neighbor_weights.entry(cb).or_default().entry(ca).or_insert(0.0) += w;
            }
        }

        let mut redirect: Vec<u32> = (0..k as u32).collect();
        let mut live = size;
        let mut merged_any = false;

        for (&tiny_id, neighbors) in &neighbor_weights {
            let here = resolve(&redirect, tiny_id);
            let tiny_size = live[here as usize];
            // Skip if something already merged into it and it's no longer tiny.
            if here != tiny_id || tiny_size >= MIN_MERGE_SIZE {
                continue;
            }

            let mut totals: BTreeMap<u32, f64> = BTreeMap::new();
            for (&nb, &w) in neighbors {
                let target = resolve(&redirect, nb);
                if target != here {
                    *totals.entry(target).or_insert(0.0) += w;
                }
            }

            // Best neighbor that won't become oversized after absorbing.
            let best = totals
                .into_iter()
                .filter(|&(cid, _)| live[cid as usize] + tiny_size <= max_target_size)
                .max_by(|a, b| a.1.total_cmp(&b.1).then_with(|| b.0.cmp(&a.0)));

            if let Some((best_comm, _)) = best {
                redirect[here as usize] = best_comm;
                live[best_comm as usize] += tiny_size;
                live[here as usize] = 0;
                merged_any = true;
            }
        }

        if !merged_any {
            break;
        }
        for c in comm.iter_mut() {
            *c = resolve(&redirect, *c);
        }
    }

    for (id, c) in ids.iter().zip(&comm) {
        if let Some(v) = communities.get_mut(id) {
            *v = *c;
        }
    }
    renumber_communities(communities);
}

/// Follow a redirect chain to its root community.
fn resolve(redirect: &[u32], mut c: u32) -> u32 {
    while redirect[c as usize] != c {
        c = redirect[c as usize];
    }
    c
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
