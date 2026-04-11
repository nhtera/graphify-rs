//! MCP tool dispatch — definitions and handlers for the 7 graph query tools.
//!
//! Each tool reuses existing query/report functions to avoid duplication.

use crate::commands::query::query_explain::{explain_node, format_explanation};
use crate::commands::query::query_format::format_results;
use crate::commands::query::query_path::find_shortest_path;
use crate::commands::query::query_search::search_nodes;
use crate::commands::query::query_traversal::{community_lookup, traverse, TraversalMode};
use crate::graph::KnowledgeGraph;

/// Convert EdgeKind to its serde snake_case string (matching JSON output).
fn edge_kind_str(kind: &crate::graph::EdgeKind) -> String {
    serde_json::to_value(kind)
        .ok()
        .and_then(|v| v.as_str().map(String::from))
        .unwrap_or_else(|| format!("{kind:?}").to_lowercase())
}
use crate::report::community_summary;
use crate::report::god_nodes::find_god_nodes;

/// Return tool definitions for MCP `tools/list`.
pub fn tool_definitions() -> serde_json::Value {
    serde_json::json!([
        {
            "name": "query_graph",
            "description": "Search the knowledge graph with a natural language query. Returns matching nodes and edges within a token budget.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Natural language search query" },
                    "budget": { "type": "integer", "description": "Token budget for results", "default": 1500 },
                    "dfs": { "type": "boolean", "description": "Use DFS instead of BFS", "default": false },
                    "max_depth": { "type": "integer", "description": "Maximum traversal depth (hops). Limits how far from seed nodes to explore.", "default": 6 }
                },
                "required": ["query"]
            }
        },
        {
            "name": "get_node",
            "description": "Look up a single node by ID or label. Returns full node details and connections.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "Node ID or label to look up" }
                },
                "required": ["id"]
            }
        },
        {
            "name": "get_neighbors",
            "description": "Get neighboring nodes for a given node. Optionally filter by edge relation type.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "Node ID or label" },
                    "relation_filter": { "type": "string", "description": "Filter neighbors by edge relation type (e.g., 'calls', 'imports', 'contains'). Returns all neighbors if omitted." }
                },
                "required": ["id"]
            }
        },
        {
            "name": "get_community",
            "description": "Get all nodes belonging to a specific community cluster.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "community_id": { "type": "integer", "description": "Community cluster ID" },
                    "budget": { "type": "integer", "description": "Token budget", "default": 1500 }
                },
                "required": ["community_id"]
            }
        },
        {
            "name": "god_nodes",
            "description": "Get the most connected (hub) nodes in the graph.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "limit": { "type": "integer", "description": "Number of top nodes", "default": 10 }
                }
            }
        },
        {
            "name": "graph_stats",
            "description": "Get graph statistics: node count, edge count, community count.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "shortest_path",
            "description": "Find the shortest path between two nodes.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "from": { "type": "string", "description": "Source node ID or label" },
                    "to": { "type": "string", "description": "Target node ID or label" }
                },
                "required": ["from", "to"]
            }
        },
        {
            "name": "list_communities",
            "description": "List all communities with their size, cohesion, and top nodes.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "min_size": { "type": "integer", "description": "Minimum community size to include", "default": 1 }
                }
            }
        }
    ])
}

/// Dispatch a tool call and return the result text.
pub fn dispatch_tool(
    graph: &KnowledgeGraph,
    tool_name: &str,
    args: &serde_json::Value,
) -> Result<String, String> {
    match tool_name {
        "query_graph" => tool_query_graph(graph, args),
        "get_node" => tool_get_node(graph, args),
        "get_neighbors" => tool_get_neighbors(graph, args),
        "get_community" => tool_get_community(graph, args),
        "god_nodes" => tool_god_nodes(graph, args),
        "graph_stats" => tool_graph_stats(graph),
        "shortest_path" => tool_shortest_path(graph, args),
        "list_communities" => tool_list_communities(graph, args),
        _ => Err(format!("Unknown tool: {tool_name}")),
    }
}

