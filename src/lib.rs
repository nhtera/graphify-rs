//! # graphify-rs
//!
//! Blazing-fast knowledge graph builder — extract, cluster, and query
//! knowledge graphs from code, documents, papers, and images.
//!
//! ## Core Pipeline
//!
//! 1. **File discovery** — walkdir traversal with `.graphifyignore` and sensitive file filtering
//! 2. **AST parsing** — tree-sitter extraction for 19 languages (parallel via Rayon)
//! 3. **LLM extraction** — Anthropic/OpenAI semantic analysis for docs, papers, images
//! 4. **Graph assembly** — deduplicated nodes and edges in a petgraph StableGraph
//! 5. **Clustering** — Louvain community detection with modularity scoring
//! 6. **Reporting** — god nodes, surprising connections, gaps, suggested questions
//!
//! ## Key Types
//!
//! - [`graph::KnowledgeGraph`] — Core graph wrapper over petgraph StableGraph
//! - [`graph::Node`] — Graph node with ID, label, kind, source location, community
//! - [`graph::Edge`] — Typed edge with confidence classification and score
//! - [`graph::NodeKind`] — Code, Document, Paper, Image, Rationale
//! - [`graph::EdgeKind`] — 18 relationship types (structural + semantic)
//! - [`graph::Confidence`] — Extracted (1.0), Inferred (0.4–0.9), Ambiguous (0.1–0.3)
//! - [`export::ExportFormat`] — JSON, HTML, GraphML, Obsidian, Canvas, SVG, Neo4j

/// CLI argument parsing via clap derive.
pub mod cli;
/// Subcommand implementations: build, add, query, report, watch, spec, lint, export.
pub mod commands;
/// Configuration: CLI > env > TOML file > defaults.
pub mod config;
/// Error types: GraphifyError, ParserError (thiserror).
pub mod error;
/// Core graph types and KnowledgeGraph wrapper over petgraph.
pub mod graph;
/// Louvain community detection on undirected graph projection.
pub mod cluster;
/// Multi-format export: JSON, HTML, GraphML, Obsidian, Canvas, SVG, Neo4j.
pub mod export;
/// Ingestion engine: URL, arXiv, tweet, PDF, DOCX, XLSX with SSRF protection.
pub mod ingest;
/// LLM integration: Anthropic + OpenAI clients, prompt engineering, hyperedge extraction.
pub mod llm;
/// Tree-sitter AST parsers for 19 languages.
pub mod parser;
/// Report generation: god nodes, surprising connections, gaps, questions.
pub mod report;
/// Video/audio transcription via yt-dlp + whisper CLI (runtime-detected).
pub mod transcribe;
/// Shared utilities: tokenizer, content hashing.
pub mod utils;
/// Cumulative LLM token cost tracking across builds.
pub mod cost_tracker;
