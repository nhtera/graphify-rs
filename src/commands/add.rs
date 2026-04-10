//! Add command — ingest URL, file, paper, or tweet into the graph.

use crate::commands::build_discovery::classify_file;
use crate::graph::{KnowledgeGraph, Node, NodeKind};
use crate::ingest::{self, SourceKind};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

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

    let (node_id, node, content) = match kind {
        SourceKind::LocalFile => ingest_local_file(&args.source, &args)?,
        SourceKind::Url => ingest_url(&args.source, &args).await?,
        SourceKind::Arxiv => ingest_arxiv(&args.source, &args).await?,
        SourceKind::Tweet => ingest_tweet(&args.source, &args).await?,
        SourceKind::Pdf => ingest_pdf(&args.source, &args)?,
        SourceKind::Docx => ingest_docx(&args.source, &args)?,
        SourceKind::Xlsx => ingest_xlsx(&args.source, &args)?,
        SourceKind::ImageUrl => ingest_image_url(&args.source, &args).await?,
        SourceKind::RemotePdf => ingest_remote_pdf(&args.source, &args).await?,
        #[cfg(feature = "video")]
        SourceKind::YouTube => ingest_youtube(&args.source, &args).await?,
    };

    // Write source markdown file with YAML frontmatter for LLM extraction pipeline.
    if !content.is_empty() {
        let mut frontmatter = node.metadata.clone();
        frontmatter.insert("type".to_string(), format!("{:?}", node.kind).to_lowercase());
        frontmatter.insert("captured_at".to_string(), current_timestamp());
        let md_path = write_source_markdown(&args.output, &node_id, &frontmatter, &content)?;
        println!("Source file: {}", md_path.display());
    }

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