fn tool_query_graph(graph: &KnowledgeGraph, args: &serde_json::Value) -> Result<String, String> {
    let query = args.get("query").and_then(|v| v.as_str()).unwrap_or("");
    if query.is_empty() {
        return Err("Missing required parameter: query".to_string());
    }
    let budget = args.get("budget").and_then(|v| v.as_u64()).unwrap_or(1500) as usize;
    let dfs = args.get("dfs").and_then(|v| v.as_bool()).unwrap_or(false);
    let max_depth = args.get("max_depth").and_then(|v| v.as_u64()).map(|d| d as usize);
    let mode = if dfs { TraversalMode::Dfs } else { TraversalMode::Bfs };

    let seeds = search_nodes(graph, query);
    if seeds.is_empty() {
        return Ok("No matching nodes found.".to_string());
    }
    let (nodes, truncated) = traverse(graph, &seeds, budget, mode, max_depth);
    Ok(format_results(graph, &nodes, truncated, budget))
}

fn tool_get_node(graph: &KnowledgeGraph, args: &serde_json::Value) -> Result<String, String> {
    let id = args.get("id").and_then(|v| v.as_str()).unwrap_or("");
    if id.is_empty() {
        return Err("Missing required parameter: id".to_string());
    }
    match explain_node(graph, id) {
        Some(explanation) => Ok(format_explanation(&explanation)),
        None => Ok(format!("Node '{id}' not found.")),
    }
}

fn tool_get_neighbors(graph: &KnowledgeGraph, args: &serde_json::Value) -> Result<String, String> {
    let id = args.get("id").and_then(|v| v.as_str()).unwrap_or("");
    if id.is_empty() {
        return Err("Missing required parameter: id".to_string());
    }
    let relation_filter = args
        .get("relation_filter")
        .and_then(|v| v.as_str())
        .map(|s| s.to_lowercase());

    let neighbors = graph.neighbors_with_edges(id);
    if neighbors.is_empty() {
        return Ok(format!("No neighbors found for '{id}' (node may not exist)."));
    }

    let lines: Vec<String> = neighbors
        .iter()
        .filter(|(_, edge, _)| {
            // Apply relation_filter if specified (uses serde snake_case names)
            if let Some(ref filter) = relation_filter {
                let edge_kind = edge_kind_str(&edge.kind);
                edge_kind == *filter
            } else {
                true
            }
        })
        .map(|(n, edge, dir)| {
            let kind = format!("{:?}", n.kind).to_lowercase();
            let edge_kind = edge_kind_str(&edge.kind);
            let src = n.source_file.as_deref().unwrap_or("?");
            let conf = format!("{:.0}%", edge.confidence_score * 100.0);
            format!("NODE {} [kind={kind} src={src}] -- {edge_kind} ({dir}, {conf})", n.id)
        })
        .collect();

    if lines.is_empty() {
        let filter_str = relation_filter.unwrap_or_default();
        return Ok(format!(
            "No neighbors found for '{id}' with relation '{filter_str}'."
        ));
    }
    Ok(lines.join("\n"))
}

fn tool_get_community(graph: &KnowledgeGraph, args: &serde_json::Value) -> Result<String, String> {
    let comm_id = args
        .get("community_id")
        .and_then(|v| v.as_u64())
        .ok_or("Missing required parameter: community_id")? as u32;
    let budget = args.get("budget").and_then(|v| v.as_u64()).unwrap_or(1500) as usize;

    let (nodes, truncated) = community_lookup(graph, comm_id, budget);
    if nodes.is_empty() {
        return Ok(format!("No nodes found in community {comm_id}."));
    }
    Ok(format_results(graph, &nodes, truncated, budget))
}

fn tool_god_nodes(graph: &KnowledgeGraph, args: &serde_json::Value) -> Result<String, String> {
    let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(10) as usize;
    let god_nodes = find_god_nodes(graph, limit);
    if god_nodes.is_empty() {
        return Ok("No god nodes found (graph may have no meaningful edges).".to_string());
    }
    let lines: Vec<String> = god_nodes
        .iter()
        .enumerate()
        .map(|(i, gn)| {
            let comm = gn.community.map(|c| format!(" community={c}")).unwrap_or_default();
            format!("{}. {} (degree={}{comm})", i + 1, gn.label, gn.degree)
        })
        .collect();
    Ok(lines.join("\n"))
}

