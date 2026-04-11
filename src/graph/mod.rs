//! Core knowledge graph module.
//!
//! Wraps petgraph's StableGraph with domain-specific types
//! (Node, Edge, NodeKind, EdgeKind, Confidence).

mod types;

pub use types::{Confidence, Edge, EdgeKind, Node, NodeKind, make_id};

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
}

impl KnowledgeGraph {
    /// Create an empty knowledge graph (directed mode by default).
    pub fn new() -> Self {
        Self {
            graph: StableGraph::new(),
            node_index: HashMap::new(),
            hyperedges: Vec::new(),
            directed_mode: true,
        }
    }

    /// Create an empty knowledge graph with explicit directed/undirected mode.
    pub fn new_with_mode(directed: bool) -> Self {
        Self {
            graph: StableGraph::new(),
            node_index: HashMap::new(),
            hyperedges: Vec::new(),
            directed_mode: directed,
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

    /// Serialize graph to JSON and write to file.
    pub fn save_to_json(&self, path: &std::path::Path) -> anyhow::Result<()> {
        let nodes: Vec<&Node> = self.graph.node_weights().collect();

        #[derive(serde::Serialize)]
        struct GraphJson<'a> {
            directed: bool,
            nodes: Vec<&'a Node>,
            edges: Vec<EdgeJson<'a>>,
            #[serde(skip_serializing_if = "Vec::is_empty")]
            hyperedges: &'a Vec<crate::llm::Hyperedge>,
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
        };

        let file = std::fs::File::create(path)?;
        serde_json::to_writer_pretty(file, &json)?;

        Ok(())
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

    /// Semantic merge deduplication (Level 3).
    /// Groups nodes by normalized label and merges near-duplicates
    /// (same NodeKind, Levenshtein distance ≤ threshold).
    /// All edges pointing to merged nodes are redirected to the surviving node.
    /// Returns the number of nodes merged.
    pub fn semantic_merge_dedup(&mut self, distance_threshold: usize) -> usize {
        use std::collections::BTreeMap;

        // Build normalized label → list of (id, kind) for grouping.
        let nodes: Vec<(String, String, NodeKind)> = self
            .graph
            .node_weights()
            .map(|n| {
                let normalized = normalize_label(&n.label);
                (n.id.clone(), normalized, n.kind.clone())
            })
            .collect();

        // Group by (normalized_label_prefix, kind) for candidate pairs.
        // Use first 3 chars as bucket key to avoid O(n²) comparison.
        let mut buckets: BTreeMap<(String, String), Vec<String>> = BTreeMap::new();
        for (id, norm, kind) in &nodes {
            let prefix = norm.chars().take(3).collect::<String>();
            let kind_str = format!("{kind:?}");
            buckets
                .entry((prefix, kind_str))
                .or_default()
                .push(id.clone());
        }

        // Find merge pairs within each bucket.
        let mut merge_map: HashMap<String, String> = HashMap::new(); // old_id → surviving_id

        for (_, ids) in &buckets {
            if ids.len() < 2 {
                continue;
            }
            for i in 0..ids.len() {
                if merge_map.contains_key(&ids[i]) {
                    continue;
                }
                let Some(node_i) = self.get_node(&ids[i]) else {
                    continue;
                };
                let label_i = normalize_label(&node_i.label);
                let kind_i = node_i.kind.clone();

                for j in (i + 1)..ids.len() {
                    if merge_map.contains_key(&ids[j]) {
                        continue;
                    }
                    let Some(node_j) = self.get_node(&ids[j]) else {
                        continue;
                    };
                    // Same kind check
                    if node_j.kind != kind_i {
                        continue;
                    }
                    // Never merge a file node with a symbol node.
                    // File nodes: source_file == label (self-referential, set in build.rs Step 3).
                    // Symbol nodes: source_file != label (points to parent file).
                    let i_is_file = node_i.source_file.as_deref() == Some(&node_i.label);
                    let j_is_file = node_j.source_file.as_deref() == Some(&node_j.label);
                    if i_is_file != j_is_file {
                        continue;
                    }
                    let label_j = normalize_label(&node_j.label);

                    let dist = strsim::levenshtein(&label_i, &label_j);
                    if dist <= distance_threshold && dist > 0 {
                        // Keep the node with the shorter ID (more likely the AST-derived one).
                        if ids[i].len() <= ids[j].len() {
                            merge_map.insert(ids[j].clone(), ids[i].clone());
                        } else {
                            merge_map.insert(ids[i].clone(), ids[j].clone());
                        }
                    }
                }
            }
        }

        if merge_map.is_empty() {
            return 0;
        }

        let merged_count = merge_map.len();

        // Redirect edges: collect all edges involving merged nodes.
        let edge_data: Vec<(String, String, Edge)> = self
            .graph
            .edge_indices()
            .filter_map(|idx| {
                let (a, b) = self.graph.edge_endpoints(idx)?;
                let edge = self.graph.edge_weight(idx)?.clone();
                let src_id = self.graph.node_weight(a)?.id.clone();
                let tgt_id = self.graph.node_weight(b)?.id.clone();
                Some((src_id, tgt_id, edge))
            })
            .collect();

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
        merged_count
    }
}

/// Normalize a label for dedup comparison: lowercase, strip punctuation/underscores.
fn normalize_label(label: &str) -> String {
    label
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == ' ')
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

impl Default for KnowledgeGraph {
    fn default() -> Self {
        Self::new()
    }
}
