//! Core knowledge graph module.
//!
//! Wraps petgraph's StableGraph with domain-specific types
//! (Node, Edge, NodeKind, EdgeKind, Confidence).

mod types;

pub use types::{Confidence, Edge, EdgeKind, Node, NodeKind, file_node_id, make_id};

use petgraph::stable_graph::{EdgeIndex, NodeIndex, StableGraph};
use petgraph::visit::{EdgeRef, IntoEdgeReferences};
use petgraph::{Directed, Direction};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};

/// The core knowledge graph — wraps petgraph StableGraph (directed).
/// Directed edges preserve semantic fidelity (calls, imports, extends).
/// Use `neighbors_undirected()` for undirected queries during clustering.
/// Set `directed_mode` to false for Python-compatible undirected output.
pub struct KnowledgeGraph {
    /// Underlying petgraph directed graph.
    graph: StableGraph<Node, Edge, Directed>,
    /// Map from node ID string to petgraph NodeIndex for fast lookup.
    node_index: HashMap<String, NodeIndex>,
    /// Hyperedges (multi-node group relationships from LLM).
    hyperedges: Vec<crate::llm::Hyperedge>,
    /// Whether the graph is conceptually directed (true) or undirected (false).
    /// Internally always stored as directed; this flag controls JSON output
    /// and how the graph is interpreted when loaded.
    directed_mode: bool,
    /// Entity map from semantic merge: old_id → canonical_id.
    /// Populated by `semantic_merge_dedup()`, exported in JSON output.
    entity_map: HashMap<String, String>,
    /// LLM-generated descriptive community labels (community_id → label).
    /// Populated by `llm::labeling::label_communities()`. Falls back to
    /// deterministic labels when empty.
    pub community_labels: HashMap<u32, String>,
}

impl KnowledgeGraph {
    /// Create an empty knowledge graph (directed mode by default).
    pub fn new() -> Self {
        Self {
            graph: StableGraph::new(),
            node_index: HashMap::new(),
            hyperedges: Vec::new(),
            directed_mode: true,
            entity_map: HashMap::new(),
            community_labels: HashMap::new(),
        }
    }

    /// Create an empty knowledge graph with explicit directed/undirected mode.
    pub fn new_with_mode(directed: bool) -> Self {
        Self {
            graph: StableGraph::new(),
            node_index: HashMap::new(),
            hyperedges: Vec::new(),
            directed_mode: directed,
            entity_map: HashMap::new(),
            community_labels: HashMap::new(),
        }
    }

    /// Whether this graph is in directed mode.
    pub fn is_directed(&self) -> bool {
        self.directed_mode
    }

    /// Set the directed mode flag.
    pub fn set_directed(&mut self, directed: bool) {
        self.directed_mode = directed;
    }

    /// Add a node. Returns NodeIndex. If node with same ID exists, returns existing index.
    pub fn add_node(&mut self, node: Node) -> NodeIndex {
        if let Some(&idx) = self.node_index.get(&node.id) {
            return idx;
        }
        let id = node.id.clone();
        let idx = self.graph.add_node(node);
        self.node_index.insert(id, idx);
        idx
    }

    /// Add or update a node. If a node with the same ID exists, replace its data
    /// (preserving the NodeIndex and all connected edges). Returns NodeIndex.
    pub fn upsert_node(&mut self, node: Node) -> NodeIndex {
        if let Some(&idx) = self.node_index.get(&node.id) {
            // Update existing node in-place.
            if let Some(existing) = self.graph.node_weight_mut(idx) {
                *existing = node;
            }
            return idx;
        }
        let id = node.id.clone();
        let idx = self.graph.add_node(node);
        self.node_index.insert(id, idx);
        idx
    }

    /// Add an edge between two nodes by their string IDs.
    /// Returns None if either node doesn't exist.
    /// Deduplicates: if an edge with the same kind already exists between
    /// the same two nodes, returns the existing edge index without adding.
    pub fn add_edge(&mut self, from_id: &str, to_id: &str, edge: Edge) -> Option<EdgeIndex> {
        let from = *self.node_index.get(from_id)?;
        let to = *self.node_index.get(to_id)?;
        // Check for existing edge with same kind between same nodes
        for existing in self.graph.edges_connecting(from, to) {
            if existing.weight().kind == edge.kind {
                return Some(existing.id());
            }
        }
        Some(self.graph.add_edge(from, to, edge))
    }

    /// Number of nodes.
    pub fn node_count(&self) -> usize {
        self.graph.node_count()
    }

