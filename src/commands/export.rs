//! Export command — export graph to various formats.

use std::path::PathBuf;

/// Arguments for the `export` subcommand.
#[derive(clap::Args, Debug)]
pub struct ExportArgs {
    /// Graph data directory
    #[arg(short, long, default_value = "./graph_data", env = "GRAPHIFY_OUTPUT")]
    pub graph_dir: PathBuf,

    /// Export format: json, html, obsidian, graphml, neo4j, svg
    #[arg(short, long, default_value = "json")]
    pub format: String,

    /// Output path (defaults to graph_dir)
    #[arg(short, long)]
    pub output: Option<PathBuf>,

    /// Neo4j bolt URL (for direct push)
    #[arg(long)]
    pub neo4j_url: Option<String>,

    /// Verbose output
    #[arg(short, long)]
    pub verbose: bool,
}

pub async fn run(_args: ExportArgs) -> anyhow::Result<()> {
    todo!("Export command not yet implemented")
}
