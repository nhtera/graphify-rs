//! Wikipedia-style wiki export — agent-crawlable markdown with `[[wikilinks]]`.
//!
//! Generates: `index.md` + one article per community + one article per god node.
//! Each article includes confidence audit trail, cross-community links, and cohesion scores.

use crate::cluster::cohesion::modularity;
use crate::graph::{Confidence, KnowledgeGraph};
use crate::report::god_nodes::find_god_nodes;
use std::collections::HashMap;
use std::path::Path;

/// Export graph as a Wikipedia-style wiki directory.
///
/// Creates: `index.md`, `<CommunityLabel>.md`, `<GodNodeLabel>.md`.
/// Returns the number of articles written (excluding index).
pub fn export(graph: &KnowledgeGraph, output: &Path) -> anyhow::Result<()> {
    std::fs::create_dir_all(output)?;

    // Group nodes by community
    let mut communities: HashMap<u32, Vec<&str>> = HashMap::new();
    for id in graph.node_ids() {
        if let Some(node) = graph.get_node(id) {
            if let Some(c) = node.community {
                communities.entry(c).or_default().push(id);
            }
        }
    }

    // Build node→community map
    let node_community: HashMap<&str, u32> = graph
        .node_ids()
        .into_iter()
        .filter_map(|id| {
            graph.get_node(id)?.community.map(|c| (id, c))
        })
        .collect();

    // Compute degrees
    let degrees: HashMap<&str, usize> = graph
        .node_ids()
        .into_iter()
        .map(|id| (id, graph.neighbors_undirected(id).len()))
        .collect();

    // Build community labels from top-degree members
    let community_labels: HashMap<u32, String> = communities
        .iter()
        .map(|(&cid, members)| {
            let label = build_community_label(graph, members, &degrees, cid);
            (cid, label)
        })
        .collect();

    // Compute cohesion (modularity) per community using edge density
    let community_map: HashMap<String, u32> = graph
        .node_ids()
        .into_iter()
        .filter_map(|id| {
            graph
                .get_node(id)?
                .community
                .map(|c| (id.to_string(), c))
        })
        .collect();
    let global_modularity = modularity(graph, &community_map);

    // Compute per-community cohesion (edge density within community)
    let cohesion: HashMap<u32, f64> = communities
        .iter()
        .map(|(&cid, members)| {
            let score = community_cohesion(graph, members);
            (cid, score)
        })
        .collect();

    // God nodes: top 10 by degree (excluding trivial hubs)
    let god_nodes_data = find_god_nodes(graph, 10);

    // Write community articles
    for (&cid, members) in &communities {
        let label = community_labels
            .get(&cid)
            .map(|s| s.as_str())
            .unwrap_or("Unknown");
        let article = community_article(
            graph,
            cid,
            members,
            label,
            &community_labels,
            cohesion.get(&cid).copied(),
            &node_community,
            &degrees,
        );
        let filename = safe_filename(label);
        std::fs::write(output.join(format!("{filename}.md")), article)?;
    }

    // Write god node articles
    for gn in &god_nodes_data {
        let article = god_node_article(graph, &gn.id, &community_labels, &node_community);
        let filename = safe_filename(&gn.label);
        std::fs::write(output.join(format!("{filename}.md")), article)?;
    }

    // Write index.md
    let index = index_md(
        &communities,
        &community_labels,
        &god_nodes_data,
        graph.node_count(),
        graph.edge_count(),
        global_modularity,
    );
    std::fs::write(output.join("index.md"), index)?;

    Ok(())
}

