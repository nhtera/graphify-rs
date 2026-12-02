//! Query command — search, traverse, path-find, and explain nodes in the knowledge graph.
//!
//! Subcommands:
//! - `query search <QUESTION>` — keyword search + BFS/DFS traversal (default)
//! - `query path <FROM> <TO>` — shortest path between two nodes
//! - `query explain <LABEL>` — full node details + incident edges
//!
//! Names may be an ID, a label, `file::name`, `file::Type.method` or `file:line`;
//! ambiguous names list candidates and fail (see `query_resolve`).

pub mod query_explain;
pub mod query_format;
pub mod query_inspect;
pub mod query_path;
pub mod query_resolve;
pub mod query_search;
pub mod query_traversal;
pub mod query_why;

use crate::graph::KnowledgeGraph;
use query_explain::{explain_all, explain_node, format_explanation};
use query_format::{format_results, save_query_memory};
use query_path::find_shortest_path;
use query_resolve::NodeLookup;
use query_search::search_nodes;
use query_traversal::{community_lookup, traverse, TraversalMode};
use query_why::{explain_why, format_why};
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
    /// Explain why two nodes are (or aren't) related
    Why(WhyArgs),
    /// Rich node inspection with stats and formatted output
    Inspect(InspectArgs),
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
    /// Source node (ID, label, file::name, file::Type.method or file:line)
    pub from: String,

    /// Target node (ID, label, file::name, file::Type.method or file:line)
    pub to: String,

    /// Graph data directory
    #[arg(short, long, default_value = "./graphify-out", env = "GRAPHIFY_OUTPUT")]
    pub graph_dir: PathBuf,

    /// Verbose output
    #[arg(short, long)]
    pub verbose: bool,

    /// Only consider nodes whose source file contains this substring
    /// (both endpoints; see --from-file and --to-file)
    #[arg(long)]
    pub file: Option<String>,

    /// File substring filter for the source node only (overrides --file)
    #[arg(long)]
    pub from_file: Option<String>,

    /// File substring filter for the target node only (overrides --file)
    #[arg(long)]
    pub to_file: Option<String>,
}

#[derive(clap::Args, Debug)]
pub struct ExplainArgs {
    /// Node to explain (ID, label, file::name, file::Type.method or file:line)
    pub label: String,

    /// Graph data directory
    #[arg(short, long, default_value = "./graphify-out", env = "GRAPHIFY_OUTPUT")]
    pub graph_dir: PathBuf,

    /// Verbose output
    #[arg(short, long)]
    pub verbose: bool,

    /// Only consider nodes whose source file contains this substring
    #[arg(long)]
    pub file: Option<String>,

    /// Explain every matching node instead of failing on ambiguity
    #[arg(long)]
    pub all: bool,
}

#[derive(clap::Args, Debug)]
pub struct WhyArgs {
    /// First node (ID, label, file::name, file::Type.method or file:line)
    pub from: String,

    /// Second node (ID, label, file::name, file::Type.method or file:line)
    pub to: String,

    /// Graph data directory
    #[arg(short, long, default_value = "./graphify-out", env = "GRAPHIFY_OUTPUT")]
    pub graph_dir: PathBuf,

    /// Verbose output
    #[arg(short, long)]
    pub verbose: bool,

    /// Only consider nodes whose source file contains this substring
    /// (both nodes; see --from-file and --to-file)
    #[arg(long)]
    pub file: Option<String>,

    /// File substring filter for the first node only (overrides --file)
    #[arg(long)]
    pub from_file: Option<String>,

    /// File substring filter for the second node only (overrides --file)
    #[arg(long)]
    pub to_file: Option<String>,
}

#[derive(clap::Args, Debug)]
pub struct InspectArgs {
    /// Node to inspect (ID, label, file::name, file::Type.method or file:line)
    pub label: String,

    /// Graph data directory
    #[arg(short, long, default_value = "./graphify-out", env = "GRAPHIFY_OUTPUT")]
    pub graph_dir: PathBuf,

    /// Output format: tree (default), json, table
    #[arg(short, long, default_value = "tree")]
    pub format: String,

    /// Verbose output
    #[arg(short, long)]
    pub verbose: bool,

    /// Only consider nodes whose source file contains this substring
    #[arg(long)]
    pub file: Option<String>,
}

pub async fn run(args: QueryArgs) -> anyhow::Result<()> {
    match args.mode {
        QueryMode::Search(search_args) => run_search(search_args).await,
        QueryMode::Path(path_args) => run_path(path_args).await,
        QueryMode::Explain(explain_args) => run_explain(explain_args).await,
        QueryMode::Why(why_args) => run_why(why_args).await,
        QueryMode::Inspect(inspect_args) => run_inspect(inspect_args).await,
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

    let lookup = NodeLookup::new(&graph);
    let from_file = args.from_file.as_deref().or(args.file.as_deref());
    let to_file = args.to_file.as_deref().or(args.file.as_deref());
    match find_shortest_path(&graph, &lookup, &args.from, &args.to, from_file, to_file)? {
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

    let lookup = NodeLookup::new(&graph);
    let file = args.file.as_deref();
    if args.all {
        let all = explain_all(&graph, &lookup, &args.label, file);
        if all.is_empty() {
            println!("Node '{}' not found in the graph.", args.label);
            return Ok(());
        }
        for (i, explanation) in all.iter().enumerate() {
            if i > 0 {
                println!();
            }
            println!("{}", format_explanation(explanation));
        }
        return Ok(());
    }

    match explain_node(&graph, &lookup, &args.label, file)? {
        Some(explanation) => {
            println!("{}", format_explanation(&explanation));
        }
        None => {
            println!("Node '{}' not found in the graph.", args.label);
        }
    }

    Ok(())
}

async fn run_why(args: WhyArgs) -> anyhow::Result<()> {
    let graph_json = args.graph_dir.join("graph.json");
    if !graph_json.exists() {
        anyhow::bail!(
            "No graph found. Run `graphify-rs build` first. (looked in '{}')",
            args.graph_dir.display()
        );
    }

    let graph = KnowledgeGraph::load_from_json(&graph_json)?;

    let lookup = NodeLookup::new(&graph);
    let from_file = args.from_file.as_deref().or(args.file.as_deref());
    let to_file = args.to_file.as_deref().or(args.file.as_deref());
    match explain_why(&graph, &lookup, &args.from, &args.to, from_file, to_file)? {
        Some(result) => {
            println!("{}", format_why(&result));
        }
        None => {
            println!(
                "Could not resolve one or both nodes: '{}', '{}'.",
                args.from, args.to
            );
        }
    }

    Ok(())
}

async fn run_inspect(args: InspectArgs) -> anyhow::Result<()> {
    let graph_json = args.graph_dir.join("graph.json");
    if !graph_json.exists() {
        anyhow::bail!(
            "No graph found. Run `graphify-rs build` first. (looked in '{}')",
            args.graph_dir.display()
        );
    }

    let graph = KnowledgeGraph::load_from_json(&graph_json)?;

    let lookup = NodeLookup::new(&graph);
    match query_inspect::inspect_node(&graph, &lookup, &args.label, args.file.as_deref())? {
        Some(result) => {
            let output = match args.format.as_str() {
                "json" => query_inspect::format_inspect_json(&result),
                "table" => query_inspect::format_inspect_table(&result),
                _ => query_inspect::format_inspect_tree(&result),
            };
            println!("{output}");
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
