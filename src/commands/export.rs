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

    /// Neo4j bolt URI for live push (e.g. bolt://localhost:7687)
    #[arg(long, requires = "neo4j_user")]
    pub neo4j_uri: Option<String>,

    /// Neo4j username
    #[arg(long)]
    pub neo4j_user: Option<String>,

    /// Neo4j password
    #[arg(long)]
    pub neo4j_password: Option<String>,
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

    // Neo4j live push (requires `neo4j` feature)
    #[cfg(feature = "neo4j")]
    if let Some(uri) = &args.neo4j_uri {
        let user = args.neo4j_user.as_deref().unwrap_or("neo4j");
        let password = args.neo4j_password.as_deref().unwrap_or("");
        let (nodes, edges) =
            crate::export::neo4j::push_to_neo4j(&graph, uri, user, password).await?;
        println!("\u{2713} Pushed to Neo4j: {nodes} nodes, {edges} edges");
    }

    #[cfg(not(feature = "neo4j"))]
    if args.neo4j_uri.is_some() {
        anyhow::bail!(
            "Neo4j push requires the `neo4j` feature. Rebuild with: cargo build --features neo4j"
        );
    }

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