/// Build a short label for a community from its top-degree members.
fn build_community_label(
    graph: &KnowledgeGraph,
    members: &[&str],
    degrees: &HashMap<&str, usize>,
    cid: u32,
) -> String {
    let mut sorted: Vec<&&str> = members.iter().collect();
    sorted.sort_by(|a, b| {
        let da = degrees.get(**a).unwrap_or(&0);
        let db = degrees.get(**b).unwrap_or(&0);
        db.cmp(da)
    });
    let top: Vec<&str> = sorted
        .iter()
        .take(3)
        .filter_map(|&&id| graph.get_node(id).map(|n| n.label.as_str()))
        .collect();
    if top.is_empty() {
        format!("Community {cid}")
    } else {
        top.join(", ")
    }
}

/// Compute edge density (cohesion) within a community: internal_edges / possible_edges.
fn community_cohesion(graph: &KnowledgeGraph, members: &[&str]) -> f64 {
    if members.len() < 2 {
        return 1.0;
    }
    let member_set: std::collections::HashSet<&str> =
        members.iter().copied().collect();
    let mut internal_edges = 0usize;
    for (src, tgt, _) in graph.edges() {
        if member_set.contains(src) && member_set.contains(tgt) {
            internal_edges += 1;
        }
    }
    let n = members.len() as f64;
    let possible = n * (n - 1.0) / 2.0;
    if possible > 0.0 {
        (internal_edges as f64 / possible).min(1.0)
    } else {
        0.0
    }
}

/// Generate a community article with Key Concepts, Relationships, Source Files, Audit Trail.
#[allow(clippy::too_many_arguments)]
fn community_article(
    graph: &KnowledgeGraph,
    cid: u32,
    members: &[&str],
    label: &str,
    community_labels: &HashMap<u32, String>,
    cohesion: Option<f64>,
    node_community: &HashMap<&str, u32>,
    degrees: &HashMap<&str, usize>,
) -> String {
    // Sort members by degree descending, take top 25
    let mut top_nodes: Vec<&&str> = members.iter().collect();
    top_nodes.sort_by(|a, b| {
        let da = degrees.get(**a).unwrap_or(&0);
        let db = degrees.get(**b).unwrap_or(&0);
        db.cmp(da)
    });
    let top_nodes: Vec<&&str> = top_nodes.into_iter().take(25).collect();

    // Cross-community links
    let cross = cross_community_links(graph, members, cid, community_labels, node_community);

    // Edge confidence breakdown
    let (extracted, inferred, ambiguous) =
        edge_confidence_breakdown(graph, members);
    let total_edges = extracted + inferred + ambiguous;
    let total_f = if total_edges > 0 { total_edges as f64 } else { 1.0 };

    // Source files
    let mut sources: Vec<String> = members
        .iter()
        .filter_map(|id| {
            graph
                .get_node(id)?
                .source_file
                .as_ref()
                .map(|s| s.clone())
        })
        .collect::<std::collections::HashSet<_>>()
        .into_iter()
        .collect();
    sources.sort();

    let mut lines: Vec<String> = Vec::new();
    lines.push(format!("# {label}"));
    lines.push(String::new());

    // Metadata line
    let mut meta_parts = vec![format!("{} nodes", members.len())];
    if let Some(c) = cohesion {
        meta_parts.push(format!("cohesion {c:.2}"));
    }
    lines.push(format!("> {}", meta_parts.join(" · ")));
    lines.push(String::new());

    // Key Concepts
    lines.push("## Key Concepts".to_string());
    lines.push(String::new());
    for &&id in &top_nodes {
        if let Some(node) = graph.get_node(id) {
            let degree = degrees.get(id).unwrap_or(&0);
            let src_str = node
                .source_file
                .as_ref()
                .map(|s| format!(" — `{s}`"))
                .unwrap_or_default();
            lines.push(format!(
                "- **{}** ({degree} connections){src_str}",
                node.label
            ));
        }
    }
    let remaining = members.len().saturating_sub(top_nodes.len());
    if remaining > 0 {
        lines.push(format!(
            "- *... and {remaining} more nodes in this community*"
        ));
    }
    lines.push(String::new());

    // Relationships (cross-community)
    lines.push("## Relationships".to_string());
    lines.push(String::new());
    if cross.is_empty() {
        lines.push("- No strong cross-community connections detected".to_string());
    } else {
        for (other_label, count) in cross.iter().take(12) {
            lines.push(format!(
                "- [[{other_label}]] ({count} shared connections)"
            ));
        }
    }
    lines.push(String::new());

    // Source Files
    if !sources.is_empty() {
        lines.push("## Source Files".to_string());
        lines.push(String::new());
        for src in sources.iter().take(20) {
            lines.push(format!("- `{src}`"));
        }
        lines.push(String::new());
    }

    // Audit Trail
    lines.push("## Audit Trail".to_string());
    lines.push(String::new());
    let pct = |n: usize| -> usize { ((n as f64 / total_f) * 100.0).round() as usize };
    lines.push(format!(
        "- EXTRACTED: {extracted} ({}%)",
        pct(extracted)
    ));
    lines.push(format!(
        "- INFERRED: {inferred} ({}%)",
        pct(inferred)
    ));
    lines.push(format!(
        "- AMBIGUOUS: {ambiguous} ({}%)",
        pct(ambiguous)
    ));
    lines.push(String::new());

    // Footer
    lines.push("---".to_string());
    lines.push(String::new());
    lines.push(
        "*Part of the graphify knowledge wiki. See [[index]] to navigate.*".to_string(),
    );

    lines.join("\n")
}

