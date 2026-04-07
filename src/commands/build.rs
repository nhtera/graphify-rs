//! Build command — file discovery, hashing, and graph skeleton.

use crate::commands::build_discovery::discover_files;
use crate::config::GlobalConfig;
use crate::graph::{KnowledgeGraph, Node};
use anyhow::Context;
use indicatif::{ProgressBar, ProgressStyle};
use rayon::prelude::*;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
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
    _hash: String,
}

/// Compute SHA256 hash of file contents. Returns hex-encoded hash string.
fn hash_file(path: &Path) -> anyhow::Result<String> {
    let content = std::fs::read(path)?;
    let hash = Sha256::digest(&content);
    let hex: String = hash.iter().map(|b| format!("{b:02x}")).collect();
    Ok(hex)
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

    // Step 2: Hash files and create nodes (parallel)
    let pb = ProgressBar::new(files.len() as u64);
    pb.set_style(
        ProgressStyle::default_bar()
            .template("[{elapsed_precise}] {bar:40} {pos}/{len} {msg}")
            .expect("valid template"),
    );

    let file_entries: Vec<FileEntry> = files
        .par_iter()
        .map(|(path, kind)| {
            let hash = hash_file(path).unwrap_or_default();
            pb.inc(1);
            FileEntry {
                path: path.clone(),
                kind: kind.clone(),
                _hash: hash,
            }
        })
        .collect();

    pb.finish_with_message("done");

    // Step 3: Build graph skeleton
    let mut graph = KnowledgeGraph::new();

    for entry in &file_entries {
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
        };

        graph.add_node(node);
    }

    // Step 4: Ensure output directory exists and save
    std::fs::create_dir_all(&config.output_dir)
        .context("Failed to create output directory")?;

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
    println!("  Output: {}", config.output_dir.display());

    Ok(())
}
