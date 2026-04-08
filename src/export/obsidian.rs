//! Obsidian vault export — directory of `.md` files with `[[wiki-links]]`.

use crate::graph::KnowledgeGraph;
use std::collections::HashMap;
use std::io::Write;
use std::path::Path;

/// Export graph as an Obsidian vault directory.
/// Creates: index.md, Community_N.md files, and god-node .md files.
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

    // Compute degree for god-node detection (top 10 by undirected degree)
    let degrees: HashMap<&str, usize> = ids
        .iter()
        .map(|&id| (id, graph.neighbors_undirected(id).len()))
        .collect();

    let mut god_nodes: Vec<&str> = ids.clone();
    god_nodes.sort_by(|a, b| degrees[b].cmp(&degrees[a]));
    god_nodes.truncate(10);
    // Only include nodes with at least 1 connection
    god_nodes.retain(|id| degrees[id] > 0);

    // Write index.md
    write_index(output, &communities, &god_nodes)?;

    // Write community files
    let mut sorted_comms: Vec<u32> = communities.keys().copied().collect();
    sorted_comms.sort();
    for comm_id in &sorted_comms {
        let members = &communities[comm_id];
        write_community_file(output, *comm_id, members, graph)?;
    }

    // Write god-node files
    for &id in &god_nodes {
        write_god_node_file(output, id, graph)?;
    }

    Ok(())
}

/// Write the vault index file.
fn write_index(
    dir: &Path,
    communities: &HashMap<u32, Vec<&str>>,
    god_nodes: &[&str],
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
        writeln!(
            f,
            "- [[Community_{comm_id}]] ({count} nodes)"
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

/// Write a community summary file.
fn write_community_file(
    dir: &Path,
    comm_id: u32,
    members: &[&str],
    graph: &KnowledgeGraph,
) -> anyhow::Result<()> {
    let path = dir.join(format!("Community_{comm_id}.md"));
    let mut f = std::io::BufWriter::new(std::fs::File::create(path)?);

    writeln!(f, "# Community {comm_id}")?;
    writeln!(f)?;
    writeln!(f, "**Members:** {}", members.len())?;
    writeln!(f)?;

    for &id in members {
        let node = graph.get_node(id).unwrap();
        let kind = format!("{:?}", node.kind).to_lowercase();
        writeln!(f, "- [[{}]] ({kind})", sanitize_filename(id))?;
    }

    f.flush()?;
    Ok(())
}

/// Write a god-node detail file.
fn write_god_node_file(
    dir: &Path,
    id: &str,
    graph: &KnowledgeGraph,
) -> anyhow::Result<()> {
    let safe = sanitize_filename(id);
    let path = dir.join(format!("{safe}.md"));
    let mut f = std::io::BufWriter::new(std::fs::File::create(path)?);

    let node = graph.get_node(id).unwrap();
    writeln!(f, "# {}", node.label)?;
    writeln!(f)?;
    writeln!(f, "- **Kind:** {:?}", node.kind)?;
    if let Some(c) = node.community {
        writeln!(f, "- **Community:** [[Community_{c}]]")?;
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
    }

    f.flush()?;
    Ok(())
}

/// Make a string safe for use as a filename (replace problematic chars).
fn sanitize_filename(s: &str) -> String {
    s.replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "_")
}
