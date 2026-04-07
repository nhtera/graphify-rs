//! File discovery, classification, and sensitive file filtering for the build pipeline.

use crate::graph::NodeKind;
use anyhow::Context;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

/// Directories to always skip during traversal.
const SKIP_DIRS: &[&str] = &[
    ".git",
    "node_modules",
    "target",
    "__pycache__",
    ".venv",
    "venv",
    ".tox",
    "dist",
    "build",
    "graph_data",
    "graphify-out",
];

/// Recursively discover and classify files in a directory.
pub fn discover_files(root: &Path) -> anyhow::Result<Vec<(PathBuf, NodeKind)>> {
    let mut files = Vec::new();

    for entry in WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| !should_skip_dir(e))
    {
        let entry = entry.context("Failed to read directory entry")?;

        if !entry.file_type().is_file() {
            continue;
        }

        let path = entry.path();

        if is_sensitive(path) {
            tracing::debug!("Skipping sensitive file: {}", path.display());
            continue;
        }

        if let Some(kind) = classify_file(path) {
            files.push((path.to_path_buf(), kind));
        }
    }

    Ok(files)
}

/// Check if a directory entry should be skipped during traversal.
fn should_skip_dir(entry: &walkdir::DirEntry) -> bool {
    if !entry.file_type().is_dir() {
        return false;
    }
    let name = entry.file_name().to_str().unwrap_or("");

    // Skip hidden directories
    if name.starts_with('.') && name != "." {
        return true;
    }

    SKIP_DIRS.contains(&name)
}

/// Map file extension to NodeKind.
fn classify_file(path: &Path) -> Option<NodeKind> {
    let ext = path.extension()?.to_str()?;
    match ext {
        // Code
        "rs" | "py" | "js" | "ts" | "go" | "java" | "c" | "cpp" | "h" | "rb" | "cs" | "kt"
        | "scala" | "php" | "swift" | "lua" | "zig" | "ex" | "exs" | "sh" | "bash" | "zsh"
        | "ps1" | "jsx" | "tsx" | "vue" | "svelte" => Some(NodeKind::Code),

        // Documents
        "md" | "txt" | "rst" | "adoc" | "org" => Some(NodeKind::Document),

        // Papers
        "pdf" => Some(NodeKind::Paper),

        // Images
        "png" | "jpg" | "jpeg" | "gif" | "svg" | "webp" => Some(NodeKind::Image),

        // Skip unknown extensions
        _ => None,
    }
}

/// Check if a file is sensitive and should be skipped.
fn is_sensitive(path: &Path) -> bool {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");

    // Exact matches
    if matches!(
        name,
        ".env"
            | ".env.local"
            | ".env.production"
            | "id_rsa"
            | "id_ed25519"
            | ".netrc"
            | "credentials.json"
    ) {
        return true;
    }

    // Extension matches
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    if matches!(ext, "pem" | "key" | "p12" | "pfx" | "jks") {
        return true;
    }

    // Pattern matches
    name.contains("secret") || name.contains("credential")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_classify_rust_file() {
        let path = Path::new("src/main.rs");
        assert_eq!(classify_file(path), Some(NodeKind::Code));
    }

    #[test]
    fn test_classify_markdown_file() {
        let path = Path::new("README.md");
        assert_eq!(classify_file(path), Some(NodeKind::Document));
    }

    #[test]
    fn test_classify_unknown_extension() {
        let path = Path::new("data.xyz");
        assert_eq!(classify_file(path), None);
    }

    #[test]
    fn test_sensitive_env_file() {
        assert!(is_sensitive(Path::new(".env")));
        assert!(is_sensitive(Path::new("id_rsa")));
        assert!(is_sensitive(Path::new("server.pem")));
        assert!(is_sensitive(Path::new("my-secret-config.toml")));
    }

    #[test]
    fn test_not_sensitive() {
        assert!(!is_sensitive(Path::new("main.rs")));
        assert!(!is_sensitive(Path::new("README.md")));
    }
}
