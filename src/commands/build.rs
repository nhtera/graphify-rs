//! Build command — file discovery, hashing, AST parsing, LLM extraction, and graph construction.

use crate::cluster;
use crate::commands::build_discovery::discover_files;
use crate::commands::build_discovery::check_corpus_health;
use crate::commands::build_discovery::convert_office_files;
use crate::commands::build_llm_extraction;
use crate::commands::build_progress::BuildProgress;
use crate::config::GlobalConfig;
use crate::cost_tracker::CostTracker;
use crate::graph::{EdgeKind, KnowledgeGraph, Node};
use crate::ingest::cache::{hash_file_contents, IncrementalCache};
use crate::llm::client::AnthropicClient;
use crate::llm::gemini::GeminiClient;
use crate::llm::openai::OpenAiClient;
use crate::llm::ExtractionMode;
use crate::parser::ParserRegistry;
use crate::parser::call_graph::{self, UnresolvedImport};
use anyhow::Context;
use rayon::prelude::*;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

/// Arguments for the `build` subcommand.
#[derive(clap::Args, Debug)]
pub struct BuildArgs {
    /// Path to directory to build graph from
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Output directory for graph data
    #[arg(short, long, default_value = "./graphify-out", env = "GRAPHIFY_OUTPUT")]
    pub output: PathBuf,

    /// Number of worker threads
    #[arg(short = 'j', long, env = "GRAPHIFY_JOBS")]
    pub jobs: Option<usize>,

    /// Only process changed files (incremental mode)
    #[arg(long)]
    pub update: bool,

    /// Extraction mode: normal or deep (aggressive INFERRED edges)
    #[arg(long, default_value = "normal")]
    pub mode: String,

    /// Number of concurrent LLM extraction requests (minimum 1)
    #[arg(long, default_value_t = build_llm_extraction::DEFAULT_LLM_CONCURRENCY)]
    pub llm_concurrency: usize,

    /// Skip HTML visualization generation
    #[arg(long)]
    pub no_viz: bool,

    /// Skip LLM community labeling
    #[arg(long)]
    pub no_labels: bool,

    /// Skip extraction, reload graph.json, run clustering + report only
    #[arg(long)]
    pub cluster_only: bool,

    /// Verbose output
    #[arg(short, long)]
    pub verbose: bool,

    /// Follow symbolic links during file discovery
    #[arg(long)]
    pub follow_symlinks: bool,

    /// Skip corpus size warning for large projects
    #[arg(long)]
    pub force: bool,

    /// Build graph in undirected mode (Python-compatible, default: directed)
    #[arg(long)]
    pub undirected: bool,

    /// Skip semantic label merging of LLM concept nodes
    /// (AST symbols and files are never merged either way)
    #[arg(long)]
    pub no_merge: bool,

    /// Skip community detection and domain detection
    /// (calls, imports and `query explain` don't need communities)
    #[arg(long)]
    pub no_cluster: bool,

    /// Write graph.json pretty-printed (default: compact)
    #[arg(long)]
    pub pretty: bool,
}

/// A discovered file with its classification and content hash.
pub(crate) struct FileEntry {
    pub path: PathBuf,
    pub kind: crate::graph::NodeKind,
    pub hash: String,
}

/// Relative path string for cache keys (forward-slash normalized).
fn rel_path_key(path: &std::path::Path, root: &std::path::Path) -> String {
    let rel = path.strip_prefix(root).unwrap_or(path);
    rel.to_string_lossy().to_string()
}

