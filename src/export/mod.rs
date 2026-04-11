//! Multi-format graph export.
//!
//! Supports 7 formats: JSON, HTML, GraphML, Obsidian vault, Obsidian Canvas,
//! SVG diagram, and Neo4j Cypher. Each format is in its own submodule.
//!
//! Use `ExportFormat::from_str_loose` for case-insensitive format parsing,
//! and `export_graph` to dispatch to the appropriate writer.

pub mod graphml;
pub mod html;
pub(crate) mod html_data;
pub(crate) mod html_template;
pub mod json;
pub mod canvas;
pub mod neo4j;
pub mod obsidian;
pub mod svg;

use crate::graph::KnowledgeGraph;
use std::path::Path;

/// Supported export formats.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExportFormat {
    Json,
    Html,
    GraphMl,
    Obsidian,
    Canvas,
    Svg,
    Neo4j,
    /// Wiki export — generates spec-style wiki articles (index + communities + god nodes).
    Wiki,
}

impl ExportFormat {
    /// Parse format string (case-insensitive).
    pub fn from_str_loose(s: &str) -> Option<Self> {
        match s.to_lowercase().as_str() {
            "json" => Some(Self::Json),
            "html" => Some(Self::Html),
            "graphml" => Some(Self::GraphMl),
            "obsidian" => Some(Self::Obsidian),
            "canvas" => Some(Self::Canvas),
            "svg" => Some(Self::Svg),
            "neo4j" | "cypher" => Some(Self::Neo4j),
            "wiki" => Some(Self::Wiki),
            _ => None,
        }
    }

    /// All valid format names (for error messages).
    pub fn valid_names() -> &'static [&'static str] {
        &["json", "html", "graphml", "obsidian", "canvas", "svg", "neo4j", "wiki"]
    }
}

/// Export a knowledge graph to the specified format.
pub fn export_graph(
    graph: &KnowledgeGraph,
    format: &ExportFormat,
    output: &Path,
) -> anyhow::Result<()> {
    match format {
        ExportFormat::Json => json::export(graph, output),
        ExportFormat::Html => html::export(graph, output),
        ExportFormat::GraphMl => graphml::export(graph, output),
        ExportFormat::Obsidian => obsidian::export(graph, output),
        ExportFormat::Canvas => canvas::export(graph, output),
        ExportFormat::Svg => svg::export(graph, output),
        ExportFormat::Neo4j => neo4j::export(graph, output),
        ExportFormat::Wiki => {
            // Wiki export delegates to Obsidian vault format
            // (same as `spec` command — community + god-node articles).
            obsidian::export(graph, output)
        }
    }
}
