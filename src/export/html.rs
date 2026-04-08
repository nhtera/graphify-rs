//! HTML export — self-contained vis.js interactive graph visualization.

use crate::graph::KnowledgeGraph;
use std::path::Path;

/// Maximum nodes before truncation warning.
const MAX_NODES_FOR_HTML: usize = 5000;

/// 10-color dark-theme community palette.
const COMMUNITY_PALETTE: &[&str] = &[
    "#4e79a7", "#f28e2b", "#e15759", "#76b7b2", "#59a14f",
    "#edc948", "#b07aa1", "#ff9da7", "#9c755f", "#bab0ac",
];

/// Export graph as a self-contained HTML file with vis.js visualization.
pub fn export(graph: &KnowledgeGraph, output: &Path) -> anyhow::Result<()> {
    let mut ids: Vec<&str> = graph.node_ids();
    ids.sort();

    let truncated = ids.len() > MAX_NODES_FOR_HTML;
    if truncated {
        ids.truncate(MAX_NODES_FOR_HTML);
    }

    // Build node JSON array
    let nodes_json = build_nodes_json(graph, &ids);
    let edges_json = build_edges_json(graph, &ids);

    let html = format!(
        r##"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="UTF-8">
<meta name="viewport" content="width=device-width, initial-scale=1.0">
<title>Knowledge Graph — graphify-rs</title>
<script src="https://unpkg.com/vis-network/standalone/umd/vis-network.min.js"></script>
<style>
  * {{ margin: 0; padding: 0; box-sizing: border-box; }}
  body {{ background: #1a1a2e; color: #e0e0e0; font-family: system-ui, sans-serif; }}
  #controls {{ padding: 8px 16px; display: flex; gap: 12px; align-items: center; background: #16213e; }}
  #controls input {{ padding: 4px 8px; border-radius: 4px; border: 1px solid #444; background: #0f3460; color: #e0e0e0; }}
  #controls button {{ padding: 4px 12px; border-radius: 4px; border: none; background: #e94560; color: white; cursor: pointer; }}
  #controls button:hover {{ background: #c73e54; }}
  #graph {{ width: 100vw; height: calc(100vh - 40px); }}
  .info {{ font-size: 12px; opacity: 0.7; }}
</style>
</head>
<body>
<div id="controls">
  <input id="search" type="text" placeholder="Search nodes..." />
  <button id="toggle-physics">Toggle Physics</button>
  <span class="info">{node_count} nodes, {edge_count} edges{truncation_msg}</span>
</div>
<div id="graph"></div>
<script>
var nodesData = new vis.DataSet({nodes_json});
var edgesData = new vis.DataSet({edges_json});
var container = document.getElementById('graph');
var data = {{ nodes: nodesData, edges: edgesData }};
var options = {{
  physics: {{ stabilization: {{ iterations: 100 }}, barnesHut: {{ gravitationalConstant: -3000 }} }},
  edges: {{ arrows: 'to', smooth: {{ type: 'continuous' }} }},
  interaction: {{ hover: true, tooltipDelay: 100 }},
  layout: {{ improvedLayout: true }}
}};
var network = new vis.Network(container, data, options);

document.getElementById('search').addEventListener('input', function(e) {{
  var term = e.target.value.toLowerCase();
  if (!term) {{ nodesData.forEach(function(n) {{ nodesData.update({{id: n.id, hidden: false}}); }}); return; }}
  nodesData.forEach(function(n) {{
    nodesData.update({{id: n.id, hidden: !n.label.toLowerCase().includes(term)}});
  }});
}});

var physicsOn = true;
document.getElementById('toggle-physics').addEventListener('click', function() {{
  physicsOn = !physicsOn;
  network.setOptions({{ physics: {{ enabled: physicsOn }} }});
}});
</script>
</body>
</html>"##,
        nodes_json = nodes_json,
        edges_json = edges_json,
        node_count = ids.len(),
        edge_count = graph.edge_count(),
        truncation_msg = if truncated {
            format!(" (truncated from {})", graph.node_count())
        } else {
            String::new()
        },
    );

    std::fs::write(output, html)?;
    Ok(())
}

/// Build vis.js nodes JSON array.
fn build_nodes_json(graph: &KnowledgeGraph, ids: &[&str]) -> String {
    let mut items: Vec<String> = Vec::new();
    for &id in ids {
        let node = graph.get_node(id).unwrap();
        let color = node
            .community
            .map(|c| COMMUNITY_PALETTE[c as usize % COMMUNITY_PALETTE.len()])
            .unwrap_or("#888888");
        let kind = format!("{:?}", node.kind);
        let comm = node
            .community
            .map(|c| c.to_string())
            .unwrap_or_else(|| "none".to_string());
        let title = format!("Kind: {kind}, Community: {comm}");
        let label_esc = json_escape(&node.label);
        let title_esc = json_escape(&title);
        let id_esc = json_escape(id);

        items.push(format!(
            r#"{{"id":"{id_esc}","label":"{label_esc}","title":"{title_esc}","color":"{color}"}}"#
        ));
    }
    format!("[{}]", items.join(","))
}

/// Build vis.js edges JSON array.
fn build_edges_json(graph: &KnowledgeGraph, ids: &[&str]) -> String {
    let id_set: std::collections::HashSet<&str> = ids.iter().copied().collect();
    let mut items: Vec<String> = Vec::new();

    for (src, tgt, edge) in graph.edges() {
        if !id_set.contains(src) || !id_set.contains(tgt) {
            continue;
        }
        let label = format!("{:?}", edge.kind);
        let src_esc = json_escape(src);
        let tgt_esc = json_escape(tgt);
        let label_esc = json_escape(&label);

        items.push(format!(
            r#"{{"from":"{src_esc}","to":"{tgt_esc}","label":"{label_esc}"}}"#
        ));
    }
    format!("[{}]", items.join(","))
}

/// Escape characters for JSON string values.
fn json_escape(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
        .replace('\t', "\\t")
}
