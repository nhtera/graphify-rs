//! Query command — search, traverse, path-find, and explain nodes in the knowledge graph.
//!
//! Subcommands:
//! - `query search <QUESTION>` — keyword search + BFS/DFS traversal (default)
//! - `query path <FROM> <TO>` — shortest path between two nodes
//! - `query explain <LABEL>` — full node details + incident edges

pub mod query_explain;
pub mod query_format;
pub mod query_path;
pub mod query_search;
pub mod query_traversal;

use crate::graph::KnowledgeGraph;
use query_explain::{explain_node, format_explanation};
use query_format::{format_results, save_query_memory};
use query_path::find_shortest_path;
use query_search::search_nodes;
use query_traversal::{community_lookup, traverse, TraversalMode};
use std::path::PathBuf;

/// Arguments for the `query` subcommand.
#[derive(clap::Args, Debug)]
pub struct QueryArgs {
    #[command(subcommand)]
    pub mode: QueryMode,
}

#[derive(clap::Subcommand, Debug)]
pub enum QueryMode {
    /// Search the graph with a natural language query (keyword match + traversal)
    Search(SearchArgs),
    /// Find shortest path between two nodes
    Path(PathArgs),
    /// Show full details of a node and its connections
    Explain(ExplainArgs),
}

#[derive(clap::Args, Debug)]
pub struct SearchArgs {
    /// Natural language query
    pub question: String,

    /// Graph data directory
    #[arg(short, long, default_value = "./graphify-out", env = "GRAPHIFY_OUTPUT")]
    pub graph_dir: PathBuf,

    /// Use DFS traversal instead of BFS
    #[arg(long)]
    pub dfs: bool,

    /// Maximum token budget for answer
    #[arg(long, default_value = "2000")]
    pub budget: usize,

    /// Verbose output
    #[arg(short, long)]
    pub verbose: bool,
}

#[derive(clap::Args, Debug)]
pub struct PathArgs {
    /// Source node (ID or label)
    pub from: String,

    /// Target node (ID or label)
    pub to: String,

    /// Graph data directory
    #[arg(short, long, default_value = "./graphify-out", env = "GRAPHIFY_OUTPUT")]
    pub graph_dir: PathBuf,

    /// Verbose output
    #[arg(short, long)]
    pub verbose: bool,
}

#[derive(clap::Args, Debug)]
pub struct ExplainArgs {
    /// Node to explain (ID or label)
    pub label: String,

    /// Graph data directory
    #[arg(short, long, default_value = "./graphify-out", env = "GRAPHIFY_OUTPUT")]
    pub graph_dir: PathBuf,

    /// Verbose output
    #[arg(short, long)]
    pub verbose: bool,
}

pub async fn run(args: QueryArgs) -> anyhow::Result<()> {
    match args.mode {
        QueryMode::Search(search_args) => run_search(search_args).await,
        QueryMode::Path(path_args) => run_path(path_args).await,
        QueryMode::Explain(explain_args) => run_explain(explain_args).await,
    }
}

async fn run_search(args: SearchArgs) -> anyhow::Result<()> {
    let graph_json = args.graph_dir.join("graph.json");
    if !graph_json.exists() {
        anyhow::bail!(
            "No graph found. Run `graphify-rs build` first. (looked in '{}')",
            args.graph_dir.display()
        );
    }

    let graph = KnowledgeGraph::load_from_json(&graph_json)?;

    // Track source node IDs for memory enrichment.
    let mut source_node_ids: Vec<String> = Vec::new();

    // Community lookup shortcut: "community N" pattern.
    let result = if let Some(comm_id) = parse_community_query(&args.question) {
        let (nodes, truncated) = community_lookup(&graph, comm_id, args.budget);
        if nodes.is_empty() {
            format!("No nodes found in community {comm_id}.")
        } else {
            source_node_ids = nodes
                .iter()
                .filter_map(|&idx| graph.node_id(idx).map(|s| s.to_string()))
                .collect();
            format_results(&graph, &nodes, truncated, args.budget)
        }
    } else {
        // Keyword search → traversal.
        let seeds = search_nodes(&graph, &args.question);
        if seeds.is_empty() {
            "No matching nodes found.".to_string()
        } else {
            let mode = if args.dfs {
                TraversalMode::Dfs
            } else {
                TraversalMode::Bfs
            };
            let (nodes, truncated) = traverse(&graph, &seeds, args.budget, mode, None);
            source_node_ids = nodes
                .iter()
                .filter_map(|&idx| graph.node_id(idx).map(|s| s.to_string()))
                .collect();
            format_results(&graph, &nodes, truncated, args.budget)
        }
    };

    println!("{result}");

    // Save query memory.
    save_query_memory(&args.graph_dir, &args.question, &result, &source_node_ids)?;

    if args.verbose {
        println!(
            "\n(query memory saved to {}/memory/)",
            args.graph_dir.display()
        );
    }

    Ok(())
}

async fn run_path(args: PathArgs) -> anyhow::Result<()> {
    let graph_json = args.graph_dir.join("graph.json");
    if !graph_json.exists() {
        anyhow::bail!(
            "No graph found. Run `graphify-rs build` first. (looked in '{}')",
            args.graph_dir.display()
        );
    }

    let graph = KnowledgeGraph::load_from_json(&graph_json)?;

    match find_shortest_path(&graph, &args.from, &args.to) {
        Some(path) => {
            println!("Path: {} → {} ({} hops)\n", args.from, args.to, path.edges.len());
            for (i, node_id) in path.nodes.iter().enumerate() {
                if i > 0 {
                    // Print edge between previous and current node.
                    if let Some(edge) = path.edges.get(i - 1) {
                        println!(
                            "  │ {} (confidence {:.0}%)",
                            edge.2, edge.3 * 100.0
                        );
                    }
                }
                // Print node info.
                let label = graph
                    .get_node(node_id)
                    .map(|n| n.label.as_str())
                    .unwrap_or(node_id);
                let kind = graph
                    .get_node(node_id)
                    .map(|n| format!("{:?}", n.kind))
                    .unwrap_or_default();
                println!("  ● {label} [{kind}]");
            }
        }
        None => {
            println!("No path found between '{}' and '{}'.", args.from, args.to);
        }
    }

    Ok(())
}

async fn run_explain(args: ExplainArgs) -> anyhow::Result<()> {
    let graph_json = args.graph_dir.join("graph.json");
    if !graph_json.exists() {
        anyhow::bail!(
            "No graph found. Run `graphify-rs build` first. (looked in '{}')",
            args.graph_dir.display()
        );
    }

    let graph = KnowledgeGraph::load_from_json(&graph_json)?;

    match explain_node(&graph, &args.label) {
        Some(explanation) => {
            println!("{}", format_explanation(&explanation));
        }
        None => {
            println!("Node '{}' not found in the graph.", args.label);
        }
    }

    Ok(())
}

/// Parse "community N" pattern from query string.
fn parse_community_query(query: &str) -> Option<u32> {
    let q = query.trim().to_lowercase();
    q.strip_prefix("community ")
        .and_then(|rest| rest.trim().parse::<u32>().ok())
}
