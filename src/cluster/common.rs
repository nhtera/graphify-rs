//! Shared utilities for community detection algorithms (Leiden + Louvain).
//!
//! Common adjacency building, scoring, and renumbering functions
//! used by both leiden.rs and louvain.rs.

use crate::graph::KnowledgeGraph;
use std::collections::HashMap;

/// Result of clustering: maps node ID → community ID.
pub type CommunityMap = HashMap<String, u32>;

/// Adjacency list: `adj[i]` = vec of (neighbor_index, weight).
/// Undirected: union of incoming + outgoing edges.
pub type Adjacency = Vec<Vec<(usize, f64)>>;

/// Get node IDs sorted alphabetically for determinism.
pub fn sorted_node_ids(graph: &KnowledgeGraph) -> Vec<String> {
    let mut ids: Vec<String> = graph.node_ids().iter().map(|s| s.to_string()).collect();
    ids.sort();
    ids
}

/// Build undirected adjacency for a set of node IDs.
/// Used for both full graph and subgraph clustering.
pub fn build_adjacency(graph: &KnowledgeGraph, node_ids: &[String]) -> Adjacency {
    let id_to_idx: HashMap<&str, usize> = node_ids
        .iter()
        .enumerate()
        .map(|(i, id)| (id.as_str(), i))
        .collect();

    let n = node_ids.len();
    let mut adj: Adjacency = vec![vec![]; n];

    for (src, tgt, edge) in graph.edges() {
        if let (Some(&si), Some(&ti)) = (id_to_idx.get(src), id_to_idx.get(tgt)) {
            let w = edge.confidence_score.max(0.1); // min weight to avoid zero
            adj[si].push((ti, w));
            adj[ti].push((si, w)); // undirected
        }
    }

    adj
}

/// Total edge weight in the graph (sum of all edge weights, undirected = each counted once).
pub fn total_graph_weight(adj: &Adjacency) -> f64 {
    let total: f64 = adj.iter().flat_map(|neighbors| neighbors.iter().map(|(_, w)| w)).sum();
    total / 2.0 // each edge counted twice in undirected adj
}

/// Local move phase: try moving each node to its best neighbor community.
/// Returns true if any node moved.
///
/// Uses standard Louvain/Leiden delta-Q formula:
/// ΔQ = [k_i_in / m - σ_tot * k_i / (2m²)] - [k_i_out / m - σ_own * k_i / (2m²)]
pub fn local_move_phase(
    adj: &Adjacency,
    community: &mut [usize],
    total_weight: f64,
    n: usize,
) -> bool {
    let mut moved = false;
    let m = total_weight;

    // Precompute: weighted degree of each node (k_i = sum of edge weights)
    let k: Vec<f64> = adj
        .iter()
        .map(|neighbors| neighbors.iter().map(|(_, w)| w).sum())
        .collect();

    // Precompute: sum_tot[c] = sum of degrees of all nodes in community c
    let mut sum_tot: Vec<f64> = vec![0.0; n];
    for i in 0..n {
        sum_tot[community[i]] += k[i];
    }

    // Process nodes in order (deterministic)
    for i in 0..n {
        let current_comm = community[i];

        // Compute weight of edges from node i to each neighboring community
        let mut comm_weights: HashMap<usize, f64> = HashMap::new();
        for &(j, w) in &adj[i] {
            *comm_weights.entry(community[j]).or_insert(0.0) += w;
        }

        // Temporarily remove node i from its current community
        sum_tot[current_comm] -= k[i];

        // Weight of edges from i to its current community (after removal)
        let k_i_in_current = *comm_weights.get(&current_comm).unwrap_or(&0.0);

        let mut best_comm = current_comm;
        let mut best_delta = 0.0;

        for (&target_comm, &k_i_in) in &comm_weights {
            if target_comm == current_comm {
                continue;
            }

            let delta = (k_i_in - k_i_in_current) / m
                - k[i] * (sum_tot[target_comm] - sum_tot[current_comm]) / (2.0 * m * m);

            if delta > best_delta {
                best_delta = delta;
                best_comm = target_comm;
            }
        }

        // Move node to best community if improvement found
        if best_comm != current_comm {
            community[i] = best_comm;
            sum_tot[best_comm] += k[i];
            moved = true;
        } else {
            // Restore node to current community
            sum_tot[current_comm] += k[i];
        }
    }

    moved
}

/// Assign each isolated node its own community (0, 1, 2, ...).
pub fn assign_isolated(node_ids: &[String]) -> CommunityMap {
    node_ids
        .iter()
        .enumerate()
        .map(|(i, id)| (id.clone(), i as u32))
        .collect()
}

/// Renumber communities by size descending (largest = 0).
pub fn renumber_by_size(node_ids: &[String], community: &[usize]) -> CommunityMap {
    // Count community sizes
    let mut sizes: HashMap<usize, usize> = HashMap::new();
    for &c in community {
        *sizes.entry(c).or_insert(0) += 1;
    }

    // Sort by size descending, then by community ID for determinism
    let mut sorted_comms: Vec<usize> = sizes.keys().copied().collect();
    sorted_comms.sort_by(|a, b| sizes[b].cmp(&sizes[a]).then_with(|| a.cmp(b)));

    // Create remapping
    let remap: HashMap<usize, u32> = sorted_comms
        .into_iter()
        .enumerate()
        .map(|(new_id, old_id)| (old_id, new_id as u32))
        .collect();

    // Apply
    node_ids
        .iter()
        .zip(community.iter())
        .map(|(id, &c)| (id.clone(), remap[&c]))
        .collect()
}