    /// Number of edges.
    pub fn edge_count(&self) -> usize {
        self.graph.edge_count()
    }

    /// Get node by string ID.
    pub fn get_node(&self, id: &str) -> Option<&Node> {
        let idx = self.node_index.get(id)?;
        self.graph.node_weight(*idx)
    }

    /// Get underlying petgraph reference (for algorithms).
    pub fn inner(&self) -> &StableGraph<Node, Edge, Directed> {
        &self.graph
    }

    /// Remove a node by its string ID.
    /// StableGraph automatically removes all connected edges.
    /// Returns the removed Node, or None if not found.
    pub fn remove_node(&mut self, id: &str) -> Option<Node> {
        let idx = self.node_index.remove(id)?;
        self.graph.remove_node(idx)
    }

    /// Remove a single edge by its EdgeIndex.
    /// Returns the removed Edge, or None if not found.
    pub fn remove_edge(&mut self, edge_index: EdgeIndex) -> Option<Edge> {
        self.graph.remove_edge(edge_index)
    }

    /// Get all neighbors regardless of edge direction (union of incoming + outgoing).
    /// Used for clustering queries on the directed graph.
    /// Returns empty vec if node not found.
    pub fn neighbors_undirected(&self, id: &str) -> Vec<&Node> {
        let Some(&idx) = self.node_index.get(id) else {
            return vec![];
        };

        // Collect unique neighbor indices from both directions
        let mut seen = HashSet::new();
        for neighbor in self.graph.neighbors_directed(idx, Direction::Outgoing) {
            seen.insert(neighbor);
        }
        for neighbor in self.graph.neighbors_directed(idx, Direction::Incoming) {
            seen.insert(neighbor);
        }

        seen.into_iter()
            .filter_map(|n| self.graph.node_weight(n))
            .collect()
    }

    /// Get all neighbors with their connecting edge info (both directions).
    /// Returns (neighbor_node, edge, direction) triples.
    /// `direction` is "outgoing" or "incoming" relative to the queried node.
    /// Unlike `neighbors_undirected()`, this returns ALL edges including
    /// multi-edges between the same node pair (e.g., calls + imports).
    pub fn neighbors_with_edges(&self, id: &str) -> Vec<(&Node, &Edge, &'static str)> {
        let Some(&idx) = self.node_index.get(id) else {
            return vec![];
        };

        let mut results = Vec::new();

        // Outgoing edges: node → neighbor
        for edge_ref in self.graph.edges_directed(idx, Direction::Outgoing) {
            let neighbor_idx = edge_ref.target();
            if let Some(node) = self.graph.node_weight(neighbor_idx) {
                results.push((node, edge_ref.weight(), "outgoing"));
            }
        }

        // Incoming edges: neighbor → node
        for edge_ref in self.graph.edges_directed(idx, Direction::Incoming) {
            let neighbor_idx = edge_ref.source();
            if let Some(node) = self.graph.node_weight(neighbor_idx) {
                results.push((node, edge_ref.weight(), "incoming"));
            }
        }

        results
    }

    /// Merge another graph into this one.
    /// Nodes are deduplicated by ID (existing nodes are kept).
    /// All edges from the other graph are added.
    pub fn merge(&mut self, other: &KnowledgeGraph) {
        // Add all nodes from other (dedup by ID)
        for node in other.graph.node_weights() {
            self.add_node(node.clone());
        }

        // Add all edges from other
        for edge_ref in other.graph.edge_references() {
            let source = &other.graph[edge_ref.source()].id;
            let target = &other.graph[edge_ref.target()].id;
            self.add_edge(source, target, edge_ref.weight().clone());
        }
    }

    /// Serialize graph to compact JSON and write it atomically to `path`.
    /// Every writer of `graph.json` uses this (or `build --pretty`), so the
    /// file's format does not depend on which command ran last.
    pub fn save_to_json(&self, path: &std::path::Path) -> anyhow::Result<()> {
        self.save_to_json_with(path, false)
    }

    /// Serialize graph to JSON (pretty-printed when `pretty` is true).
    ///
    /// Output is buffered (one large write instead of one syscall per token)
    /// and written to `<path>.tmp` first, then renamed, so a crash or Ctrl-C
    /// never leaves a truncated graph.json behind for `query`/`serve`.
    pub fn save_to_json_with(&self, path: &std::path::Path, pretty: bool) -> anyhow::Result<()> {
        let nodes: Vec<&Node> = self.graph.node_weights().collect();

        #[derive(serde::Serialize)]
        struct GraphJson<'a> {
            directed: bool,
            nodes: Vec<&'a Node>,
            edges: Vec<EdgeJson<'a>>,
            #[serde(skip_serializing_if = "Vec::is_empty")]
            hyperedges: &'a Vec<crate::llm::Hyperedge>,
            #[serde(skip_serializing_if = "HashMap::is_empty")]
            entity_map: &'a HashMap<String, String>,
            #[serde(skip_serializing_if = "HashMap::is_empty")]
            community_labels: &'a HashMap<u32, String>,
        }

