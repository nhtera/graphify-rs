//! Lint command — check graph health and find inconsistencies.
//!
//! Detects: dangling edges, schema issues, isolated nodes,
//! thin communities, high ambiguity. Supports `--fix` auto-repair.

mod lint_checks;
mod lint_fixes;
mod lint_report;

use crate::graph::KnowledgeGraph;
use std::path::PathBuf;

/// Arguments for the `lint` subcommand.
#[derive(clap::Args, Debug)]
pub struct LintArgs {
    /// Graph data directory
    #[arg(short, long, default_value = "./graphify-out", env = "GRAPHIFY_OUTPUT")]
    pub graph_dir: PathBuf,

    /// Fix auto-fixable issues
    #[arg(long)]
    pub fix: bool,
}

/// Severity level for lint issues.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Severity {
    Error,
    Warn,
}

/// A single lint finding.
pub(crate) struct LintIssue {
    pub severity: Severity,
    pub message: String,
    pub fixable: bool,
}

pub async fn run(args: LintArgs) -> anyhow::Result<()> {
    let graph_json = args.graph_dir.join("graph.json");
    if !graph_json.exists() {
        anyhow::bail!(
            "No graph found. Run `graphify-rs build` first. (looked in '{}')",
            args.graph_dir.display()
        );
    }

    // Count dangling edges by comparing raw JSON edge count vs loaded graph.
    let raw_edge_count = lint_checks::count_raw_edges(&graph_json)?;
    let mut graph = KnowledgeGraph::load_from_json(&graph_json)?;
    let dangling_count = raw_edge_count.saturating_sub(graph.edge_count());

    let mut issues = Vec::new();

    // Run all checks.
    lint_checks::check_dangling_edges(dangling_count, &mut issues);
    lint_checks::check_schema(&graph, &mut issues);
    let isolated = lint_checks::find_isolated_nodes(&graph);
    if !isolated.is_empty() {
        issues.push(LintIssue {
            severity: Severity::Warn,
            message: format!(
                "{} isolated nodes found: [{}]",
                isolated.len(),
                isolated.join(", ")
            ),
            fixable: true,
        });
    }
    lint_checks::check_thin_communities(&graph, &mut issues);
    lint_checks::check_ambiguity(&graph, &mut issues);

    // Apply fixes if requested, then mark fixed issues.
    if args.fix {
        let fixed = lint_fixes::apply_fixes(&mut graph, dangling_count, &isolated, &graph_json)?;
        if fixed > 0 {
            // Mark fixable issues as resolved for scoring/exit.
            issues.retain(|i| !i.fixable);
            println!("Fixed {fixed} issue(s).");
        }
    }

    // Output report.
    lint_report::print_report(&graph, &issues);

    // Exit 1 if any Error or Warn issues remain.
    let has_issues = issues
        .iter()
        .any(|i| matches!(i.severity, Severity::Error | Severity::Warn));

    if has_issues {
        std::process::exit(1);
    }

    Ok(())
}
