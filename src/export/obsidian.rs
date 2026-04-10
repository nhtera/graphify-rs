//! Obsidian vault export — directory of `.md` files with `[[wiki-links]]`,
//! YAML frontmatter, Dataview queries, community color groups, bridge nodes,
//! and inter-community edge tracking.

use crate::export::html_data::COMMUNITY_PALETTE;
use crate::graph::{Confidence, KnowledgeGraph};
use std::collections::HashMap;
use std::io::Write;
use std::path::Path;

/// Export graph as an Obsidian vault directory.
/// Creates: index.md, _COMMUNITY_*.md files, node .md files (god nodes),
/// `.obsidian/graph.json` with community color groups.
pub fn export(graph: &KnowledgeGraph, output: &Path) -> anyhow::Result<()> {
    std::fs::create_dir_all(output)?;

    let mut ids: Vec<&str> = graph.node_ids();
    ids.sort();

    // Group nodes by community
    let mut communities: HashMap<u32, Vec<&str>> = HashMap::new();
    let mut unclustered: Vec<&str> = Vec::new();
    for &id in &ids {
        let node = graph.get_node(id).unwrap();
        match node.community {
            Some(c) => communities.entry(c).or_default().push(id),
            None => unclustered.push(id),
        }
    }

    // Build node→community map
    let node_community: HashMap<&str, u32> = ids
        .iter()
        .filter_map(|&id| {
            graph.get_node(id)?.community.map(|c| (id, c))
        })
        .collect();

    // Compute degree for god-node detection (top 10 by undirected degree)
    let degrees: HashMap<&str, usize> = ids
        .iter()
        .map(|&id| (id, graph.neighbors_undirected(id).len()))
        .collect();

    let mut god_nodes: Vec<&str> = ids.clone();
    god_nodes.sort_by(|a, b| degrees[b].cmp(&degrees[a]));
    god_nodes.truncate(10);
    god_nodes.retain(|id| degrees[id] > 0);

    // Build community labels from top nodes
    let community_labels: HashMap<u32, String> = communities
        .iter()
        .map(|(&cid, members)| {
            let label = build_community_label(graph, members, &degrees);
            (cid, label)
        })
        .collect();

    // Precompute inter-community edge counts
    let inter_community_edges = compute_inter_community_edges(graph, &node_community);

    // Write index.md
    write_index(output, &communities, &god_nodes, &community_labels)?;

    // Write community files with all enhancements
    let mut sorted_comms: Vec<u32> = communities.keys().copied().collect();
    sorted_comms.sort();
    for comm_id in &sorted_comms {
        let members = &communities[comm_id];
        let label = community_labels
            .get(comm_id)
            .map(|s| s.as_str())
            .unwrap_or("Unknown");
        let cross = inter_community_edges.get(comm_id);
        let bridges = compute_bridge_nodes(members, graph, &node_community, &degrees);
        write_community_file(
            output,
            *comm_id,
            label,
            members,
            graph,
            cross,
            &bridges,
            &community_labels,
        )?;
    }

    // Write god-node files with YAML frontmatter
    for &id in &god_nodes {
        write_god_node_file(output, id, graph, &node_community, &community_labels)?;
    }

    // Write .obsidian/graph.json with community color groups
    write_obsidian_graph_json(output, &community_labels)?;

    Ok(())
}

/// Build a short label for a community from its top-degree members.
fn build_community_label(
    graph: &KnowledgeGraph,
    members: &[&str],
    degrees: &HashMap<&str, usize>,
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
        "Unknown".to_string()
    } else {
        top.join(", ")
    }
}

