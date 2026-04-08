//! Add command — ingest URL, file, paper, or tweet into the graph.

use crate::commands::build_discovery::classify_file;
use crate::graph::{KnowledgeGraph, Node, NodeKind};
use crate::ingest::{self, SourceKind};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Arguments for the `add` subcommand.
#[derive(clap::Args, Debug)]
pub struct AddArgs {
    /// URL or file path to add
    pub source: String,

    /// Output directory for graph data
    #[arg(short, long, default_value = "./graph_data", env = "GRAPHIFY_OUTPUT")]
    pub output: PathBuf,

    /// Author attribution
    #[arg(long)]
    pub author: Option<String>,

    /// Contributor attribution (who added this)
    #[arg(long)]
    pub contributor: Option<String>,

    /// Verbose output
    #[arg(short, long)]
    pub verbose: bool,
}

pub async fn run(args: AddArgs) -> anyhow::Result<()> {
    let graph_path = args.output.join("graph.json");

    // Load existing graph or create new one.
    let mut graph = if graph_path.exists() {
        KnowledgeGraph::load_from_json(&graph_path)?
    } else {
        KnowledgeGraph::new()
    };

    let kind = ingest::classify_source(&args.source);
    tracing::info!("Source classified as: {kind:?}");

    let (node_id, node) = match kind {
        SourceKind::LocalFile => ingest_local_file(&args.source, &args)?,
        SourceKind::Url => ingest_url(&args.source, &args).await?,
        SourceKind::Arxiv => ingest_arxiv(&args.source, &args).await?,
        SourceKind::Tweet => ingest_tweet(&args.source, &args).await?,
        SourceKind::Pdf => ingest_pdf(&args.source, &args)?,
        SourceKind::Docx => ingest_docx(&args.source, &args)?,
        SourceKind::Xlsx => ingest_xlsx(&args.source, &args)?,
    };

    // Dedup: upsert replaces existing node with same ID.
    let prev_count = graph.node_count();
    graph.upsert_node(node);
    let is_new = graph.node_count() > prev_count;

    // Ensure output directory exists and save.
    std::fs::create_dir_all(&args.output)?;
    graph.save_to_json(&graph_path)?;

    if is_new {
        println!("Added new node: {node_id}");
    } else {
        println!("Updated existing node: {node_id}");
    }
    println!("Graph saved: {} nodes, {} edges", graph.node_count(), graph.edge_count());

    Ok(())
}

/// Generate a stable node ID from a source string.
fn source_to_node_id(source: &str) -> String {
    source
        .replace(['/', '\\', '.', ':', '-', '?', '=', '&', '#'], "_")
        .to_lowercase()
        .trim_matches('_')
        .to_string()
}

/// Build metadata HashMap from add args.
fn build_metadata(args: &AddArgs, source: &str) -> HashMap<String, String> {
    let mut meta = HashMap::new();
    meta.insert("source".to_string(), source.to_string());
    if let Some(ref author) = args.author {
        meta.insert("author".to_string(), author.clone());
    }
    if let Some(ref contributor) = args.contributor {
        meta.insert("contributor".to_string(), contributor.clone());
    }
    meta
}

/// Ingest a local file into the graph.
fn ingest_local_file(source: &str, args: &AddArgs) -> anyhow::Result<(String, Node)> {
    let path = Path::new(source);
    if !path.exists() {
        anyhow::bail!("File not found: {source}");
    }

    let kind = classify_file(path).unwrap_or(NodeKind::Document);
    let node_id = source_to_node_id(source);
    let label = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(source)
        .to_string();

    let node = Node {
        id: node_id.clone(),
        label,
        kind,
        source_file: Some(source.to_string()),
        source_location: None,
        community: None,
        metadata: build_metadata(args, source),
    };

    Ok((node_id, node))
}

/// Ingest a web page URL into the graph.
async fn ingest_url(source: &str, args: &AddArgs) -> anyhow::Result<(String, Node)> {
    // Validate URL format.
    let parsed = url::Url::parse(source)?;
    if !matches!(parsed.scheme(), "http" | "https") {
        anyhow::bail!("Invalid URL scheme: {}", parsed.scheme());
    }

    let _content = ingest::url::fetch_url_text(source).await?;
    let node_id = source_to_node_id(source);

    let label = parsed
        .path_segments()
        .and_then(|s| s.last())
        .filter(|s| !s.is_empty())
        .unwrap_or(parsed.host_str().unwrap_or("webpage"))
        .to_string();

    let node = Node {
        id: node_id.clone(),
        label,
        kind: NodeKind::Document,
        source_file: Some(source.to_string()),
        source_location: None,
        community: None,
        metadata: build_metadata(args, source),
    };

    Ok((node_id, node))
}

