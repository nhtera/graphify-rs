//! Lint auto-fix — repair dangling edges and assign isolated nodes.

use crate::graph::KnowledgeGraph;

/// Apply auto-fixes and save the graph. Returns count of fixed issues.
pub fn apply_fixes(
    graph: &mut KnowledgeGraph,
    dangling_count: usize,
    isolated: &[String],
    graph_json: &std::path::Path,
) -> anyhow::Result<usize> {
    let mut fixed = 0;

    // Dangling edges were already dropped by load_from_json.
    // Re-saving the graph removes them from the file.
    if dangling_count > 0 {
        fixed += dangling_count;
    }

    // Assign isolated nodes to first available community.
    // They have degree 0 so no "nearest neighbor" exists — best-effort.
    if !isolated.is_empty()
        && let Some(comm) = find_any_community(graph)
    {
        for node_id in isolated {
            graph.set_community(node_id, comm);
            fixed += 1;
        }
    }

    graph.save_to_json(graph_json)?;
    Ok(fixed)
}

/// Find any community ID in the graph (for assigning orphan nodes).
fn find_any_community(graph: &KnowledgeGraph) -> Option<u32> {
    graph.inner().node_weights().find_map(|n| n.community)
}