/// Write ingested content as a markdown file with YAML frontmatter.
/// Path: {output}/sources/{node_id}.md
fn write_source_markdown(
    output_dir: &Path,
    node_id: &str,
    frontmatter: &HashMap<String, String>,
    body: &str,
) -> anyhow::Result<PathBuf> {
    let sources_dir = output_dir.join("sources");
    std::fs::create_dir_all(&sources_dir)?;
    let path = sources_dir.join(format!("{node_id}.md"));

    let mut content = String::from("---\n");
    // Sort keys for deterministic output.
    let mut keys: Vec<&String> = frontmatter.keys().collect();
    keys.sort();
    for key in keys {
        let val = frontmatter[key].replace('"', r#"\""#);
        content.push_str(&format!("{key}: \"{val}\"\n"));
    }
    content.push_str("---\n\n");
    content.push_str(body);
    content.push('\n');

    std::fs::write(&path, &content)?;
    Ok(path)
}

/// Current UNIX timestamp as a string (avoids chrono dependency).
fn current_timestamp() -> String {
    SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
        .to_string()
}

/// Ingest a local file into the graph.
fn ingest_local_file(source: &str, args: &AddArgs) -> anyhow::Result<(String, Node, String)> {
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

    let content = std::fs::read_to_string(path).unwrap_or_default();

    let node = Node {
        id: node_id.clone(),
        label,
        kind,
        source_file: Some(source.to_string()),
        source_location: None,
        community: None,
        metadata: build_metadata(args, source),
    };

    Ok((node_id, node, content))
}

/// Ingest a web page URL into the graph.
async fn ingest_url(source: &str, args: &AddArgs) -> anyhow::Result<(String, Node, String)> {
    // Validate URL format.
    let parsed = url::Url::parse(source)?;
    if !matches!(parsed.scheme(), "http" | "https") {
        anyhow::bail!("Invalid URL scheme: {}", parsed.scheme());
    }

    let content = ingest::url::fetch_url_text(source).await?;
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

    Ok((node_id, node, content))
}

/// Ingest an arXiv paper into the graph.
async fn ingest_arxiv(source: &str, args: &AddArgs) -> anyhow::Result<(String, Node, String)> {
    let arxiv_id = ingest::arxiv::parse_arxiv_id(source)
        .ok_or_else(|| anyhow::anyhow!("Could not parse arXiv ID from: {source}"))?;

    let meta = ingest::arxiv::fetch_arxiv(&arxiv_id).await?;
    let node_id = format!("arxiv_{}", arxiv_id.replace('.', "_"));

    let mut metadata = build_metadata(args, source);
    metadata.insert("arxiv_id".to_string(), arxiv_id);
    if !meta.authors.is_empty() {
        metadata.insert("authors".to_string(), meta.authors.join(", "));
    }

    // Use abstract/summary as body content.
    let content = meta.summary.clone();

    let node = Node {
        id: node_id.clone(),
        label: meta.title,
        kind: NodeKind::Paper,
        source_file: Some(source.to_string()),
        source_location: None,
        community: None,
        metadata,
    };

    Ok((node_id, node, content))
}

/// Ingest a tweet into the graph.
async fn ingest_tweet(source: &str, args: &AddArgs) -> anyhow::Result<(String, Node, String)> {
    let tweet_data = ingest::tweet::fetch_tweet(source).await?;
    let node_id = source_to_node_id(source);

    let mut metadata = build_metadata(args, source);
    if let Some(ref author) = tweet_data.author {
        metadata
            .entry("author".to_string())
            .or_insert_with(|| author.clone());
    }

    let content = tweet_data.text.clone();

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

    Ok((node_id, node, content))
}

/// Ingest a PDF file into the graph.
fn ingest_pdf(source: &str, args: &AddArgs) -> anyhow::Result<(String, Node, String)> {
    let path = Path::new(source);
    if !path.exists() {
        anyhow::bail!("PDF not found: {source}");
    }

    let text = ingest::pdf::extract_pdf_text(path)?;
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

    Ok((node_id, node, text))
}

/// Ingest a .docx (Word) file into the graph.
fn ingest_docx(source: &str, args: &AddArgs) -> anyhow::Result<(String, Node, String)> {
    let path = Path::new(source);
    if !path.exists() {
        anyhow::bail!("DOCX not found: {source}");
    }

    let text = ingest::docx::extract_docx_text(path)?;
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

    Ok((node_id, node, text))
}

/// Ingest an .xlsx (Excel) file into the graph.
fn ingest_xlsx(source: &str, args: &AddArgs) -> anyhow::Result<(String, Node, String)> {
    let path = Path::new(source);
    if !path.exists() {
        anyhow::bail!("XLSX not found: {source}");
    }

    let text = ingest::xlsx::extract_xlsx_text(path)?;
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

    Ok((node_id, node, text))
}

/// Ingest a remote image URL into the graph.
/// Downloads the binary file and saves to {output}/sources/{node_id}.{ext}.
async fn ingest_image_url(source: &str, args: &AddArgs) -> anyhow::Result<(String, Node, String)> {
    let data = ingest::url::fetch_url_binary(source).await?;

    let ext = Path::new(source)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("png");
    let node_id = source_to_node_id(source);
    let sources_dir = args.output.join("sources");
    std::fs::create_dir_all(&sources_dir)?;
    let img_path = sources_dir.join(format!("{node_id}.{ext}"));
    std::fs::write(&img_path, &data)?;

    let label = Path::new(source)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("image")
        .to_string();

    let node = Node {
        id: node_id.clone(),
        label: label.clone(),
        kind: NodeKind::Image,
        source_file: Some(source.to_string()),
        source_location: None,
        community: None,
        metadata: build_metadata(args, source),
    };

    // Markdown body references the saved image.
    let content = format!("![{label}]({})", img_path.display());
    Ok((node_id, node, content))
}

/// Ingest a remote PDF URL into the graph.
/// Downloads PDF, extracts text, creates Paper node.
async fn ingest_remote_pdf(source: &str, args: &AddArgs) -> anyhow::Result<(String, Node, String)> {
    let data = ingest::url::fetch_url_binary(source).await?;

    let node_id = source_to_node_id(source);
    let sources_dir = args.output.join("sources");
    std::fs::create_dir_all(&sources_dir)?;
    let pdf_path = sources_dir.join(format!("{node_id}.pdf"));
    std::fs::write(&pdf_path, &data)?;

    let text = ingest::pdf::extract_pdf_text(&pdf_path)?;

    let label = Path::new(source)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("paper")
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

    Ok((node_id, node, text))
}

/// Ingest a YouTube video URL into the graph (feature-gated).
/// Downloads audio via yt-dlp, transcribes via whisper.
#[cfg(feature = "video")]
async fn ingest_youtube(source: &str, args: &AddArgs) -> anyhow::Result<(String, Node, String)> {
    let node_id = source_to_node_id(source);
    let sources_dir = args.output.join("sources");
    std::fs::create_dir_all(&sources_dir)?;
    let audio_path = sources_dir.join(format!("{node_id}.m4a"));

    let status = std::process::Command::new("yt-dlp")
        .args(["-f", "bestaudio[ext=m4a]/bestaudio/best"])
        .args(["-o", &audio_path.to_string_lossy()])
        .arg(source)
        .status()?;

    if !status.success() {
        anyhow::bail!("yt-dlp failed for: {source}");
    }

    let output = std::process::Command::new("whisper")
        .args(["--model", "base", "--output_format", "txt"])
        .arg(&audio_path)
        .output()?;

    let transcript = String::from_utf8_lossy(&output.stdout).to_string();

    let label = format!("YouTube: {}", &source[..source.len().min(60)]);

    let node = Node {
        id: node_id.clone(),
        label,
        kind: NodeKind::Document,
        source_file: Some(source.to_string()),
        source_location: None,
        community: None,
        metadata: build_metadata(args, source),
    };

    Ok((node_id, node, transcript))
}