pub async fn run(args: BuildArgs) -> anyhow::Result<()> {
    let config = GlobalConfig::load()?
        .with_output_dir(args.output.clone())
        .with_jobs(args.jobs)
        .with_verbose(args.verbose);

    tracing::info!("Building graph from: {}", args.path.display());

    // Progress tracker for all build stages.
    let mut progress = BuildProgress::new();

    // Cluster-only mode: skip extraction, reload graph, re-cluster + report.
    if args.cluster_only {
        let graph_path = config.output_dir.join("graph.json");
        anyhow::ensure!(
            graph_path.exists(),
            "No graph.json found at {}. Run `build` first.",
            graph_path.display()
        );

        let mut graph = KnowledgeGraph::load_from_json(&graph_path)?;
        tracing::info!(
            "Loaded graph: {} nodes, {} edges",
            graph.node_count(),
            graph.edge_count()
        );

        let (community_count, modularity) = cluster::cluster_graph(&mut graph);
        graph.save_to_json_with(&graph_path, args.pretty)?;

        // Generate report.
        let report_path = config.output_dir.join("GRAPH_REPORT.md");
        crate::report::generate_report(&graph, &report_path)?;

        println!(
            "\u{2713} Re-clustered: {community_count} communities (Q={modularity:.3})"
        );
        println!("  Report: {}", report_path.display());

        // HTML visualization in cluster-only mode (unless --no-viz)
        if !args.no_viz {
            let html_path = config.output_dir.join("graph.html");
            if graph.node_count() > crate::export::html_data::MAX_NODES_FOR_HTML {
                println!(
                    "  ⚠ Graph has {} nodes — HTML truncated to {}. Use Obsidian vault for full graph.",
                    graph.node_count(),
                    crate::export::html_data::MAX_NODES_FOR_HTML
                );
            }
            crate::export::html::export(&graph, &html_path)?;
            println!("  HTML: {}", html_path.display());
        }

        return Ok(());
    }

    // Step 1: Discover files
    let discovery_start = Instant::now();
    let discovery_spinner = progress.stage_spinner("Discovering");
    let mut files = discover_files(&args.path, args.follow_symlinks)?;
    discovery_spinner.finish_with_message(format!("{} files found", files.len()));
    progress.record_stage("Discovery", discovery_start.elapsed(), files.len() as u64, "files");
    tracing::info!("Discovered {} supported files", files.len());

    if files.is_empty() {
        anyhow::bail!("No supported files found in {}", args.path.display());
    }

    // Step 1a.pre: Corpus size guard (skip with --force)
    if !args.force {
        let total_bytes: u64 = files
            .iter()
            .filter_map(|(path, _)| std::fs::metadata(path).ok())
            .map(|m| m.len())
            .sum();
        let estimated_words = total_bytes / 5;

        if files.len() > 200 || estimated_words > 2_000_000 {
            eprintln!(
                "⚠ Large corpus: {} files, ~{} words. This may take a while and consume significant LLM tokens.",
                files.len(),
                estimated_words
            );
            eprintln!("  Consider: graphify-rs build <subfolder> or use --force to proceed anyway.");

            // List top 5 subdirectories by file count
            let mut dir_counts: std::collections::HashMap<String, usize> =
                std::collections::HashMap::new();
            for (path, _) in &files {
                if let Some(parent) = path
                    .strip_prefix(&args.path)
                    .ok()
                    .and_then(|p| p.components().next())
                {
                    let dir = parent.as_os_str().to_string_lossy().to_string();
                    *dir_counts.entry(dir).or_default() += 1;
                }
            }
            let mut sorted: Vec<_> = dir_counts.into_iter().collect();
            sorted.sort_by(|a, b| b.1.cmp(&a.1));
            eprintln!("  Top directories:");
            for (dir, count) in sorted.iter().take(5) {
                eprintln!("    {dir}/  ({count} files)");
            }

            anyhow::bail!("Corpus too large. Use --force to proceed or pick a subfolder.");
        }
    }

    // Step 1a.0: Auto-convert DOCX/XLSX to markdown sidecars for extraction.
    let converted = convert_office_files(&files, &config.output_dir);
    if !converted.is_empty() {
        tracing::info!("Converted {} office files to markdown", converted.len());
        files.extend(converted);
    }

    // Step 1a: Transcribe video/audio files (runtime — requires yt-dlp + whisper on PATH)
    {
        if which::which("whisper").is_ok() {
            let video_files: Vec<std::path::PathBuf> = files
                .iter()
                .filter(|(path, _)| crate::transcribe::is_video_file(path))
                .map(|(path, _)| path.clone())
                .collect();

            if !video_files.is_empty() {
                println!("🎬 Found {} video/audio files to transcribe", video_files.len());

                // Auto-generate domain-aware Whisper prompt from god nodes
                // if no explicit prompt is configured.
                // On incremental builds, load existing graph for god node detection.
                let whisper_prompt = config.video.prompt().or_else(|| {
                    let graph_path = config.output_dir.join("graph.json");
                    if graph_path.exists() {
                        if let Ok(existing) = KnowledgeGraph::load_from_json(&graph_path) {
                            let god_nodes = crate::report::god_nodes::find_god_nodes(&existing, 10);
                            let prompt = crate::transcribe::build_whisper_prompt(&god_nodes);
                            if !prompt.is_empty() { return Some(prompt); }
                        }
                    }
                    None
                });

                let whisper_model = config.video.model();
                let whisper_lang = config.video.language();
                let transcripts = crate::transcribe::transcribe_all(
                    &video_files,
                    &config.output_dir,
                    &whisper_model,
                    whisper_prompt.as_deref(),
                    whisper_lang.as_deref(),
                );

                // Remove video files from the list and add transcripts as documents.
                files.retain(|(path, _)| !crate::transcribe::is_video_file(path));
                for transcript in transcripts {
                    files.push((transcript, crate::graph::NodeKind::Document));
                }
                tracing::info!("Transcription complete, {} transcripts added", files.len());
            }
        } else {
            let video_count = files.iter().filter(|(path, _)| {
                crate::transcribe::is_video_file(path)
            }).count();
            if video_count > 0 {
                tracing::warn!(
                    "Found {video_count} video/audio files but whisper not on PATH. Install whisper for transcription."
                );
            }
        }
    }

    // Step 1b: Corpus health warnings
    let health_warnings = check_corpus_health(&files);
    for w in &health_warnings {
        println!("⚠ {}", w.message);
    }

    // Step 2: Hash files (parallel) and load incremental cache
    let hash_start = Instant::now();
    let cache_path = config.output_dir.join(".graphify_cache.json");
    let mut cache = if args.update {
        IncrementalCache::load(&cache_path)?
    } else {
        IncrementalCache::new()
    };

    let pb = progress.stage_bar("Hashing", files.len() as u64);

    let file_entries: Vec<FileEntry> = files
        .par_iter()
        .map(|(path, kind)| {
            let hash = hash_file_contents(path).unwrap_or_default();
            pb.inc(1);
            FileEntry {
                path: path.clone(),
                kind: kind.clone(),
                hash,
            }
        })
        .collect();

    pb.finish_with_message("done");
    progress.record_stage("Hashing", hash_start.elapsed(), file_entries.len() as u64, "files");

    // Step 2b: Incremental filtering — skip unchanged files
    let mut skipped = 0usize;
    let entries_to_process: Vec<&FileEntry> = if args.update {
        file_entries
            .iter()
            .filter(|entry| {
                let rel = rel_path_key(&entry.path, &args.path);
                if cache.is_unchanged(&rel, &entry.hash) {
                    skipped += 1;
                    false
                } else {
                    true
                }
            })
            .collect()
    } else {
        file_entries.iter().collect()
    };

    // Step 2c: Handle deleted files (in cache but not on disk)
    let mut deleted_count = 0usize;

    // Snapshot old graph for diff (before any modifications)
    let old_snapshot = if args.update {
        let graph_path = config.output_dir.join("graph.json");
        if graph_path.exists() {
            KnowledgeGraph::load_from_json(&graph_path).ok()
        } else {
            None
        }
    } else {
        None
    };

    let mut graph = if args.update {
        let graph_path = config.output_dir.join("graph.json");
        let mut g = if graph_path.exists() {
            KnowledgeGraph::load_from_json(&graph_path)?
        } else {
            KnowledgeGraph::new_with_mode(!args.undirected)
        };

        let current_owned: Vec<String> = file_entries
            .iter()
            .map(|e| rel_path_key(&e.path, &args.path))
            .collect();
        let current_refs: Vec<&str> = current_owned.iter().map(|s| s.as_str()).collect();

        for removed_path in cache.removed_files(&current_refs) {
            if let Some(node_id) = cache.node_id(&removed_path) {
                g.remove_node(node_id);
                deleted_count += 1;
                tracing::info!("Removed deleted file from graph: {removed_path}");
            }
            cache.files.remove(&removed_path);
        }

        g
    } else {
        KnowledgeGraph::new_with_mode(!args.undirected)
    };

    // Step 3: Build/update graph skeleton
    for entry in &entries_to_process {
        let relative = entry.path.strip_prefix(&args.path).unwrap_or(&entry.path);
        let id = relative
            .to_string_lossy()
            .replace(['/', '\\', '.'], "_")
            .to_lowercase();

        // Detect academic papers in text-based documents.
        let kind = if entry.kind == crate::graph::NodeKind::Document {
            if let Ok(content) = std::fs::read_to_string(&entry.path) {
                if crate::commands::build_discovery::is_paper(&content) {
                    crate::graph::NodeKind::Paper
                } else {
                    entry.kind.clone()
                }
            } else {
                entry.kind.clone()
            }
        } else {
            entry.kind.clone()
        };

        let node = Node {
            id,
            label: relative.to_string_lossy().to_string(),
            kind,
            source_file: Some(relative.to_string_lossy().to_string()),
            source_location: None,
            community: None,
            metadata: std::collections::HashMap::new(),
        };

        graph.upsert_node(node);
    }

    // Step 4a: AST parsing — extract symbols and relationships
    let ast_start = Instant::now();
    let ast_spinner = progress.stage_spinner("AST Parsing");
    let code_count = entries_to_process.iter().filter(|e| e.kind == crate::graph::NodeKind::Code).count();
    let (symbols_added, edges_added, unresolved_imports) = run_ast_parsing(&mut graph, &entries_to_process, &args.path);
    ast_spinner.finish_with_message(format!("{} symbols, {} edges", symbols_added, edges_added));
    progress.record_stage("AST Parsing", ast_start.elapsed(), code_count as u64, "code files");
    tracing::info!("AST parsing: {symbols_added} symbols, {edges_added} edges, {} unresolved imports", unresolved_imports.len());

    // Step 4a.2: Rationale comment extraction (all languages)
    let rationale_count = run_rationale_extraction(&mut graph, &entries_to_process, &args.path);
    tracing::info!("Rationale comments: {rationale_count} extracted");

    // Step 4a.3: Call graph resolution (2nd pass over all files)
    let call_edges = call_graph::resolve_calls(&mut graph, &args.path);
    tracing::info!("Call graph: {call_edges} call edges added");

    // Step 4a.4: Cross-file import resolution (all languages)
    let import_edges = call_graph::resolve_cross_file_imports(&mut graph, &args.path, &unresolved_imports);
    tracing::info!("Cross-file imports: {import_edges} edges added");

    // Step 4b: LLM extraction — semantic analysis of non-code files
    let extraction_mode = ExtractionMode::from_str_lossy(&args.mode);
    let llm_client: Option<Arc<dyn crate::llm::LlmClient>> = match config.llm.provider_name().as_str() {
        "openai" | "gpt" => OpenAiClient::from_config(&config.llm)
            .ok()
            .map(|c| Arc::new(c) as Arc<dyn crate::llm::LlmClient>),
        "gemini" | "google" => GeminiClient::from_config(&config.llm)
            .ok()
            .map(|c| Arc::new(c) as Arc<dyn crate::llm::LlmClient>),
        _ => AnthropicClient::from_config(&config.llm)
            .ok()
            .map(|c| Arc::new(c) as Arc<dyn crate::llm::LlmClient>),
    };

    let llm_stats = if let Some(ref client) = llm_client {
        let stats = build_llm_extraction::run_llm_extraction(
            &mut graph,
            &entries_to_process,
            &args.path,
            extraction_mode,
            Arc::clone(client),
            &config.output_dir,
            args.llm_concurrency,
        )
        .await;
        Some(stats)
    } else {
        tracing::debug!("LLM extraction skipped (no API key configured)");
        None
    };

    // Step 4c: Semantic merge deduplication (Level 3) with entity canonicalization.
    // Merge near-duplicate nodes with similar labels and same kind.
    // Stores provenance (aliases, merged labels, source files) on surviving nodes.
    let (merged_count, entity_map) = if args.no_merge {
        (0, std::collections::HashMap::new())
    } else {
        let merge_start = Instant::now();
        let result = graph.semantic_merge_dedup(2);
        tracing::info!("Semantic merge took {:.2?}", merge_start.elapsed());
        result
    };
    if merged_count > 0 {
        tracing::info!(
            "Entity resolution: {merged_count} nodes merged, {} aliases applied",
            entity_map.len()
        );
    }

    // Step 5: Clustering — community detection (skipped with --no-cluster)
    let (community_count, modularity) = if args.no_cluster {
        tracing::info!("Clustering skipped (--no-cluster)");
        (0, 0.0)
    } else {
        let cluster_start = Instant::now();
        let cluster_spinner = progress.stage_spinner("Clustering");
        let (count, q) = cluster::cluster_graph(&mut graph);
        cluster_spinner.finish_with_message(format!("{count} communities (Q={q:.3})"));
        progress.record_stage("Clustering", cluster_start.elapsed(), count as u64, "communities");
        tracing::info!("Clustering: {count} communities (modularity: {q:.3}) in {:.2?}", cluster_start.elapsed());
        (count, q)
    };

    // Step 5b: LLM community labeling (optional — needs API key + --no-labels not set)
    if !args.no_labels && !args.no_cluster {
        if let Some(ref client) = llm_client {
            match crate::llm::labeling::label_communities(&graph, client.as_ref()).await {
                Ok(labels) if !labels.is_empty() => {
                    println!("  Labels: {} communities named via LLM", labels.len());
                    graph.community_labels = labels;
                }
                Ok(_) => { /* empty result, keep deterministic labels */ }
                Err(e) => {
                    tracing::warn!("Community labeling failed, using defaults: {e}");
                }
            }
        }
    }

    // Step 5c: Domain emergence detection — cross-community bridge nodes.
    let domain_start = Instant::now();
    let domains = if args.no_cluster {
        Vec::new()
    } else {
        cluster::domain_detection::detect_domains(&graph, 3)
    };
    tracing::info!("Domain detection took {:.2?}", domain_start.elapsed());
    if !domains.is_empty() {
        tracing::info!("{} domains detected", domains.len());
        for domain in &domains {
            let domain_id = format!(
                "domain_{}",
                domain.name.to_lowercase().replace(' ', "_")
            );
            let mut metadata = std::collections::HashMap::new();
            metadata.insert(
                "communities".to_string(),
                domain
                    .communities
                    .iter()
                    .map(|c| c.to_string())
                    .collect::<Vec<_>>()
                    .join(","),
            );
            metadata.insert("strength".to_string(), format!("{:.2}", domain.strength));
            metadata.insert(
                "bridge_nodes".to_string(),
                domain.bridging_nodes.len().to_string(),
            );

            graph.add_node(Node {
                id: domain_id.clone(),
                label: domain.name.clone(),
                kind: crate::graph::NodeKind::Domain,
                source_file: None,
                source_location: None,
                community: None,
                metadata,
            });

            // Link domain to its bridge nodes.
            for node_id in &domain.bridging_nodes {
                graph.add_edge(
                    &domain_id,
                    node_id,
                    crate::graph::Edge {
                        kind: EdgeKind::ConceptuallyRelatedTo,
                        confidence: crate::graph::Confidence::Inferred,
                        confidence_score: 0.6,
                        weight: 0.6,
                        source_file: None,
                        source_location: None,
                    },
                );
            }
        }
    }

    // Step 6: Update cache and save
    std::fs::create_dir_all(&config.output_dir)
        .context("Failed to create output directory")?;

    for entry in &file_entries {
        let rel = rel_path_key(&entry.path, &args.path);
        let node_id = entry
            .path
            .strip_prefix(&args.path)
            .unwrap_or(&entry.path)
            .to_string_lossy()
            .replace(['/', '\\', '.'], "_")
            .to_lowercase();
        cache.update(&rel, &entry.hash, &node_id);
    }
    cache.save(&cache_path)?;

    let graph_json_path = config.output_dir.join("graph.json");
    let save_start = Instant::now();
    graph.save_to_json_with(&graph_json_path, args.pretty)?;
    tracing::info!("Graph saved to: {} in {:.2?}", graph_json_path.display(), save_start.elapsed());

    // Step 6a: Persist cumulative LLM cost tracker
    if let Some(stats) = &llm_stats {
        if stats.token_tracker.requests() > 0 {
            let cost_path = config.output_dir.join("cost.json");
            let mut cost = CostTracker::load(&cost_path);
            cost.record(
                stats.token_tracker.total_input(),
                stats.token_tracker.total_output(),
                file_entries.len(),
            );
            cost.save(&cost_path)?;
            println!(
                "  Cost: this run {}/{} tokens, all-time {}/{} ({} runs)",
                stats.token_tracker.total_input(),
                stats.token_tracker.total_output(),
                cost.total_input_tokens,
                cost.total_output_tokens,
                cost.runs.len()
            );
        }
    }

    // Step 6b: Print diff summary for --update builds
    if let Some(old) = &old_snapshot {
        let diff = crate::report::graph_diff::graph_diff(old, &graph);
        if !diff.new_nodes.is_empty()
            || !diff.removed_nodes.is_empty()
            || !diff.new_edges.is_empty()
            || !diff.removed_edges.is_empty()
        {
            println!("  Diff: {}", diff.summary);
            if !diff.new_nodes.is_empty() {
                let labels: Vec<&str> = diff
                    .new_nodes
                    .iter()
                    .take(5)
                    .map(|n| n.label.as_str())
                    .collect();
                let suffix = if diff.new_nodes.len() > 5 { " ..." } else { "" };
                println!("  New: {}{}", labels.join(", "), suffix);
            }
        }
    }

    // Step 6d: Generate manifest.json (file list + types + word counts)
    let manifest_path = config.output_dir.join("manifest.json");
    generate_manifest(&file_entries, &args.path, &manifest_path)?;
    tracing::info!("Manifest saved to: {}", manifest_path.display());

    // Step 6e: Generate .graphify_detect.json (detection metadata for benchmarking)
    let detect_path = config.output_dir.join(".graphify_detect.json");
    generate_detect_json(&file_entries, &args.path, &detect_path)?;
    tracing::info!("Detection metadata saved to: {}", detect_path.display());

    // Step 6f: HTML visualization (unless --no-viz)
    if !args.no_viz {
        let html_path = config.output_dir.join("graph.html");
        if graph.node_count() > crate::export::html_data::MAX_NODES_FOR_HTML {
            println!(
                "  ⚠ Graph has {} nodes — HTML truncated to {}. Use Obsidian vault for full graph.",
                graph.node_count(),
                crate::export::html_data::MAX_NODES_FOR_HTML
            );
        }
        crate::export::html::export(&graph, &html_path)?;
        println!("  HTML: {}", html_path.display());
    }

    // Summary table
    let (tokens_in, tokens_out) = llm_stats
        .as_ref()
        .map(|s| (s.token_tracker.total_input(), s.token_tracker.total_output()))
        .unwrap_or((0, 0));
    progress.print_summary(
        graph.node_count(),
        graph.edge_count(),
        community_count,
        modularity,
        tokens_in,
        tokens_out,
    );

    // Machine-readable status lines (used by tests and scripts).
    println!(
        "Built graph: {} nodes, {} edges",
        graph.node_count(),
        graph.edge_count()
    );
    if args.update {
        println!(
            "Incremental: {} unchanged, {} processed, {} deleted",
            skipped,
            entries_to_process.len(),
            deleted_count
        );
    }
    println!("Output: {}", config.output_dir.display());

    Ok(())
}

