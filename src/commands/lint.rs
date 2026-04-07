//! Lint command — check graph health and find inconsistencies.

use std::path::PathBuf;

/// Arguments for the `lint` subcommand.
#[derive(clap::Args, Debug)]
pub struct LintArgs {
    /// Graph data directory
    #[arg(short, long, default_value = "./graph_data", env = "GRAPHIFY_OUTPUT")]
    pub graph_dir: PathBuf,

    /// Fix auto-fixable issues
    #[arg(long)]
    pub fix: bool,

    /// Verbose output
    #[arg(short, long)]
    pub verbose: bool,
}

pub async fn run(_args: LintArgs) -> anyhow::Result<()> {
    todo!("Lint command not yet implemented")
}
