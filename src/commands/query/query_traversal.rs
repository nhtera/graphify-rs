//! Graph traversal — unified BFS/DFS with token budget enforcement.

use crate::graph::KnowledgeGraph;
use crate::utils::tokenizer::estimate_tokens;
use petgraph::stable_graph::NodeIndex;
use petgraph::visit::{Bfs, Dfs};
use std::collections::HashSet;

use super::query_format::format_node_line;

/// Traversal mode selection.
pub enum TraversalMode {
    Bfs,
    Dfs,
}

/// BFS or DFS traversal from seed nodes with token budget.
pub fn traverse(
    graph: &KnowledgeGraph,
    seeds: &[NodeIndex],
    budget: usize,
    mode: TraversalMode,
) -> (Vec<NodeIndex>, bool) {
    let inner = graph.inner();
    let mut visited: HashSet<NodeIndex> = HashSet::new();
    let mut collected: Vec<NodeIndex> = Vec::new();
    let mut tokens_used = 0usize;
    let mut budget_hit = false;

    for &seed in seeds {
        if budget_hit {
            break;
        }
        match mode {
            TraversalMode::Bfs => {
                let mut bfs = Bfs::new(inner, seed);
                while let Some(idx) = bfs.next(inner) {
                    if try_collect(graph, idx, &mut visited, &mut collected, &mut tokens_used, budget) {
                        budget_hit = true;
                        break;
                    }
                }
            }
            TraversalMode::Dfs => {
                let mut dfs = Dfs::new(inner, seed);
                while let Some(idx) = dfs.next(inner) {
                    if try_collect(graph, idx, &mut visited, &mut collected, &mut tokens_used, budget) {
                        budget_hit = true;
                        break;
                    }
                }
            }
        }
    }

    let truncated = budget_hit && collected.len() < graph.node_count();
    (collected, truncated)
}

/// Try to add a node to the collection. Returns true if budget is exceeded.
fn try_collect(
    graph: &KnowledgeGraph,
    idx: NodeIndex,
    visited: &mut HashSet<NodeIndex>,
    collected: &mut Vec<NodeIndex>,
    tokens_used: &mut usize,
    budget: usize,
) -> bool {
    if !visited.insert(idx) {
        return false; // already visited, not a budget issue
    }
    let line = format_node_line(graph, idx);
    let line_tokens = estimate_tokens(&line);
    if *tokens_used + line_tokens > budget && !collected.is_empty() {
        return true; // budget exceeded
    }
    *tokens_used += line_tokens;
    collected.push(idx);
    false
}

/// Community lookup: return all nodes in a given community, respecting budget.
pub fn community_lookup(graph: &KnowledgeGraph, comm_id: u32, budget: usize) -> (Vec<NodeIndex>, bool) {
    let mut collected: Vec<NodeIndex> = Vec::new();
    let mut tokens_used = 0usize;

    for idx in graph.node_indices() {
        let matches = graph
            .inner()
            .node_weight(idx)
            .and_then(|n| n.community)
            .is_some_and(|c| c == comm_id);

        if matches {
            let line = format_node_line(graph, idx);
            let line_tokens = estimate_tokens(&line);
            if tokens_used + line_tokens > budget && !collected.is_empty() {
                return (collected, true);
            }
            tokens_used += line_tokens;
            collected.push(idx);
        }
    }

    (collected, false)
}
