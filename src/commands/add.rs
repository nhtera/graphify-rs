//! Add command — ingest URL, file, paper, or tweet into the graph.

use std::path::PathBuf;

/// Arguments for the `add` subcommand.
#[derive(clap::Args, Debug)]
pub struct AddArgs {
    /// URL or file path to add
    pub source: String,

    /// Output directory for graph data
    #[arg(short, long, default_value = "./graph_data", env = "GRAPHIFY_OUTPUT")]
    pub output: PathBuf,

    /// Author attribution
    #[arg(long)]
    pub author: Option<String>,

    /// Contributor attribution (who added this)
    #[arg(long)]
    pub contributor: Option<String>,

    /// Verbose output
    #[arg(short, long)]
    pub verbose: bool,
}

pub async fn run(_args: AddArgs) -> anyhow::Result<()> {
    todo!("Add command not yet implemented")
}
