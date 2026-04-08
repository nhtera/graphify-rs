//! Error types for graphify-rs library code.
//!
//! Uses `thiserror` for structured, matchable errors.
//! CLI/command code uses `anyhow::Result` with `.context()`.

use thiserror::Error;

/// Top-level library error type.
#[derive(Error, Debug)]
pub enum GraphifyError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Node not found: {0}")]
    NodeNotFound(String),

    #[error("Invalid edge: {from} -> {to}")]
    InvalidEdge { from: String, to: String },

    #[error("Graph cycle detected")]
    CycleDetected,

    #[error("Parse error: {0}")]
    Parse(String),

    #[error("Config error: {0}")]
    Config(String),

    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
}

/// Parser-specific error type.
#[derive(Error, Debug)]
pub enum ParserError {
    #[error("Unsupported file type: {0}")]
    UnsupportedFileType(String),

    #[error("Parse failed for {file}: {reason}")]
    ParseFailed { file: String, reason: String },

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
}

/// Security-related error type for URL validation, path traversal, and label sanitization.
#[derive(Error, Debug)]
pub enum SecurityError {
    #[error("Invalid URL: {0}")]
    InvalidUrl(String),

    #[error("Path traversal detected: {0}")]
    PathTraversal(String),

    #[error("Invalid label: {0}")]
    InvalidLabel(String),
}

/// Convenience alias for library results.
pub type Result<T> = std::result::Result<T, GraphifyError>;
