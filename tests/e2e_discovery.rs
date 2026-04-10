//! E2E tests for file discovery, classification, and directory filtering.

mod common;

use graphify_rs::commands::build_discovery::{discover_files, check_corpus_health};
use graphify_rs::graph::NodeKind;
use std::fs;
use tempfile::TempDir;

/// Helper: create a non-hidden project dir inside TempDir, write a file, and run discover_files.
fn discover_with_file(dir: &TempDir, filename: &str) -> Vec<(std::path::PathBuf, NodeKind)> {
    let project = dir.path().join("project");
    fs::create_dir_all(&project).unwrap();
    fs::write(project.join(filename), "content").unwrap();
    discover_files(&project, false).unwrap()
}

// --- File type classification ---

#[test]
fn test_discover_rust_files() {
    let dir = TempDir::new().unwrap();
    let results = discover_with_file(&dir, "main.rs");
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].1, NodeKind::Code);
}

#[test]
fn test_discover_python_files() {
    let dir = TempDir::new().unwrap();
    let results = discover_with_file(&dir, "app.py");
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].1, NodeKind::Code);
}

#[test]
fn test_discover_typescript_files() {
    let dir = TempDir::new().unwrap();
    let project = dir.path().join("project");
    fs::create_dir_all(&project).unwrap();
    fs::write(project.join("index.ts"), "content").unwrap();
    fs::write(project.join("component.tsx"), "content").unwrap();
    let results = discover_files(&project, false).unwrap();
    assert_eq!(results.len(), 2);
    assert!(results.iter().all(|(_, kind)| *kind == NodeKind::Code));
}

#[test]
fn test_discover_javascript_files() {
    let dir = TempDir::new().unwrap();
    let project = dir.path().join("project");
    fs::create_dir_all(&project).unwrap();
    fs::write(project.join("app.js"), "content").unwrap();
    fs::write(project.join("component.jsx"), "content").unwrap();
    let results = discover_files(&project, false).unwrap();
    assert_eq!(results.len(), 2);
    assert!(results.iter().all(|(_, kind)| *kind == NodeKind::Code));
}

#[test]
fn test_discover_go_files() {
    let dir = TempDir::new().unwrap();
    let results = discover_with_file(&dir, "main.go");
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].1, NodeKind::Code);
}

#[test]
fn test_discover_markdown_as_document() {
    let dir = TempDir::new().unwrap();
    let results = discover_with_file(&dir, "README.md");
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].1, NodeKind::Document);
}

#[test]
fn test_discover_txt_as_document() {
    let dir = TempDir::new().unwrap();
    let results = discover_with_file(&dir, "notes.txt");
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].1, NodeKind::Document);
}

#[test]
fn test_discover_pdf_as_paper() {
    let dir = TempDir::new().unwrap();
    let results = discover_with_file(&dir, "paper.pdf");
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].1, NodeKind::Paper);
}

#[test]
fn test_discover_images() {
    let dir = TempDir::new().unwrap();
    let project = dir.path().join("project");
    fs::create_dir_all(&project).unwrap();
    fs::write(project.join("photo.png"), "img").unwrap();
    fs::write(project.join("icon.jpg"), "img").unwrap();
    fs::write(project.join("logo.svg"), "img").unwrap();
    let results = discover_files(&project, false).unwrap();
    assert_eq!(results.len(), 3);
    assert!(results.iter().all(|(_, kind)| *kind == NodeKind::Image));
}

// --- Filtering ---

#[test]
fn test_discover_skips_unknown_ext() {
    let dir = TempDir::new().unwrap();
    let project = dir.path().join("project");
    fs::create_dir_all(&project).unwrap();
    fs::write(project.join("data.csv"), "a,b").unwrap();
    fs::write(project.join("file.xyz"), "data").unwrap();
    fs::write(project.join("main.rs"), "fn main(){}").unwrap();
    let results = discover_files(&project, false).unwrap();
    // Only main.rs should be discovered
    assert_eq!(results.len(), 1);
    assert!(results[0].0.ends_with("main.rs"));
}

#[test]
fn test_discover_skips_sensitive_env() {
    let dir = TempDir::new().unwrap();
    let project = dir.path().join("project");
    fs::create_dir_all(&project).unwrap();
    fs::write(project.join(".env"), "SECRET=abc").unwrap();
    fs::write(project.join("main.rs"), "fn main(){}").unwrap();
    let results = discover_files(&project, false).unwrap();
    assert_eq!(results.len(), 1);
    assert!(!results.iter().any(|(p, _)| p.ends_with(".env")));
}

