//! LLM extraction step for the build pipeline.
//!
//! Processes non-code files (documents, papers, images) through the LLM API
//! for semantic entity and relationship extraction.
//! Uses bounded concurrency (default: 3) via tokio::Semaphore.

use crate::commands::build::FileEntry;
use crate::graph::{KnowledgeGraph, NodeKind};
use crate::ingest;
use crate::ingest::cache::{hash_file_contents, SemanticCache};
use crate::llm::extraction::parse_response;
use crate::llm::token_tracker::TokenTracker;
use crate::llm::{ExtractionMode, ExtractionResult, LlmClient};
use indicatif::{ProgressBar, ProgressStyle};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::Semaphore;

/// Default number of concurrent LLM extraction requests.
pub const DEFAULT_LLM_CONCURRENCY: usize = 3;

/// Result of running LLM extraction on all non-code files.
#[allow(dead_code)]
pub(crate) struct LlmExtractionStats {
    pub nodes_added: usize,
    pub edges_added: usize,
    pub token_tracker: Arc<TokenTracker>,
    pub cache_hits: usize,
    pub cache_misses: usize,
}

/// Outcome of a single file's extraction (returned from spawned task).
struct FileExtraction {
    source_file: String,
    content_hash: String,
    result: Result<ExtractionResult, String>,
}

/// Run LLM extraction on non-code files and merge results into the graph.
/// Uses semantic cache to skip re-extraction of unchanged files.
/// Runs up to `concurrency` parallel LLM requests via tokio::Semaphore.
pub(crate) async fn run_llm_extraction(
    graph: &mut KnowledgeGraph,
    entries: &[&FileEntry],
    root: &Path,
    mode: ExtractionMode,
    client: Arc<dyn LlmClient>,
    output_dir: &Path,
    concurrency: usize,
) -> LlmExtractionStats {
    let token_tracker = Arc::new(TokenTracker::new());
    let mut nodes_added = 0usize;
    let mut edges_added = 0usize;
    let mut cache_hits = 0usize;
    let mut cache_misses = 0usize;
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
            cache_hits,
            cache_misses,
        };
    }

    tracing::info!(
        "LLM extraction: {} non-code files (mode: {mode:?}, concurrency: {concurrency})",
        non_code.len()
    );

    let pb = ProgressBar::new(non_code.len() as u64);
    pb.set_style(
        ProgressStyle::default_bar()
            .template("[{elapsed_precise}] {bar:40} {pos}/{len} LLM {msg}")
            .expect("valid template"),
    );

    // Phase 1: Apply cache hits immediately (no LLM call needed).
    // Collect tasks that need actual LLM extraction.
    let mut llm_tasks: Vec<(PathBuf, NodeKind, String, String)> = Vec::new();

    for entry in &non_code {
        let source_file = entry
            .path
            .strip_prefix(root)
            .unwrap_or(&entry.path)
            .to_string_lossy()
            .to_string();

        let content_hash = hash_file_contents(&entry.path).unwrap_or_default();

        // Check semantic cache — apply immediately if hit.
        if !content_hash.is_empty() {
            if let Some(cached_json) = semantic_cache.get(&content_hash) {
                cache_hits += 1;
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

        cache_misses += 1;
        llm_tasks.push((
            entry.path.clone(),
            entry.kind.clone(),
            source_file,
            content_hash,
        ));
    }

    // Phase 2: Run LLM extraction in parallel with bounded concurrency.
    // LlmClient is Send + Sync, so Arc<dyn LlmClient> can cross spawn boundaries.
    if !llm_tasks.is_empty() {
        let sem = Arc::new(Semaphore::new(concurrency.max(1)));
        let mut handles = Vec::with_capacity(llm_tasks.len());

        for (path, kind, source_file, content_hash) in llm_tasks {
            let permit = Arc::clone(&sem);
            let client = Arc::clone(&client);
            let pb = pb.clone();

            // Pre-read file content on current thread (filesystem I/O).
            let file_input = prepare_file_input(&path, &kind, &source_file);

            handles.push(tokio::spawn(async move {
                let _permit = permit.acquire().await.expect("semaphore closed");

                let result = match file_input {
                    FileInput::Text(text) => {
                        client.extract_text(&text, &source_file, mode).await
                    }
                    FileInput::Image(data, mime) => {
                        client.extract_image(&data, mime, &source_file, mode).await
                    }
                    FileInput::Skip => {
                        pb.inc(1);
                        return FileExtraction {
                            source_file,
                            content_hash,
                            result: Err("skipped".to_string()),
                        };
                    }
                };

                pb.inc(1);
                FileExtraction {
                    source_file,
                    content_hash,
                    result: result.map_err(|e| e.to_string()),
                }
            }));
        }

        // Collect results and merge into graph (sequential — graph is not Sync).
        for handle in handles {
            let extraction = match handle.await {
                Ok(ext) => ext,
                Err(e) => {
                    tracing::warn!("LLM task panicked: {e}");
                    continue;
                }
            };

            match extraction.result {
                Ok(result) => {
                    token_tracker.record(result.input_tokens, result.output_tokens);

                    // Cache the raw LLM response for future reuse.
                    if !extraction.content_hash.is_empty() {
                        if let Some(ref raw) = result.raw_json {
                            if let Err(e) = semantic_cache.put(&extraction.content_hash, raw) {
                                tracing::debug!(
                                    "Failed to cache extraction for {}: {e}",
                                    extraction.source_file
                                );
                            }
                        }
                    }

                    for node in result.nodes {
                        graph.add_node(node);
                        nodes_added += 1;
                    }
                    for (from, to, edge) in result.edges {
                        if graph.add_edge(&from, &to, edge).is_some() {
                            edges_added += 1;
                        }
                    }
                    for he in result.hyperedges {
                        graph.add_hyperedge(he);
                    }
                }
                Err(msg) => {
                    if msg != "skipped" {
                        token_tracker.record_error();
                        tracing::warn!(
                            "LLM extraction failed for {}: {msg}",
                            extraction.source_file
                        );
                    }
                }
            }
        }
    }

    pb.finish_with_message("done");
    tracing::info!("LLM extraction: {nodes_added} nodes, {edges_added} edges");

    LlmExtractionStats {
        nodes_added,
        edges_added,
        token_tracker,
        cache_hits,
        cache_misses,
    }
}

/// Pre-read file content for extraction (filesystem I/O on caller thread).
enum FileInput {
    Text(String),
    Image(Vec<u8>, &'static str),
    Skip,
}

/// Prepare file input by reading content and determining extraction type.
fn prepare_file_input(path: &Path, kind: &NodeKind, source_file: &str) -> FileInput {
    match kind {
        NodeKind::Image => {
            let mime = match mime_from_extension(path) {
                Some(m) => m,
                None => {
                    tracing::debug!("Skipping unsupported image: {source_file}");
                    return FileInput::Skip;
                }
            };
            match std::fs::read(path) {
                Ok(data) => FileInput::Image(data, mime),
                Err(_) => FileInput::Skip,
            }
        }
        _ => match extract_file_text(path) {
            Ok(text) if !text.is_empty() => FileInput::Text(text),
            Ok(_) => {
                tracing::debug!("No extractable text in {source_file}");
                FileInput::Skip
            }
            Err(e) => {
                tracing::warn!("Failed to extract text from {source_file}: {e}");
                FileInput::Skip
            }
        },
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
