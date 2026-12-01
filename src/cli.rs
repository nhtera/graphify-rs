//! CLI definition — top-level parser and command dispatch enum.

use clap::{Parser, Subcommand};

use crate::commands::{
    add::AddArgs, bench::BenchArgs, build::BuildArgs, eval::EvalArgs, export::ExportArgs,
    hooks::HooksArgs,
    install::InstallArgs, lint::LintArgs, query::QueryArgs, report::ReportArgs,
    save_result::SaveResultArgs, serve::ServeArgs, spec::SpecArgs, uninstall::UninstallArgs,
    validate::ValidateArgs, watch::WatchArgs,
};

#[derive(Parser, Debug)]
#[command(name = "graphify-rs")]
#[command(version)]
#[command(about = "Blazing-fast knowledge graph builder — Rust port of Graphify")]
#[command(
    long_about = "Build, query, and visualize knowledge graphs from code, documents, papers, and images.\nInspired by Karpathy's LLM Knowledge Base workflow."
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Subcommand, Debug)]
pub enum Commands {
    /// Build knowledge graph from a directory
    Build(BuildArgs),
    /// Add URL, file, paper, or tweet to the graph
    Add(AddArgs),
    /// Query the knowledge graph
    Query(QueryArgs),
    /// Generate GRAPH_REPORT.md with insights
    Report(ReportArgs),
    /// Watch for file changes and rebuild incrementally
    Watch(WatchArgs),
    /// Ingest graph into a declarative wiki
    Spec(SpecArgs),
    /// Check graph health and find inconsistencies
    Lint(LintArgs),
    /// Export graph to various formats
    Export(ExportArgs),
    /// Manage git hooks for auto-rebuild
    Hooks(HooksArgs),
    /// Install graphify for AI coding platforms
    Install(InstallArgs),
    /// Uninstall graphify from AI coding platforms
    Uninstall(UninstallArgs),
    /// Start MCP server (stdin/stdout JSON-RPC)
    Serve(ServeArgs),
    /// Benchmark graph query efficiency vs raw corpus
    Bench(BenchArgs),
    /// Validate graph data and extraction results
    Validate(ValidateArgs),
    /// Save a Q&A result to graph memory (feedback loop)
    SaveResult(SaveResultArgs),
    /// Measure call/import edge precision and recall against a reference
    Eval(EvalArgs),
}
