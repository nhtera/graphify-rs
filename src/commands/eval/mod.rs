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
    #[arg(long, conflicts_with = "expected", value_parser = parse_sample)]
    pub sample: Option<usize>,

    /// PRNG seed for --sample (ignored without it)
    #[arg(long, default_value = "7")]
    pub seed: u64,

    /// Write the report as JSON to this path
    #[arg(long)]
    pub json: Option<PathBuf>,

    /// Compare against a previously saved --json report
    #[arg(long)]
    pub baseline: Option<PathBuf>,

    /// Maximum allowed drop in precision/recall versus the baseline (0..=1)
    #[arg(long, default_value = "0.02", value_parser = parse_max_drop)]
    pub max_drop: f64,
}

fn parse_sample(s: &str) -> Result<usize, String> {
    match s.parse::<usize>() {
        Ok(0) => Err("--sample must be at least 1".into()),
        Ok(n) => Ok(n),
        Err(e) => Err(e.to_string()),
    }
}

fn parse_max_drop(s: &str) -> Result<f64, String> {
    let v: f64 = s.parse().map_err(|e: std::num::ParseFloatError| e.to_string())?;
    if v.is_finite() && (0.0..=1.0).contains(&v) {
        Ok(v)
    } else {
        Err(format!("--max-drop must be a number between 0 and 1, got {s}"))
    }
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
        (expected::load(path)?, "expected".to_string())
    } else {
        let path = args.scip.as_ref().context("--scip or --expected required")?;
        let bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
        let docs = scip::parse_index(&bytes).context("decoding SCIP index")?;
        let truth = scip_truth::derive(&docs);
        // The sample parameters are part of the reference identity so a
        // baseline from a different sample is never compared.
        let source = match args.sample {
            Some(n) => format!("scip (sample {n}, seed {})", args.seed),
            None => "scip".to_string(),
        };
        (scip_truth::to_reference(&truth, &view, args.sample, args.seed), source)
    };

    let rep = metrics::evaluate(&view, &reference, &source);
    report::print(&rep);

    // Read and gate against the baseline before writing --json: the two may be
    // the same file, and a failed gate must leave the old baseline intact.
    let gate = match &args.baseline {
        Some(path) => {
            let base = report::read_json(path)?;
            if base.reference != rep.reference {
                eprintln!(
                    "REGRESSION: baseline reference is \"{}\" but this run used \"{}\"; the numbers are not comparable",
                    base.reference, rep.reference
                );
                bail!("baseline reference mismatch");
            }
            Some(report::compare_baseline(&rep, &base, args.max_drop))
        }
        None => None,
    };
    if let Some(problems) = &gate
        && !problems.is_empty()
    {
        for p in problems {
            eprintln!("REGRESSION: {p}");
        }
        bail!(
            "{} metric(s) dropped more than {} versus baseline",
            problems.len(),
            args.max_drop
        );
    }
    if let Some(path) = &args.json {
        report::write_json(&rep, path)?;
        println!("\nReport written to {}", path.display());
    }
    if gate.is_some() {
        println!("Baseline gate: OK (max drop {})", args.max_drop);
    }
    Ok(())
}
