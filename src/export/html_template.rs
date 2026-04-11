//! HTML template — full vis.js interactive visualization with sidebar panels.
//!
//! Generates a self-contained HTML string with:
//! - Sidebar: search, node info, community legend, statistics
//! - Hyperedge convex hull rendering (canvas overlay)
//! - Physics controls (pause/resume/reset)
//! - Edge styling by confidence, node sizing by degree
//! - Mobile-responsive layout
//! - vis-network.min.js inlined for fully offline use (no CDN dependency)

use crate::export::html_data::GraphStats;

/// vis-network v10.0.2 (Apache-2.0 / MIT dual-license) — inlined for offline HTML export.
/// Source: https://unpkg.com/vis-network@10.0.2/standalone/umd/vis-network.min.js
const VIS_NETWORK_JS: &str = include_str!("../../vendor/vis-network.min.js");

/// Build the complete HTML document from pre-computed JSON data.
pub fn build_html(
    nodes_json: &str,
    edges_json: &str,
    legend_json: &str,
    stats: &GraphStats,
) -> String {
    format!(
        r##"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="UTF-8">
<meta name="viewport" content="width=device-width, initial-scale=1.0">
<title>Knowledge Graph — graphify-rs</title>
<script>{vis_js}</script>
{css}
</head>
<body>
<div id="sidebar">
  {search_panel}
  {info_panel}
  {legend_panel}
  {stats_panel}
  {physics_panel}
</div>
<div id="graph"></div>
<script>
{js_init}
{js_search}
{js_click_handler}
{js_legend}
{js_physics}
{js_hyperedge}
</script>
</body>
</html>"##,
        vis_js = VIS_NETWORK_JS,
        css = css_block(),
        search_panel = search_panel_html(),
        info_panel = info_panel_html(),
        legend_panel = legend_panel_html(),
        stats_panel = stats_panel_html(stats),
        physics_panel = physics_panel_html(),
        js_init = js_init_block(nodes_json, edges_json),
        js_search = js_search_block(),
        js_click_handler = js_click_handler_block(),
        js_legend = js_legend_block(legend_json),
        js_physics = js_physics_block(),
        js_hyperedge = js_hyperedge_block(),
    )
}

fn css_block() -> &'static str {
    r##"<style>
