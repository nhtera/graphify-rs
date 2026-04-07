//! Report command — generate GRAPH_REPORT.md with god nodes & insights.

use std::path::PathBuf;

/// Arguments for the `report` subcommand.
#[derive(clap::Args, Debug)]
pub struct ReportArgs {
    /// Graph data directory
    #[arg(short, long, default_value = "./graph_data", env = "GRAPHIFY_OUTPUT")]
    pub graph_dir: PathBuf,

    /// Output file path for report
    #[arg(short, long)]
    pub output: Option<PathBuf>,

    /// Verbose output
    #[arg(short, long)]
    pub verbose: bool,
}

pub async fn run(_args: ReportArgs) -> anyhow::Result<()> {
    todo!("Report command not yet implemented")
}
