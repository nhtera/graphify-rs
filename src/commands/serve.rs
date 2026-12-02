//! MCP server — exposes graph query tools via the official rmcp SDK.
//!
//! Uses the Model Context Protocol over stdin/stdout with the `rmcp`
//! crate's stdio transport. Reads graph.json on startup and exposes
//! 8 tools for querying the knowledge graph.

use crate::commands::query::query_explain::{explain_node, format_explanation};
use crate::commands::query::query_format::format_results;
use crate::commands::query::query_path::find_shortest_path;
use crate::commands::query::query_resolve::{resolve_one, Ambiguous, NodeLookup};
use crate::commands::query::query_search::search_nodes;
use crate::commands::query::query_traversal::{community_lookup, traverse, TraversalMode};
use crate::graph::KnowledgeGraph;
use crate::report::community_summary;
use crate::report::god_nodes::find_god_nodes_fast;

use rmcp::{
    ServerHandler, ServiceExt,
    handler::server::{router::tool::ToolRouter, tool::Parameters},
    model::*,
    schemars, tool, tool_router, tool_handler,
};
use std::path::PathBuf;
use std::sync::Arc;

/// Arguments for the `serve` subcommand.
#[derive(clap::Args, Debug)]
pub struct ServeArgs {
    /// Graph data directory
    #[arg(short, long, default_value = "./graphify-out", env = "GRAPHIFY_OUTPUT")]
    pub graph_dir: PathBuf,
}

// ---------------------------------------------------------------------------
// Request types (auto-generate JSON Schema for rmcp tool definitions)
// ---------------------------------------------------------------------------

#[derive(serde::Deserialize, schemars::JsonSchema)]
pub struct QueryGraphRequest {
    /// Natural language search query
    query: String,
    /// Token budget for results (default: 2000)
    #[serde(default = "default_budget")]
    budget: usize,
    /// Use DFS instead of BFS (default: false)
    #[serde(default)]
    dfs: bool,
    /// Maximum traversal depth in hops (default: 6)
    #[serde(default = "default_max_depth")]
    max_depth: Option<usize>,
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
pub struct GetNodeRequest {
    /// Node ID, label, `file::name`, `file::Type.method` or `file:line`
    id: String,
    /// Only consider nodes whose source file contains this substring
    file: Option<String>,
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
pub struct GetNeighborsRequest {
    /// Node ID, label, `file::name`, `file::Type.method` or `file:line`
    id: String,
    /// Only consider nodes whose source file contains this substring
    file: Option<String>,
    /// Filter by edge relation type (e.g. "calls", "imports"). All if omitted.
    relation_filter: Option<String>,
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
pub struct GetCommunityRequest {
    /// Community cluster ID
    community_id: u32,
    /// Token budget (default: 2000)
    #[serde(default = "default_budget")]
    budget: usize,
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
pub struct GodNodesRequest {
    /// Number of top nodes to return (default: 10)
    #[serde(default = "default_limit")]
    limit: usize,
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
pub struct ShortestPathRequest {
    /// Source node ID or label
    from: String,
    /// Target node ID or label
    to: String,
    /// Only consider nodes whose source file contains this substring (both endpoints)
    file: Option<String>,
    /// File substring filter for `from` only (overrides `file`)
    from_file: Option<String>,
    /// File substring filter for `to` only (overrides `file`)
    to_file: Option<String>,
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
pub struct ListCommunitiesRequest {
    /// Minimum community size to include (default: 1)
    #[serde(default = "default_min_size")]
    min_size: usize,
}

fn default_budget() -> usize { 2000 }
fn default_max_depth() -> Option<usize> { Some(6) }
fn default_limit() -> usize { 10 }
fn default_min_size() -> usize { 1 }

// ---------------------------------------------------------------------------
// MCP Server handler
// ---------------------------------------------------------------------------

pub struct GraphifyServer {
    graph: Arc<KnowledgeGraph>,
    /// Label index, built once at server start.
    lookup: Arc<NodeLookup>,
    tool_router: ToolRouter<Self>,
}

#[tool_router]
impl GraphifyServer {
    pub fn new(graph: Arc<KnowledgeGraph>) -> Self {
        let lookup = Arc::new(NodeLookup::new(&graph));
        Self {
            graph,
            lookup,
            tool_router: Self::tool_router(),
        }
    }

    /// Search the knowledge graph with a natural language query.
    /// Returns matching nodes and edges within a token budget.
    #[tool(
        name = "query_graph",
        description = "Search the knowledge graph with a natural language query. Returns matching nodes and edges within a token budget."
    )]
    async fn query_graph(&self, Parameters(req): Parameters<QueryGraphRequest>) -> String {
        if req.query.is_empty() {
            return "Missing required parameter: query".to_string();
        }
        let mode = if req.dfs { TraversalMode::Dfs } else { TraversalMode::Bfs };
        let seeds = search_nodes(&self.graph, &req.query);
        if seeds.is_empty() {
            return "No matching nodes found.".to_string();
        }
        let (nodes, truncated) = traverse(&self.graph, &seeds, req.budget, mode, req.max_depth);
        format_results(&self.graph, &nodes, truncated, req.budget)
    }