*{margin:0;padding:0;box-sizing:border-box}
body{background:#1a1a2e;color:#e0e0e0;font-family:system-ui,sans-serif;display:flex;height:100vh;overflow:hidden}
#sidebar{width:300px;min-width:260px;background:#16213e;border-right:1px solid #333;overflow-y:auto;display:flex;flex-direction:column;gap:0}
#graph{flex:1;height:100vh}
.panel{padding:12px 14px;border-bottom:1px solid #2a2a4a}
.panel h3{font-size:13px;text-transform:uppercase;letter-spacing:1px;color:#8888aa;margin-bottom:8px}
.panel input[type=text]{width:100%;padding:6px 10px;border-radius:4px;border:1px solid #444;background:#0f3460;color:#e0e0e0;font-size:13px}
.panel input[type=text]:focus{outline:none;border-color:#4e79a7}
#search-results{max-height:120px;overflow-y:auto;font-size:12px;margin-top:6px}
#search-results div{padding:3px 6px;cursor:pointer;border-radius:3px}
#search-results div:hover{background:#0f3460}
#node-info{font-size:12px;line-height:1.6}
#node-info .field{color:#8888aa;font-size:11px;text-transform:uppercase}
#node-info .value{color:#e0e0e0;margin-bottom:6px}
#node-info .neighbors{max-height:100px;overflow-y:auto;margin-top:4px}
#node-info .neighbor{padding:2px 4px;cursor:pointer;border-radius:3px;font-size:11px}
#node-info .neighbor:hover{background:#0f3460}
.legend-item{display:flex;align-items:center;gap:8px;padding:3px 0;font-size:12px;cursor:pointer}
.legend-item:hover{opacity:0.8}
.legend-swatch{width:14px;height:14px;border-radius:3px;flex-shrink:0}
.legend-item.hidden{opacity:0.3;text-decoration:line-through}
.stat-row{display:flex;justify-content:space-between;font-size:12px;padding:2px 0}
.stat-row .stat-label{color:#8888aa}
.stat-row .stat-value{color:#e0e0e0;font-weight:600}
.confidence-bar{height:6px;border-radius:3px;margin-top:6px;display:flex;overflow:hidden}
.confidence-bar div{height:100%}
.btn{padding:5px 12px;border-radius:4px;border:none;cursor:pointer;font-size:12px;color:white;margin:2px}
.btn-primary{background:#e94560}.btn-primary:hover{background:#c73e54}
.btn-secondary{background:#0f3460}.btn-secondary:hover{background:#1a4a80}
.btn-group{display:flex;flex-wrap:wrap;gap:4px;margin-top:6px}
#no-info{color:#666;font-size:12px;font-style:italic}
@media(max-width:768px){
  body{flex-direction:column}
  #sidebar{width:100%;min-width:0;max-height:40vh;border-right:none;border-bottom:1px solid #333}
  #graph{height:60vh}
}
</style>"##
}

fn search_panel_html() -> &'static str {
    r#"<div class="panel">
  <h3>Search</h3>
  <input id="search" type="text" placeholder="Filter nodes by label..." />
  <div id="search-results"></div>
</div>"#
}

fn info_panel_html() -> &'static str {
    r#"<div class="panel">
  <h3>Node Info</h3>
  <div id="node-info"><span id="no-info">Click a node to see details</span></div>
</div>"#
}

fn legend_panel_html() -> &'static str {
    r#"<div class="panel">
  <h3>Communities</h3>
  <div id="legend"></div>
</div>"#
}

fn stats_panel_html(stats: &GraphStats) -> String {
    let total_edges = stats.extracted_count + stats.inferred_count + stats.ambiguous_count;
    let pct = |n: usize| if total_edges > 0 { (n as f64 / total_edges as f64 * 100.0) as u32 } else { 0 };
    let truncation = stats
        .truncated_from
        .map(|t| format!(r#"<div class="stat-row"><span class="stat-label">Truncated from</span><span class="stat-value">{t}</span></div>"#))
        .unwrap_or_default();

    format!(
        r#"<div class="panel">
  <h3>Statistics</h3>
  <div class="stat-row"><span class="stat-label">Nodes</span><span class="stat-value">{nodes}</span></div>
  <div class="stat-row"><span class="stat-label">Edges</span><span class="stat-value">{edges}</span></div>
  <div class="stat-row"><span class="stat-label">Communities</span><span class="stat-value">{communities}</span></div>
  {truncation}
  <div class="stat-row" style="margin-top:6px"><span class="stat-label">Extracted</span><span class="stat-value">{extracted} ({ep}%)</span></div>
  <div class="stat-row"><span class="stat-label">Inferred</span><span class="stat-value">{inferred} ({ip}%)</span></div>
  <div class="stat-row"><span class="stat-label">Ambiguous</span><span class="stat-value">{ambiguous} ({ap}%)</span></div>
  <div class="confidence-bar">
    <div style="width:{ep}%;background:#59a14f"></div>
    <div style="width:{ip}%;background:#f28e2b"></div>
    <div style="width:{ap}%;background:#e15759"></div>
  </div>
</div>"#,
        nodes = stats.node_count,
        edges = stats.edge_count,
        communities = stats.community_count,
        truncation = truncation,
        extracted = stats.extracted_count,
        inferred = stats.inferred_count,
        ambiguous = stats.ambiguous_count,
        ep = pct(stats.extracted_count),
        ip = pct(stats.inferred_count),
        ap = pct(stats.ambiguous_count),
    )
}

fn physics_panel_html() -> &'static str {
    r#"<div class="panel">
  <h3>Physics</h3>
  <div class="btn-group">
    <button class="btn btn-primary" id="toggle-physics">Pause</button>
    <button class="btn btn-secondary" id="reset-layout">Reset Layout</button>
  </div>
</div>"#
}

fn js_init_block(nodes_json: &str, edges_json: &str) -> String {
    format!(
        r#"var nodesData = new vis.DataSet({nodes_json});
var edgesData = new vis.DataSet({edges_json});
var container = document.getElementById('graph');
var data = {{ nodes: nodesData, edges: edgesData }};
var options = {{
  physics: {{ stabilization: {{ iterations: 150 }}, forceAtlas2Based: {{ gravitationalConstant: -50, centralGravity: 0.01, springLength: 100 }}, solver: 'forceAtlas2Based' }},
  edges: {{ arrows: 'to', smooth: {{ type: 'continuous' }}, font: {{ size: 9, color: '#666' }} }},
  nodes: {{ shape: 'dot', font: {{ color: '#e0e0e0', size: 12 }}, borderWidth: 0 }},
  interaction: {{ hover: true, tooltipDelay: 100, multiselect: true }},
  layout: {{ improvedLayout: true }}
}};
var network = new vis.Network(container, data, options);
var hiddenCommunities = new Set();"#,
        nodes_json = nodes_json,
        edges_json = edges_json,
    )
}

fn js_search_block() -> &'static str {
    r#"
document.getElementById('search').addEventListener('input', function(e) {
  var term = e.target.value.toLowerCase();
  var resultsEl = document.getElementById('search-results');
  resultsEl.innerHTML = '';
  if (!term) { nodesData.forEach(function(n){ nodesData.update({id:n.id,hidden:hiddenCommunities.has(n.community)}); }); return; }
  var matches = [];
  nodesData.forEach(function(n) {
    var match = n.label.toLowerCase().includes(term);
    nodesData.update({id:n.id, hidden:!match || hiddenCommunities.has(n.community)});
    if (match) matches.push(n);
  });
  matches.slice(0,20).forEach(function(n) {
    var d = document.createElement('div');
    d.textContent = n.label;
    d.onclick = function(){ network.focus(n.id,{scale:1.2,animation:true}); network.selectNodes([n.id]); showNodeInfo(n.id); };
    resultsEl.appendChild(d);
  });
});"#
}

fn js_click_handler_block() -> &'static str {
    r#"
function showNodeInfo(nodeId) {
  var node = nodesData.get(nodeId);
  if (!node) return;
  var neighbors = network.getConnectedNodes(nodeId);
  var el = document.getElementById('node-info');
  el.innerHTML =
    '<div class="field">Label</div><div class="value">' + escHtml(node.label) + '</div>' +
    '<div class="field">Kind</div><div class="value">' + escHtml(node.kind) + '</div>' +
    '<div class="field">Community</div><div class="value">' + (node.community !== null ? node.community : 'none') + '</div>' +
    '<div class="field">Degree</div><div class="value">' + node.degree + '</div>' +
    '<div class="field">Source</div><div class="value">' + escHtml(node.sourceFile) + (node.sourceLoc ? ' ' + escHtml(node.sourceLoc) : '') + '</div>' +
    '<div class="field">Neighbors (' + neighbors.length + ')</div>' +
    '<div class="neighbors">' + neighbors.map(function(nid) {
      var nb = nodesData.get(nid);
      return '<div class="neighbor" data-nid="' + escAttr(nid) + '">' + escHtml(nb ? nb.label : nid) + '</div>';
    }).join('') + '</div>';
  // Bind click handlers safely via DOM (avoids XSS in inline onclick).
  el.querySelectorAll('.neighbor[data-nid]').forEach(function(elem) {
    elem.addEventListener('click', function() {
      var id = elem.getAttribute('data-nid');
      network.focus(id, {scale:1.2, animation:true});
      network.selectNodes([id]);
      showNodeInfo(id);
    });
  });
}
function escHtml(s) { if(!s) return ''; var d=document.createElement('div'); d.textContent=s; return d.innerHTML; }
function escAttr(s) { return escHtml(s).replace(/'/g,'&#39;').replace(/"/g,'&quot;'); }
network.on('click', function(p) {
  if (p.nodes.length > 0) showNodeInfo(p.nodes[0]);
  else document.getElementById('node-info').innerHTML = '<span id="no-info">Click a node to see details</span>';
});"#
}

fn js_legend_block(legend_json: &str) -> String {
    format!(
        r#"
(function() {{
  var legend = {legend_json};
  var el = document.getElementById('legend');
  legend.forEach(function(c) {{
    var item = document.createElement('div');
    item.className = 'legend-item';
    item.innerHTML = '<div class="legend-swatch" style="background:' + c.color + '"></div><span>Community ' + c.id + ' (' + c.count + ')</span>';
    item.onclick = function() {{
      if (hiddenCommunities.has(c.id)) {{ hiddenCommunities.delete(c.id); item.classList.remove('hidden'); }}
      else {{ hiddenCommunities.add(c.id); item.classList.add('hidden'); }}
      nodesData.forEach(function(n) {{
        nodesData.update({{id:n.id, hidden: hiddenCommunities.has(n.community)}});
      }});
    }};
    el.appendChild(item);
  }});
}})();"#,
        legend_json = legend_json,
    )
}

fn js_physics_block() -> &'static str {
    r#"
var physicsOn = true;
document.getElementById('toggle-physics').addEventListener('click', function() {
  physicsOn = !physicsOn;
  network.setOptions({ physics: { enabled: physicsOn } });
  this.textContent = physicsOn ? 'Pause' : 'Resume';
});
document.getElementById('reset-layout').addEventListener('click', function() {
  if (!physicsOn) { physicsOn = true; network.setOptions({ physics: { enabled: true } }); document.getElementById('toggle-physics').textContent = 'Pause'; }
  network.stabilize(150);
});"#
}

fn js_hyperedge_block() -> &'static str {
    r#"
network.on('afterDrawing', function(ctx) {
  var comms = {};
  nodesData.forEach(function(n) {
    if (n.community === null || n.community === undefined || n.hidden) return;
    if (hiddenCommunities.has(n.community)) return;
    if (!comms[n.community]) comms[n.community] = [];
    var pos = network.getPositions([n.id])[n.id];
    if (pos) comms[n.community].push({x:pos.x, y:pos.y, color:n.color});
  });
  Object.keys(comms).forEach(function(cid) {
    var pts = comms[cid];
    if (pts.length < 3) return;
    var hull = convexHull(pts);
    if (hull.length < 3) return;
    ctx.beginPath();
    ctx.moveTo(hull[0].x, hull[0].y);
    for(var i=1;i<hull.length;i++) ctx.lineTo(hull[i].x, hull[i].y);
    ctx.closePath();
    ctx.fillStyle = pts[0].color + '15';
    ctx.strokeStyle = pts[0].color + '30';
    ctx.lineWidth = 1;
    ctx.fill();
    ctx.stroke();
  });
});
function convexHull(pts) {
  pts.sort(function(a,b){return a.x-b.x||a.y-b.y});
  if(pts.length<=1) return pts;
  var lower=[];
  for(var i=0;i<pts.length;i++){while(lower.length>=2&&cross(lower[lower.length-2],lower[lower.length-1],pts[i])<=0)lower.pop();lower.push(pts[i]);}
  var upper=[];
  for(var i=pts.length-1;i>=0;i--){while(upper.length>=2&&cross(upper[upper.length-2],upper[upper.length-1],pts[i])<=0)upper.pop();upper.push(pts[i]);}
  lower.pop();upper.pop();
  return lower.concat(upper);
}
function cross(o,a,b){return(a.x-o.x)*(b.y-o.y)-(a.y-o.y)*(b.x-o.x);}"#
}