#[test]
fn test_discover_skips_sensitive_keys() {
    let dir = TempDir::new().unwrap();
    let project = dir.path().join("project");
    fs::create_dir_all(&project).unwrap();
    fs::write(project.join("id_rsa"), "key").unwrap();
    fs::write(project.join("server.pem"), "cert").unwrap();
    fs::write(project.join("main.rs"), "fn main(){}").unwrap();
    let results = discover_files(&project, false).unwrap();
    assert_eq!(results.len(), 1);
    assert!(results[0].0.ends_with("main.rs"));
}

#[test]
fn test_discover_skips_node_modules() {
    let dir = TempDir::new().unwrap();
    let project = dir.path().join("project");
    fs::create_dir_all(&project).unwrap();
    let nm = project.join("node_modules");
    fs::create_dir_all(&nm).unwrap();
    fs::write(nm.join("dep.js"), "module").unwrap();
    fs::write(project.join("app.js"), "app").unwrap();
    let results = discover_files(&project, false).unwrap();
    assert_eq!(results.len(), 1);
    assert!(results[0].0.ends_with("app.js"));
}

#[test]
fn test_discover_skips_git_dir() {
    let dir = TempDir::new().unwrap();
    let project = dir.path().join("project");
    fs::create_dir_all(&project).unwrap();
    let git = project.join(".git");
    fs::create_dir_all(&git).unwrap();
    fs::write(git.join("config.rs"), "git internals").unwrap();
    fs::write(project.join("main.rs"), "fn main(){}").unwrap();
    let results = discover_files(&project, false).unwrap();
    assert_eq!(results.len(), 1);
    assert!(results[0].0.ends_with("main.rs"));
}

#[test]
fn test_discover_skips_target_dir() {
    let dir = TempDir::new().unwrap();
    let project = dir.path().join("project");
    fs::create_dir_all(&project).unwrap();
    let target = project.join("target");
    fs::create_dir_all(&target).unwrap();
    fs::write(target.join("output.rs"), "compiled").unwrap();
    fs::write(project.join("lib.rs"), "pub fn x(){}").unwrap();
    let results = discover_files(&project, false).unwrap();
    assert_eq!(results.len(), 1);
    assert!(results[0].0.ends_with("lib.rs"));
}

#[test]
fn test_discover_empty_dir() {
    let dir = TempDir::new().unwrap();
    let project = dir.path().join("project");
    fs::create_dir_all(&project).unwrap();
    let results = discover_files(&project, false).unwrap();
    assert!(results.is_empty());
}

#[test]
fn test_discover_nested_dirs() {
    let dir = TempDir::new().unwrap();
    let project = dir.path().join("project");
    let sub = project.join("src").join("utils");
    fs::create_dir_all(&sub).unwrap();
    fs::write(sub.join("helper.rs"), "fn help(){}").unwrap();
    fs::write(project.join("main.rs"), "fn main(){}").unwrap();
    let results = discover_files(&project, false).unwrap();
    assert_eq!(results.len(), 2);
}

#[test]
fn test_discover_graphifyignore() {
    let dir = TempDir::new().unwrap();
    let project = dir.path().join("project");
    fs::create_dir_all(&project).unwrap();

    // Create source files.
    fs::write(project.join("main.rs"), "fn main(){}").unwrap();
    fs::write(project.join("lib.rs"), "pub fn lib(){}").unwrap();
    fs::write(project.join("generated.rs"), "// auto-gen").unwrap();
    let vendor = project.join("vendor");
    fs::create_dir_all(&vendor).unwrap();
    fs::write(vendor.join("dep.rs"), "fn dep(){}").unwrap();

    // Create .graphifyignore that excludes vendor/ and generated.rs.
    fs::write(
        project.join(".graphifyignore"),
        "vendor/*.rs\ngenerated.rs\n# This is a comment\n",
    )
    .unwrap();

    let results = discover_files(&project, false).unwrap();
    let names: Vec<&str> = results
        .iter()
        .filter_map(|(p, _)| p.file_name().and_then(|n| n.to_str()))
        .collect();

    assert!(names.contains(&"main.rs"), "main.rs should be discovered");
    assert!(names.contains(&"lib.rs"), "lib.rs should be discovered");
    assert!(
        !names.contains(&"generated.rs"),
        "generated.rs should be ignored by .graphifyignore"
    );
    assert!(
        !names.contains(&"dep.rs"),
        "vendor/dep.rs should be ignored by .graphifyignore"
    );
}

#[test]
fn test_discover_skips_sensitive_envrc() {
    let dir = TempDir::new().unwrap();
    let project = dir.path().join("project");
    fs::create_dir_all(&project).unwrap();
    fs::write(project.join(".envrc"), "export KEY=val").unwrap();
    fs::write(project.join(".env.staging"), "DB=x").unwrap();
    fs::write(project.join("main.rs"), "fn main(){}").unwrap();
    let results = discover_files(&project, false).unwrap();
    assert_eq!(results.len(), 1, "only main.rs should be discovered");
    assert!(results[0].0.ends_with("main.rs"));
}

