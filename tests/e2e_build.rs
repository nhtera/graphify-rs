//! E2E tests for the build command — runs the actual binary.

mod common;

use assert_cmd::Command;
use predicates::prelude::*;
use std::fs;
use tempfile::TempDir;

fn cmd() -> Command {
    Command::cargo_bin(common::bin_name()).expect("binary exists")
}

/// Create a temp project with known files and return (dir_handle, project_path, expected_file_count).
/// Uses a non-hidden subdirectory to avoid WalkDir skipping hidden temp dir names.
fn setup_temp_project() -> (TempDir, std::path::PathBuf, usize) {
    let dir = TempDir::new().unwrap();
    let project = dir.path().join("project");
    fs::create_dir_all(&project).unwrap();
    fs::write(project.join("main.py"), "def hello(): pass\n").unwrap();
    fs::write(project.join("lib.rs"), "pub fn add() {}\n").unwrap();
    fs::write(project.join("README.md"), "# Test\n").unwrap();
    // 3 supported files
    (dir, project, 3)
}

#[test]
fn test_build_sample_project() {
    let (dir, project, _) = setup_temp_project();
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
    assert!(output_dir.join("graph.json").exists());
}

#[test]
fn test_build_creates_output_dir() {
    let (dir, project, _) = setup_temp_project();
    let output_dir = dir.path().join("new_output_dir");
    assert!(!output_dir.exists());
    cmd()
        .args([
            "build",
            project.to_str().unwrap(),
            "-o",
            output_dir.to_str().unwrap(),
        ])
        .assert()
        .success();
    assert!(output_dir.exists());
}

#[test]
fn test_build_graph_json_valid() {
    let (dir, project, _) = setup_temp_project();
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
    assert!(val["nodes"].is_array());
    assert!(val["edges"].is_array());
    assert_eq!(val["directed"], true);
}

#[test]
fn test_build_node_count_includes_symbols() {
    let (dir, project, file_count) = setup_temp_project();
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
    // Node count >= file count because AST parser adds symbol nodes
    assert!(
        nodes.len() >= file_count,
        "expected at least {file_count} nodes (files + symbols), got {}",
        nodes.len()
    );
}

#[test]
fn test_build_produces_edges() {
    // AST parser now extracts symbols and relationships
    let (dir, project, _) = setup_temp_project();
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
    let edges = val["edges"].as_array().unwrap();
    // Python file has `def hello(): pass` and Rust file has `pub fn add() {}`
    // Parser should extract Contains edges (file→function)
    assert!(
        !edges.is_empty(),
        "AST parser should produce edges from code files"
    );
}

#[test]
fn test_build_node_ids_normalized() {
    let (dir, project, _) = setup_temp_project();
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
    for node in nodes {
        let id = node["id"].as_str().unwrap();
        // IDs should be lowercase with no slashes or backslashes
        assert_eq!(id, &id.to_lowercase(), "ID not lowercase: {id}");
        assert!(!id.contains('/'), "ID contains slash: {id}");
        assert!(!id.contains('\\'), "ID contains backslash: {id}");
    }
}