        #[derive(serde::Serialize)]
        struct EdgeJson<'a> {
            source: &'a str,
            target: &'a str,
            #[serde(flatten)]
            edge: &'a Edge,
        }

        let edges: Vec<EdgeJson> = self
            .graph
            .edge_indices()
            .filter_map(|idx| {
                let (a, b) = self.graph.edge_endpoints(idx)?;
                let edge = self.graph.edge_weight(idx)?;
                let source_node = self.graph.node_weight(a)?;
                let target_node = self.graph.node_weight(b)?;
                Some(EdgeJson {
                    source: &source_node.id,
                    target: &target_node.id,
                    edge,
                })
            })
            .collect();

        let json = GraphJson {
            directed: self.directed_mode,
            nodes,
            edges,
            hyperedges: &self.hyperedges,
            entity_map: &self.entity_map,
            community_labels: &self.community_labels,
        };

        write_json_atomic(path, &json, pretty)
    }

    /// Load a knowledge graph from a previously saved JSON file.
    /// Reconstructs the full graph including the node_index lookup map.
    pub fn load_from_json(path: &std::path::Path) -> anyhow::Result<Self> {
        /// Deserialization struct matching save format.
        #[derive(Deserialize)]
        struct GraphJson {
            #[serde(default = "default_directed")]
            directed: bool,
            nodes: Vec<Node>,
            edges: Vec<EdgeJson>,
            #[serde(default)]
            hyperedges: Vec<crate::llm::Hyperedge>,
            #[serde(default)]
            entity_map: HashMap<String, String>,
            #[serde(default)]
            community_labels: HashMap<u32, String>,
        }

        /// Default: directed = true (backward compat for files without the field).
        fn default_directed() -> bool {
            true
        }

        #[derive(Deserialize)]
        struct EdgeJson {
            source: String,
            target: String,
            #[serde(flatten)]
            edge: Edge,
        }

        let content = std::fs::read_to_string(path)?;
        let data: GraphJson = serde_json::from_str(&content)?;

        let mut kg = KnowledgeGraph::new_with_mode(data.directed);

        // Reconstruct nodes
        for node in data.nodes {
            kg.add_node(node);
        }

        // Reconstruct edges
        for edge_json in data.edges {
            kg.add_edge(&edge_json.source, &edge_json.target, edge_json.edge);
        }

        // Reconstruct hyperedges
        kg.hyperedges = data.hyperedges;

        // Reconstruct entity map
        kg.entity_map = data.entity_map;

        // Reconstruct community labels
        kg.community_labels = data.community_labels;

        Ok(kg)
    }

    /// Set community ID for a node by its string ID.
    /// Returns true if node was found and updated.
    pub fn set_community(&mut self, id: &str, community: u32) -> bool {
        if let Some(&idx) = self.node_index.get(id)
            && let Some(node) = self.graph.node_weight_mut(idx) {
                node.community = Some(community);
                return true;
            }
        false
    }

    /// Iterate over all node IDs in the graph.
    pub fn node_ids(&self) -> Vec<&str> {
        self.node_index.keys().map(|s| s.as_str()).collect()
    }

    /// Get all node indices (for algorithmic access).
    pub fn node_indices(&self) -> Vec<NodeIndex> {
        self.graph.node_indices().collect()
    }

    /// Get edge weight between two nodes by string ID.
    /// Returns the first edge found (directed: from → to).
    pub fn edge_weight(&self, from_id: &str, to_id: &str) -> Option<&Edge> {
        let &from = self.node_index.get(from_id)?;
        let &to = self.node_index.get(to_id)?;
        self.graph.find_edge(from, to).and_then(|e| self.graph.edge_weight(e))
    }

    /// Get node ID from a NodeIndex.
    pub fn node_id(&self, idx: NodeIndex) -> Option<&str> {
        self.graph.node_weight(idx).map(|n| n.id.as_str())
    }

    /// Get NodeIndex for a string ID.
    pub fn get_node_index(&self, id: &str) -> Option<NodeIndex> {
        self.node_index.get(id).copied()
    }

    /// Add a hyperedge (multi-node group relationship).
    pub fn add_hyperedge(&mut self, he: crate::llm::Hyperedge) {
        self.hyperedges.push(he);
    }

    /// Get all hyperedges.
    pub fn hyperedges(&self) -> &[crate::llm::Hyperedge] {
        &self.hyperedges
    }

    /// Get all edges as (source_id, target_id, edge_weight) triples.
    pub fn edges(&self) -> Vec<(&str, &str, &Edge)> {
        self.graph
            .edge_indices()
            .filter_map(|idx| {
                let (a, b) = self.graph.edge_endpoints(idx)?;
                let edge = self.graph.edge_weight(idx)?;
                let src = self.graph.node_weight(a)?;
                let tgt = self.graph.node_weight(b)?;
                Some((src.id.as_str(), tgt.id.as_str(), edge))
            })
            .collect()
    }

    /// Semantic merge deduplication (Level 3) with provenance tracking.
    ///
    /// Only *concept* nodes are candidates — nodes produced by LLM extraction
    /// (no `source_location`, a `source_file`, and not a file node). AST
    /// symbols and file nodes are distinct by definition (`DataField` vs
    /// `DateField`, `x.py` vs `x.js`) and are never merged.
    ///
    /// Candidates of the same kind are merged when their normalized labels are
    /// equal, or — for labels of at least `FUZZY_MIN_LEN` characters — within
    /// Levenshtein distance `distance_threshold`. Labels are normalized once
    /// and bucketed by exact label, so the common case is linear; fuzzy
    /// comparison only runs on long labels inside small prefix buckets.
    ///
    /// All edges pointing to merged nodes are redirected to the surviving node.
    /// Stores original IDs, labels, and source files as metadata on surviving nodes.
    /// Returns (nodes_merged, entity_map: old_id → canonical_id).
    pub fn semantic_merge_dedup(
        &mut self,
        distance_threshold: usize,
    ) -> (usize, HashMap<String, String>) {
        use std::collections::BTreeMap;

        /// Minimum normalized label length for fuzzy (non-exact) matching.
        /// Normalized labels are ASCII, so byte length equals character count.
        const FUZZY_MIN_LEN: usize = 10;
        /// Prefix buckets larger than this skip fuzzy matching (exact only).
        const FUZZY_MAX_BUCKET: usize = 2_000;

        // Candidates: (id, normalized label, kind). Sorted for determinism.
        let mut candidates: Vec<(String, String, NodeKind)> = self
            .graph
            .node_weights()
            .filter(|n| is_merge_candidate(n))
            .map(|n| (n.id.clone(), normalize_label(&n.label), n.kind.clone()))
            .filter(|(_, norm, _)| !norm.is_empty())
            .collect();
        candidates.sort_by(|a, b| a.0.cmp(&b.0));

        // The survivor is the shorter ID (ties broken lexicographically).
        fn survivor_key(id: &str) -> (usize, &str) {
            (id.len(), id)
        }

        let mut merge_map: HashMap<String, String> = HashMap::new(); // old_id → surviving_id

        // Pass 1: exact normalized-label match within the same kind.
        let mut exact: BTreeMap<(&NodeKind, &str), Vec<&str>> = BTreeMap::new();
        for (id, norm, kind) in &candidates {
            exact.entry((kind, norm.as_str())).or_default().push(id.as_str());
        }
        for ids in exact.values() {
            if ids.len() < 2 {
                continue;
            }
            let Some(survivor) = ids.iter().copied().min_by_key(|id| survivor_key(id)) else {
                continue;
            };
            for &id in ids {
                if id != survivor {
                    merge_map.insert(id.to_string(), survivor.to_string());
                }
            }
        }

        // Pass 2: fuzzy match on long labels, bucketed by (kind, 3-char prefix).
        // Inside a bucket, entries are sorted by length so the scan for a label
        // stops at the first one too long to be within the threshold, and each
        // comparison is a banded Levenshtein that gives up past the threshold.
        if distance_threshold > 0 {
            let mut buckets: BTreeMap<(&NodeKind, &str), Vec<(&str, &str)>> = BTreeMap::new();
            for (id, norm, kind) in &candidates {
                if merge_map.contains_key(id) || norm.len() < FUZZY_MIN_LEN {
                    continue;
                }
                buckets.entry((kind, &norm[..3])).or_default().push((id.as_str(), norm.as_str()));
            }
            let mut oversized = 0usize;
            for entries in buckets.values_mut() {
                if entries.len() < 2 {
                    continue;
                }
                if entries.len() > FUZZY_MAX_BUCKET {
                    oversized += 1;
                    continue;
                }
                entries.sort_by_key(|&(id, norm)| (norm.len(), id));
                for i in 0..entries.len() {
                    let (id_i, norm_i) = entries[i];
                    if merge_map.contains_key(id_i) {
                        continue;
                    }
                    for &(id_j, norm_j) in &entries[i + 1..] {
                        if norm_j.len() - norm_i.len() > distance_threshold {
                            break;
                        }
                        if merge_map.contains_key(id_j)
                            || norm_i == norm_j
                            || !levenshtein_within(norm_i.as_bytes(), norm_j.as_bytes(), distance_threshold)
                        {
                            continue;
                        }
                        if survivor_key(id_i) <= survivor_key(id_j) {
                            merge_map.insert(id_j.to_string(), id_i.to_string());
                        } else {
                            merge_map.insert(id_i.to_string(), id_j.to_string());
                            break;
                        }
                    }
                }
            }
            if oversized > 0 {
                tracing::info!(
                    "Semantic merge: {oversized} label bucket(s) over {FUZZY_MAX_BUCKET} entries used exact matching only"
                );
            }
        }

        // Resolve chains (a → b → c) so every entry points at a live survivor.
        let keys: Vec<String> = merge_map.keys().cloned().collect();
        for key in keys {
            let mut target = merge_map[&key].clone();
            let mut hops = 0;
            while let Some(next) = merge_map.get(&target) {
                if *next == key || hops > 16 {
                    break;
                }
                target = next.clone();
                hops += 1;
            }
            merge_map.insert(key, target);
        }
        merge_map.retain(|k, v| k != v);

        if merge_map.is_empty() {
            return (0, HashMap::new());
        }

        let merged_count = merge_map.len();

        // Store provenance metadata on surviving nodes before removal.
        // Group merged nodes by their surviving canonical node.
        let mut canonical_groups: HashMap<String, Vec<String>> = HashMap::new();
        for (old_id, surviving_id) in &merge_map {
            canonical_groups
                .entry(surviving_id.clone())
                .or_default()
                .push(old_id.clone());
        }

        // Collect labels and source files from nodes about to be merged.
        for old_ids in canonical_groups.values_mut() {
            old_ids.sort();
        }
        for (canonical_id, old_ids) in &canonical_groups {
            let merged_labels: Vec<String> = old_ids
                .iter()
                .filter_map(|id| self.get_node(id).map(|n| n.label.clone()))
                .collect();
            let merged_sources: Vec<String> = old_ids
                .iter()
                .filter_map(|id| {
                    self.get_node(id)
                        .and_then(|n| n.source_file.clone())
                })
                .collect();

            // Update surviving node's metadata with provenance.
            if let Some(idx) = self.node_index.get(canonical_id) {
                if let Some(node) = self.graph.node_weight_mut(*idx) {
                    // Append to existing aliases (in case of multi-pass dedup).
                    let existing_aliases = node
                        .metadata
                        .get("aliases")
                        .cloned()
                        .unwrap_or_default();
                    let new_aliases = if existing_aliases.is_empty() {
                        old_ids.join(",")
                    } else {
                        format!("{existing_aliases},{}", old_ids.join(","))
                    };
                    node.metadata
                        .insert("aliases".to_string(), new_aliases);

                    if !merged_labels.is_empty() {
                        let existing = node
                            .metadata
                            .get("merged_labels")
                            .cloned()
                            .unwrap_or_default();
                        let new_labels = if existing.is_empty() {
                            merged_labels.join(",")
                        } else {
                            format!("{existing},{}", merged_labels.join(","))
                        };
                        node.metadata
                            .insert("merged_labels".to_string(), new_labels);
                    }

                    if !merged_sources.is_empty() {
                        let existing = node
                            .metadata
                            .get("merged_sources")
                            .cloned()
                            .unwrap_or_default();
                        let new_sources = if existing.is_empty() {
                            merged_sources.join(",")
                        } else {
                            format!("{existing},{}", merged_sources.join(","))
                        };
                        node.metadata
                            .insert("merged_sources".to_string(), new_sources);
                    }
                }
            }
        }

        // Redirect edges: collect only the edges incident to merged nodes.
        let mut edge_data: Vec<(String, String, Edge)> = Vec::new();
        for old_id in merge_map.keys() {
            let Some(&idx) = self.node_index.get(old_id) else {
                continue;
            };
            for dir in [Direction::Outgoing, Direction::Incoming] {
                for e in self.graph.edges_directed(idx, dir) {
                    let src = &self.graph[e.source()].id;
                    let tgt = &self.graph[e.target()].id;
                    // An edge between two merged nodes is seen twice; keep one copy.
                    if dir == Direction::Incoming && merge_map.contains_key(src) {
                        continue;
                    }
                    edge_data.push((src.clone(), tgt.clone(), e.weight().clone()));
                }
            }
        }

        // Remove merged nodes (this also removes their edges).
        for old_id in merge_map.keys() {
            self.remove_node(old_id);
        }

        // Re-add redirected edges.
        for (src, tgt, edge) in edge_data {
            let new_src = merge_map.get(&src).unwrap_or(&src);
            let new_tgt = merge_map.get(&tgt).unwrap_or(&tgt);
            // Skip self-loops created by merging.
            if new_src != new_tgt {
                self.add_edge(new_src, new_tgt, edge);
            }
        }

        tracing::info!("Semantic merge: {merged_count} duplicate nodes merged");
        // Store entity map for JSON export.
        self.entity_map.extend(merge_map.clone());
        (merged_count, merge_map)
    }
}

