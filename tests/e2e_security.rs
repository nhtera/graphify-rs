//! E2E tests for security — sensitive file filtering, future URL/path validation.

mod common;

use assert_cmd::Command;
use graphify_rs::commands::build_discovery::discover_files;
use std::fs;
use tempfile::TempDir;

fn cmd() -> Command {
    Command::cargo_bin(common::bin_name()).expect("binary exists")
}

/// Helper: create temp dir with one safe file + one test file, run discover_files.
fn discover_with_sensitive(sensitive_filename: &str) -> bool {
    let dir = TempDir::new().unwrap();
    fs::write(dir.path().join("main.rs"), "fn main(){}").unwrap();
    fs::write(dir.path().join(sensitive_filename), "sensitive").unwrap();
    let results = discover_files(dir.path(), false).unwrap();
    results.iter().any(|(p, _)| {
        p.file_name()
            .and_then(|n| n.to_str())
            .map_or(false, |n| n == sensitive_filename)
    })
}

// --- Exact match sensitive files ---

#[test]
fn test_filter_env_file() {
    assert!(!discover_with_sensitive(".env"), ".env should be filtered");
}

#[test]
fn test_filter_env_local() {
    assert!(
        !discover_with_sensitive(".env.local"),
        ".env.local should be filtered"
    );
}

#[test]
fn test_filter_env_production() {
    assert!(
        !discover_with_sensitive(".env.production"),
        ".env.production should be filtered"
    );
}

#[test]
fn test_filter_ssh_keys() {
    assert!(
        !discover_with_sensitive("id_rsa"),
        "id_rsa should be filtered"
    );
    assert!(
        !discover_with_sensitive("id_ed25519"),
        "id_ed25519 should be filtered"
    );
}

// --- Extension-based sensitive files ---

#[test]
fn test_filter_pem_certs() {
    assert!(
        !discover_with_sensitive("server.pem"),
        ".pem should be filtered"
    );
}

#[test]
fn test_filter_p12_keystore() {
    assert!(
        !discover_with_sensitive("cert.p12"),
        ".p12 should be filtered"
    );
    assert!(
        !discover_with_sensitive("store.pfx"),
        ".pfx should be filtered"
    );
    assert!(
        !discover_with_sensitive("keystore.jks"),
        ".jks should be filtered"
    );
}

#[test]
fn test_filter_netrc() {
    assert!(
        !discover_with_sensitive(".netrc"),
        ".netrc should be filtered"
    );
}

#[test]
fn test_filter_credentials_json() {
    assert!(
        !discover_with_sensitive("credentials.json"),
        "credentials.json should be filtered"
    );
}

// --- Pattern-based sensitive files ---

#[test]
fn test_filter_secret_in_name() {
    assert!(
        !discover_with_sensitive("my-secret-config.toml"),
        "files with 'secret' in name should be filtered"
    );
}

#[test]
fn test_filter_credential_in_name() {
    assert!(
        !discover_with_sensitive("db-credential.yaml"),
        "files with 'credential' in name should be filtered"
    );
}

// --- Non-sensitive files pass through ---

#[test]
fn test_non_sensitive_normal_files() {
    let dir = TempDir::new().unwrap();
    let project = dir.path().join("project");
    fs::create_dir_all(&project).unwrap();
    fs::write(project.join("main.rs"), "fn main(){}").unwrap();
    fs::write(project.join("README.md"), "# Hello").unwrap();
    fs::write(project.join("app.py"), "def x(): pass").unwrap();
    let results = discover_files(&project, false).unwrap();
    assert_eq!(results.len(), 3);
}

// --- Build-level integration (binary) ---

#[test]
fn test_build_excludes_sensitive_from_graph() {
    let dir = TempDir::new().unwrap();
    let project = dir.path().join("project");
    fs::create_dir_all(&project).unwrap();
    fs::write(project.join("main.rs"), "fn main(){}").unwrap();
    fs::write(project.join(".env"), "SECRET=x").unwrap();
    fs::write(project.join("id_rsa"), "key").unwrap();
    fs::write(project.join("server.pem"), "cert").unwrap();
    let output_dir = dir.path().join("output");

    cmd()
        .args([
            "build",
            project.to_str().unwrap(),
            "-o",
            output_dir.to_str().unwrap(),
        ])
        .assert()
        .success();

    let content = fs::read_to_string(output_dir.join("graph.json")).unwrap();
    let val: serde_json::Value = serde_json::from_str(&content).unwrap();
    let nodes = val["nodes"].as_array().unwrap();
    // main.rs file node + fn main symbol node from AST parser, but no sensitive files
    assert!(
        nodes.iter().all(|n| {
            let id = n["id"].as_str().unwrap_or("");
            !id.contains("env") && !id.contains("id_rsa") && !id.contains("pem")
        }),
        "sensitive file nodes should not appear in graph"
    );
    assert!(
        nodes.iter().any(|n| {
            let id = n["id"].as_str().unwrap_or("");
            id.contains("main")
        }),
        "expected main.rs node in graph"
    );
}

// --- Security features (now implemented) ---

#[test]
fn test_url_validation() {
    use graphify_rs::utils::security::validate_url;

    // Valid URLs pass
    assert!(validate_url("https://example.com/page").is_ok());
    assert!(validate_url("http://github.com/repo").is_ok());

    // Reject file:// scheme
    assert!(validate_url("file:///etc/passwd").is_err());

    // Reject ftp://
    assert!(validate_url("ftp://files.example.com").is_err());

    // Reject localhost
    assert!(validate_url("http://localhost:3000").is_err());

    // Reject 127.0.0.1
    assert!(validate_url("http://127.0.0.1/api").is_err());

    // Reject private IPs
    assert!(validate_url("http://192.168.1.1/admin").is_err());
    assert!(validate_url("http://10.0.0.1/internal").is_err());
}

#[test]
fn test_path_traversal_prevention() {
    use graphify_rs::utils::security::prevent_path_traversal;
    use std::path::PathBuf;

    let dir = TempDir::new().unwrap();
    let safe_file = dir.path().join("data.txt");
    fs::write(&safe_file, "safe content").unwrap();

    // Safe path inside root should succeed
    let result = prevent_path_traversal(&safe_file, dir.path());
    assert!(result.is_ok());

    // Path outside root should fail
    let evil = PathBuf::from("/tmp");
    let result = prevent_path_traversal(&evil, dir.path());
    assert!(result.is_err());
}

#[test]
fn test_label_sanitization() {
    use graphify_rs::utils::security::sanitize_label;

    // Strip control characters
    let result = sanitize_label("hello\x00world\x07!");
    assert_eq!(result, "helloworld!");
    assert!(!result.contains('\x00'));

    // Cap at 256 characters
    let long = "x".repeat(300);
    let result = sanitize_label(&long);
    assert_eq!(result.len(), 256);

    // HTML-escape for safe display
    let result = sanitize_label("<script>alert('xss')</script>");
    assert!(!result.contains('<'));
    assert!(!result.contains('>'));
    assert!(result.contains("&lt;"));
    assert!(result.contains("&gt;"));
}