/// Ingest an arXiv paper into the graph.
async fn ingest_arxiv(source: &str, args: &AddArgs) -> anyhow::Result<(String, Node)> {
    let arxiv_id = ingest::arxiv::parse_arxiv_id(source)
        .ok_or_else(|| anyhow::anyhow!("Could not parse arXiv ID from: {source}"))?;

    let meta = ingest::arxiv::fetch_arxiv(&arxiv_id).await?;
    let node_id = format!("arxiv_{}", arxiv_id.replace('.', "_"));

    let mut metadata = build_metadata(args, source);
    metadata.insert("arxiv_id".to_string(), arxiv_id);
    if !meta.authors.is_empty() {
        metadata.insert("authors".to_string(), meta.authors.join(", "));
    }

    let node = Node {
        id: node_id.clone(),
        label: meta.title,
        kind: NodeKind::Paper,
        source_file: Some(source.to_string()),
        source_location: None,
        community: None,
        metadata,
    };

    Ok((node_id, node))
}

/// Ingest a tweet into the graph.
async fn ingest_tweet(source: &str, args: &AddArgs) -> anyhow::Result<(String, Node)> {
    let tweet_data = ingest::tweet::fetch_tweet(source).await?;
    let node_id = source_to_node_id(source);

    let mut metadata = build_metadata(args, source);
    if let Some(ref author) = tweet_data.author {
        metadata
            .entry("author".to_string())
            .or_insert_with(|| author.clone());
    }

    let label = if tweet_data.text.chars().count() > 80 {
        let truncated: String = tweet_data.text.chars().take(77).collect();
        format!("{truncated}...")
    } else {
        tweet_data.text.clone()
    };

    let node = Node {
        id: node_id.clone(),
        label,
        kind: NodeKind::Document,
        source_file: Some(source.to_string()),
        source_location: None,
        community: None,
        metadata,
    };

    Ok((node_id, node))
}

/// Ingest a PDF file into the graph.
fn ingest_pdf(source: &str, args: &AddArgs) -> anyhow::Result<(String, Node)> {
    let path = Path::new(source);
    if !path.exists() {
        anyhow::bail!("PDF not found: {source}");
    }

    let _text = ingest::pdf::extract_pdf_text(path)?;
    let node_id = source_to_node_id(source);
    let label = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(source)
        .to_string();

    let node = Node {
        id: node_id.clone(),
        label,
        kind: NodeKind::Paper,
        source_file: Some(source.to_string()),
        source_location: None,
        community: None,
        metadata: build_metadata(args, source),
    };

    Ok((node_id, node))
}

/// Ingest a .docx (Word) file into the graph.
fn ingest_docx(source: &str, args: &AddArgs) -> anyhow::Result<(String, Node)> {
    let path = Path::new(source);
    if !path.exists() {
        anyhow::bail!("DOCX not found: {source}");
    }

    let _text = ingest::docx::extract_docx_text(path)?;
    let node_id = source_to_node_id(source);
    let label = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(source)
        .to_string();

    let node = Node {
        id: node_id.clone(),
        label,
        kind: NodeKind::Document,
        source_file: Some(source.to_string()),
        source_location: None,
        community: None,
        metadata: build_metadata(args, source),
    };

    Ok((node_id, node))
}

/// Ingest an .xlsx (Excel) file into the graph.
fn ingest_xlsx(source: &str, args: &AddArgs) -> anyhow::Result<(String, Node)> {
    let path = Path::new(source);
    if !path.exists() {
        anyhow::bail!("XLSX not found: {source}");
    }

    let _text = ingest::xlsx::extract_xlsx_text(path)?;
    let node_id = source_to_node_id(source);
    let label = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(source)
        .to_string();

    let node = Node {
        id: node_id.clone(),
        label,
        kind: NodeKind::Document,
        source_file: Some(source.to_string()),
        source_location: None,
        community: None,
        metadata: build_metadata(args, source),
    };

    Ok((node_id, node))
}