/// Whether a node may take part in semantic label merging.
///
/// Only LLM concept nodes qualify: they carry a `source_file` (the document
/// they were extracted from) but no `source_location`, and are not file nodes.
/// AST symbols (which always have a line), file nodes (label == source_file),
/// AST placeholders (no source_file), rationale comments and domain nodes are
/// excluded.
fn is_merge_candidate(node: &Node) -> bool {
    !matches!(node.kind, NodeKind::Rationale | NodeKind::Domain)
        && node.source_location.is_none()
        && node.source_file.as_deref().is_some_and(|sf| sf != node.label)
}

/// Whether the Levenshtein distance between `a` and `b` is at most `k`.
/// Banded dynamic programming: O(len × k), and it stops as soon as every
/// cell of a row exceeds `k`.
fn levenshtein_within(a: &[u8], b: &[u8], k: usize) -> bool {
    let (a, b) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    if b.len() - a.len() > k {
        return false;
    }
    let over = k + 1;
    let mut prev: Vec<usize> = (0..=b.len()).map(|j| j.min(over)).collect();
    let mut cur = vec![over; b.len() + 1];
    for i in 1..=a.len() {
        let lo = i.saturating_sub(k).max(1);
        let hi = (i + k).min(b.len());
        cur[lo - 1] = if lo == 1 { i.min(over) } else { over };
        let mut row_min = cur[lo - 1];
        for j in lo..=hi {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let v = (prev[j - 1] + cost).min(prev[j] + 1).min(cur[j - 1] + 1).min(over);
            cur[j] = v;
            row_min = row_min.min(v);
        }
        if hi < b.len() {
            cur[hi + 1] = over;
        }
        if row_min > k {
            return false;
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()] <= k
}

/// Write `value` as JSON to `path` through a large buffer, via a temp file
/// that is renamed into place once fully written and flushed.
fn write_json_atomic<T: serde::Serialize>(
    path: &std::path::Path,
    value: &T,
    pretty: bool,
) -> anyhow::Result<()> {
    use std::io::Write;

    let mut tmp_name = path.as_os_str().to_owned();
    tmp_name.push(".tmp");
    let tmp_path = std::path::PathBuf::from(tmp_name);

    let result = (|| -> anyhow::Result<()> {
        let file = std::fs::File::create(&tmp_path)?;
        let mut writer = std::io::BufWriter::with_capacity(1 << 20, file);
        if pretty {
            serde_json::to_writer_pretty(&mut writer, value)?;
        } else {
            serde_json::to_writer(&mut writer, value)?;
        }
        writer.flush()?;
        drop(writer);
        std::fs::rename(&tmp_path, path)?;
        Ok(())
    })();

    if result.is_err() {
        let _ = std::fs::remove_file(&tmp_path);
    }
    result
}

/// Normalize a label for dedup comparison: Unicode NFKD decomposition to strip
/// diacritics, lowercase, and split into ASCII alphanumeric words on any other
/// character, so separator style does not matter ("Auth Service",
/// "auth-service", "auth_service" and "AuthService" all give "authservice").
/// Trailing variant words (`impl`, `test`, `spec`, `mock`) are dropped. The
/// result is ASCII.
fn normalize_label(label: &str) -> String {
    use unicode_normalization::UnicodeNormalization;

    const VARIANT_SUFFIXES: &[&str] = &["impl", "test", "spec", "mock"];
    let decomposed: String = label.nfkd().collect::<String>().to_lowercase();
    let mut words: Vec<&str> = decomposed
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    while words.len() > 1 && words.last().is_some_and(|w| VARIANT_SUFFIXES.contains(w)) {
        words.pop();
    }
    words.concat()
}

impl Default for KnowledgeGraph {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::types::{Confidence, Edge, EdgeKind, Node, NodeKind};

    fn make_node(id: &str, label: &str, kind: NodeKind) -> Node {
        Node {
            id: id.to_string(),
            label: label.to_string(),
            kind,
            source_file: Some("test.rs".to_string()),
            source_location: None,
            community: None,
            metadata: HashMap::new(),
        }
    }

    fn make_edge() -> Edge {
        Edge {
            kind: EdgeKind::Contains,
            confidence: Confidence::Extracted,
            confidence_score: 1.0,
            weight: 1.0,
            source_file: None,
            source_location: None,
        }
    }

    #[test]
    fn test_semantic_merge_stores_aliases() {
        let mut graph = KnowledgeGraph::new();
        // "parse_config" normalizes to "parseconfig", "parseconfigx" normalizes to "parseconfigx"
        // Levenshtein distance = 1 (trailing 'x'), within threshold of 2.
        graph.add_node(make_node("parse_config", "parse_config", NodeKind::Code));
        graph.add_node(make_node("parseconfigx", "parseconfigx", NodeKind::Code));
        graph.add_edge("test_file", "parse_config", make_edge());

        let (merged, entity_map) = graph.semantic_merge_dedup(2);
        assert_eq!(merged, 1);
        assert_eq!(entity_map.len(), 1);

        // The surviving node should have aliases metadata.
        let surviving_id = entity_map.values().next().unwrap();
        let node = graph.get_node(surviving_id).unwrap();
        assert!(node.metadata.contains_key("aliases"));
    }

    #[test]
    fn test_semantic_merge_entity_map() {
        let mut graph = KnowledgeGraph::new();
        // "get_user_profile" → "getuserprofile", "getuserprofilex", distance = 1
        graph.add_node(make_node("get_user_profile", "get_user_profile", NodeKind::Code));
        graph.add_node(make_node("getuserprofilex", "getuserprofilex", NodeKind::Code));

        let (merged, entity_map) = graph.semantic_merge_dedup(2);
        assert_eq!(merged, 1);

        // entity_map should map old → canonical
        let old_id = entity_map.keys().next().unwrap();
        let canonical_id = &entity_map[old_id];
        assert!(graph.get_node(canonical_id).is_some());
        assert!(graph.get_node(old_id).is_none()); // merged away
    }

    #[test]
    fn test_semantic_merge_no_cross_kind_merge() {
        let mut graph = KnowledgeGraph::new();
        graph.add_node(make_node("config", "config", NodeKind::Code));
        graph.add_node(make_node("configs", "configs", NodeKind::Document));

        let (merged, _) = graph.semantic_merge_dedup(2);
        assert_eq!(merged, 0); // Different kinds, should not merge
    }

    #[test]
    fn test_normalize_label_unicode() {
        // NFKC normalization: ﬁ → fi, café → cafe (with combining accent)
        assert_eq!(normalize_label("café"), "cafe");
        assert_eq!(normalize_label("naïve"), "naive");
        // Punctuation stripped
        assert_eq!(normalize_label("get_user"), "getuser");
        assert_eq!(normalize_label("GET-USER"), "getuser");
    }

    #[test]
    fn test_normalize_label_separators_are_equivalent() {
        for l in ["Auth Service", "auth-service", "auth_service", "AuthService", "auth.service impl"] {
            assert_eq!(normalize_label(l), "authservice", "{l}");
        }
        assert_eq!(normalize_label("Test"), "test");
    }

    #[test]
    fn test_levenshtein_within_matches_full_distance() {
        let words = [
            "", "a", "abc", "abd", "kitten", "sitting", "authservice", "authsvc", "getuserprofile",
            "getuserprofiles", "setuserprofile", "flaw", "lawn", "xxxxxxxxxxxx",
        ];
        for a in words {
            for b in words {
                let d = strsim::levenshtein(a, b);
                for k in 0..5 {
                    assert_eq!(levenshtein_within(a.as_bytes(), b.as_bytes(), k), d <= k, "{a} {b} {k}");
                }
            }
        }
    }

    #[test]
    fn test_normalize_label_suffix_stripping() {
        // After punctuation stripping, "_impl" becomes "impl" appended directly.
        // The suffix strip uses no-space match since underscores are stripped.
        assert_eq!(normalize_label("parser impl"), "parser");
        assert_eq!(normalize_label("parser test"), "parser");
        assert_eq!(normalize_label("parser spec"), "parser");
        assert_eq!(normalize_label("parser mock"), "parser");
        // Should NOT strip if the suffix is part of the word
        assert_eq!(normalize_label("implementation"), "implementation");
    }

    #[test]
    fn test_entity_map_persists_in_graph() {
        let mut graph = KnowledgeGraph::new();
        // "run_task_queue" → "runtaskqueue", "runtaskqueuex", distance = 1
        graph.add_node(make_node("run_task_queue", "run_task_queue", NodeKind::Code));
        graph.add_node(make_node("runtaskqueuex", "runtaskqueuex", NodeKind::Code));

        graph.semantic_merge_dedup(2);
        assert!(!graph.entity_map.is_empty());
    }

    fn ast_symbol(id: &str, label: &str, file: &str, line: usize) -> Node {
        Node {
            id: id.to_string(),
            label: label.to_string(),
            kind: NodeKind::Code,
            source_file: Some(file.to_string()),
            source_location: Some(format!("L{line}")),
            community: None,
            metadata: HashMap::new(),
        }
    }

    fn file_node(path: &str) -> Node {
        Node {
            id: make_id(&[path]),
            label: path.to_string(),
            kind: NodeKind::Code,
            source_file: Some(path.to_string()),
            source_location: None,
            community: None,
            metadata: HashMap::new(),
        }
    }

    #[test]
    fn test_semantic_merge_never_merges_ast_symbols() {
        let mut graph = KnowledgeGraph::new();
        graph.add_node(ast_symbol("a_datafield", "DataField", "a.ts", 1));
        graph.add_node(ast_symbol("b_datefield", "DateField", "b.ts", 1));
        graph.add_node(ast_symbol("c_tabs", "Tabs", "c.ts", 3));
        graph.add_node(ast_symbol("c_table", "Table", "c.ts", 9));
        // Same label in two files is still two distinct symbols.
        graph.add_node(ast_symbol("x_syncpod", "syncPod", "x.go", 5));
        graph.add_node(ast_symbol("y_syncpod", "syncPod", "y.go", 7));

        let (merged, _) = graph.semantic_merge_dedup(2);
        assert_eq!(merged, 0);
        assert_eq!(graph.node_count(), 6);
    }

    #[test]
    fn test_semantic_merge_never_merges_file_nodes() {
        let mut graph = KnowledgeGraph::new();
        graph.add_node(file_node("po/purchase_order.py"));
        graph.add_node(file_node("po/purchase_order.js"));
        graph.add_node(file_node("ui/tabs.tsx"));
        graph.add_node(file_node("ui/stats.tsx"));
        graph.add_node(file_node("ui/table.tsx"));

        let (merged, _) = graph.semantic_merge_dedup(2);
        assert_eq!(merged, 0);
        assert_eq!(graph.node_count(), 5);
    }

    #[test]
    fn test_semantic_merge_exact_concept_match() {
        let mut graph = KnowledgeGraph::new();
        let mut a = make_node("auth_service", "Auth Service", NodeKind::Document);
        a.source_file = Some("docs/a.md".into());
        let mut b = make_node("authservice_2", "auth-service", NodeKind::Document);
        b.source_file = Some("docs/b.md".into());
        let mut c = make_node("authservice_long_3", "AuthService", NodeKind::Document);
        c.source_file = Some("docs/c.md".into());
        graph.add_node(a);
        graph.add_node(b);
        graph.add_node(c);
        graph.add_node(make_node("other", "other", NodeKind::Document));
        graph.add_edge("authservice_2", "other", make_edge());

        // Threshold 0: only the exact pass runs, so separator style alone
        // ("Auth Service", "auth-service", "AuthService") must not matter.
        let (merged, map) = graph.semantic_merge_dedup(0);
        assert_eq!(merged, 2);
        assert_eq!(map["authservice_2"], "auth_service");
        assert_eq!(map["authservice_long_3"], "auth_service");
        // Edge was redirected onto the survivor.
        assert!(graph.edge_weight("auth_service", "other").is_some());
    }

    #[test]
    fn test_semantic_merge_short_concepts_not_fuzzy_matched() {
        let mut graph = KnowledgeGraph::new();
        graph.add_node(make_node("datafield", "DataField", NodeKind::Document));
        graph.add_node(make_node("datefield", "DateField", NodeKind::Document));

        let (merged, _) = graph.semantic_merge_dedup(2);
        assert_eq!(merged, 0);
    }
}
