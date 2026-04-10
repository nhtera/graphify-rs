//! E2E tests for incremental processing — SHA256 caching and change detection.

mod common;

use assert_cmd::Command;
use predicates::prelude::*;
use std::fs;
use tempfile::TempDir;

fn cmd() -> Command {
    Command::cargo_bin(common::bin_name()).expect("binary exists")
}

/// Build a project and return handles for incremental testing.
fn setup_incremental_project() -> (TempDir, std::path::PathBuf, std::path::PathBuf) {
    let dir = TempDir::new().unwrap();
    let project = dir.path().join("project");
    let output = dir.path().join("output");
    fs::create_dir_all(&project).unwrap();
    fs::write(project.join("main.rs"), "fn main() {}\n").unwrap();
    fs::write(project.join("lib.rs"), "pub fn add(a: i32, b: i32) -> i32 { a + b }\n").unwrap();
    fs::write(project.join("README.md"), "# Test\n").unwrap();

    // Initial full build.
    cmd()
        .args([
            "build",
            project.to_str().unwrap(),
            "-o",
            output.to_str().unwrap(),
        ])
        .assert()
        .success();

    (dir, project, output)
}

fn read_graph(output: &std::path::Path) -> serde_json::Value {
    let content = fs::read_to_string(output.join("graph.json")).unwrap();
    serde_json::from_str(&content).unwrap()
}

#[test]
fn test_incremental_sha256_cache() {
    let (_dir, _project, output) = setup_incremental_project();

    // After build, cache file should exist.
    let cache_path = output.join(".graphify_cache.json");
    assert!(cache_path.exists(), "cache file should exist after build");

    let cache_content = fs::read_to_string(&cache_path).unwrap();
    let cache: serde_json::Value = serde_json::from_str(&cache_content).unwrap();
    assert_eq!(cache["version"], 1);
    assert!(
        cache["files"].as_object().unwrap().len() >= 3,
        "cache should have entries for all discovered files"
    );

    // Each entry should have a sha256 hash.
    for (_path, entry) in cache["files"].as_object().unwrap() {
        assert!(
            entry["sha256"].as_str().is_some_and(|h| h.len() == 64),
            "cache entry should have 64-char SHA256 hash"
        );
    }
}

#[test]
fn test_incremental_skip_unchanged() {
    let (_dir, project, output) = setup_incremental_project();

    let graph_before = read_graph(&output);
    let nodes_before = graph_before["nodes"].as_array().unwrap().len();

    // Second build with --update: no changes, should skip all files.
    cmd()
        .args([
            "build",
            project.to_str().unwrap(),
            "-o",
            output.to_str().unwrap(),
            "--update",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("Incremental"))
        .stdout(predicate::str::contains("unchanged"));

    let graph_after = read_graph(&output);
    let nodes_after = graph_after["nodes"].as_array().unwrap().len();

    // Graph should be identical — same node count.
    assert_eq!(
        nodes_before, nodes_after,
        "unchanged incremental build should produce same node count"
    );
}

#[test]
fn test_incremental_detect_modified() {
    let (_dir, project, output) = setup_incremental_project();

    // Modify a file.
    fs::write(
        project.join("main.rs"),
        "fn main() {}\nfn helper() {}\n",
    )
    .unwrap();

    // Incremental rebuild should detect modified file.
    cmd()
        .args([
            "build",
            project.to_str().unwrap(),
            "-o",
            output.to_str().unwrap(),
            "--update",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("Incremental"));

    // Graph should now include the new helper function.
    let graph = read_graph(&output);
    let nodes = graph["nodes"].as_array().unwrap();
    let has_helper = nodes
        .iter()
        .any(|n| n["label"].as_str().is_some_and(|l| l.contains("helper")));
    assert!(has_helper, "modified file should add new symbols to graph");
}

#[test]
fn test_incremental_detect_new_files() {
    let (_dir, project, output) = setup_incremental_project();

    let nodes_before = read_graph(&output)["nodes"].as_array().unwrap().len();

    // Add a new file.
    fs::write(project.join("utils.rs"), "pub fn util_fn() {}\n").unwrap();

    // Incremental rebuild should detect new file.
    cmd()
        .args([
            "build",
            project.to_str().unwrap(),
            "-o",
            output.to_str().unwrap(),
            "--update",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("Incremental"));

    let nodes_after = read_graph(&output)["nodes"].as_array().unwrap().len();
    assert!(
        nodes_after > nodes_before,
        "new file should add nodes: {} -> {}",
        nodes_before,
        nodes_after
    );
}

#[test]
fn test_incremental_detect_deleted_files() {
    let (_dir, project, output) = setup_incremental_project();

    // Verify lib.rs node exists in graph.
    let graph_before = read_graph(&output);
    let has_lib = graph_before["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .any(|n| {
            n["source_file"]
                .as_str()
                .is_some_and(|s| s.contains("lib.rs"))
        });
    assert!(has_lib, "lib.rs should be in initial graph");

    // Delete lib.rs.
    fs::remove_file(project.join("lib.rs")).unwrap();

    // Incremental rebuild should detect deletion.
    cmd()
        .args([
            "build",
            project.to_str().unwrap(),
            "-o",
            output.to_str().unwrap(),
            "--update",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("deleted"));

    let graph_after = read_graph(&output);
    let still_has_lib = graph_after["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .any(|n| {
            n["id"]
                .as_str()
                .is_some_and(|id| id == "lib_rs")
        });
    assert!(
        !still_has_lib,
        "deleted file's node should be removed from graph"
    );
}

#[test]
fn test_incremental_semantic_cache() {
    use graphify_rs::ingest::cache::SemanticCache;

    let dir = TempDir::new().unwrap();
    let output = dir.path().join("output");
    fs::create_dir_all(&output).unwrap();

    let cache = SemanticCache::new(&output);

    // Initially empty
    assert!(!cache.has("abc123"), "cache should be empty initially");
    assert!(cache.get("abc123").is_none());

    // Store a result
    let json = r#"{"entities": [{"id": "a", "label": "A"}], "relationships": []}"#;
    cache.put("abc123", json).unwrap();

    // Should be retrievable
    assert!(cache.has("abc123"), "cache should contain stored entry");
    let retrieved = cache.get("abc123").unwrap();
    assert_eq!(retrieved, json);

    // Different hash should miss
    assert!(!cache.has("different_hash"));
    assert!(cache.get("different_hash").is_none());
}
