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
/// Greedy: each ungrouped node (in order) absorbs every later ungrouped node
/// with Jaccard(comms_A, comms_B) > 0.5.
///
/// Candidates come from an inverted index (community → bridges) over the
/// rarest `|A|/2 + 1` communities of A: if J(A, B) > 0.5 then B shares more
/// than half of A, so it must contain at least one of them. That avoids
/// comparing every pair of bridges on large graphs.
fn group_by_community_overlap(
    bridges: &[(String, HashSet<u32>)],
) -> Vec<Vec<(String, HashSet<u32>)>> {
    // Sorted community lists for fast merge-intersection.
    let sets: Vec<Vec<u32>> = bridges
        .iter()
        .map(|(_, comms)| {
            let mut v: Vec<u32> = comms.iter().copied().collect();
            v.sort_unstable();
            v
        })
        .collect();

    let mut inverted: HashMap<u32, Vec<usize>> = HashMap::new();
    for (i, set) in sets.iter().enumerate() {
        for &c in set {
            inverted.entry(c).or_default().push(i);
        }
    }

    let mut assigned = vec![false; bridges.len()];
    let mut groups: Vec<Vec<(String, HashSet<u32>)>> = Vec::new();
    let mut candidates: Vec<usize> = Vec::new();

    for i in 0..bridges.len() {
        if assigned[i] {
            continue;
        }
        assigned[i] = true;
        let mut group = vec![bridges[i].clone()];

        let a = &sets[i];
        let mut rarest: Vec<u32> = a.clone();
        rarest.sort_by_key(|c| (inverted[c].len(), *c));
        rarest.truncate(a.len() / 2 + 1);

        candidates.clear();
        for c in &rarest {
            candidates.extend(inverted[c].iter().copied().filter(|&j| j > i && !assigned[j]));
        }
        candidates.sort_unstable();
        candidates.dedup();

        for &j in &candidates {
            let b = &sets[j];
            // J > 0.5 requires |B| in (|A|/2, 2|A|).
            if b.len() * 2 <= a.len() || b.len() >= a.len() * 2 {
                continue;
            }
            if jaccard_sorted(a, b) > 0.5 {
                assigned[j] = true;
                group.push(bridges[j].clone());
            }
        }

        groups.push(group);
    }

    groups
}

/// Jaccard similarity between two sorted, deduplicated lists.
fn jaccard_sorted(a: &[u32], b: &[u32]) -> f64 {
    let (mut i, mut j, mut inter) = (0, 0, 0usize);
    while i < a.len() && j < b.len() {
        match a[i].cmp(&b[j]) {
            std::cmp::Ordering::Less => i += 1,
            std::cmp::Ordering::Greater => j += 1,
            std::cmp::Ordering::Equal => {
                inter += 1;
                i += 1;
                j += 1;
            }
        }
    }
    let union = a.len() + b.len() - inter;
    if union == 0 {
        return 0.0;
    }
    inter as f64 / union as f64
}

/// Build a DetectedDomain from a group of bridge nodes.
fn build_domain(
    graph: &KnowledgeGraph,
    group: &[(String, HashSet<u32>)],
) -> DetectedDomain {
    use petgraph::visit::EdgeRef;

    // Merge all community sets.
    let mut all_comms: HashSet<u32> = HashSet::new();
    let mut node_ids: Vec<String> = Vec::new();
    for (id, comms) in group {
        all_comms.extend(comms);
        node_ids.push(id.clone());
    }

    let mut communities: Vec<u32> = all_comms.into_iter().collect();
    communities.sort();

    // Count cross-community edges and total edges touching the group, walking
    // only the group's incident edges. An edge between two group members is
    // counted once (from its source side).
    let inner = graph.inner();
    let node_set: HashSet<&str> = node_ids.iter().map(|s| s.as_str()).collect();
    let mut cross_edges = 0usize;
    let mut total_edges = 0usize;

    for id in &node_ids {
        let Some(idx) = graph.get_node_index(id) else {
            continue;
        };
        for dir in [Direction::Outgoing, Direction::Incoming] {
            for e in inner.edges_directed(idx, dir) {
                let (src, tgt) = (&inner[e.source()], &inner[e.target()]);
                if dir == Direction::Incoming && node_set.contains(src.id.as_str()) {
                    continue;
                }
                total_edges += 1;
                if src.community != tgt.community {
                    cross_edges += 1;
                }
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
        .max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(&a.0)))
        .map(|(word, _)| word)
        .unwrap_or_else(|| "Cross-cutting".to_string());

    // Capitalize first letter.
    let mut name = top_word;
    if let Some(first) = name.get_mut(..1) {
        first.make_ascii_uppercase();
    }

    format!("{name} Domain")
}
