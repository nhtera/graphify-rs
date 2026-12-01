//! `eval` command — measure precision/recall of call and import edges against
//! a reference (SCIP index or hand-written expected-edges JSON).

mod expected;
mod graph_view;
mod metrics;
mod report;
mod scip;
mod scip_truth;

use anyhow::{Context, bail};
use std::path::PathBuf;

use crate::graph::KnowledgeGraph;

/// Arguments for the `eval` subcommand.
#[derive(clap::Args, Debug)]
pub struct EvalArgs {
    /// Graph data directory (contains graph.json)
    #[arg(short, long, default_value = "./graphify-out", env = "GRAPHIFY_OUTPUT")]
    pub graph_dir: PathBuf,

    /// Path to a graph.json file (overrides --graph-dir)
    #[arg(long)]
    pub graph: Option<PathBuf>,

    /// SCIP index (index.scip) used as ground truth
    #[arg(long, conflicts_with = "expected", required_unless_present = "expected")]
    pub scip: Option<PathBuf>,

    /// Hand-written expected edges JSON used as ground truth
    #[arg(long)]
    pub expected: Option<PathBuf>,

    /// Sample N SCIP callable definitions (calls only; SCIP mode)
    #[arg(long)]
    pub sample: Option<usize>,

    /// PRNG seed for --sample
    #[arg(long, default_value = "7")]
    pub seed: u64,

    /// Write the report as JSON to this path
    #[arg(long)]
    pub json: Option<PathBuf>,

    /// Compare against a previously saved --json report
    #[arg(long)]
    pub baseline: Option<PathBuf>,

    /// Maximum allowed drop in precision/recall versus the baseline
    #[arg(long, default_value = "0.02")]
    pub max_drop: f64,
}

pub async fn run(args: EvalArgs) -> anyhow::Result<()> {
    let graph_path = args
        .graph
        .clone()
        .unwrap_or_else(|| args.graph_dir.join("graph.json"));
    if !graph_path.exists() {
        bail!("graph file not found: {}", graph_path.display());
    }
    let graph = KnowledgeGraph::load_from_json(&graph_path)
        .with_context(|| format!("loading {}", graph_path.display()))?;
    let view = graph_view::GraphView::from_graph(&graph);

    let (reference, source) = if let Some(path) = &args.expected {
        (expected::load(path)?, "expected")
    } else {
        let path = args.scip.as_ref().context("--scip or --expected required")?;
        let bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
        let docs = scip::parse_index(&bytes).context("decoding SCIP index")?;
        let truth = scip_truth::derive(&docs);
        (
            scip_truth::to_reference(&truth, &view, args.sample, args.seed),
            "scip",
        )
    };

    let rep = metrics::evaluate(&view, &reference, source);
    report::print(&rep);
    if let Some(path) = &args.json {
        report::write_json(&rep, path)?;
        println!("\nReport written to {}", path.display());
    }
    if let Some(path) = &args.baseline {
        let base = report::read_json(path)?;
        let problems = report::compare_baseline(&rep, &base, args.max_drop);
        if problems.is_empty() {
            println!("Baseline gate: OK (max drop {})", args.max_drop);
        } else {
            for p in &problems {
                eprintln!("REGRESSION: {p}");
            }
            bail!(
                "{} metric(s) dropped more than {} versus baseline",
                problems.len(),
                args.max_drop
            );
        }
    }
    Ok(())
}
