//! Result formatting and query memory — NODE/EDGE compact lines + memory save.

use crate::graph::KnowledgeGraph;
use crate::utils::tokenizer::estimate_tokens;
use petgraph::stable_graph::NodeIndex;
use petgraph::visit::{EdgeRef, IntoEdgeReferences};
use std::collections::HashSet;

/// Format a single NODE line.
pub fn format_node_line(graph: &KnowledgeGraph, idx: NodeIndex) -> String {
    let Some(node) = graph.inner().node_weight(idx) else {
        return String::new();
    };
    let src = node.source_file.as_deref().unwrap_or("?");
    let kind = format!("{:?}", node.kind).to_lowercase();
    let comm = node
        .community
        .map(|c| format!(" community={c}"))
        .unwrap_or_default();
    format!("NODE {} [kind={kind} src={src}{comm}]", node.id)
}

/// Format results: NODE lines + EDGE lines between collected nodes.
/// Edge tokens are counted against budget; excess edges are truncated.
pub fn format_results(
    graph: &KnowledgeGraph,
    nodes: &[NodeIndex],
    truncated: bool,
    budget: usize,
) -> String {
    let node_set: HashSet<NodeIndex> = nodes.iter().copied().collect();
    let mut lines: Vec<String> = Vec::new();
    let mut tokens_used = 0usize;

    // NODE lines.
    for &idx in nodes {
        let line = format_node_line(graph, idx);
        tokens_used += estimate_tokens(&line);
        lines.push(line);
    }

    // EDGE lines between included nodes, with budget enforcement.
    let inner = graph.inner();
    for edge_ref in inner.edge_references() {
        let src = edge_ref.source();
        let tgt = edge_ref.target();
        if node_set.contains(&src) && node_set.contains(&tgt) {
            let edge = edge_ref.weight();
            let src_id = graph.node_id(src).unwrap_or("?");
            let tgt_id = graph.node_id(tgt).unwrap_or("?");
            let line = format!(
                "EDGE {src_id} --{:?}--> {tgt_id} [{:?} {:.1}]",
                edge.kind, edge.confidence, edge.confidence_score
            );
            let line_tokens = estimate_tokens(&line);
            if tokens_used + line_tokens > budget {
                lines.push("... (edge output truncated by budget)".into());
                break;
            }
            tokens_used += line_tokens;
            lines.push(line);
        }
    }

    if truncated {
        let remaining = graph.node_count().saturating_sub(nodes.len());
        lines.push(format!("... (truncated, {remaining} more nodes)"));
    }

    lines.join("\n")
}

/// Save query result to memory directory as markdown.
/// Includes source node IDs, type, and contributor for richer memory.
pub fn save_query_memory(
    graph_dir: &std::path::Path,
    question: &str,
    result: &str,
    source_node_ids: &[String],
) -> anyhow::Result<()> {
    let memory_dir = graph_dir.join("memory");
    std::fs::create_dir_all(&memory_dir)?;

    let timestamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();

    let slug: String = question
        .chars()
        .take(40)
        .map(|c| if c.is_alphanumeric() { c.to_ascii_lowercase() } else { '_' })
        .collect::<String>()
        .trim_end_matches('_')
        .to_string();
    let slug = if slug.is_empty() { "query".to_string() } else { slug };

    let filename = format!("{timestamp}_{slug}.md");
    let path = memory_dir.join(&filename);

    let escaped_question = question.replace('"', r#"\""#);
    let node_count = result.lines().filter(|l| l.starts_with("NODE ")).count();

    let source_nodes_yaml = if source_node_ids.is_empty() {
        String::new()
    } else {
        format!(
            "source_nodes:\n{}\n",
            source_node_ids
                .iter()
                .map(|id| format!("  - \"{id}\""))
                .collect::<Vec<_>>()
                .join("\n")
        )
    };

    let content = format!(
        "---\nquery: \"{escaped_question}\"\ntimestamp: \"{timestamp}\"\n\
         node_count: {node_count}\ntype: \"query\"\ncontributor: \"graphify\"\n\
         {source_nodes_yaml}---\n\n{result}\n"
    );

    std::fs::write(&path, content)?;
    Ok(())
}
