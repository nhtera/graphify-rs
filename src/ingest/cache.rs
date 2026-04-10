//! Incremental processing cache — SHA256 content hashing to skip unchanged files.

use anyhow::Context;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::Path;

/// Incremental cache tracking file content hashes and associated graph data.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IncrementalCache {
    /// Cache format version.
    pub version: u32,
    /// Map from relative file path to cache entry.
    pub files: HashMap<String, CacheEntry>,
}

/// Per-file cache entry with content hash and graph node references.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CacheEntry {
    /// SHA256 hex digest of file contents.
    pub sha256: String,
    /// Primary node ID for this file in the graph.
    pub node_id: String,
    /// All node IDs produced from this file (file node + symbols).
    #[serde(default)]
    pub nodes: Vec<String>,
    /// Edges produced from this file: (source, target, kind).
    #[serde(default)]
    pub edges: Vec<(String, String, String)>,
}

impl IncrementalCache {
    /// Create a new empty cache.
    pub fn new() -> Self {
        Self {
            version: 1,
            files: HashMap::new(),
        }
    }

    /// Load cache from a JSON file. Returns empty cache if file doesn't exist.
    pub fn load(path: &Path) -> anyhow::Result<Self> {
        if !path.exists() {
            return Ok(Self::new());
        }
        let content = std::fs::read_to_string(path)
            .context("Failed to read cache file")?;
        let cache: Self = serde_json::from_str(&content)
            .context("Failed to parse cache file")?;
        Ok(cache)
    }

    /// Save cache to a JSON file.
    pub fn save(&self, path: &Path) -> anyhow::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .context("Failed to create cache directory")?;
        }
        let content = serde_json::to_string_pretty(self)
            .context("Failed to serialize cache")?;
        std::fs::write(path, content)
            .context("Failed to write cache file")?;
        Ok(())
    }

    /// Check if a file is unchanged (hash matches cached value).
    pub fn is_unchanged(&self, rel_path: &str, hash: &str) -> bool {
        self.files
            .get(rel_path)
            .is_some_and(|entry| entry.sha256 == hash)
    }

    /// Update cache entry for a file.
    pub fn update(&mut self, rel_path: &str, hash: &str, node_id: &str) {
        self.files.insert(
            rel_path.to_string(),
            CacheEntry {
                sha256: hash.to_string(),
                node_id: node_id.to_string(),
                nodes: vec![node_id.to_string()],
                edges: Vec::new(),
            },
        );
    }

    /// Find files in cache that no longer exist on disk.
    /// Returns relative paths of deleted files.
    pub fn removed_files(&self, current_files: &[&str]) -> Vec<String> {
        self.files
            .keys()
            .filter(|cached| !current_files.contains(&cached.as_str()))
            .cloned()
            .collect()
    }

    /// Get the node ID for a cached file.
    pub fn node_id(&self, rel_path: &str) -> Option<&str> {
        self.files.get(rel_path).map(|e| e.node_id.as_str())
    }
}

impl Default for IncrementalCache {
    fn default() -> Self {
        Self::new()
    }
}

/// Compute SHA256 hash of file contents. Returns hex-encoded hash string.
/// For markdown files, strips YAML frontmatter before hashing so
/// metadata-only changes don't invalidate the cache.
pub fn hash_file_contents(path: &Path) -> anyhow::Result<String> {
    let content = std::fs::read(path)?;

    let hashable = if is_markdown(path) {
        strip_yaml_frontmatter(&content)
    } else {
        content
    };

    let hash = Sha256::digest(&hashable);
    let hex: String = hash.iter().map(|b| format!("{b:02x}")).collect();
    Ok(hex)
}

/// Check if a path is a markdown file by extension.
fn is_markdown(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| e == "md" || e == "markdown")
        .unwrap_or(false)
}

/// Strip YAML frontmatter (---\n...\n---\n) from content.
/// Returns original content if no valid frontmatter found.
fn strip_yaml_frontmatter(content: &[u8]) -> Vec<u8> {
    let text = match std::str::from_utf8(content) {
        Ok(t) => t,
        Err(_) => return content.to_vec(),
    };

    if !text.starts_with("---") {
        return content.to_vec();
    }

    // Find the closing --- (must be on its own line after the opening).
    if let Some(end_pos) = text[3..].find("\n---") {
        let after = end_pos + 3 + 4; // skip "\n---"
        // Skip optional newline after closing ---.
        let body_start = if text.as_bytes().get(after) == Some(&b'\n') {
            after + 1
        } else {
            after
        };
        text[body_start..].as_bytes().to_vec()
    } else {
        content.to_vec()
    }
}

// ---------------------------------------------------------------------------
// Per-file semantic cache — stores LLM extraction results keyed by content hash.
// ---------------------------------------------------------------------------

/// Per-file semantic cache directory: `{output}/semantic_cache/{hash}.json`.
/// Allows skipping LLM extraction for files whose content hasn't changed.
pub struct SemanticCache {
    cache_dir: std::path::PathBuf,
}

