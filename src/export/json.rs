//! JSON export — NetworkX-compatible node-link format.

use crate::graph::KnowledgeGraph;
use std::path::Path;

/// Export graph as pretty-printed JSON to the given path, in the
/// `{ directed, nodes, edges }` NetworkX node-link format. Unlike the
/// `graph.json` data file (compact by default), an export is meant to be read.
pub fn export(graph: &KnowledgeGraph, output: &Path) -> anyhow::Result<()> {
    graph.save_to_json_with(output, true)
}
