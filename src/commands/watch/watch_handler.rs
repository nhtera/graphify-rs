//! Watch change handler — update graph, re-cluster, save on file changes.

use crate::cluster;
use crate::commands::build_discovery::classify_file;
use crate::graph::{KnowledgeGraph, Node};
use crate::parser::ParserRegistry;
use super::watch_events::ChangeKind;
use std::path::Path;
use std::time::Instant;

use crate::commands::watch::watch_println;

/// Tree-sitter supported code extensions for fast AST-only rebuild.
fn is_code_ext(ext: &str) -> bool {
    matches!(
        ext,
        "rs" | "py" | "ts" | "tsx" | "js" | "jsx" | "go" | "java" | "c" | "h" | "cpp"
    )
}

/// Handle detected file changes: update graph, re-cluster, save.
pub(super) fn handle_changes(
    changes: &[(std::path::PathBuf, ChangeKind)],
    graph: &mut KnowledgeGraph,
    registry: &mut ParserRegistry,
    root: &Path,
    graph_json: &Path,
) {
    let start = Instant::now();
    let mut has_non_code = false;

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

                // Upsert file node (update existing if already in graph).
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
                } else if !is_code_ext(ext) {
                    has_non_code = true;
                }
            }
            ChangeKind::Deleted => {
                graph.remove_node(&file_id);
            }
        }
    }

    // Re-cluster and save.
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

    if has_non_code {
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
