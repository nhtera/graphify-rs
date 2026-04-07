//! graphify-rs — Blazing-fast knowledge graph builder.
//!
//! Rust port of the Python Graphify tool for building knowledge graphs
//! from code, documents, papers, and images.

pub mod cli;
pub mod commands;
pub mod config;
pub mod error;
pub mod graph;

// Future modules — empty stubs for now
pub mod cluster;
pub mod export;
pub mod ingest;
pub mod llm;
pub mod parser;
pub mod report;
pub mod utils;
