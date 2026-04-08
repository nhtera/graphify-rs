//! Query command — search and traverse the knowledge graph.
//!
//! Supports BFS/DFS traversal from keyword-matched seed nodes,
//! token budget limiting, community lookup, and query memory.

pub mod query_format;
pub mod query_search;
pub mod query_traversal;

use crate::graph::KnowledgeGraph;
use query_format::{format_results, save_query_memory};
use query_search::search_nodes;
use query_traversal::{community_lookup, traverse, TraversalMode};
use std::path::PathBuf;

/// Arguments for the `query` subcommand.
#[derive(clap::Args, Debug)]
pub struct QueryArgs {
    /// Natural language query
    pub question: String,

    /// Graph data directory
    #[arg(short, long, default_value = "./graph_data", env = "GRAPHIFY_OUTPUT")]
    pub graph_dir: PathBuf,

    /// Use DFS traversal instead of BFS
    #[arg(long)]
    pub dfs: bool,

    /// Maximum token budget for answer
    #[arg(long, default_value = "1500")]
    pub budget: usize,

    /// Verbose output
    #[arg(short, long)]
    pub verbose: bool,
}

pub async fn run(args: QueryArgs) -> anyhow::Result<()> {
    let graph_json = args.graph_dir.join("graph.json");
    if !graph_json.exists() {
        anyhow::bail!(
            "No graph found. Run `graphify-rs build` first. (looked in '{}')",
            args.graph_dir.display()
        );
    }

    let graph = KnowledgeGraph::load_from_json(&graph_json)?;

    // Community lookup shortcut: "community N" pattern.
    let result = if let Some(comm_id) = parse_community_query(&args.question) {
        let (nodes, truncated) = community_lookup(&graph, comm_id, args.budget);
        if nodes.is_empty() {
            format!("No nodes found in community {comm_id}.")
        } else {
            format_results(&graph, &nodes, truncated, args.budget)
        }
    } else {
        // Keyword search → traversal.
        let seeds = search_nodes(&graph, &args.question);
        if seeds.is_empty() {
            "No matching nodes found.".to_string()
        } else {
            let mode = if args.dfs { TraversalMode::Dfs } else { TraversalMode::Bfs };
            let (nodes, truncated) = traverse(&graph, &seeds, args.budget, mode);
            format_results(&graph, &nodes, truncated, args.budget)
        }
    };

    println!("{result}");

    // Save query memory.
    save_query_memory(&args.graph_dir, &args.question, &result)?;

    if args.verbose {
        println!("\n(query memory saved to {}/memory/)", args.graph_dir.display());
    }

    Ok(())
}

/// Parse "community N" pattern from query string.
fn parse_community_query(query: &str) -> Option<u32> {
    let q = query.trim().to_lowercase();
    q.strip_prefix("community ")
        .and_then(|rest| rest.trim().parse::<u32>().ok())
}