/// Run AST parsing on code files and extract symbols + edges into the graph.
fn run_ast_parsing(
    graph: &mut KnowledgeGraph,
    entries: &[&FileEntry],
    root: &std::path::Path,
) -> (usize, usize, Vec<UnresolvedImport>) {
    let mut registry = ParserRegistry::new();
    let mut symbols_added = 0usize;
    let mut edges_added = 0usize;
    let mut unresolved_imports: Vec<UnresolvedImport> = Vec::new();

    for entry in entries {
        let relative = entry.path.strip_prefix(root).unwrap_or(&entry.path);
        let relative_str = relative.to_string_lossy().to_string();
        let file_id = relative_str
            .replace(['/', '\\', '.'], "_")
            .to_lowercase();

        let ext = entry
            .path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("");

        if !registry.supports(ext) {
            continue;
        }

        let content = match std::fs::read(&entry.path) {
            Ok(c) => c,
            Err(e) => {
                tracing::warn!("Failed to read {}: {e}", entry.path.display());
                continue;
            }
        };

        if let Some(parse_result) = registry.parse(ext, &content, &file_id) {
            // Rewrite source_file from file_id to real relative path on nodes
            for mut node in parse_result.nodes {
                if node.source_file.as_deref() == Some(&file_id) {
                    node.source_file = Some(relative_str.clone());
                }
                graph.add_node(node);
                symbols_added += 1;
            }
            for (from, to, mut edge) in parse_result.edges {
                // Rewrite source_file on edges too
                if edge.source_file.as_deref() == Some(&file_id) {
                    edge.source_file = Some(relative_str.clone());
                }
                // Collect unresolved import/uses edges instead of silently dropping
                if (edge.kind == EdgeKind::Imports
                    || edge.kind == EdgeKind::ImportsFrom
                    || edge.kind == EdgeKind::Uses)
                    && graph.get_node(&to).is_none()
                {
                    unresolved_imports.push(UnresolvedImport {
                        from_id: from,
                        target_module: to,
                        edge,
                    });
                } else if graph.add_edge(&from, &to, edge).is_some() {
                    edges_added += 1;
                }
            }
        }
    }

    (symbols_added, edges_added, unresolved_imports)
}