/// Compute cross-community connection counts: (community_label, edge_count) sorted desc.
fn cross_community_links(
    graph: &KnowledgeGraph,
    members: &[&str],
    own_cid: u32,
    community_labels: &HashMap<u32, String>,
    node_community: &HashMap<&str, u32>,
) -> Vec<(String, usize)> {
    let mut counts: HashMap<String, usize> = HashMap::new();

    for &id in members {
        for neighbor in graph.neighbors_undirected(id) {
            let neighbor_id = neighbor.id.as_str();
            if let Some(&ncid) = node_community.get(neighbor_id) {
                if ncid != own_cid {
                    let label = community_labels
                        .get(&ncid)
                        .cloned()
                        .unwrap_or_else(|| format!("Community {ncid}"));
                    *counts.entry(label).or_default() += 1;
                }
            }
        }
    }

    let mut result: Vec<(String, usize)> = counts.into_iter().collect();
    result.sort_by(|a, b| b.1.cmp(&a.1));
    result
}

/// Count edges by confidence level touching any member node.
fn edge_confidence_breakdown(
    graph: &KnowledgeGraph,
    members: &[&str],
) -> (usize, usize, usize) {
    let member_set: std::collections::HashSet<&str> =
        members.iter().copied().collect();
    let mut extracted = 0usize;
    let mut inferred = 0usize;
    let mut ambiguous = 0usize;

    for (src, tgt, edge) in graph.edges() {
        if member_set.contains(src) || member_set.contains(tgt) {
            match edge.confidence {
                Confidence::Extracted => extracted += 1,
                Confidence::Inferred => inferred += 1,
                Confidence::Ambiguous => ambiguous += 1,
            }
        }
    }

    (extracted, inferred, ambiguous)
}

