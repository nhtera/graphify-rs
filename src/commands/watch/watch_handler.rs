//! Watch change handler — update graph, re-cluster, save on file changes.
//! Code changes trigger full rebuild; non-code changes attempt LLM re-extraction
//! if an API key is available, otherwise write a `needs_update` flag.

use crate::cluster;
use crate::commands::build_discovery::classify_file;
use crate::commands::build_llm_extraction;
use crate::graph::{KnowledgeGraph, Node};
use crate::llm::{ExtractionMode, LlmClient};
use crate::parser::ParserRegistry;
use crate::parser::call_graph;
use super::watch_events::{ChangeKind, is_code_file, is_non_code_file};
use std::path::Path;
use std::time::Instant;

use crate::commands::watch::watch_println;

/// Name of the flag file written when non-code changes are detected.
const NEEDS_UPDATE_FLAG: &str = "needs_update";

/// Handle detected file changes: code changes trigger full rebuild,
/// non-code changes attempt LLM re-extraction or write `needs_update` flag.
pub(super) async fn handle_changes(
    changes: &[(std::path::PathBuf, ChangeKind)],
    graph: &mut KnowledgeGraph,
    registry: &mut ParserRegistry,
    root: &Path,
    graph_json: &Path,
    llm_client: Option<&dyn LlmClient>,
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

    // Import edges whose targets are not nodes yet; resolved after all
    // changes are applied, exactly as in a full build.
    let mut unresolved_imports = Vec::new();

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
                        let rel = relative.to_string_lossy().replace('\\', "/");
                        call_graph::add_parse_result(
                            graph,
                            result,
                            &file_id,
                            &rel,
                            &mut unresolved_imports,
                        );
                    }
                }
            }
            ChangeKind::Deleted => {
                graph.remove_node(&file_id);
            }
        }
    }

    if !unresolved_imports.is_empty() {
        call_graph::resolve_cross_file_imports(graph, root, &unresolved_imports);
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

    if has_non_code {
        // Always announce non-code changes (observable regardless of LLM availability).
        let non_code_count = changes
            .iter()
            .filter(|(p, _)| is_non_code_file(p))
            .count();
        watch_println(&format!(
            "Non-code change detected ({non_code_count} file(s))."
        ));

        if let Some(client) = llm_client {
            // Auto-extract non-code files via LLM.
            let non_code_paths: Vec<(&Path, String)> = changes
                .iter()
                .filter(|(p, k)| *k == ChangeKind::Upsert && is_non_code_file(p))
                .map(|(p, _)| (p.as_path(), file_id_from_path(p, root)))
                .collect();

            for (path, file_id) in non_code_paths {
                let content = match build_llm_extraction::extract_file_text(path) {
                    Ok(c) if !c.is_empty() => c,
                    Ok(_) => continue,
                    Err(_) => continue,
                };

                match client
                    .extract_text(&content, &file_id, ExtractionMode::Normal)
                    .await
                {
                    Ok(result) => {
                        for n in result.nodes {
                            graph.add_node(n);
                        }
                        for (from, to, edge) in result.edges {
                            graph.add_edge(&from, &to, edge);
                        }
                        for he in result.hyperedges {
                            graph.add_hyperedge(he);
                        }
                        watch_println(&format!("LLM extracted: {}", path.display()));
                    }
                    Err(e) => {
                        tracing::warn!("LLM extraction failed for {}: {e}", path.display());
                    }
                }
            }

            // Save after LLM extraction.
            if let Err(e) = graph.save_to_json(graph_json) {
                tracing::error!("Failed to save graph: {e}");
            }
        } else {
            // No LLM client: write flag file so `build --update` can process later.
            let flag_path = graph_json
                .parent()
                .unwrap_or(Path::new("."))
                .join(NEEDS_UPDATE_FLAG);
            if let Err(e) = std::fs::write(&flag_path, "1") {
                tracing::error!("Failed to write needs_update flag: {e}");
            }
            watch_println("No LLM key configured — run `build --update` to process.");
        }
    }
}

/// Generate a file ID from path, matching build.rs convention.
fn file_id_from_path(path: &Path, root: &Path) -> String {
    crate::graph::file_node_id(&path.strip_prefix(root).unwrap_or(path).to_string_lossy())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::{EdgeKind, NodeKind};

    fn file_node(rel: &str) -> Node {
        Node {
            id: crate::graph::file_node_id(rel),
            label: rel.to_string(),
            kind: NodeKind::Code,
            source_file: Some(rel.to_string()),
            source_location: None,
            community: None,
            metadata: std::collections::HashMap::new(),
        }
    }

    /// A watch re-parse of a TS file must resolve its `jsmod:` imports into
    /// file edges instead of dropping them.
    #[tokio::test]
    async fn watch_resolves_js_imports() {
        let dir = tempfile::TempDir::new().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join("src/a.ts"), "import { b } from './b';\nexport const a = b;\n").unwrap();
        std::fs::write(root.join("src/b.ts"), "export const b = 1;\n").unwrap();

        let mut graph = KnowledgeGraph::new();
        graph.upsert_node(file_node("src/a.ts"));
        graph.upsert_node(file_node("src/b.ts"));
        let mut registry = ParserRegistry::new();
        let out = root.join("graph.json");
        let changes = vec![(root.join("src/a.ts"), ChangeKind::Upsert)];
        handle_changes(&changes, &mut graph, &mut registry, root, &out, None).await;

        let has_edge = graph.edges().iter().any(|(f, t, e)| {
            *f == "src_a_ts" && *t == "src_b_ts" && e.kind == EdgeKind::ImportsFrom
        });
        assert!(has_edge, "watch dropped the a.ts -> b.ts import");
        // Symbols keep the real relative path, as in a full build.
        assert!(graph
            .inner()
            .node_weights()
            .filter(|n| n.id != "src_a_ts" && n.id.starts_with("src_a_ts"))
            .all(|n| n.source_file.as_deref() == Some("src/a.ts")));
    }
}