/// Extract rationale comments (NOTE, HACK, TODO, etc.) from code files.
fn run_rationale_extraction(
    graph: &mut KnowledgeGraph,
    entries: &[&FileEntry],
    root: &std::path::Path,
) -> usize {
    let registry = ParserRegistry::new();
    let mut total = 0usize;

    for entry in entries {
        let ext = entry
            .path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("");

        if !registry.supports(ext) {
            continue;
        }

        let content = match std::fs::read(&entry.path) {
            Ok(c) => c,
            Err(_) => continue,
        };

        let relative = entry
            .path
            .strip_prefix(root)
            .unwrap_or(&entry.path);
        let relative_str = relative.to_string_lossy().to_string();
        let file_id = relative_str
            .replace(['/', '\\', '.'], "_")
            .to_lowercase();

        // Collect symbol line numbers for parent resolution
        // Note: source_file on nodes was rewritten to relative path in run_ast_parsing,
        // so we match on relative_str, not file_id.
        let symbol_lines: Vec<(String, usize)> = graph
            .inner()
            .node_weights()
            .filter(|n| {
                n.kind == crate::graph::NodeKind::Code
                    && n.source_file.as_deref() == Some(relative_str.as_str())
            })
            .filter_map(|n| {
                let line = n
                    .source_location
                    .as_deref()?
                    .strip_prefix('L')?
                    .parse::<usize>()
                    .ok()?;
                Some((n.id.clone(), line))
            })
            .collect();

        let result = call_graph::extract_rationale_comments(&content, &file_id, &symbol_lines);

        for node in result.nodes {
            graph.add_node(node);
            total += 1;
        }
        for (from, to, edge) in result.edges {
            graph.add_edge(&from, &to, edge);
        }
    }

    total
}

