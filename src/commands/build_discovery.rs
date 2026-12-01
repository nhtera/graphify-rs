//! File discovery, classification, sensitive file filtering, and paper detection
//! for the build pipeline.

use crate::graph::NodeKind;
use anyhow::Context;
use glob::Pattern;
use regex::Regex;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use walkdir::WalkDir;

/// Structural patterns for sensitive file detection — safe to match against full paths.
/// These patterns target file extensions and specific filenames, not generic keywords.
static SENSITIVE_PATH_PATTERNS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [
        // Pattern 1: .env files
        r"(?i)(^|[\\/])\.env(rc|\..+)?$",
        // Pattern 2: Key/cert extensions
        r"(?i)\.(pem|key|p12|pfx|cert|crt|der|p8|jks)$",
        // Pattern 4: SSH keys
        r"(^|[\\/])id_(rsa|dsa|ecdsa|ed25519)(\.pub)?$",
        // Pattern 5: Auth dotfiles
        r"(^|[\\/])\.?(netrc|pgpass|htpasswd)$",
        // Pattern 6: Cloud credentials
        r"(?i)(aws_credentials|gcloud_credentials|service[\._]account)",
    ]
    .iter()
    .map(|p| Regex::new(p).expect("valid regex"))
    .collect()
});

/// Compiled regex patterns for academic paper signal detection (case-insensitive).
static PAPER_SIGNALS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [
        r"(?i)\barxiv\b",
        r"(?i)\bdoi\s*:",
        r"(?i)\babstract\b",
        r"(?i)\bproceedings\b",
        r"(?i)\bjournal\b",
        r"(?i)\bpreprint\b",
        r"\\cite\{",
        r"\[\d{1,3}\]",           // numbered citations [1], [23]
        r"(?i)eq\.\s*\d+",       // equation refs eq. 1
        r"(?i)equation\s+\d+",
        r"\d{4}\.\d{4,5}",       // arXiv ID pattern
        r"(?i)\bwe propose\b",
        r"(?i)\bliterature\b",
    ]
    .iter()
    .map(|p| Regex::new(p).expect("valid regex"))
    .collect()
});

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
    "graphify-out",
];

