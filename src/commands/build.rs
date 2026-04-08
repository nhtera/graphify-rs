//! Build command — file discovery, hashing, AST parsing, and graph construction.

use crate::cluster;
use crate::commands::build_discovery::discover_files;
use crate::config::GlobalConfig;
use crate::graph::{KnowledgeGraph, Node};
use crate::ingest::cache::{hash_file_contents, IncrementalCache};
use crate::parser::ParserRegistry;
use anyhow::Context;
use indicatif::{ProgressBar, ProgressStyle};
use rayon::prelude::*;
use std::path::PathBuf;
use std::time::Instant;

/// Arguments for the `build` subcommand.
#[derive(clap::Args, Debug)]
pub struct BuildArgs {
    /// Path to directory to build graph from
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Output directory for graph data
    #[arg(short, long, default_value = "./graph_data", env = "GRAPHIFY_OUTPUT")]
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

    /// Skip HTML visualization generation
    #[arg(long)]
    pub no_viz: bool,

    /// Verbose output
    #[arg(short, long)]
    pub verbose: bool,
}

/// A discovered file with its classification and content hash.
struct FileEntry {
    path: PathBuf,
    kind: crate::graph::NodeKind,
    hash: String,
}

/// Relative path string for cache keys (forward-slash normalized).
fn rel_path_key(path: &std::path::Path, root: &std::path::Path) -> String {
    let rel = path.strip_prefix(root).unwrap_or(path);
    rel.to_string_lossy().to_string()
}

pub async fn run(args: BuildArgs) -> anyhow::Result<()> {
    let start = Instant::now();
    let config = GlobalConfig::load()?
        .with_output_dir(args.output.clone())
        .with_jobs(args.jobs)
        .with_verbose(args.verbose);

    tracing::info!("Building graph from: {}", args.path.display());

    // Step 1: Discover files
    let files = discover_files(&args.path)?;
    tracing::info!("Discovered {} supported files", files.len());

    if files.is_empty() {
        anyhow::bail!("No supported files found in {}", args.path.display());
    }

    // Step 2: Hash files (parallel) and load incremental cache
    let cache_path = config.output_dir.join(".graphify_cache.json");
    let mut cache = if args.update {
        IncrementalCache::load(&cache_path)?
    } else {
        IncrementalCache::new()
    };

    let pb = ProgressBar::new(files.len() as u64);
    pb.set_style(
        ProgressStyle::default_bar()
            .template("[{elapsed_precise}] {bar:40} {pos}/{len} {msg}")
            .expect("valid template"),
    );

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
    let mut graph = if args.update {
        // Load existing graph for incremental update.
        let graph_path = config.output_dir.join("graph.json");
        let mut g = if graph_path.exists() {
            KnowledgeGraph::load_from_json(&graph_path)?
        } else {
            KnowledgeGraph::new()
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
        KnowledgeGraph::new()
    };

    // Step 3: Build/update graph skeleton
    for entry in &entries_to_process {
        let relative = entry.path.strip_prefix(&args.path).unwrap_or(&entry.path);
        let id = relative
            .to_string_lossy()
            .replace(['/', '\\', '.'], "_")
            .to_lowercase();

        let node = Node {
            id,
            label: relative.to_string_lossy().to_string(),
            kind: entry.kind.clone(),
            source_file: Some(relative.to_string_lossy().to_string()),
            source_location: None,
            community: None,
            metadata: std::collections::HashMap::new(),
        };

        graph.upsert_node(node);
    }

    // Step 4: AST parsing — extract symbols and relationships
    let mut registry = ParserRegistry::new();
    let mut symbols_added = 0usize;
    let mut edges_added = 0usize;

    for entry in &entries_to_process {
        let relative = entry.path.strip_prefix(&args.path).unwrap_or(&entry.path);
        let file_id = relative
            .to_string_lossy()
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
            for node in parse_result.nodes {
                graph.add_node(node);
                symbols_added += 1;
            }
            for (from, to, edge) in parse_result.edges {
                if graph.add_edge(&from, &to, edge).is_some() {
                    edges_added += 1;
                }
            }
        }
    }

    tracing::info!("AST parsing: {symbols_added} symbols, {edges_added} edges");

    // Step 5: Clustering — community detection
    let (community_count, modularity) = cluster::cluster_graph(&mut graph);
    tracing::info!("Clustering: {community_count} communities (modularity: {modularity:.3})");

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
    graph.save_to_json(&graph_json_path)?;
    tracing::info!("Graph saved to: {}", graph_json_path.display());

    // Summary
    let elapsed = start.elapsed();
    println!(
        "\n\u{2713} Built graph: {} nodes, {} edges in {:.2}s",
        graph.node_count(),
        graph.edge_count(),
        elapsed.as_secs_f64()
    );
    println!(
        "  Files: {} discovered, {} hashed",
        files.len(),
        file_entries.len()
    );
    if args.update {
        println!(
            "  Incremental: {skipped} unchanged, {} processed, {deleted_count} deleted",
            entries_to_process.len()
        );
    }
    println!("  Communities: {community_count} (Q={modularity:.3})");
    println!("  Output: {}", config.output_dir.display());

    Ok(())
}
