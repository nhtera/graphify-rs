//! JSON export — NetworkX-compatible node-link format.

use crate::graph::KnowledgeGraph;
use std::path::Path;

/// Export graph as JSON to the given path.
/// Reuses the graph's built-in `save_to_json` which produces
/// `{ directed, nodes, edges }` matching NetworkX node-link format.
pub fn export(graph: &KnowledgeGraph, output: &Path) -> anyhow::Result<()> {
    graph.save_to_json(output)?;
    Ok(())
}