/// Recursively discover and classify files in a directory.
/// When `follow_symlinks` is true, symbolic links are followed with cycle detection.
pub fn discover_files(root: &Path, follow_symlinks: bool) -> anyhow::Result<Vec<(PathBuf, NodeKind)>> {
    let mut files = Vec::new();
    let ignore_patterns = load_ignore_patterns(root);
    let mut visited = HashSet::new();

    for entry in WalkDir::new(root)
        .follow_links(follow_symlinks)
        .into_iter()
        .filter_entry(|e| !should_skip_dir(e))
    {
        let entry = entry.context("Failed to read directory entry")?;

        if !entry.file_type().is_file() {
            continue;
        }

        let path = entry.path();

        // Cycle detection when following symlinks.
        if follow_symlinks {
            if let Ok(canonical) = path.canonicalize() {
                if !visited.insert(canonical) {
                    tracing::warn!("Symlink cycle detected, skipping: {}", path.display());
                    continue;
                }
            }
        }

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

/// Load ignore patterns from ignore files — project root + ancestor directories.
/// Uses `.graphifyignore` if it exists at the project root; otherwise falls back to `.gitignore`.
/// The same filename is used consistently at every directory level during the ancestor walk.
/// Walks up from root until `.git` boundary or filesystem root.
fn load_ignore_patterns(root: &Path) -> Vec<Pattern> {
    // Determine which ignore file to use based on project root.
    let ignore_filename = if root.join(".graphifyignore").exists() {
        ".graphifyignore"
    } else {
        ".gitignore"
    };

    tracing::debug!("Using ignore file: {}", ignore_filename);

    let mut raw_patterns = Vec::new();

    // Load from project root first.
    if let Ok(content) = std::fs::read_to_string(root.join(ignore_filename)) {
        raw_patterns.extend(parse_ignore_lines(&content));
    }

    // Walk up ancestors until .git or filesystem root.
    let mut dir = root.parent();
    while let Some(parent) = dir {
        if let Ok(content) = std::fs::read_to_string(parent.join(ignore_filename)) {
            raw_patterns.extend(parse_ignore_lines(&content));
        }
        // Stop at .git boundary (monorepo root).
        if parent.join(".git").exists() {
            break;
        }
        dir = parent.parent();
    }

    raw_patterns
        .into_iter()
        .filter_map(|line| {
            Pattern::new(&line)
                .map_err(|e| tracing::warn!("Invalid ignore pattern '{line}': {e}"))
                .ok()
        })
        .collect()
}

/// Parse non-empty, non-comment lines from a .graphifyignore file.
fn parse_ignore_lines(content: &str) -> Vec<String> {
    content
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| line.to_string())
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
pub(crate) fn should_skip_dir(entry: &walkdir::DirEntry) -> bool {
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
        "rs" | "py" | "js" | "ts" | "go" | "java" | "c" | "cpp" | "cc" | "cxx" | "h" | "hpp"
        | "rb" | "cs" | "kt" | "kts" | "scala" | "php" | "swift" | "lua" | "toc" | "zig" | "ex"
        | "exs" | "sh" | "bash" | "zsh" | "ps1" | "jsx" | "tsx" | "vue" | "svelte" | "m" | "mm"
        | "jl" | "tf" | "hcl" | "dart" => Some(NodeKind::Code),

        // Documents
        "md" | "txt" | "rst" | "adoc" | "org" => Some(NodeKind::Document),

        // Papers
        "pdf" => Some(NodeKind::Paper),

        // Documents (Office)
        "docx" => Some(NodeKind::Document),
        "xlsx" => Some(NodeKind::Document),

        // Images
        "png" | "jpg" | "jpeg" | "gif" | "svg" | "webp" => Some(NodeKind::Image),

        // Video/Audio — runtime-detected (requires whisper on PATH for transcription)
        "mp4" | "mov" | "webm" | "mkv" | "avi" | "m4v" | "mp3" | "wav" | "m4a" | "ogg" => {
            Some(NodeKind::Document)
        }

        // Skip unknown extensions
        _ => None,
    }
}

/// Check if a file is sensitive and should be skipped.
/// Structural patterns (extensions, specific filenames) are matched against both
/// filename and full path. Keyword patterns use stem-level matching with compound
/// identifier exclusion to avoid false positives on code files.
fn is_sensitive(path: &Path) -> bool {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let full = path.to_string_lossy();
    // Structural patterns: safe to match against full path.
    if SENSITIVE_PATH_PATTERNS
        .iter()
        .any(|pat| pat.is_match(name) || pat.is_match(&full))
    {
        return true;
    }
    // Keyword matching: check if any credential keyword appears as a
    // standalone segment in the filename stem (stripped of extension).
    // Split the stem on common delimiters and check each segment.
    // "my-secret-config" → segments: ["my", "secret", "config"] → "secret" matches → SENSITIVE
    // "token_tracker"    → segments: ["token", "tracker"]       → "token" matches → SENSITIVE?
    //
    // To distinguish credential files from code files:
    // - Credential files: the keyword IS the purpose (secret.json, api_token, my-password.txt)
    // - Code files: the keyword describes what the code HANDLES (token_tracker.rs, password_validator.rs)
    //
    // Heuristic: if the file has a code extension (.rs, .py, .js, .ts, .go, .java, etc.),
    // skip keyword matching entirely — code files are never credential files.
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    let is_code_ext = matches!(
        ext,
        "rs" | "py" | "js" | "ts" | "jsx" | "tsx" | "go" | "java" | "c" | "cpp" | "cc"
            | "h" | "hpp" | "rb" | "cs" | "kt" | "scala" | "php" | "swift" | "lua"
            | "zig" | "ex" | "exs" | "sh" | "bash" | "ps1" | "vue" | "svelte"
            | "m" | "mm" | "jl" | "tf" | "hcl" | "dart" | "md" | "rst" | "adoc"
    );
    if is_code_ext {
        return false;
    }
    // For non-code files, check if any stem segment matches a credential keyword,
    // or if the full stem contains "private_key" (compound keyword).
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let lower_stem = stem.to_lowercase();
    if lower_stem.contains("private_key") {
        return true;
    }
    stem.split(|c: char| c == '-' || c == '_' || c == '.')
        .any(|segment| {
            matches!(
                segment.to_lowercase().as_str(),
                "credential" | "credentials"
                    | "secret" | "secrets"
                    | "passwd"
                    | "password" | "passwords"
                    | "token" | "tokens"
            )
        })
}

/// Count academic paper signals in the first 3000 characters of content.
pub fn detect_paper_signals(content: &str) -> usize {
    let sample = content.get(..3000).unwrap_or(content);
    PAPER_SIGNALS.iter().filter(|pat| pat.is_match(sample)).count()
}

/// Returns true if content has ≥3 academic paper signals.
pub fn is_paper(content: &str) -> bool {
    detect_paper_signals(content) >= 3
}

/// Convert DOCX/XLSX files to markdown sidecars for the LLM extraction pipeline.
/// Writes converted files to `{output}/converted/{stem}.md`.
pub fn convert_office_files(
    files: &[(PathBuf, NodeKind)],
    output_dir: &Path,
) -> Vec<(PathBuf, NodeKind)> {
    let converted_dir = output_dir.join("converted");
    let mut extra_files = Vec::new();

    for (path, _kind) in files {
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        let text = match ext {
            "docx" => crate::ingest::docx::extract_docx_text(path).ok(),
            "xlsx" => crate::ingest::xlsx::extract_xlsx_text(path).ok(),
            _ => None,
        };

        if let Some(text) = text {
            if !text.trim().is_empty() {
                if std::fs::create_dir_all(&converted_dir).is_err() {
                    continue;
                }
                let stem = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("file");
                let md_path = converted_dir.join(format!("{stem}.md"));
                let content = format!(
                    "---\nsource_file: \"{}\"\nconverted_from: \"{ext}\"\n---\n\n{text}\n",
                    path.display()
                );
                if std::fs::write(&md_path, content).is_ok() {
                    extra_files.push((md_path, NodeKind::Document));
                }
            }
        }
    }

    extra_files
}

/// Corpus health warning — emitted when the corpus size is unusual.
#[derive(Debug, Clone, PartialEq)]
pub struct CorpusHealthWarning {
    pub message: String,
}

/// Check corpus health based on file count and total word count.
/// Returns warnings for unusually small or large corpora.
pub fn check_corpus_health(files: &[(PathBuf, NodeKind)]) -> Vec<CorpusHealthWarning> {
    let mut warnings = Vec::new();

    if files.len() < 3 {
        warnings.push(CorpusHealthWarning {
            message: format!(
                "Very few files ({}). Graph may be sparse.",
                files.len()
            ),
        });
    }

    // Estimate total word count from readable text files.
    let total_words: usize = files
        .iter()
        .filter_map(|(path, _)| std::fs::read_to_string(path).ok())
        .map(|content| content.split_whitespace().count())
        .sum();

    if total_words < 50_000 && total_words > 0 {
        warnings.push(CorpusHealthWarning {
            message: format!(
                "Small corpus (~{total_words} words). Graph may not add much value over reading the files directly."
            ),
        });
    }

    if total_words > 500_000 {
        warnings.push(CorpusHealthWarning {
            message: format!(
                "Large corpus (~{total_words} words). Consider filtering with .graphifyignore to reduce token cost."
            ),
        });
    }

    for w in &warnings {
        tracing::warn!("Corpus health: {}", w.message);
    }

    warnings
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
        assert!(is_sensitive(Path::new(".envrc")));
        assert!(is_sensitive(Path::new(".env.local")));
        assert!(is_sensitive(Path::new(".env.production")));
        assert!(is_sensitive(Path::new(".env.staging")));
        assert!(is_sensitive(Path::new("id_rsa")));
        assert!(is_sensitive(Path::new("id_rsa.pub")));
        assert!(is_sensitive(Path::new("id_dsa")));
        assert!(is_sensitive(Path::new("id_ecdsa")));
        assert!(is_sensitive(Path::new("id_ed25519")));
        assert!(is_sensitive(Path::new("server.pem")));
        assert!(is_sensitive(Path::new("cert.crt")));
        assert!(is_sensitive(Path::new("key.der")));
        assert!(is_sensitive(Path::new("store.p8")));
        assert!(is_sensitive(Path::new("my-secret-config.toml")));
        assert!(is_sensitive(Path::new("my-password.txt")));
        assert!(is_sensitive(Path::new("private_key.json")));
        assert!(is_sensitive(Path::new(".netrc")));
        assert!(is_sensitive(Path::new(".pgpass")));
        assert!(is_sensitive(Path::new(".htpasswd")));
        assert!(is_sensitive(Path::new("pgpass")));
        assert!(is_sensitive(Path::new("htpasswd")));
        assert!(is_sensitive(Path::new("aws_credentials")));
        assert!(is_sensitive(Path::new("gcloud_credentials.json")));
        assert!(is_sensitive(Path::new("service_account.json")));
        assert!(is_sensitive(Path::new("service.account.key")));
    }

    #[test]
    fn test_not_sensitive() {
        assert!(!is_sensitive(Path::new("main.rs")));
        assert!(!is_sensitive(Path::new("README.md")));
        assert!(!is_sensitive(Path::new("config.toml")));
        assert!(!is_sensitive(Path::new("Cargo.lock")));
    }

    #[test]
    fn test_sensitive_full_path() {
        // Full-path scanning catches sensitive files in nested directories
        // via structural patterns (env files, key extensions, cloud credentials).
        assert!(is_sensitive(Path::new("config/.env.production")));
        assert!(is_sensitive(Path::new("infra/aws_credentials")));
        assert!(is_sensitive(Path::new("certs/server.pem")));
        assert!(is_sensitive(Path::new("deep/nested/path/.envrc")));
        assert!(is_sensitive(Path::new("keys/id_rsa")));
    }

    #[test]
    fn test_sensitive_no_false_positives_on_code_files() {
        // Code files are never flagged by keyword patterns, even if their names
        // contain credential keywords — they handle credentials, not store them.
        assert!(!is_sensitive(Path::new("src/llm/token_tracker.rs")));
        assert!(!is_sensitive(Path::new("src/utils/tokenizer.rs")));
        assert!(!is_sensitive(Path::new("src/report/token_cost.rs")));
        assert!(!is_sensitive(Path::new("src/auth/password_validator.rs")));
        assert!(!is_sensitive(Path::new("docs/authentication-tokens.md")));
        assert!(!is_sensitive(Path::new("tokens/refresh.rs")));
        assert!(!is_sensitive(Path::new("src/secret_manager.py")));
        // Non-code files with credential keywords ARE flagged.
        assert!(is_sensitive(Path::new("my-secret-config.toml")));
        assert!(is_sensitive(Path::new("private_key.json")));
        assert!(is_sensitive(Path::new("api-token.yaml")));
        assert!(is_sensitive(Path::new("password.txt")));
    }

    #[test]
    fn test_paper_detection_academic_text() {
        let academic = "This is an arxiv preprint. doi: 10.1234/test \
            We review the literature and propose a new method. \
            See equation 1 and [1] for details.";
        assert!(is_paper(academic), "academic text should be detected as paper");
        assert!(detect_paper_signals(academic) >= 3);
    }

    #[test]
    fn test_paper_detection_code_file() {
        let code = "fn main() {\n    println!(\"hello world\");\n}\n\
            // This is a normal code file with abstract method\n";
        // Should have at most 1 signal ("abstract")
        assert!(!is_paper(code), "code file should not be detected as paper");
    }

    #[test]
    fn test_paper_detection_threshold() {
        // Exactly 2 signals — below threshold
        let borderline = "This mentions arxiv and has a doi: reference.";
        assert!(!is_paper(borderline), "2 signals should not trigger paper detection");
    }

    #[test]
    fn test_gitignore_fallback() {
        // No .graphifyignore present — should fall back to .gitignore patterns.
        let tmp = tempfile::tempdir().expect("tempdir");
        let root = tmp.path();

        // Write a .gitignore that ignores files inside an ignored_dir/
        std::fs::write(root.join(".gitignore"), "ignored_dir/*\n").unwrap();

        // Create a file inside ignored_dir/ and one outside.
        let ignored = root.join("ignored_dir");
        std::fs::create_dir_all(&ignored).unwrap();
        std::fs::write(ignored.join("lib.rs"), "// should be ignored").unwrap();
        std::fs::write(root.join("main.rs"), "fn main() {}").unwrap();

        let patterns = load_ignore_patterns(root);
        assert!(!patterns.is_empty(), "should load patterns from .gitignore");

        let ignored_file = ignored.join("lib.rs");
        assert!(
            matches_ignore_pattern(&ignored_file, root, &patterns),
            "ignored_dir/lib.rs should be ignored via .gitignore fallback"
        );

        let main_file = root.join("main.rs");
        assert!(
            !matches_ignore_pattern(&main_file, root, &patterns),
            "main.rs should NOT be ignored"
        );
    }

    #[test]
    fn test_graphifyignore_takes_precedence() {
        // Both .graphifyignore and .gitignore present — only .graphifyignore patterns apply.
        let tmp = tempfile::tempdir().expect("tempdir");
        let root = tmp.path();

        // .graphifyignore ignores gen/*, .gitignore ignores src_other/*
        std::fs::write(root.join(".graphifyignore"), "gen/*\n").unwrap();
        std::fs::write(root.join(".gitignore"), "src_other/*\n").unwrap();

        // Create files in both directories.
        let gen_dir = root.join("gen");
        let other_dir = root.join("src_other");
        std::fs::create_dir_all(&gen_dir).unwrap();
        std::fs::create_dir_all(&other_dir).unwrap();
        std::fs::write(gen_dir.join("output.rs"), "// generated").unwrap();
        std::fs::write(other_dir.join("lib.rs"), "// other").unwrap();
        std::fs::write(root.join("main.rs"), "fn main() {}").unwrap();

        let patterns = load_ignore_patterns(root);
        assert!(!patterns.is_empty(), "should load patterns from .graphifyignore");

        // gen/ must be ignored (from .graphifyignore)
        let gen_file = gen_dir.join("output.rs");
        assert!(
            matches_ignore_pattern(&gen_file, root, &patterns),
            "gen/output.rs should be ignored via .graphifyignore"
        );

        // src_other/ must NOT be ignored (.gitignore should not be consulted)
        let other_file = other_dir.join("lib.rs");
        assert!(
            !matches_ignore_pattern(&other_file, root, &patterns),
            "src_other/lib.rs should NOT be ignored when .graphifyignore takes precedence"
        );
    }
}
