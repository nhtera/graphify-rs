//! Watch command — monitor file changes and rebuild graph incrementally.

use std::path::PathBuf;

/// Arguments for the `watch` subcommand.
#[derive(clap::Args, Debug)]
pub struct WatchArgs {
    /// Path to watch
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Output directory for graph data
    #[arg(short, long, default_value = "./graph_data", env = "GRAPHIFY_OUTPUT")]
    pub output: PathBuf,

    /// Debounce interval in milliseconds
    #[arg(long, default_value = "500")]
    pub debounce_ms: u64,

    /// Verbose output
    #[arg(short, long)]
    pub verbose: bool,
}

pub async fn run(_args: WatchArgs) -> anyhow::Result<()> {
    todo!("Watch command not yet implemented")
}
