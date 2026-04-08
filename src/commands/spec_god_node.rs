//! Generate `NodeLabel.md` articles for god nodes — community membership,
//! connections grouped by relation type (max 20 per relation).

use crate::graph::KnowledgeGraph;
use std::collections::HashMap;
use std::io::Write;
use std::path::Path;

/// Max neighbors listed per relation type.
const MAX_PER_RELATION: usize = 20;

/// Write a god node article to `dir/<label>.md`.
pub fn write_god_node_article(
    dir: &Path,
    node_id: &str,
    graph: &KnowledgeGraph,
) -> anyhow::Result<()> {
    let node = graph
        .get_node(node_id)
        .ok_or_else(|| anyhow::anyhow!("Node not found: {node_id}"))?;

    let safe = super::spec::sanitize_filename(&node.label);
    let path = dir.join(format!("{safe}.md"));
    let mut f = std::io::BufWriter::new(std::fs::File::create(path)?);

    writeln!(f, "# {}", node.label)?;
    writeln!(f)?;

    // Metadata
    writeln!(f, "- **Kind:** {:?}", node.kind)?;
    if let Some(c) = node.community {
        writeln!(f, "- **Community:** [[Community_{c}]]")?;
    }
    if let Some(ref sf) = node.source_file {
        writeln!(f, "- **Source:** `{sf}`")?;
    }
    writeln!(f)?;

    // Connections grouped by relation type.
    // Collect outgoing and incoming edges separately.
    let mut outgoing: HashMap<String, Vec<String>> = HashMap::new();
    let mut incoming: HashMap<String, Vec<String>> = HashMap::new();

    for (src, tgt, edge) in graph.edges() {
        let kind_str = format!("{:?}", edge.kind);
        if src == node_id {
            let tgt_label = graph
                .get_node(tgt)
                .map(|n| n.label.clone())
                .unwrap_or_else(|| tgt.to_string());
            outgoing.entry(kind_str).or_default().push(tgt_label);
        } else if tgt == node_id {
            let src_label = graph
                .get_node(src)
                .map(|n| n.label.clone())
                .unwrap_or_else(|| src.to_string());
            incoming.entry(kind_str).or_default().push(src_label);
        }
    }

    // Write outgoing connections.
    if !outgoing.is_empty() {
        writeln!(f, "## Outgoing Connections")?;
        writeln!(f)?;
        let mut kinds: Vec<String> = outgoing.keys().cloned().collect();
        kinds.sort();
        for kind in &kinds {
            let targets = &outgoing[kind];
            writeln!(f, "### {kind}")?;
            writeln!(f)?;
            for (i, label) in targets.iter().enumerate() {
                if i >= MAX_PER_RELATION {
                    writeln!(f, "- _... and {} more_", targets.len() - MAX_PER_RELATION)?;
                    break;
                }
                let safe = super::spec::sanitize_filename(label);
                writeln!(f, "- [[{safe}]]")?;
            }
            writeln!(f)?;
        }
    }

    // Write incoming connections.
    if !incoming.is_empty() {
        writeln!(f, "## Incoming Connections")?;
        writeln!(f)?;
        let mut kinds: Vec<String> = incoming.keys().cloned().collect();
        kinds.sort();
        for kind in &kinds {
            let sources = &incoming[kind];
            writeln!(f, "### {kind}")?;
            writeln!(f)?;
            for (i, label) in sources.iter().enumerate() {
                if i >= MAX_PER_RELATION {
                    writeln!(f, "- _... and {} more_", sources.len() - MAX_PER_RELATION)?;
                    break;
                }
                let safe = super::spec::sanitize_filename(label);
                writeln!(f, "- [[{safe}]]")?;
            }
            writeln!(f)?;
        }
    }

    f.flush()?;
    Ok(())
}
