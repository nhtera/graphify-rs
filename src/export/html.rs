//! HTML export — self-contained vis.js interactive graph visualization.
//!
//! Orchestrates data building (html_data) and template rendering (html_template)
//! to produce a single self-contained HTML file with:
//! - Sidebar panels: search, node info, community legend, statistics
//! - Edge styling by confidence level (solid/dashed/dotted)
//! - Node sizing proportional to degree
//! - Hyperedge rendering via convex hull overlays
//! - Physics controls (pause/resume/reset)

use crate::export::html_data::{
    build_edges_json, build_legend_json, build_nodes_json, compute_stats, MAX_NODES_FOR_HTML,
};
use crate::export::html_template;
use crate::graph::KnowledgeGraph;
use std::path::Path;

/// Export graph as a self-contained HTML file with vis.js visualization.
pub fn export(graph: &KnowledgeGraph, output: &Path) -> anyhow::Result<()> {
    let mut ids: Vec<&str> = graph.node_ids();
    ids.sort();

    let truncated_from = if ids.len() > MAX_NODES_FOR_HTML {
        let total = ids.len();
        ids.truncate(MAX_NODES_FOR_HTML);
        Some(total)
    } else {
        None
    };

    // Build all data payloads.
    let nodes_json = build_nodes_json(graph, &ids);
    let edges_json = build_edges_json(graph, &ids);
    let legend_json = build_legend_json(graph, &ids);
    let stats = compute_stats(graph, &ids, truncated_from);

    // Render full HTML from template.
    let html = html_template::build_html(&nodes_json, &edges_json, &legend_json, &stats);

    std::fs::write(output, html)?;
    Ok(())
}
