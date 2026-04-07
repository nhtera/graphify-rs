//! Query command — ask questions about the knowledge graph.

use std::path::PathBuf;

/// Arguments for the `query` subcommand.
#[derive(clap::Args, Debug)]
pub struct QueryArgs {
    /// Natural language query
    pub question: String,

    /// Graph data directory
    #[arg(short, long, default_value = "./graph_data", env = "GRAPHIFY_OUTPUT")]
    pub graph_dir: PathBuf,

    /// Use DFS traversal instead of BFS
    #[arg(long)]
    pub dfs: bool,

    /// Maximum token budget for answer
    #[arg(long, default_value = "1500")]
    pub budget: usize,

    /// Verbose output
    #[arg(short, long)]
    pub verbose: bool,
}

pub async fn run(_args: QueryArgs) -> anyhow::Result<()> {
    todo!("Query command not yet implemented")
}
