//! Core knowledge graph module.
//!
//! Wraps petgraph's StableGraph with domain-specific types
//! (Node, Edge, NodeKind, EdgeKind, Confidence).

mod types;

pub use types::{Confidence, Edge, EdgeKind, Node, NodeKind};

use petgraph::stable_graph::{EdgeIndex, NodeIndex, StableGraph};
use petgraph::Directed;
use std::collections::HashMap;

/// The core knowledge graph — wraps petgraph StableGraph (directed).
/// Directed edges preserve semantic fidelity (calls, imports, extends).
/// Use `neighbors_undirected()` for undirected queries during clustering.
pub struct KnowledgeGraph {
    /// Underlying petgraph directed graph.
    graph: StableGraph<Node, Edge, Directed>,
    /// Map from node ID string to petgraph NodeIndex for fast lookup.
    node_index: HashMap<String, NodeIndex>,
}

impl KnowledgeGraph {
    /// Create an empty knowledge graph.
    pub fn new() -> Self {
        Self {
            graph: StableGraph::new(),
            node_index: HashMap::new(),
        }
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

    /// Add an edge between two nodes by their string IDs.
    /// Returns None if either node doesn't exist.
    pub fn add_edge(&mut self, from_id: &str, to_id: &str, edge: Edge) -> Option<EdgeIndex> {
        let from = self.node_index.get(from_id)?;
        let to = self.node_index.get(to_id)?;
        Some(self.graph.add_edge(*from, *to, edge))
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

    /// Serialize graph to JSON and write to file.
    pub fn save_to_json(&self, path: &std::path::Path) -> anyhow::Result<()> {
        let nodes: Vec<&Node> = self.graph.node_weights().collect();

        #[derive(serde::Serialize)]
        struct GraphJson<'a> {
            directed: bool,
            nodes: Vec<&'a Node>,
            edges: Vec<EdgeJson<'a>>,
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
            directed: true,
            nodes,
            edges,
        };

        let file = std::fs::File::create(path)?;
        serde_json::to_writer_pretty(file, &json)?;

        Ok(())
    }
}

impl Default for KnowledgeGraph {
    fn default() -> Self {
        Self::new()
    }
}