#[test]
fn test_build_stdout_summary() {
    let (dir, project, _) = setup_temp_project();
    let output_dir = dir.path().join("output");
    cmd()
        .args([
            "build",
            project.to_str().unwrap(),
            "-o",
            output_dir.to_str().unwrap(),
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("Built graph"))
        .stdout(predicate::str::contains("nodes"));
}

#[test]
fn test_build_empty_dir_error() {
    let dir = TempDir::new().unwrap();
    let empty_project = dir.path().join("empty");
    fs::create_dir_all(&empty_project).unwrap();
    let output_dir = dir.path().join("output");
    cmd()
        .args([
            "build",
            empty_project.to_str().unwrap(),
            "-o",
            output_dir.to_str().unwrap(),
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("No supported files"));
}

#[test]
fn test_build_custom_output_dir() {
    let (dir, project, _) = setup_temp_project();
    let custom_path = dir.path().join("my_custom_graph");
    cmd()
        .args([
            "build",
            project.to_str().unwrap(),
            "-o",
            custom_path.to_str().unwrap(),
        ])
        .assert()
        .success();
    assert!(custom_path.join("graph.json").exists());
}

#[test]
fn test_build_verbose_flag() {
    let (dir, project, _) = setup_temp_project();
    let output_dir = dir.path().join("output");
    cmd()
        .args([
            "build",
            project.to_str().unwrap(),
            "-o",
            output_dir.to_str().unwrap(),
            "-v",
        ])
        .assert()
        .success();
}

#[test]
fn test_build_skips_sensitive_files() {
    let dir = TempDir::new().unwrap();
    let project = dir.path().join("project");
    fs::create_dir_all(&project).unwrap();
    fs::write(project.join("main.rs"), "fn main(){}").unwrap();
    fs::write(project.join(".env"), "SECRET=x").unwrap();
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
    // main.rs file node + fn main symbol node (from AST parser), but no .env
    assert!(!content.contains(".env"), ".env should not appear in graph");
    assert!(
        nodes.iter().all(|n| {
            let id = n["id"].as_str().unwrap_or("");
            !id.contains("env")
        }),
        "no .env node should exist"
    );
}

#[test]
fn test_build_skips_hidden_dirs() {
    let dir = TempDir::new().unwrap();
    let project = dir.path().join("project");
    fs::create_dir_all(&project).unwrap();
    let hidden = project.join(".hidden_dir");
    fs::create_dir_all(&hidden).unwrap();
    fs::write(hidden.join("secret.rs"), "fn x(){}").unwrap();
    fs::write(project.join("main.rs"), "fn main(){}").unwrap();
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
    // Should have main.rs file node + fn main symbol, but nothing from .hidden_dir
    assert!(
        nodes.iter().all(|n| {
            let sf = n["source_file"].as_str().unwrap_or("");
            !sf.contains(".hidden_dir") && !sf.contains("secret")
        }),
        "hidden dir files should not appear in graph"
    );
}

#[test]
fn test_build_incremental_flag() {
    // --update flag should be accepted (currently no-op)
    let (dir, project, _) = setup_temp_project();
    let output_dir = dir.path().join("output");
    cmd()
        .args([
            "build",
            project.to_str().unwrap(),
            "-o",
            output_dir.to_str().unwrap(),
            "--update",
        ])
        .assert()
        .success();
}

#[test]
fn test_build_mode_deep() {
    // --mode deep should be accepted (currently same as normal)
    let (dir, project, _) = setup_temp_project();
    let output_dir = dir.path().join("output");
    cmd()
        .args([
            "build",
            project.to_str().unwrap(),
            "-o",
            output_dir.to_str().unwrap(),
            "--mode",
            "deep",
        ])
        .assert()
        .success();
}

#[test]
fn test_build_with_edges() {
    // Build with parser produces edges from AST analysis
    let dir = TempDir::new().unwrap();
    let project = dir.path().join("project");
    fs::create_dir_all(&project).unwrap();
    // Rust file with function + struct
    fs::write(
        project.join("main.rs"),
        "struct App {}\n\nfn main() {}\nfn helper() {}\n",
    )
    .unwrap();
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
    let edges = val["edges"].as_array().unwrap();
    // Should have Contains edges (file→fn, file→struct)
    assert!(
        edges.len() >= 3,
        "expected >= 3 Contains edges from AST, got {}",
        edges.len()
    );
    // Verify edge types
    let edge_kinds: Vec<&str> = edges
        .iter()
        .filter_map(|e| e["kind"].as_str())
        .collect();
    assert!(
        edge_kinds.contains(&"contains"),
        "expected Contains edges, got: {:?}",
        edge_kinds
    );
}

#[test]
fn test_build_incremental_skips_unchanged() {
    let (dir, project, _) = setup_temp_project();
    let output_dir = dir.path().join("output");

    // First full build.
    cmd()
        .args([
            "build",
            project.to_str().unwrap(),
            "-o",
            output_dir.to_str().unwrap(),
        ])
        .assert()
        .success();

    // Second build with --update: should skip unchanged files.
    cmd()
        .args([
            "build",
            project.to_str().unwrap(),
            "-o",
            output_dir.to_str().unwrap(),
            "--update",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("Incremental"))
        .stdout(predicate::str::contains("unchanged"));
}