    /// Look up a single node by ID or label.
    /// Returns full node details and connections.
    #[tool(
        name = "get_node",
        description = "Look up a single node by ID or label. Returns full node details and connections."
    )]
    async fn get_node(&self, Parameters(req): Parameters<GetNodeRequest>) -> String {
        if req.id.is_empty() {
            return "Missing required parameter: id".to_string();
        }
        match explain_node(&self.graph, &self.lookup, &req.id, req.file.as_deref()) {
            Ok(Some(explanation)) => format_explanation(&explanation),
            Ok(None) => format!("Node '{}' not found.", req.id),
            Err(amb) => ambiguous_json(&amb),
        }
    }

    /// Get neighboring nodes for a given node.
    /// Optionally filter by edge relation type.
    #[tool(
        name = "get_neighbors",
        description = "Get neighboring nodes for a given node. Optionally filter by edge relation type."
    )]
    async fn get_neighbors(&self, Parameters(req): Parameters<GetNeighborsRequest>) -> String {
        if req.id.is_empty() {
            return "Missing required parameter: id".to_string();
        }
        let relation_filter = req.relation_filter.map(|s| s.to_lowercase());

        let node_id = match resolve_one(&self.graph, &self.lookup, &req.id, req.file.as_deref()) {
            Ok(Some(idx)) => self.graph.node_id(idx).unwrap_or(&req.id).to_string(),
            Ok(None) => return format!("No neighbors found for '{}' (node may not exist).", req.id),
            Err(amb) => return ambiguous_json(&amb),
        };
        let neighbors = self.graph.neighbors_with_edges(&node_id);
        if neighbors.is_empty() {
            return format!("No neighbors found for '{}' (node may not exist).", req.id);
        }

        let lines: Vec<String> = neighbors
            .iter()
            .filter(|(_, edge, _)| {
                if let Some(ref filter) = relation_filter {
                    edge_kind_str(&edge.kind) == *filter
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
            return format!("No neighbors found for '{}' with relation '{filter_str}'.", req.id);
        }
        lines.join("\n")
    }

    /// Get all nodes belonging to a specific community cluster.
    #[tool(
        name = "get_community",
        description = "Get all nodes belonging to a specific community cluster."
    )]
    async fn get_community(&self, Parameters(req): Parameters<GetCommunityRequest>) -> String {
        let (nodes, truncated) = community_lookup(&self.graph, req.community_id, req.budget);
        if nodes.is_empty() {
            return format!("No nodes found in community {}.", req.community_id);
        }
        format_results(&self.graph, &nodes, truncated, req.budget)
    }

    /// Get the most connected (hub) nodes in the graph.
    #[tool(
        name = "god_nodes",
        description = "Get the most connected (hub) nodes in the graph."
    )]
    async fn god_nodes(&self, Parameters(req): Parameters<GodNodesRequest>) -> String {
        let god_nodes = find_god_nodes_fast(&self.graph, req.limit);
        if god_nodes.is_empty() {
            return "No god nodes found (graph may have no meaningful edges).".to_string();
        }
        let lines: Vec<String> = god_nodes
            .iter()
            .enumerate()
            .map(|(i, gn)| {
                let comm = gn.community.map(|c| format!(" community={c}")).unwrap_or_default();
                format!("{}. {} (degree={}{comm})", i + 1, gn.label, gn.degree)
            })
            .collect();
        lines.join("\n")
    }

    /// Get graph statistics: node count, edge count, community count.
    #[tool(
        name = "graph_stats",
        description = "Get graph statistics: node count, edge count, community count."
    )]
    async fn graph_stats(&self) -> String {
        let communities: std::collections::HashSet<u32> = self
            .graph
            .node_indices()
            .iter()
            .filter_map(|&idx| self.graph.inner().node_weight(idx)?.community)
            .collect();
        format!(
            "Nodes: {}\nEdges: {}\nCommunities: {}",
            self.graph.node_count(),
            self.graph.edge_count(),
            communities.len()
        )
    }

    /// Find the shortest path between two nodes.
    #[tool(
        name = "shortest_path",
        description = "Find the shortest path between two nodes."
    )]
    async fn shortest_path(&self, Parameters(req): Parameters<ShortestPathRequest>) -> String {
        if req.from.is_empty() || req.to.is_empty() {
            return "Missing required parameters: from, to".to_string();
        }
        let from_file = req.from_file.as_deref().or(req.file.as_deref());
        let to_file = req.to_file.as_deref().or(req.file.as_deref());
        let found = match find_shortest_path(&self.graph, &self.lookup, &req.from, &req.to, from_file, to_file) {
            Ok(found) => found,
            Err(amb) => return ambiguous_json(&amb),
        };
        match found {
            Some(path) => {
                let mut lines = vec![format!("Path: {} → {} ({} hops)", req.from, req.to, path.edges.len())];
                for (i, node_id) in path.nodes.iter().enumerate() {
                    if i > 0 {
                        if let Some(edge) = path.edges.get(i - 1) {
                            lines.push(format!("  │ {} (confidence {:.0}%)", edge.2, edge.3 * 100.0));
                        }
                    }
                    if let Some(node) = self.graph.get_node(node_id) {
                        lines.push(format!("  ● {} [{:?}]", node.label, node.kind));
                    } else {
                        lines.push(format!("  ● {node_id}"));
                    }
                }
                lines.join("\n")
            }
            None => format!("No path found between '{}' and '{}'.", req.from, req.to),
        }
    }

    /// List all communities with their size, cohesion, and top nodes.
    #[tool(
        name = "list_communities",
        description = "List all communities with their size, cohesion, and top nodes."
    )]
    async fn list_communities(&self, Parameters(req): Parameters<ListCommunitiesRequest>) -> String {
        let communities = community_summary::summarize_communities(&self.graph);
        let filtered: Vec<_> = communities.iter().filter(|c| c.size >= req.min_size).collect();

        if filtered.is_empty() {
            return format!("No communities found with ≥ {} nodes.", req.min_size);
        }

        let mut result = format!("{} communities (filtered ≥ {} nodes):\n\n", filtered.len(), req.min_size);
        for cs in &filtered {
            result.push_str(&format!(
                "Community {} — {} ({} nodes, cohesion {:.2})\n  Top: {}\n\n",
                cs.id, cs.label, cs.size, cs.cohesion, cs.top_nodes.join(", ")
            ));
        }
        result
    }
}

