//! Domain emergence detection — identify cross-community bridge nodes
//! and auto-create Domain meta-nodes for emergent architectural concerns.
//!
//! Algorithm:
//! 1. For each node, collect communities of its undirected neighbors.
//! 2. If a node connects to `threshold`+ distinct communities → "bridge node".
//! 3. Group bridge nodes by community-set overlap (Jaccard similarity > 0.5).
//! 4. Each group = a detected domain. Name from most common edge kinds.

use crate::graph::KnowledgeGraph;
use petgraph::Direction;
use std::collections::{HashMap, HashSet};

/// Minimum graph size before domain detection runs (avoids noise on tiny graphs).
const MIN_GRAPH_SIZE: usize = 50;

/// Minimum bridge nodes required to form a domain.
const MIN_DOMAIN_SIZE: usize = 2;

/// A detected cross-community domain.
pub struct DetectedDomain {
    /// Auto-generated label describing the domain.
    pub name: String,
    /// Node IDs that bridge across communities.
    pub bridging_nodes: Vec<String>,
    /// Which communities this domain spans.
    pub communities: Vec<u32>,
    /// Number of cross-community edges in this domain.
    pub bridge_edge_count: usize,
    /// Strength score (0.0–1.0): cross_edges / total_edges_of_group.
    pub strength: f64,
}

/// Detect cross-community domains by finding bridge nodes.
pub fn detect_domains(graph: &KnowledgeGraph, threshold: usize) -> Vec<DetectedDomain> {
    if graph.node_count() < MIN_GRAPH_SIZE {
        return Vec::new();
    }

    // Step 1: Find bridge nodes (nodes connecting to `threshold`+ communities).
    let bridge_nodes = find_bridge_nodes(graph, threshold);
    if bridge_nodes.len() < MIN_DOMAIN_SIZE {
        return Vec::new();
    }

    // Step 2: Group by community overlap (Jaccard > 0.5).
    let groups = group_by_community_overlap(&bridge_nodes);

    // Step 3: Build DetectedDomain for each qualifying group.
    groups
        .into_iter()
        .filter(|g| g.len() >= MIN_DOMAIN_SIZE)
        .map(|group| build_domain(graph, &group))
        .collect()
}

/// Find nodes whose undirected neighbors span `threshold`+ distinct communities.
/// Returns (node_id, set_of_neighbor_communities).
fn find_bridge_nodes(
    graph: &KnowledgeGraph,
    threshold: usize,
) -> Vec<(String, HashSet<u32>)> {
    let inner = graph.inner();
    let mut bridges = Vec::new();

    for idx in graph.node_indices() {
        let node = match inner.node_weight(idx) {
            Some(n) => n,
            None => continue,
        };

        // Collect distinct communities of all undirected neighbors.
        let mut neighbor_comms: HashSet<u32> = HashSet::new();
        for dir in [Direction::Outgoing, Direction::Incoming] {
            for neighbor in inner.neighbors_directed(idx, dir) {
                if let Some(n) = inner.node_weight(neighbor) {
                    if let Some(c) = n.community {
                        // Exclude the node's own community.
                        if Some(c) != node.community {
                            neighbor_comms.insert(c);
                        }
                    }
                }
            }
        }

        if neighbor_comms.len() >= threshold {
            bridges.push((node.id.clone(), neighbor_comms));
        }
    }

    bridges
}

/// Group bridge nodes by Jaccard similarity of their community sets.
/// Two nodes in same group if Jaccard(comms_A, comms_B) > 0.5.
fn group_by_community_overlap(
    bridges: &[(String, HashSet<u32>)],
) -> Vec<Vec<(String, HashSet<u32>)>> {
    let mut assigned = vec![false; bridges.len()];
    let mut groups: Vec<Vec<(String, HashSet<u32>)>> = Vec::new();

    for i in 0..bridges.len() {
        if assigned[i] {
            continue;
        }
        assigned[i] = true;
        let mut group = vec![bridges[i].clone()];

        for j in (i + 1)..bridges.len() {
            if assigned[j] {
                continue;
            }
            if jaccard(&bridges[i].1, &bridges[j].1) > 0.5 {
                assigned[j] = true;
                group.push(bridges[j].clone());
            }
        }

        groups.push(group);
    }

    groups
}

/// Jaccard similarity between two sets.
fn jaccard(a: &HashSet<u32>, b: &HashSet<u32>) -> f64 {
    let intersection = a.intersection(b).count();
    let union = a.union(b).count();
    if union == 0 {
        return 0.0;
    }
    intersection as f64 / union as f64
}

/// Build a DetectedDomain from a group of bridge nodes.
fn build_domain(
    graph: &KnowledgeGraph,
    group: &[(String, HashSet<u32>)],
) -> DetectedDomain {
    // Merge all community sets.
    let mut all_comms: HashSet<u32> = HashSet::new();
    let mut node_ids: Vec<String> = Vec::new();
    for (id, comms) in group {
        all_comms.extend(comms);
        node_ids.push(id.clone());
    }

    let mut communities: Vec<u32> = all_comms.into_iter().collect();
    communities.sort();

    // Count cross-community edges and total edges for strength calculation.
    let node_set: HashSet<&str> = node_ids.iter().map(|s| s.as_str()).collect();
    let mut cross_edges = 0usize;
    let mut total_edges = 0usize;

    for (src, tgt, _edge) in graph.edges() {
        if node_set.contains(src) || node_set.contains(tgt) {
            total_edges += 1;
            let src_comm = graph.get_node(src).and_then(|n| n.community);
            let tgt_comm = graph.get_node(tgt).and_then(|n| n.community);
            if src_comm != tgt_comm {
                cross_edges += 1;
            }
        }
    }

    let strength = if total_edges > 0 {
        cross_edges as f64 / total_edges as f64
    } else {
        0.0
    };

    // Generate name from most common edge kinds among bridge nodes.
    let name = generate_domain_name(graph, &node_ids);

    DetectedDomain {
        name,
        bridging_nodes: node_ids,
        communities,
        bridge_edge_count: cross_edges,
        strength,
    }
}

/// Generate a descriptive name for a domain from its bridge nodes' labels.
/// Uses the most common label word (excluding common stopwords).
fn generate_domain_name(graph: &KnowledgeGraph, node_ids: &[String]) -> String {
    let stopwords: HashSet<&str> = [
        "the", "a", "an", "is", "of", "to", "in", "for", "and", "or", "rs", "py", "ts", "js",
        "mod", "lib", "src", "main", "test", "impl",
    ]
    .into_iter()
    .collect();

    let mut word_counts: HashMap<String, usize> = HashMap::new();
    for id in node_ids {
        if let Some(node) = graph.get_node(id) {
            for word in node.label.split(|c: char| !c.is_alphanumeric()) {
                let w = word.to_lowercase();
                if w.len() > 2 && !stopwords.contains(w.as_str()) {
                    *word_counts.entry(w).or_default() += 1;
                }
            }
        }
    }

    let top_word = word_counts
        .into_iter()
        .max_by_key(|(_, count)| *count)
        .map(|(word, _)| word)
        .unwrap_or_else(|| "Cross-cutting".to_string());

    // Capitalize first letter.
    let mut name = top_word;
    if let Some(first) = name.get_mut(..1) {
        first.make_ascii_uppercase();
    }

    format!("{name} Domain")
}
