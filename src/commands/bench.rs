//! Benchmark command — measure token reduction: raw corpus vs graph query.
//!
//! Compares the cost of dumping an entire codebase into an LLM context window
//! vs using targeted graph queries. Runs 5 default questions through the query
//! pipeline and measures result tokens.

use crate::commands::query::query_format::format_results;
use crate::commands::query::query_search::search_nodes;
use crate::commands::query::query_traversal::{traverse, TraversalMode};
use crate::graph::KnowledgeGraph;
use crate::utils::tokenizer::estimate_tokens;
use std::collections::HashSet;
use std::path::PathBuf;

/// Arguments for the `bench` subcommand.
#[derive(clap::Args, Debug)]
pub struct BenchArgs {
    /// Graph data directory
    #[arg(short, long, default_value = "./graphify-out", env = "GRAPHIFY_OUTPUT")]
    pub graph_dir: PathBuf,

    /// Additional questions (beyond defaults)
    #[arg(short, long)]
    pub question: Vec<String>,

    /// Token budget per query
    #[arg(long, default_value = "1500")]
    pub budget: usize,

    /// Output results as JSON
    #[arg(long)]
    pub json: bool,
}

const DEFAULT_QUESTIONS: &[&str] = &[
    "What are the main components of this project?",
    "How does the build pipeline work?",
    "What are the key data structures?",
    "How is error handling implemented?",
    "What are the external dependencies and why?",
];

#[derive(serde::Serialize)]
struct BenchResult {
    corpus_tokens: usize,
    avg_query_tokens: usize,
    reduction_ratio: f64,
    node_count: usize,
    edge_count: usize,
    questions: Vec<QuestionResult>,
}

#[derive(serde::Serialize)]
struct QuestionResult {
    question: String,
    result_tokens: usize,
    nodes_returned: usize,
}

pub async fn run(args: BenchArgs) -> anyhow::Result<()> {
    let graph_json = args.graph_dir.join("graph.json");
    if !graph_json.exists() {
        anyhow::bail!(
            "No graph found. Run `graphify-rs build` first. (looked in '{}')",
            args.graph_dir.display()
        );
    }

    let graph = KnowledgeGraph::load_from_json(&graph_json)?;
    let corpus_tokens = count_corpus_tokens(&graph);

    // Collect all questions: defaults + user-provided.
    let mut questions: Vec<String> = DEFAULT_QUESTIONS.iter().map(|q| q.to_string()).collect();
    questions.extend(args.question);

    let mut question_results = Vec::new();
    for q in &questions {
        let seeds = search_nodes(&graph, q);
        let (nodes, truncated) = traverse(&graph, &seeds, args.budget, TraversalMode::Bfs, None);
        let result_text = format_results(&graph, &nodes, truncated, args.budget);
        let result_tokens = estimate_tokens(&result_text);
        question_results.push(QuestionResult {
            question: q.clone(),
            result_tokens,
            nodes_returned: nodes.len(),
        });
    }

    let total_query_tokens: usize = question_results.iter().map(|q| q.result_tokens).sum();
    let avg_query_tokens = if question_results.is_empty() {
        0
    } else {
        total_query_tokens / question_results.len()
    };
    let reduction_ratio = if avg_query_tokens > 0 {
        corpus_tokens as f64 / avg_query_tokens as f64
    } else {
        0.0
    };

    let result = BenchResult {
        corpus_tokens,
        avg_query_tokens,
        reduction_ratio,
        node_count: graph.node_count(),
        edge_count: graph.edge_count(),
        questions: question_results,
    };

    if args.json {
        println!("{}", serde_json::to_string_pretty(&result)?);
    } else {
        print_table(&result);
    }

    Ok(())
}

/// Count corpus tokens by reading source files referenced in graph nodes.
/// Falls back to heuristic (node_count × 67 tokens) when files aren't on disk.
fn count_corpus_tokens(graph: &KnowledgeGraph) -> usize {
    // Deduplicate source file paths.
    let mut paths: HashSet<String> = HashSet::new();
    for idx in graph.node_indices() {
        if let Some(node) = graph.inner().node_weight(idx) {
            if let Some(ref src) = node.source_file {
                paths.insert(src.clone());
            }
        }
    }

    if paths.is_empty() {
        // Heuristic fallback: ~50 words per node × 4/3 tokens/word ≈ 67 tokens/node.
        return graph.node_count() * 67;
    }

    let mut total = 0usize;
    let mut files_read = 0usize;
    for path in &paths {
        if let Ok(content) = std::fs::read_to_string(path) {
            total += estimate_tokens(&content);
            files_read += 1;
        }
    }

    if files_read == 0 {
        // None of the source files exist on disk — use heuristic.
        graph.node_count() * 67
    } else {
        total
    }
}

/// Pretty-print benchmark results as a table.
fn print_table(result: &BenchResult) {
    println!();
    println!("  Graphify Benchmark");
    println!("  ──────────────────────────────────────────────────");
    println!("  Graph:           {:>8} nodes, {:>6} edges", result.node_count, result.edge_count);
    println!("  Corpus tokens:   {:>8}", format_num(result.corpus_tokens));
    println!("  Avg query tokens:{:>8}", format_num(result.avg_query_tokens));
    println!("  Reduction:       {:>7.1}x", result.reduction_ratio);
    println!("  ──────────────────────────────────────────────────");
    println!("  {:<40} {:>7} {:>5}", "Question", "Tokens", "Nodes");
    println!("  {:<40} {:>7} {:>5}", "────────", "──────", "─────");
    for q in &result.questions {
        let display = if q.question.chars().count() > 38 {
            let truncated: String = q.question.chars().take(37).collect();
            format!("{truncated}…")
        } else {
            q.question.clone()
        };
        println!(
            "  {:<40} {:>7} {:>5}",
            display,
            format_num(q.result_tokens),
            q.nodes_returned
        );
    }
    println!();
}

/// Format a number with comma separators.
fn format_num(n: usize) -> String {
    let s = n.to_string();
    let mut result = String::new();
    for (i, c) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            result.push(',');
        }
        result.push(c);
    }
    result.chars().rev().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::{Node, NodeKind};

    #[test]
    fn test_corpus_tokens_heuristic() {
        let mut g = KnowledgeGraph::new();
        for i in 0..10 {
            g.add_node(Node {
                id: format!("n{i}"),
                label: format!("Node{i}"),
                kind: NodeKind::Code,
                source_file: None,
                source_location: None,
                metadata: Default::default(),
                community: None,
            });
        }
        // No source files → heuristic: 10 × 67 = 670
        assert_eq!(count_corpus_tokens(&g), 670);
    }

    #[test]
    fn test_format_num() {
        assert_eq!(format_num(0), "0");
        assert_eq!(format_num(999), "999");
        assert_eq!(format_num(1000), "1,000");
        assert_eq!(format_num(1_234_567), "1,234,567");
    }

    #[test]
    fn test_reduction_ratio() {
        // If corpus is 10000 tokens and avg query is 100, ratio should be 100x.
        let ratio: f64 = 10000.0 / 100.0;
        assert!((ratio - 100.0).abs() < 0.01);
    }
}
