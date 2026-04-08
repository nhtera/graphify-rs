//! Generate `index.md` — wiki entry point with stats, community table, god nodes.

use crate::graph::KnowledgeGraph;
use std::collections::HashMap;
use std::io::Write;
use std::path::Path;

/// Summary stats for the index page (local to this module).
struct WikiStats {
    node_count: usize,
    edge_count: usize,
    community_count: usize,
    god_node_count: usize,
}

/// Write `index.md` to the target directory.
pub fn write_index(
    dir: &Path,
    graph: &KnowledgeGraph,
    communities: &HashMap<u32, Vec<String>>,
    god_node_ids: &[String],
) -> anyhow::Result<()> {
    let path = dir.join("index.md");
    let mut f = std::io::BufWriter::new(std::fs::File::create(path)?);

    let stats = WikiStats {
        node_count: graph.node_count(),
        edge_count: graph.edge_count(),
        community_count: communities.len(),
        god_node_count: god_node_ids.len(),
    };

    // Header
    writeln!(f, "# Knowledge Graph Wiki")?;
    writeln!(f)?;

    // Summary stats
    writeln!(f, "## Summary")?;
    writeln!(f)?;
    writeln!(f, "| Metric | Value |")?;
    writeln!(f, "|--------|-------|")?;
    writeln!(f, "| Nodes | {} |", stats.node_count)?;
    writeln!(f, "| Edges | {} |", stats.edge_count)?;
    writeln!(f, "| Communities | {} |", stats.community_count)?;
    writeln!(f, "| God Nodes | {} |", stats.god_node_count)?;
    writeln!(f)?;

    // Community table
    if !communities.is_empty() {
        writeln!(f, "## Communities")?;
        writeln!(f)?;
        let mut sorted_comms: Vec<u32> = communities.keys().copied().collect();
        sorted_comms.sort();
        for comm_id in &sorted_comms {
            let count = communities[comm_id].len();
            writeln!(f, "- [[Community_{comm_id}]] — {count} nodes")?;
        }
        writeln!(f)?;
    }

    // God nodes
    if !god_node_ids.is_empty() {
        writeln!(f, "## God Nodes")?;
        writeln!(f)?;
        for id in god_node_ids {
            let label = graph
                .get_node(id)
                .map(|n| n.label.as_str())
                .unwrap_or(id);
            let safe = super::spec::sanitize_filename(label);
            writeln!(f, "- [[{safe}]]")?;
        }
        writeln!(f)?;
    }

    f.flush()?;
    Ok(())
}
