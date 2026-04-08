//! File discovery, classification, and sensitive file filtering for the build pipeline.

use crate::graph::NodeKind;
use anyhow::Context;
use glob::Pattern;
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
    let ignore_patterns = load_ignore_patterns(root);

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

        // Check against .graphifyignore patterns.
        if matches_ignore_pattern(path, root, &ignore_patterns) {
            tracing::debug!("Skipping ignored file: {}", path.display());
            continue;
        }

        if let Some(kind) = classify_file(path) {
            files.push((path.to_path_buf(), kind));
        }
    }

    Ok(files)
}

/// Load ignore patterns from `.graphifyignore` file in the project root.
/// Each non-empty, non-comment line is compiled as a glob pattern.
fn load_ignore_patterns(root: &Path) -> Vec<Pattern> {
    let ignore_file = root.join(".graphifyignore");
    let content = match std::fs::read_to_string(&ignore_file) {
        Ok(c) => c,
        Err(_) => return Vec::new(),
    };

    content
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .filter_map(|line| {
            Pattern::new(line)
                .map_err(|e| tracing::warn!("Invalid .graphifyignore pattern '{line}': {e}"))
                .ok()
        })
        .collect()
}

/// Check if a file path matches any `.graphifyignore` pattern.
/// Patterns are matched against the path relative to root.
fn matches_ignore_pattern(path: &Path, root: &Path, patterns: &[Pattern]) -> bool {
    if patterns.is_empty() {
        return false;
    }
    let relative = path.strip_prefix(root).unwrap_or(path);
    let rel_str = relative.to_string_lossy();
    patterns.iter().any(|p| p.matches(&rel_str))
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
pub fn classify_file(path: &Path) -> Option<NodeKind> {
    let ext = path.extension()?.to_str()?;
    match ext {
        // Code
        "rs" | "py" | "js" | "ts" | "go" | "java" | "c" | "cpp" | "h" | "rb" | "cs" | "kt"
        | "scala" | "php" | "swift" | "lua" | "zig" | "ex" | "exs" | "sh" | "bash" | "zsh"
        | "ps1" | "jsx" | "tsx" | "vue" | "svelte" | "m" | "mm" => Some(NodeKind::Code),

        // Documents
        "md" | "txt" | "rst" | "adoc" | "org" => Some(NodeKind::Document),

        // Papers
        "pdf" => Some(NodeKind::Paper),

        // Documents (Office)
        "docx" => Some(NodeKind::Document),
        "xlsx" => Some(NodeKind::Document),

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