/// Compute inter-community edge counts: comm_id → { other_comm_id → count }.
fn compute_inter_community_edges<'a>(
    graph: &'a KnowledgeGraph,
    node_community: &HashMap<&'a str, u32>,
) -> HashMap<u32, HashMap<u32, usize>> {
    let mut result: HashMap<u32, HashMap<u32, usize>> = HashMap::new();
    for (src, tgt, _edge) in graph.edges() {
        let cu = node_community.get(src).copied();
        let cv = node_community.get(tgt).copied();
        if let (Some(cu), Some(cv)) = (cu, cv)
            && cu != cv
        {
            *result.entry(cu).or_default().entry(cv).or_default() += 1;
            *result.entry(cv).or_default().entry(cu).or_default() += 1;
        }
    }
    result
}

/// Compute bridge nodes: members that connect to other communities.
/// Returns vec of (node_id, degree, community_reach) sorted by reach desc, degree desc.
fn compute_bridge_nodes<'a>(
    members: &[&'a str],
    graph: &'a KnowledgeGraph,
    node_community: &HashMap<&str, u32>,
    degrees: &HashMap<&str, usize>,
) -> Vec<(&'a str, usize, usize)> {
    let mut bridges: Vec<(&str, usize, usize)> = members
        .iter()
        .filter_map(|&id| {
            let my_comm = node_community.get(id)?;
            let neighbors = graph.neighbors_undirected(id);
            let reach: usize = neighbors
                .iter()
                .filter_map(|n| node_community.get(n.id.as_str()))
                .filter(|c| *c != my_comm)
                .collect::<std::collections::HashSet<_>>()
                .len();
            if reach > 0 {
                Some((id, *degrees.get(id).unwrap_or(&0), reach))
            } else {
                None
            }
        })
        .collect();
    bridges.sort_by(|a, b| b.2.cmp(&a.2).then(b.1.cmp(&a.1)));
    bridges.truncate(5);
    bridges
}

/// Compute dominant confidence for a node across all its edges.
fn dominant_confidence(id: &str, graph: &KnowledgeGraph) -> Confidence {
    let mut counts: HashMap<Confidence, usize> = HashMap::new();
    for (src, tgt, edge) in graph.edges() {
        if src == id || tgt == id {
            *counts.entry(edge.confidence.clone()).or_default() += 1;
        }
    }
    counts
        .into_iter()
        .max_by_key(|(_, count)| *count)
        .map(|(conf, _)| conf)
        .unwrap_or(Confidence::Extracted)
}

/// Sanitize a community label for use as an Obsidian tag (no spaces, no specials).
fn sanitize_tag(s: &str) -> String {
    s.replace(' ', "_")
        .replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|', '#', '^', '[', ']'], "")
}

/// Write the vault index file.
fn write_index(
    dir: &Path,
    communities: &HashMap<u32, Vec<&str>>,
    god_nodes: &[&str],
    community_labels: &HashMap<u32, String>,
) -> anyhow::Result<()> {
    let path = dir.join("index.md");
    let mut f = std::io::BufWriter::new(std::fs::File::create(path)?);

    writeln!(f, "---")?;
    writeln!(f, "title: Knowledge Graph Index")?;
    writeln!(f, "---")?;
    writeln!(f)?;
    writeln!(f, "# Knowledge Graph")?;
    writeln!(f)?;

    // Communities section
    writeln!(f, "## Communities")?;
    writeln!(f)?;
    let mut sorted_comms: Vec<u32> = communities.keys().copied().collect();
    sorted_comms.sort();
    for comm_id in &sorted_comms {
        let count = communities[comm_id].len();
        let label = community_labels
            .get(comm_id)
            .map(|s| s.as_str())
            .unwrap_or("Unknown");
        let safe_label = sanitize_filename(label);
        writeln!(
            f,
            "- [[_COMMUNITY_{safe_label}]] ({count} nodes)"
        )?;
    }
    writeln!(f)?;

    // God nodes section
    if !god_nodes.is_empty() {
        writeln!(f, "## Key Nodes")?;
        writeln!(f)?;
        for id in god_nodes {
            let safe = sanitize_filename(id);
            writeln!(f, "- [[{safe}]]")?;
        }
    }

    f.flush()?;
    Ok(())
}

