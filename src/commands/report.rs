//! Report command — generate GRAPH_REPORT.md with god nodes & insights.

use crate::graph::KnowledgeGraph;
use crate::report::{generate_report, generate_report_with_diff};
use std::path::{Path, PathBuf};

/// Arguments for the `report` subcommand.
#[derive(clap::Args, Debug)]
pub struct ReportArgs {
    /// Graph data directory
    #[arg(short, long, default_value = "./graphify-out", env = "GRAPHIFY_OUTPUT")]
    pub graph_dir: PathBuf,

    /// Output file path for report
    #[arg(short, long)]
    pub output: Option<PathBuf>,

    /// Compare current graph with an old snapshot (path to old graph.json)
    #[arg(long, value_name = "OLD_GRAPH_JSON")]
    pub diff: Option<PathBuf>,

    /// Verbose output
    #[arg(short, long)]
    pub verbose: bool,
}

pub async fn run(args: ReportArgs) -> anyhow::Result<()> {
    let graph_json = args.graph_dir.join("graph.json");
    if !graph_json.exists() {
        anyhow::bail!(
            "No graph.json found in '{}'. Run `graphify-rs build` first.",
            args.graph_dir.display()
        );
    }

    let graph = KnowledgeGraph::load_from_json(&graph_json)?;

    let output = args
        .output
        .unwrap_or_else(|| default_output(&args.graph_dir));

    // Create parent directory if needed.
    if let Some(parent) = output.parent() {
        std::fs::create_dir_all(parent)?;
    }

    if let Some(diff_path) = &args.diff {
        // Validate diff path exists
        if !diff_path.exists() {
            anyhow::bail!(
                "Old graph snapshot not found: '{}'. Provide a valid graph.json path.",
                diff_path.display()
            );
        }
        let old_graph = KnowledgeGraph::load_from_json(diff_path)?;
        generate_report_with_diff(&graph, Some(&old_graph), &output)?;
    } else {
        generate_report(&graph, &output)?;
    }

    if args.verbose {
        println!("Report written to {}", output.display());
    }

    Ok(())
}

/// Default output path: `graph_dir/GRAPH_REPORT.md`.
fn default_output(graph_dir: &Path) -> PathBuf {
    graph_dir.join("GRAPH_REPORT.md")
}
