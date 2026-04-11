//! Save-result command — save Q&A pairs for the feedback loop.
//!
//! Allows external tools and agents to inject query results into the graph
//! memory directory for future re-extraction on `--update` builds.

use crate::commands::query::query_format::save_query_memory;
use std::path::PathBuf;

/// Arguments for the `save-result` subcommand.
#[derive(clap::Args, Debug)]
pub struct SaveResultArgs {
    /// The question that was asked
    #[arg(long)]
    pub question: String,

    /// The answer/result text
    #[arg(long)]
    pub answer: String,

    /// Query type: query, path_query, or explain
    #[arg(long, default_value = "query")]
    pub query_type: String,

    /// Source node IDs involved (comma-separated)
    #[arg(long, value_delimiter = ',')]
    pub nodes: Vec<String>,

    /// Graph data directory
    #[arg(short = 'g', long, default_value = "./graphify-out", env = "GRAPHIFY_OUTPUT")]
    pub graph_dir: PathBuf,
}

pub async fn run(args: SaveResultArgs) -> anyhow::Result<()> {
    // Build a result text with type annotation.
    let result_text = format!(
        "type: {}\n\n{}",
        args.query_type, args.answer
    );

    save_query_memory(
        &args.graph_dir,
        &args.question,
        &result_text,
        &args.nodes,
    )?;

    println!(
        "Saved result to {}/memory/",
        args.graph_dir.display()
    );
    Ok(())
}