/// Implement the ServerHandler trait — defines server capabilities.
#[tool_handler]
impl ServerHandler for GraphifyServer {
    fn get_info(&self) -> ServerInfo {
        ServerInfo {
            capabilities: ServerCapabilities::builder().enable_tools().build(),
            server_info: Implementation {
                name: "graphify-rs".to_string(),
                version: env!("CARGO_PKG_VERSION").to_string(),
            },
            ..Default::default()
        }
    }
}

/// Structured response for an ambiguous name: message plus candidate list.
fn ambiguous_json(amb: &Ambiguous) -> String {
    serde_json::json!({
        "error": "ambiguous",
        "message": amb.message(),
        "total_candidates": amb.candidates.len(),
        "candidates": amb.listed(),
    })
    .to_string()
}

/// Convert EdgeKind to its serde snake_case string (matching JSON output).
fn edge_kind_str(kind: &crate::graph::EdgeKind) -> String {
    serde_json::to_value(kind)
        .ok()
        .and_then(|v| v.as_str().map(String::from))
        .unwrap_or_else(|| format!("{kind:?}").to_lowercase())
}

/// Entry point for the `serve` subcommand.
pub async fn run(args: ServeArgs) -> anyhow::Result<()> {
    let graph_json = args.graph_dir.join("graph.json");
    if !graph_json.exists() {
        anyhow::bail!(
            "No graph found. Run `graphify-rs build` first. (looked in '{}')",
            args.graph_dir.display()
        );
    }

    let graph = KnowledgeGraph::load_from_json(&graph_json)?;
    tracing::info!("MCP server started ({} nodes, {} edges)", graph.node_count(), graph.edge_count());

    let server = GraphifyServer::new(Arc::new(graph));
    let transport = (tokio::io::stdin(), tokio::io::stdout());
    let service = server.serve(transport).await?;
    service.waiting().await?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::{Edge, EdgeKind, Confidence, Node, NodeKind};

    fn test_graph() -> Arc<KnowledgeGraph> {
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
        Arc::new(g)
    }

    #[tokio::test]
    async fn test_graph_stats() {
        let graph = test_graph();
        let server = GraphifyServer::new(graph);
        let result = server.graph_stats().await;
        assert!(result.contains("Nodes: 2"));
        assert!(result.contains("Edges: 1"));
    }

    #[tokio::test]
    async fn test_query_graph() {
        let graph = test_graph();
        let server = GraphifyServer::new(graph);
        let result = server.query_graph(Parameters(QueryGraphRequest {
            query: "main".to_string(),
            budget: 2000,
            dfs: false,
            max_depth: Some(6),
        })).await;
        assert!(result.contains("main_rs"));
    }

    #[tokio::test]
    async fn test_get_node_ambiguous_returns_candidates() {
        let mut g = KnowledgeGraph::new();
        for (id, file) in [("a_dup", "a.rs"), ("b_dup", "b.rs")] {
            g.add_node(Node {
                id: id.to_string(),
                label: "dup".to_string(),
                kind: NodeKind::Code,
                source_file: Some(file.to_string()),
                source_location: Some("L3".to_string()),
                metadata: Default::default(),
                community: None,
            });
        }
        let server = GraphifyServer::new(Arc::new(g));
        let result = server
            .get_node(Parameters(GetNodeRequest { id: "dup".into(), file: None }))
            .await;
        let v: serde_json::Value = serde_json::from_str(&result).unwrap();
        assert_eq!(v["candidates"].as_array().unwrap().len(), 2);
        assert_eq!(v["candidates"][0]["line"], 3);
        let one = server
            .get_node(Parameters(GetNodeRequest { id: "dup".into(), file: Some("b.rs".into()) }))
            .await;
        assert!(one.contains("b_dup"));
    }
}