/// Write a community summary file with Dataview queries, inter-community edges,
/// and bridge nodes.
#[allow(clippy::too_many_arguments)]
fn write_community_file(
    dir: &Path,
    comm_id: u32,
    label: &str,
    members: &[&str],
    graph: &KnowledgeGraph,
    cross_edges: Option<&HashMap<u32, usize>>,
    bridges: &[(&str, usize, usize)],
    community_labels: &HashMap<u32, String>,
) -> anyhow::Result<()> {
    let safe_label = sanitize_filename(label);
    let path = dir.join(format!("_COMMUNITY_{safe_label}.md"));
    let mut f = std::io::BufWriter::new(std::fs::File::create(path)?);

    // YAML frontmatter for community file
    let comm_tag = sanitize_tag(label);
    writeln!(f, "---")?;
    writeln!(f, "type: community")?;
    writeln!(f, "community_id: {comm_id}")?;
    writeln!(f, "members: {}", members.len())?;
    writeln!(f, "---")?;
    writeln!(f)?;

    writeln!(f, "# {label}")?;
    writeln!(f)?;
    writeln!(f, "**Members:** {} nodes", members.len())?;
    writeln!(f)?;

    // Members section
    writeln!(f, "## Members")?;
    writeln!(f)?;
    for &id in members {
        let node = graph.get_node(id).unwrap();
        let kind = format!("{:?}", node.kind).to_lowercase();
        let source = node
            .source_file
            .as_deref()
            .map(|s| format!(" - {s}"))
            .unwrap_or_default();
        writeln!(f, "- [[{}]] ({kind}){source}", sanitize_filename(id))?;
    }
    writeln!(f)?;

    // Dataview live query
    writeln!(f, "## Live Query (requires Dataview plugin)")?;
    writeln!(f)?;
    writeln!(f, "```dataview")?;
    writeln!(f, "TABLE source_file, type FROM #community/{comm_tag}")?;
    writeln!(f, "SORT file.name ASC")?;
    writeln!(f, "```")?;
    writeln!(f)?;

    // Inter-community edges section
    if let Some(cross) = cross_edges
        && !cross.is_empty()
    {
        writeln!(f, "## Connections to other communities")?;
        writeln!(f)?;
        let mut sorted_cross: Vec<(u32, usize)> =
            cross.iter().map(|(&k, &v)| (k, v)).collect();
        sorted_cross.sort_by(|a, b| b.1.cmp(&a.1));
        for (other_cid, edge_count) in &sorted_cross {
            let other_label = community_labels
                .get(other_cid)
                .map(|s| s.as_str())
                .unwrap_or("Unknown");
            let other_safe = sanitize_filename(other_label);
            let plural = if *edge_count == 1 { "" } else { "s" };
            writeln!(
                f,
                "- {edge_count} edge{plural} to [[_COMMUNITY_{other_safe}]]"
            )?;
        }
        writeln!(f)?;
    }

    // Bridge nodes section
    if !bridges.is_empty() {
        writeln!(f, "## Top bridge nodes")?;
        writeln!(f)?;
        for &(id, degree, reach) in bridges {
            let node_safe = sanitize_filename(id);
            let plural = if reach == 1 {
                "community"
            } else {
                "communities"
            };
            writeln!(
                f,
                "- [[{node_safe}]] - degree {degree}, connects to {reach} {plural}"
            )?;
        }
    }

    f.flush()?;
    Ok(())
}

