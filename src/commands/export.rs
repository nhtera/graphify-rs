//! Export command — export graph to various formats.

use crate::export::{self, ExportFormat};
use crate::graph::KnowledgeGraph;
use std::path::{Path, PathBuf};

/// Arguments for the `export` subcommand.
#[derive(clap::Args, Debug)]
pub struct ExportArgs {
    /// Graph data directory
    #[arg(short, long, default_value = "./graphify-out", env = "GRAPHIFY_OUTPUT")]
    pub graph_dir: PathBuf,

    /// Export format: json, html, obsidian, graphml, neo4j, svg
    #[arg(short, long, default_value = "json")]
    pub format: String,

    /// Output path (defaults based on format)
    #[arg(short, long)]
    pub output: Option<PathBuf>,

    /// Verbose output
    #[arg(short, long)]
    pub verbose: bool,
}

pub async fn run(args: ExportArgs) -> anyhow::Result<()> {
    // Validate format
    let format = ExportFormat::from_str_loose(&args.format).ok_or_else(|| {
        anyhow::anyhow!(
            "Unknown export format '{}'. Valid formats: {}",
            args.format,
            ExportFormat::valid_names().join(", ")
        )
    })?;

    // Load graph
    let graph_json = args.graph_dir.join("graph.json");
    if !graph_json.exists() {
        anyhow::bail!(
            "No graph found at {}. Run `graphify-rs build` first.",
            graph_json.display()
        );
    }

    let graph = KnowledgeGraph::load_from_json(&graph_json)?;
    tracing::info!(
        "Loaded graph: {} nodes, {} edges",
        graph.node_count(),
        graph.edge_count()
    );

    // Determine output path
    let output = args.output.unwrap_or_else(|| default_output(&args.graph_dir, &format));

    // Ensure parent directory exists (for file outputs)
    if let Some(parent) = output.parent() {
        std::fs::create_dir_all(parent)?;
    }

    // Export
    export::export_graph(&graph, &format, &output)?;

    println!(
        "\u{2713} Exported {} format to: {}",
        args.format,
        output.display()
    );

    Ok(())
}

/// Default output path based on format.
fn default_output(graph_dir: &Path, format: &ExportFormat) -> PathBuf {
    match format {
        ExportFormat::Json => graph_dir.join("export.json"),
        ExportFormat::Html => graph_dir.join("graph.html"),
        ExportFormat::GraphMl => graph_dir.join("graph.graphml"),
        ExportFormat::Obsidian => graph_dir.join("obsidian_vault"),
        ExportFormat::Canvas => graph_dir.join("graph.canvas"),
        ExportFormat::Svg => graph_dir.join("graph.svg"),
        ExportFormat::Neo4j => graph_dir.join("graph.cypher"),
        ExportFormat::Wiki => graph_dir.join("wiki"),
    }
}