fn tool_graph_stats(graph: &KnowledgeGraph) -> Result<String, String> {
    let communities: std::collections::HashSet<u32> = graph
        .node_indices()
        .iter()
        .filter_map(|&idx| graph.inner().node_weight(idx)?.community)
        .collect();
    Ok(format!(
        "Nodes: {}\nEdges: {}\nCommunities: {}",
        graph.node_count(),
        graph.edge_count(),
        communities.len()
    ))
}

fn tool_shortest_path(graph: &KnowledgeGraph, args: &serde_json::Value) -> Result<String, String> {
    let from = args.get("from").and_then(|v| v.as_str()).unwrap_or("");
    let to = args.get("to").and_then(|v| v.as_str()).unwrap_or("");
    if from.is_empty() || to.is_empty() {
        return Err("Missing required parameters: from, to".to_string());
    }
    match find_shortest_path(graph, from, to) {
        Some(path) => {
            let mut lines = vec![format!("Path: {} → {} ({} hops)", from, to, path.edges.len())];
            for (i, node_id) in path.nodes.iter().enumerate() {
                if i > 0 {
                    if let Some(edge) = path.edges.get(i - 1) {
                        lines.push(format!("  │ {} (confidence {:.0}%)", edge.2, edge.3 * 100.0));
                    }
                }
                if let Some(node) = graph.get_node(node_id) {
                    lines.push(format!("  ● {} [{:?}]", node.label, node.kind));
                } else {
                    lines.push(format!("  ● {node_id}"));
                }
            }
            Ok(lines.join("\n"))
        }
        None => Ok(format!("No path found between '{from}' and '{to}'.")),
    }
}

fn tool_list_communities(graph: &KnowledgeGraph, args: &serde_json::Value) -> Result<String, String> {
    let min_size = args
        .get("min_size")
        .and_then(|v| v.as_u64())
        .unwrap_or(1) as usize;

    let communities = community_summary::summarize_communities(graph);
    let filtered: Vec<_> = communities.iter().filter(|c| c.size >= min_size).collect();

    if filtered.is_empty() {
        return Ok(format!(
            "No communities found with ≥ {min_size} nodes."
        ));
    }

    let mut result = format!(
        "{} communities (filtered ≥ {min_size} nodes):\n\n",
        filtered.len()
    );
    for cs in &filtered {
        result.push_str(&format!(
            "Community {} — {} ({} nodes, cohesion {:.2})\n  Top: {}\n\n",
            cs.id, cs.label, cs.size, cs.cohesion, cs.top_nodes.join(", ")
        ));
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::{Edge, EdgeKind, Confidence, Node, NodeKind};

    fn test_graph() -> KnowledgeGraph {
        let mut g = KnowledgeGraph::new();
        g.add_node(Node {
            id: "main_rs".to_string(),
            label: "main.rs".to_string(),
            kind: NodeKind::Code,
            source_file: Some("src/main.rs".to_string()),
            source_location: None,
            metadata: Default::default(),
            community: Some(0),
        });
        g.add_node(Node {
            id: "lib_rs".to_string(),
            label: "lib.rs".to_string(),
            kind: NodeKind::Code,
            source_file: Some("src/lib.rs".to_string()),
            source_location: None,
            metadata: Default::default(),
            community: Some(0),
        });
        g.add_edge("main_rs", "lib_rs", Edge {
            kind: EdgeKind::Imports,
            confidence: Confidence::Extracted,
            confidence_score: 1.0,
            weight: 1.0,
            source_file: None,
            source_location: None,
        });
        g
    }

    #[test]
    fn test_tool_definitions_count() {
        let defs = tool_definitions();
        assert_eq!(defs.as_array().unwrap().len(), 8);
    }

    #[test]
    fn test_dispatch_graph_stats() {
        let g = test_graph();
        let result = dispatch_tool(&g, "graph_stats", &serde_json::json!({}));
        let text = result.unwrap();
        assert!(text.contains("Nodes: 2"));
        assert!(text.contains("Edges: 1"));
    }

    #[test]
    fn test_dispatch_unknown_tool() {
        let g = test_graph();
        let result = dispatch_tool(&g, "nonexistent", &serde_json::json!({}));
        assert!(result.is_err());
    }

    #[test]
    fn test_dispatch_query_graph() {
        let g = test_graph();
        let result = dispatch_tool(&g, "query_graph", &serde_json::json!({"query": "main"}));
        assert!(result.is_ok());
        let text = result.unwrap();
        assert!(text.contains("main_rs"));
    }
}