/// Write a god-node detail file with YAML frontmatter and tags.
fn write_god_node_file(
    dir: &Path,
    id: &str,
    graph: &KnowledgeGraph,
    node_community: &HashMap<&str, u32>,
    community_labels: &HashMap<u32, String>,
) -> anyhow::Result<()> {
    let safe = sanitize_filename(id);
    let path = dir.join(format!("{safe}.md"));
    let mut f = std::io::BufWriter::new(std::fs::File::create(path)?);

    let node = graph.get_node(id).unwrap();
    let kind_str = format!("{:?}", node.kind).to_lowercase();
    let dom_conf = dominant_confidence(id, graph);
    let conf_str = format!("{:?}", dom_conf).to_uppercase();

    // Build tags
    let kind_tag = format!("graphify/{kind_str}");
    let conf_tag = format!("graphify/{conf_str}");
    let comm_tag = node_community
        .get(id)
        .and_then(|c| community_labels.get(c))
        .map(|label| format!("community/{}", sanitize_tag(label)))
        .unwrap_or_else(|| "community/unclustered".to_string());

    let community_name = node_community
        .get(id)
        .and_then(|c| community_labels.get(c))
        .map(|s| s.as_str())
        .unwrap_or("Unclustered");

    // YAML frontmatter
    writeln!(f, "---")?;
    writeln!(
        f,
        "source_file: \"{}\"",
        node.source_file.as_deref().unwrap_or("")
    )?;
    writeln!(f, "type: \"{kind_str}\"")?;
    writeln!(f, "community: \"{community_name}\"")?;
    if let Some(ref loc) = node.source_location {
        writeln!(f, "location: \"{loc}\"")?;
    }
    writeln!(f, "tags:")?;
    writeln!(f, "  - {kind_tag}")?;
    writeln!(f, "  - {conf_tag}")?;
    writeln!(f, "  - {comm_tag}")?;
    writeln!(f, "---")?;
    writeln!(f)?;

    writeln!(f, "# {}", node.label)?;
    writeln!(f)?;
    writeln!(f, "- **Kind:** {:?}", node.kind)?;
    if let Some(c) = node.community {
        let label = community_labels
            .get(&c)
            .map(|s| s.as_str())
            .unwrap_or("Unknown");
        let safe_label = sanitize_filename(label);
        writeln!(f, "- **Community:** [[_COMMUNITY_{safe_label}]]")?;
    }
    if let Some(ref sf) = node.source_file {
        writeln!(f, "- **Source:** `{sf}`")?;
    }
    writeln!(f)?;

    // Connections
    let neighbors = graph.neighbors_undirected(id);
    if !neighbors.is_empty() {
        writeln!(f, "## Connections")?;
        writeln!(f)?;
        for neighbor in &neighbors {
            writeln!(f, "- [[{}]]", sanitize_filename(&neighbor.id))?;
        }
        writeln!(f)?;
    }

    // Inline tags at bottom
    writeln!(f, "#{kind_tag} #{conf_tag} #{comm_tag}")?;

    f.flush()?;
    Ok(())
}

/// Write `.obsidian/graph.json` with community color groups for Obsidian's graph view.
fn write_obsidian_graph_json(
    vault_dir: &Path,
    community_labels: &HashMap<u32, String>,
) -> anyhow::Result<()> {
    let obsidian_dir = vault_dir.join(".obsidian");
    std::fs::create_dir_all(&obsidian_dir)?;

    let color_groups: Vec<serde_json::Value> = {
        let mut sorted: Vec<(&u32, &String)> = community_labels.iter().collect();
        sorted.sort_by_key(|(cid, _)| **cid);
        sorted
            .iter()
            .map(|(cid, label)| {
                let tag = sanitize_tag(label);
                let hex = COMMUNITY_PALETTE[**cid as usize % COMMUNITY_PALETTE.len()];
                let rgb = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0);
                serde_json::json!({
                    "query": format!("tag:#community/{tag}"),
                    "color": { "a": 1, "rgb": rgb }
                })
            })
            .collect()
    };

    let config = serde_json::json!({ "colorGroups": color_groups });
    let json_str = serde_json::to_string_pretty(&config)?;
    std::fs::write(obsidian_dir.join("graph.json"), json_str)?;

    Ok(())
}

/// Make a string safe for use as a filename (replace problematic chars).
fn sanitize_filename(s: &str) -> String {
    s.replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "_")
}
