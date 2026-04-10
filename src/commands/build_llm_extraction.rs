//! LLM extraction step for the build pipeline.
//!
//! Processes non-code files (documents, papers, images) through the Claude API
//! for semantic entity and relationship extraction.

use crate::commands::build::FileEntry;
use crate::graph::{KnowledgeGraph, NodeKind};
use crate::ingest;
use crate::ingest::cache::{hash_file_contents, SemanticCache};
use crate::llm::extraction::parse_response;
use crate::llm::token_tracker::TokenTracker;
use crate::llm::{ExtractionMode, LlmClient};
use indicatif::{ProgressBar, ProgressStyle};
use std::path::Path;
use std::sync::Arc;

/// Result of running LLM extraction on all non-code files.
pub(crate) struct LlmExtractionStats {
    pub nodes_added: usize,
    pub edges_added: usize,
    pub token_tracker: Arc<TokenTracker>,
}

/// Run LLM extraction on non-code files and merge results into the graph.
/// Uses semantic cache to skip re-extraction of unchanged files.
pub(crate) async fn run_llm_extraction(
    graph: &mut KnowledgeGraph,
    entries: &[&FileEntry],
    root: &Path,
    mode: ExtractionMode,
    client: &dyn LlmClient,
    output_dir: &Path,
) -> LlmExtractionStats {
    let token_tracker = Arc::new(TokenTracker::new());
    let mut nodes_added = 0usize;
    let mut edges_added = 0usize;
    let semantic_cache = SemanticCache::new(output_dir);

    let non_code: Vec<&&FileEntry> = entries
        .iter()
        .filter(|e| !matches!(e.kind, NodeKind::Code))
        .collect();

    if non_code.is_empty() {
        return LlmExtractionStats {
            nodes_added,
            edges_added,
            token_tracker,
        };
    }

    tracing::info!(
        "LLM extraction: {} non-code files (mode: {mode:?})",
        non_code.len()
    );

    let pb = ProgressBar::new(non_code.len() as u64);
    pb.set_style(
        ProgressStyle::default_bar()
            .template("[{elapsed_precise}] {bar:40} {pos}/{len} LLM {msg}")
            .expect("valid template"),
    );

    for entry in &non_code {
        let source_file = entry
            .path
            .strip_prefix(root)
            .unwrap_or(&entry.path)
            .to_string_lossy()
            .to_string();

        // Check semantic cache — skip LLM call if content unchanged.
        let content_hash = hash_file_contents(&entry.path).unwrap_or_default();
        if !content_hash.is_empty() {
            if let Some(cached_json) = semantic_cache.get(&content_hash) {
                let extraction = parse_response(&cached_json, &source_file);
                for node in extraction.nodes {
                    graph.add_node(node);
                    nodes_added += 1;
                }
                for (from, to, edge) in extraction.edges {
                    if graph.add_edge(&from, &to, edge).is_some() {
                        edges_added += 1;
                    }
                }
                for he in extraction.hyperedges {
                    graph.add_hyperedge(he);
                }
                tracing::debug!("Semantic cache hit for {source_file}");
                pb.inc(1);
                continue;
            }
        }

        let result = match &entry.kind {
            NodeKind::Image => {
                let mime = match mime_from_extension(&entry.path) {
                    Some(m) => m,
                    None => {
                        tracing::debug!("Skipping unsupported image: {source_file}");
                        pb.inc(1);
                        continue;
                    }
                };
                if let Ok(img) = std::fs::read(&entry.path) {
                    client
                        .extract_image(&img, mime, &source_file, mode)
                        .await
                } else {
                    pb.inc(1);
                    continue;
                }
            }
            _ => {
                // Extract text: use format-specific extractors for binary files,
                // fall back to read_to_string for plain-text documents.
                let text = match extract_file_text(&entry.path) {
                    Ok(t) if !t.is_empty() => t,
                    Ok(_) => {
                        tracing::debug!("No extractable text in {source_file}");
                        pb.inc(1);
                        continue;
                    }
                    Err(e) => {
                        tracing::warn!("Failed to extract text from {source_file}: {e}");
                        pb.inc(1);
                        continue;
                    }
                };
                client
                    .extract_text(&text, &source_file, mode)
                    .await
            }
        };

        match result {
            Ok(extraction) => {
                token_tracker.record(extraction.input_tokens, extraction.output_tokens);

                // Cache the raw LLM response for future reuse.
                if !content_hash.is_empty() {
                    if let Some(ref raw) = extraction.raw_json {
                        if let Err(e) = semantic_cache.put(&content_hash, raw) {
                            tracing::debug!("Failed to cache extraction for {source_file}: {e}");
                        }
                    }
                }

                for node in extraction.nodes {
                    graph.add_node(node);
                    nodes_added += 1;
                }
                for (from, to, edge) in extraction.edges {
                    if graph.add_edge(&from, &to, edge).is_some() {
                        edges_added += 1;
                    }
                }
                for he in extraction.hyperedges {
                    graph.add_hyperedge(he);
                }
            }
            Err(e) => {
                token_tracker.record_error();
                tracing::warn!("LLM extraction failed for {source_file}: {e}");
            }
        }

        pb.inc(1);
    }

    pb.finish_with_message("done");
    tracing::info!("LLM extraction: {nodes_added} nodes, {edges_added} edges");

    LlmExtractionStats {
        nodes_added,
        edges_added,
        token_tracker,
    }
}

/// Extract text from a file based on its extension.
/// Uses format-specific extractors for binary formats (PDF, DOCX, XLSX)
/// and falls back to plain-text reading for documents.
pub(crate) fn extract_file_text(path: &std::path::Path) -> anyhow::Result<String> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    match ext {
        "pdf" => ingest::pdf::extract_pdf_text(path),
        "docx" => ingest::docx::extract_docx_text(path),
        "xlsx" => ingest::xlsx::extract_xlsx_text(path),
        _ => {
            // Plain-text documents (md, txt, rst, etc.)
            let text = std::fs::read_to_string(path)?;
            Ok(text)
        }
    }
}

/// Map file extension to MIME type for image vision API.
/// Returns None for unsupported image types (e.g., SVG).
fn mime_from_extension(path: &Path) -> Option<&'static str> {
    match path.extension().and_then(|e| e.to_str()) {
        Some("png") => Some("image/png"),
        Some("jpg" | "jpeg") => Some("image/jpeg"),
        Some("gif") => Some("image/gif"),
        Some("webp") => Some("image/webp"),
        _ => None, // SVG and others not supported by Claude vision
    }
}
