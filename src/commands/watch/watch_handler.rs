//! Watch change handler — update graph, re-cluster, save on file changes.
//! Code changes trigger full rebuild; non-code changes write a `needs_update` flag.

use crate::cluster;
use crate::commands::build_discovery::classify_file;
use crate::graph::{KnowledgeGraph, Node};
use crate::parser::ParserRegistry;
use super::watch_events::{ChangeKind, is_code_file, is_non_code_file};
use std::path::Path;
use std::time::Instant;

use crate::commands::watch::watch_println;

/// Name of the flag file written when non-code changes are detected.
const NEEDS_UPDATE_FLAG: &str = "needs_update";

/// Handle detected file changes: code changes trigger full rebuild,
/// non-code-only changes write `needs_update` flag + notification.
pub(super) fn handle_changes(
    changes: &[(std::path::PathBuf, ChangeKind)],
    graph: &mut KnowledgeGraph,
    registry: &mut ParserRegistry,
    root: &Path,
    graph_json: &Path,
) {
    let start = Instant::now();
    let mut has_code = false;
    let mut has_non_code = false;

    // Classify changes.
    for (path, _) in changes {
        if is_code_file(path) {
            has_code = true;
        } else if is_non_code_file(path) {
            has_non_code = true;
        }
    }

    // Process all changes (upsert/delete nodes).
    for (path, kind) in changes {
        let file_id = file_id_from_path(path, root);

        let action = match kind {
            ChangeKind::Upsert => {
                if graph.get_node(&file_id).is_some() {
                    "modified"
                } else {
                    "new file"
                }
            }
            ChangeKind::Deleted => "deleted",
        };
        watch_println(&format!("Detected: {action} {}", path.display()));

        match kind {
            ChangeKind::Upsert => {
                let node_kind = match classify_file(path) {
                    Some(k) => k,
                    None => continue,
                };
                let relative = path.strip_prefix(root).unwrap_or(path);

                let node = Node {
                    id: file_id.clone(),
                    label: relative.to_string_lossy().to_string(),
                    kind: node_kind,
                    source_file: Some(relative.to_string_lossy().to_string()),
                    source_location: None,
                    community: None,
                    metadata: std::collections::HashMap::new(),
                };
                graph.upsert_node(node);

                // AST parse if code file.
                let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
                if registry.supports(ext) {
                    if let Ok(content) = std::fs::read(path)
                        && let Some(result) = registry.parse(ext, &content, &file_id)
                    {
                        for n in result.nodes {
                            graph.add_node(n);
                        }
                        for (from, to, edge) in result.edges {
                            graph.add_edge(&from, &to, edge);
                        }
                    }
                }
            }
            ChangeKind::Deleted => {
                graph.remove_node(&file_id);
            }
        }
    }

    if has_code {
        // Code changes: full rebuild (re-cluster + save).
        let (communities, _modularity) = cluster::cluster_graph(graph);
        if let Err(e) = graph.save_to_json(graph_json) {
            tracing::error!("Failed to save graph: {e}");
            return;
        }

        let elapsed = start.elapsed();
        watch_println(&format!(
            "Rebuilt graph: {} nodes, {} edges, {} communities ({:.0}ms)",
            graph.node_count(),
            graph.edge_count(),
            communities,
            elapsed.as_secs_f64() * 1000.0
        ));
    }

    if has_non_code && !has_code {
        // Non-code-only changes: write needs_update flag, skip rebuild.
        let flag_path = graph_json.parent().unwrap_or(Path::new(".")).join(NEEDS_UPDATE_FLAG);
        if let Err(e) = std::fs::write(&flag_path, "1") {
            tracing::error!("Failed to write needs_update flag: {e}");
        }
        watch_println("Non-code change detected. Run `build --update` for full re-extraction.");
    } else if has_non_code && has_code {
        // Mixed batch: rebuilt for code, but flag non-code too.
        let flag_path = graph_json.parent().unwrap_or(Path::new(".")).join(NEEDS_UPDATE_FLAG);
        let _ = std::fs::write(&flag_path, "1");
        watch_println("Non-code change detected. Run `build --update` for full re-extraction.");
    }
}

/// Generate a file ID from path, matching build.rs convention.
fn file_id_from_path(path: &Path, root: &Path) -> String {
    let rel = path.strip_prefix(root).unwrap_or(path);
    rel.to_string_lossy()
        .replace(['/', '\\', '.'], "_")
        .to_lowercase()
}