/// Generate a god node article with connections grouped by relation type.
fn god_node_article(
    graph: &KnowledgeGraph,
    id: &str,
    community_labels: &HashMap<u32, String>,
    node_community: &HashMap<&str, u32>,
) -> String {
    let node = match graph.get_node(id) {
        Some(n) => n,
        None => return String::new(),
    };
    let degree = graph.neighbors_undirected(id).len();
    let src = node
        .source_file
        .as_deref()
        .unwrap_or("");
    let community_name = node_community
        .get(id)
        .and_then(|c| community_labels.get(c))
        .cloned();

    let mut lines: Vec<String> = Vec::new();
    lines.push(format!("# {}", node.label));
    lines.push(String::new());
    lines.push(format!(
        "> God node · {degree} connections · `{src}`"
    ));
    lines.push(String::new());

    if let Some(ref comm) = community_name {
        lines.push(format!("**Community:** [[{comm}]]"));
        lines.push(String::new());
    }

    // Group neighbors by edge kind (relation type)
    let mut by_relation: HashMap<String, Vec<String>> = HashMap::new();
    let neighbors = graph.neighbors_with_edges(id);
    // Sort by degree descending
    let mut sorted_neighbors = neighbors;
    sorted_neighbors.sort_by(|a, b| {
        let da = graph.neighbors_undirected(&a.0.id).len();
        let db = graph.neighbors_undirected(&b.0.id).len();
        db.cmp(&da)
    });

    for (neighbor, edge, _direction) in &sorted_neighbors {
        let rel = format!("{:?}", edge.kind);
        let conf = format!("{:?}", edge.confidence).to_uppercase();
        by_relation
            .entry(rel)
            .or_default()
            .push(format!("[[{}]] `{conf}`", neighbor.label));
    }

    lines.push("## Connections by Relation".to_string());
    lines.push(String::new());
    let mut sorted_relations: Vec<(String, Vec<String>)> =
        by_relation.into_iter().collect();
    sorted_relations.sort_by(|a, b| a.0.cmp(&b.0));
    for (rel, targets) in &sorted_relations {
        lines.push(format!("### {rel}"));
        for t in targets.iter().take(20) {
            lines.push(format!("- {t}"));
        }
        lines.push(String::new());
    }

    // Footer
    lines.push("---".to_string());
    lines.push(String::new());
    lines.push(
        "*Part of the graphify knowledge wiki. See [[index]] to navigate.*".to_string(),
    );

    lines.join("\n")
}

/// Generate the wiki index page.
fn index_md(
    communities: &HashMap<u32, Vec<&str>>,
    community_labels: &HashMap<u32, String>,
    god_nodes_data: &[crate::report::god_nodes::GodNode],
    total_nodes: usize,
    total_edges: usize,
    modularity_score: f64,
) -> String {
    let mut lines: Vec<String> = vec![
        "# Knowledge Graph Index".to_string(),
        String::new(),
        "> Auto-generated by graphify. Start here — read community articles for context, then drill into god nodes for detail.".to_string(),
        String::new(),
        format!(
            "**{total_nodes} nodes · {total_edges} edges · {} communities · modularity {modularity_score:.2}**",
            communities.len()
        ),
        String::new(),
        "---".to_string(),
        String::new(),
        "## Communities".to_string(),
        "(sorted by size, largest first)".to_string(),
        String::new(),
    ];

    // Sort communities by size descending
    let mut sorted: Vec<(&u32, &Vec<&str>)> = communities.iter().collect();
    sorted.sort_by(|a, b| b.1.len().cmp(&a.1.len()));

    for (cid, members) in &sorted {
        let label = community_labels
            .get(cid)
            .map(|s| s.as_str())
            .unwrap_or("Unknown");
        lines.push(format!(
            "- [[{label}]] — {} nodes",
            members.len()
        ));
    }
    lines.push(String::new());

    if !god_nodes_data.is_empty() {
        lines.push("## God Nodes".to_string());
        lines.push(
            "(most connected concepts — the load-bearing abstractions)".to_string(),
        );
        lines.push(String::new());
        for gn in god_nodes_data {
            lines.push(format!(
                "- [[{}]] — {} connections",
                gn.label, gn.degree
            ));
        }
        lines.push(String::new());
    }

    lines.push("---".to_string());
    lines.push(String::new());
    lines.push(
        "*Generated by [graphify-rs](https://github.com/nhtera/graphify-rs)*"
            .to_string(),
    );

    lines.join("\n")
}

/// Make a string safe for use as a filename.
fn safe_filename(name: &str) -> String {
    name.replace('/', "-")
        .replace(' ', "_")
        .replace(':', "-")
        .replace(['\\', '*', '?', '"', '<', '>', '|'], "_")
}
