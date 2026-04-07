//! Spec command — ingest graph into a declarative wiki structure.

use std::path::PathBuf;

/// Arguments for the `spec` subcommand.
#[derive(clap::Args, Debug)]
pub struct SpecArgs {
    /// Graph data directory
    #[arg(short, long, default_value = "./graph_data", env = "GRAPHIFY_OUTPUT")]
    pub graph_dir: PathBuf,

    /// Target wiki directory
    #[arg(short, long)]
    pub target: PathBuf,

    /// Path to SPEC file defining wiki structure
    #[arg(long)]
    pub spec_file: Option<PathBuf>,

    /// Verbose output
    #[arg(short, long)]
    pub verbose: bool,
}

pub async fn run(_args: SpecArgs) -> anyhow::Result<()> {
    todo!("Spec command not yet implemented")
}