#[test]
fn test_discover_skips_sensitive_ssh_keys() {
    let dir = TempDir::new().unwrap();
    let project = dir.path().join("project");
    fs::create_dir_all(&project).unwrap();
    fs::write(project.join("id_dsa"), "key").unwrap();
    fs::write(project.join("id_ecdsa"), "key").unwrap();
    fs::write(project.join("id_ed25519.pub"), "pubkey").unwrap();
    fs::write(project.join("main.rs"), "fn main(){}").unwrap();
    let results = discover_files(&project, false).unwrap();
    assert_eq!(results.len(), 1);
    assert!(results[0].0.ends_with("main.rs"));
}

#[test]
fn test_discover_skips_auth_dotfiles() {
    let dir = TempDir::new().unwrap();
    let project = dir.path().join("project");
    fs::create_dir_all(&project).unwrap();
    fs::write(project.join(".pgpass"), "host:port:db:user:pass").unwrap();
    fs::write(project.join(".htpasswd"), "user:hash").unwrap();
    fs::write(project.join("main.rs"), "fn main(){}").unwrap();
    let results = discover_files(&project, false).unwrap();
    assert_eq!(results.len(), 1);
    assert!(results[0].0.ends_with("main.rs"));
}

#[test]
fn test_discover_skips_cloud_credentials() {
    let dir = TempDir::new().unwrap();
    let project = dir.path().join("project");
    fs::create_dir_all(&project).unwrap();
    fs::write(project.join("aws_credentials"), "key=val").unwrap();
    fs::write(project.join("service_account.json"), "{}").unwrap();
    fs::write(project.join("main.rs"), "fn main(){}").unwrap();
    let results = discover_files(&project, false).unwrap();
    assert_eq!(results.len(), 1);
    assert!(results[0].0.ends_with("main.rs"));
}

// --- Paper detection ---

#[test]
fn test_paper_detection_api() {
    use graphify_rs::commands::build_discovery::{detect_paper_signals, is_paper};

    let academic = "We propose a novel approach. This arxiv preprint reviews the literature. \
        doi: 10.1234/test. See [1] for the abstract.";
    assert!(detect_paper_signals(academic) >= 3);
    assert!(is_paper(academic));

    let code = "fn main() { println!(\"hello\"); }";
    assert!(!is_paper(code));
}

#[test]
fn test_discover_symlinks_not_followed() {
    let dir = TempDir::new().unwrap();
    let project = dir.path().join("project");
    fs::create_dir_all(&project).unwrap();
    let target_dir = TempDir::new().unwrap();
    let target_project = target_dir.path().join("target_project");
    fs::create_dir_all(&target_project).unwrap();
    fs::write(target_project.join("secret.rs"), "fn x(){}").unwrap();

    // Create symlink to another directory
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&target_project, project.join("linked")).unwrap();
    }

    fs::write(project.join("main.rs"), "fn main(){}").unwrap();
    let results = discover_files(&project, false).unwrap();

    // Should only find main.rs, not files through symlink
    // (follow_links=false in WalkDir)
    #[cfg(unix)]
    assert_eq!(results.len(), 1);
}

#[test]
fn test_discover_follows_symlinks_when_enabled() {
    let dir = TempDir::new().unwrap();
    let project = dir.path().join("project");
    fs::create_dir_all(&project).unwrap();
    let target_dir = TempDir::new().unwrap();
    let target_project = target_dir.path().join("target_project");
    fs::create_dir_all(&target_project).unwrap();
    fs::write(target_project.join("linked.rs"), "fn x(){}").unwrap();

    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&target_project, project.join("linked")).unwrap();
    }

    fs::write(project.join("main.rs"), "fn main(){}").unwrap();
    // With follow_symlinks=true, should find both main.rs and linked.rs
    let results = discover_files(&project, true).unwrap();
    #[cfg(unix)]
    assert_eq!(results.len(), 2, "should follow symlink and find linked.rs");
}

#[test]
fn test_discover_corpus_health_warning() {
    let dir = TempDir::new().unwrap();
    let project = dir.path().join("project");
    fs::create_dir_all(&project).unwrap();

    // Very few files — should warn about sparse graph
    fs::write(project.join("tiny.rs"), "fn main() {}").unwrap();
    let files = discover_files(&project, false).unwrap();
    let warnings = check_corpus_health(&files);
    assert!(
        warnings.iter().any(|w| w.message.contains("Very few files")),
        "expected warning for < 3 files, got: {warnings:?}"
    );

    // Small word count — should warn about small corpus
    assert!(
        warnings.iter().any(|w| w.message.contains("Small corpus")),
        "expected warning for small word count, got: {warnings:?}"
    );
}