/// Generate manifest.json — file list with types and word counts.
fn generate_manifest(
    entries: &[FileEntry],
    root: &std::path::Path,
    output: &std::path::Path,
) -> anyhow::Result<()> {
    let items: Vec<serde_json::Value> = entries
        .iter()
        .map(|entry| {
            let rel = entry
                .path
                .strip_prefix(root)
                .unwrap_or(&entry.path)
                .to_string_lossy()
                .to_string();
            let word_count = std::fs::read_to_string(&entry.path)
                .map(|c| c.split_whitespace().count())
                .unwrap_or(0);
            serde_json::json!({
                "path": rel,
                "kind": format!("{:?}", entry.kind),
                "hash": entry.hash,
                "word_count": word_count,
            })
        })
        .collect();

    let manifest = serde_json::json!({
        "version": 1,
        "file_count": items.len(),
        "files": items,
    });

    let json = serde_json::to_string_pretty(&manifest)?;
    std::fs::write(output, json).context("Failed to write manifest.json")?;
    Ok(())
}

/// Generate `.graphify_detect.json` — detection metadata matching Python's detect() output.
fn generate_detect_json(
    entries: &[FileEntry],
    root: &std::path::Path,
    output: &std::path::Path,
) -> anyhow::Result<()> {
    use std::collections::HashMap;

    let mut files_by_kind: HashMap<&str, Vec<String>> = HashMap::new();
    let mut total_words = 0usize;

    for entry in entries {
        let rel = entry
            .path
            .strip_prefix(root)
            .unwrap_or(&entry.path)
            .to_string_lossy()
            .to_string();

        let kind_key = match entry.kind {
            crate::graph::NodeKind::Code => "code",
            crate::graph::NodeKind::Document => "document",
            crate::graph::NodeKind::Paper => "paper",
            crate::graph::NodeKind::Image => "image",
            crate::graph::NodeKind::Rationale => "document",
            crate::graph::NodeKind::Domain => "document",
        };

        files_by_kind.entry(kind_key).or_default().push(rel);

        // Count words for text-based files
        if matches!(
            entry.kind,
            crate::graph::NodeKind::Code
                | crate::graph::NodeKind::Document
                | crate::graph::NodeKind::Paper
        ) {
            if let Ok(content) = std::fs::read_to_string(&entry.path) {
                total_words += content.split_whitespace().count();
            }
        }
    }

    let detect = serde_json::json!({
        "files": {
            "code": files_by_kind.get("code").unwrap_or(&vec![]),
            "document": files_by_kind.get("document").unwrap_or(&vec![]),
            "paper": files_by_kind.get("paper").unwrap_or(&vec![]),
            "image": files_by_kind.get("image").unwrap_or(&vec![]),
            "video": files_by_kind.get("video").unwrap_or(&vec![]),
        },
        "total_files": entries.len(),
        "total_words": total_words,
        "needs_graph": entries.len() > 1,
    });

    let json = serde_json::to_string_pretty(&detect)?;
    std::fs::write(output, json).context("Failed to write .graphify_detect.json")?;
    Ok(())
}
