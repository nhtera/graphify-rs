//! Obsidian Canvas export — `.canvas` JSON with community groups and labeled edges.
//!
//! Layout: nodes grouped by community in a grid (3 columns).
//! Edge cap: 200 max to keep canvas usable.

use crate::graph::KnowledgeGraph;
use serde::Serialize;
use std::collections::HashMap;
use std::path::Path;

/// Maximum edges in canvas output (matching Python's cap).
const MAX_CANVAS_EDGES: usize = 200;
/// Grid layout: number of columns for community groups.
const GRID_COLS: usize = 3;
/// Width of each community column in canvas units.
const COL_WIDTH: i32 = 600;
/// Height of each community row in canvas units.
const ROW_HEIGHT: i32 = 400;
/// Width/height of individual node cards.
const NODE_WIDTH: i32 = 250;
const NODE_HEIGHT: i32 = 80;

/// Obsidian canvas color codes (cycle through for communities).
const COMMUNITY_COLORS: &[&str] = &["1", "2", "3", "4", "5", "6"];

#[derive(Serialize)]
struct CanvasJson {
    nodes: Vec<CanvasNode>,
    edges: Vec<CanvasEdge>,
}

#[derive(Serialize)]
struct CanvasNode {
    id: String,
    #[serde(rename = "type")]
    node_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    label: Option<String>,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    color: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CanvasEdge {
    id: String,
    from_node: String,
    to_node: String,
    from_side: String,
    to_side: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    label: Option<String>,
}

/// Export knowledge graph as an Obsidian `.canvas` JSON file.
pub fn export(graph: &KnowledgeGraph, output: &Path) -> anyhow::Result<()> {
    let mut canvas = CanvasJson {
        nodes: Vec::new(),
        edges: Vec::new(),
    };

    // Group nodes by community.
    let communities = group_by_community(graph);

    // Layout communities in a grid.
    for (i, (comm_id, members)) in communities.iter().enumerate() {
        let col = (i % GRID_COLS) as i32;
        let row = (i / GRID_COLS) as i32;
        let base_x = col * COL_WIDTH;
        let base_y = row * ROW_HEIGHT;
        let color = COMMUNITY_COLORS[i % COMMUNITY_COLORS.len()];

        // Community group node (bounding box).
        let group_label = if *comm_id == u32::MAX {
            "Unclustered".to_string()
        } else {
            format!("Community {comm_id}")
        };
        let group_width = COL_WIDTH - 40;
        let group_height = (members.len() as i32 * (NODE_HEIGHT + 10)).max(200);
        canvas.nodes.push(CanvasNode {
            id: format!("group_{comm_id}"),
            node_type: "group".to_string(),
            text: None,
            label: Some(group_label),
            x: base_x + 20,
            y: base_y + 20,
            width: group_width,
            height: group_height,
            color: Some(color.to_string()),
        });

        // Member nodes within the group.
        for (j, (node_id, node_label, node_kind, source_file)) in members.iter().enumerate() {
            let node_x = base_x + 40;
            let node_y = base_y + 40 + (j as i32 * (NODE_HEIGHT + 10));

            let text = format!(
                "# {}\n**Kind:** {:?}\n**File:** {}",
                node_label,
                node_kind,
                source_file.as_deref().unwrap_or("—")
            );

            canvas.nodes.push(CanvasNode {
                id: node_id.clone(),
                node_type: "text".to_string(),
                text: Some(text),
                label: None,
                x: node_x,
                y: node_y,
                width: NODE_WIDTH,
                height: NODE_HEIGHT,
                color: Some(color.to_string()),
            });
        }
    }

    // Add edges (capped at MAX_CANVAS_EDGES).
    let mut edge_count = 0usize;
    for (src, tgt, edge) in graph.edges() {
        if edge_count >= MAX_CANVAS_EDGES {
            break;
        }

        let label = format!(
            "{:?} ({:?} {:.0}%)",
            edge.kind, edge.confidence, edge.confidence_score * 100.0
        );

        canvas.edges.push(CanvasEdge {
            id: format!("e{edge_count}"),
            from_node: src.to_string(),
            to_node: tgt.to_string(),
            from_side: "right".to_string(),
            to_side: "left".to_string(),
            label: Some(label),
        });

        edge_count += 1;
    }

    // Write JSON.
    let json = serde_json::to_string_pretty(&canvas)?;
    std::fs::write(output, json)?;

    Ok(())
}

/// Group nodes by community ID. Unclustered nodes go into community u32::MAX.
fn group_by_community(
    graph: &KnowledgeGraph,
) -> Vec<(u32, Vec<(String, String, crate::graph::NodeKind, Option<String>)>)> {
    let mut groups: HashMap<u32, Vec<(String, String, crate::graph::NodeKind, Option<String>)>> =
        HashMap::new();

    for id in graph.node_ids() {
        if let Some(node) = graph.get_node(id) {
            let comm = node.community.unwrap_or(u32::MAX);
            groups.entry(comm).or_default().push((
                node.id.clone(),
                node.label.clone(),
                node.kind.clone(),
                node.source_file.clone(),
            ));
        }
    }

    let mut sorted: Vec<_> = groups.into_iter().collect();
    sorted.sort_by_key(|(comm_id, _)| *comm_id);
    sorted
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::{Confidence, Edge, EdgeKind, KnowledgeGraph, Node, NodeKind};

    #[test]
    fn test_canvas_export_structure() {
        let mut graph = KnowledgeGraph::new();
        for i in 0..5 {
            let mut node = Node {
                id: format!("n{i}"),
                label: format!("Node{i}"),
                kind: NodeKind::Code,
                source_file: Some(format!("src/mod{i}.rs")),
                source_location: None,
                community: Some(i as u32 % 2),
                metadata: Default::default(),
            };
            graph.add_node(node);
        }
        graph.add_edge(
            "n0",
            "n1",
            Edge {
                kind: EdgeKind::Calls,
                confidence: Confidence::Inferred,
                confidence_score: 0.8,
                weight: 0.8,
                source_file: None,
                source_location: None,
            },
        );

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("graph.canvas");
        export(&graph, &path).unwrap();

        let content: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert!(content["nodes"].is_array());
        assert!(content["edges"].is_array());
        // 2 community groups + 5 node cards
        assert!(content["nodes"].as_array().unwrap().len() >= 7);
        assert_eq!(content["edges"].as_array().unwrap().len(), 1);
    }
}