impl SemanticCache {
    /// Create or open a semantic cache at the given directory.
    pub fn new(output_dir: &Path) -> Self {
        let cache_dir = output_dir.join("semantic_cache");
        Self { cache_dir }
    }

    /// Check if a cached extraction result exists for the given content hash.
    pub fn get(&self, content_hash: &str) -> Option<String> {
        let path = self.cache_dir.join(format!("{content_hash}.json"));
        std::fs::read_to_string(path).ok()
    }

    /// Store an extraction result JSON for the given content hash.
    pub fn put(&self, content_hash: &str, json: &str) -> anyhow::Result<()> {
        std::fs::create_dir_all(&self.cache_dir)
            .context("Failed to create semantic cache directory")?;
        let path = self.cache_dir.join(format!("{content_hash}.json"));
        std::fs::write(path, json).context("Failed to write semantic cache entry")?;
        Ok(())
    }

    /// Check if an entry exists without reading it.
    pub fn has(&self, content_hash: &str) -> bool {
        self.cache_dir
            .join(format!("{content_hash}.json"))
            .exists()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn test_cache_new_is_empty() {
        let cache = IncrementalCache::new();
        assert!(cache.files.is_empty());
        assert_eq!(cache.version, 1);
    }

    #[test]
    fn test_cache_update_and_check() {
        let mut cache = IncrementalCache::new();
        cache.update("src/main.rs", "abc123", "src_main_rs");

        assert!(cache.is_unchanged("src/main.rs", "abc123"));
        assert!(!cache.is_unchanged("src/main.rs", "different"));
        assert!(!cache.is_unchanged("nonexistent.rs", "abc123"));
    }

    #[test]
    fn test_cache_removed_files() {
        let mut cache = IncrementalCache::new();
        cache.update("a.rs", "h1", "a_rs");
        cache.update("b.rs", "h2", "b_rs");
        cache.update("c.rs", "h3", "c_rs");

        let current = vec!["a.rs", "c.rs"];
        let removed = cache.removed_files(&current);
        assert_eq!(removed, vec!["b.rs"]);
    }

    #[test]
    fn test_cache_save_and_load() {
        let dir = TempDir::new().unwrap();
        let cache_path = dir.path().join(".graphify_cache.json");

        let mut cache = IncrementalCache::new();
        cache.update("src/main.rs", "abc123", "src_main_rs");
        cache.save(&cache_path).unwrap();

        let loaded = IncrementalCache::load(&cache_path).unwrap();
        assert!(loaded.is_unchanged("src/main.rs", "abc123"));
        assert_eq!(loaded.version, 1);
    }

    #[test]
    fn test_cache_load_nonexistent() {
        let cache = IncrementalCache::load(Path::new("/nonexistent/cache.json")).unwrap();
        assert!(cache.files.is_empty());
    }

    #[test]
    fn test_strip_yaml_frontmatter_basic() {
        let content = b"---\ntitle: \"Test\"\n---\n\nBody content here\n";
        let result = strip_yaml_frontmatter(content);
        assert_eq!(std::str::from_utf8(&result).unwrap(), "\nBody content here\n");
    }

    #[test]
    fn test_strip_yaml_frontmatter_no_frontmatter() {
        let content = b"Just body content\nNo frontmatter\n";
        let result = strip_yaml_frontmatter(content);
        assert_eq!(result, content);
    }

    #[test]
    fn test_strip_yaml_frontmatter_unclosed() {
        let content = b"---\ntitle: \"Test\"\nNo closing marker\n";
        let result = strip_yaml_frontmatter(content);
        assert_eq!(result, content, "unclosed frontmatter returns original");
    }

    #[test]
    fn test_is_markdown() {
        assert!(is_markdown(Path::new("README.md")));
        assert!(is_markdown(Path::new("doc.markdown")));
        assert!(!is_markdown(Path::new("main.rs")));
        assert!(!is_markdown(Path::new("data.json")));
    }

    #[test]
    fn test_hash_file_contents_strips_frontmatter() {
        let dir = TempDir::new().unwrap();

        // Two files with same body but different frontmatter.
        let md1 = dir.path().join("a.md");
        let md2 = dir.path().join("b.md");
        std::fs::write(&md1, "---\nv: 1\n---\n\nBody\n").unwrap();
        std::fs::write(&md2, "---\nv: 2\n---\n\nBody\n").unwrap();

        let hash1 = hash_file_contents(&md1).unwrap();
        let hash2 = hash_file_contents(&md2).unwrap();
        assert_eq!(hash1, hash2, "same body with different frontmatter should hash equal");

        // A non-markdown file hashes including all content.
        let rs_file = dir.path().join("main.rs");
        std::fs::write(&rs_file, "fn main() {}").unwrap();
        let _hash3 = hash_file_contents(&rs_file).unwrap();
    }
}
