//! E2E tests for the Add command.

mod common;

use assert_cmd::Command;
use predicates::prelude::*;
use std::fs;
use tempfile::TempDir;

fn cmd() -> Command {
    Command::cargo_bin(common::bin_name()).expect("binary exists")
}

/// Create a temp dir with an existing graph (from a build) for add tests.
fn setup_graph_dir() -> (TempDir, std::path::PathBuf, std::path::PathBuf) {
    let dir = TempDir::new().unwrap();
    let project = dir.path().join("project");
    let output = dir.path().join("output");
    fs::create_dir_all(&project).unwrap();
    fs::create_dir_all(&output).unwrap();

    // Create a minimal source file and build the graph first.
    fs::write(project.join("main.rs"), "fn main() {}\n").unwrap();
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

/// Read graph.json and return parsed JSON value.
fn read_graph(output: &std::path::Path) -> serde_json::Value {
    let content = fs::read_to_string(output.join("graph.json")).unwrap();
    serde_json::from_str(&content).unwrap()
}

#[test]
fn test_add_local_file() {
    let (_dir, project, output) = setup_graph_dir();
    let initial_graph = read_graph(&output);
    let initial_count = initial_graph["nodes"].as_array().unwrap().len();

    // Create a new file to add.
    let new_file = project.join("notes.md");
    fs::write(&new_file, "# Notes\nSome knowledge content\n").unwrap();

    cmd()
        .args([
            "add",
            new_file.to_str().unwrap(),
            "-o",
            output.to_str().unwrap(),
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("Added new node"));

    let updated_graph = read_graph(&output);
    let updated_count = updated_graph["nodes"].as_array().unwrap().len();
    assert!(
        updated_count > initial_count,
        "node count should increase after add: {} -> {}",
        initial_count,
        updated_count
    );
}

#[test]
#[ignore = "requires network access"]
fn test_add_url_webpage() {
    let dir = TempDir::new().unwrap();
    let output = dir.path().join("output");
    fs::create_dir_all(&output).unwrap();

    cmd()
        .args([
            "add",
            "https://example.com",
            "-o",
            output.to_str().unwrap(),
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("Added new node"));

    assert!(output.join("graph.json").exists());
    let graph = read_graph(&output);
    let nodes = graph["nodes"].as_array().unwrap();
    assert!(!nodes.is_empty(), "should have at least one node");
}

#[test]
#[ignore = "requires network access"]
fn test_add_url_arxiv() {
    let dir = TempDir::new().unwrap();
    let output = dir.path().join("output");
    fs::create_dir_all(&output).unwrap();

    cmd()
        .args([
            "add",
            "https://arxiv.org/abs/2301.12345",
            "-o",
            output.to_str().unwrap(),
        ])
        .assert()
        .success();

    let graph = read_graph(&output);
    let nodes = graph["nodes"].as_array().unwrap();
    // Should create a Paper node.
    assert!(
        nodes.iter().any(|n| n["kind"].as_str() == Some("paper")),
        "should have a paper node"
    );
}

#[test]
#[ignore = "requires network access"]
fn test_add_url_tweet() {
    let dir = TempDir::new().unwrap();
    let output = dir.path().join("output");
    fs::create_dir_all(&output).unwrap();

    let _ = cmd()
        .args([
            "add",
            "https://x.com/user/status/123456",
            "-o",
            output.to_str().unwrap(),
        ])
        .assert();
    // Just verify the command doesn't panic — tweet API may fail.
}

#[test]
fn test_add_pdf() {
    let dir = TempDir::new().unwrap();
    let output = dir.path().join("output");
    fs::create_dir_all(&output).unwrap();

    // Create a minimal "PDF" file (just enough for the extractor to handle).
    let pdf_path = dir.path().join("paper.pdf");
    fs::write(&pdf_path, b"%PDF-1.4\nBT (Hello World) Tj ET\n%%EOF").unwrap();

    cmd()
        .args([
            "add",
            pdf_path.to_str().unwrap(),
            "-o",
            output.to_str().unwrap(),
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("Added new node"));

    let graph = read_graph(&output);
    let nodes = graph["nodes"].as_array().unwrap();
    assert!(
        nodes.iter().any(|n| n["kind"].as_str() == Some("paper")),
        "PDF should be classified as Paper node"
    );
}

#[test]
fn test_add_with_author() {
    let (_dir, project, output) = setup_graph_dir();

    let new_file = project.join("doc.md");
    fs::write(&new_file, "# Doc\nContent\n").unwrap();

    cmd()
        .args([
            "add",
            new_file.to_str().unwrap(),
            "-o",
            output.to_str().unwrap(),
            "--author",
            "Jane Doe",
        ])
        .assert()
        .success();

    let graph = read_graph(&output);
    let nodes = graph["nodes"].as_array().unwrap();
    let doc_node = nodes
        .iter()
        .find(|n| {
            n["metadata"]["author"]
                .as_str()
                .is_some_and(|a| a == "Jane Doe")
        });
    assert!(doc_node.is_some(), "node should have author metadata");
}

#[test]
fn test_add_with_contributor() {
    let (_dir, project, output) = setup_graph_dir();

    let new_file = project.join("doc2.md");
    fs::write(&new_file, "# Doc2\nMore content\n").unwrap();

    cmd()
        .args([
            "add",
            new_file.to_str().unwrap(),
            "-o",
            output.to_str().unwrap(),
            "--contributor",
            "John",
        ])
        .assert()
        .success();

    let graph = read_graph(&output);
    let nodes = graph["nodes"].as_array().unwrap();
    let contrib_node = nodes
        .iter()
        .find(|n| {
            n["metadata"]["contributor"]
                .as_str()
                .is_some_and(|c| c == "John")
        });
    assert!(
        contrib_node.is_some(),
        "node should have contributor metadata"
    );
}

#[test]
fn test_add_duplicate_url() {
    let (_dir, project, output) = setup_graph_dir();

    let file = project.join("dup.md");
    fs::write(&file, "# Dup\nOriginal\n").unwrap();

    // Add the same file twice.
    cmd()
        .args([
            "add",
            file.to_str().unwrap(),
            "-o",
            output.to_str().unwrap(),
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("Added new node"));

    let count_after_first = read_graph(&output)["nodes"]
        .as_array()
        .unwrap()
        .len();

    // Second add of same file → should update, not duplicate.
    cmd()
        .args([
            "add",
            file.to_str().unwrap(),
            "-o",
            output.to_str().unwrap(),
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("Updated existing node"));

    let count_after_second = read_graph(&output)["nodes"]
        .as_array()
        .unwrap()
        .len();

    assert_eq!(
        count_after_first, count_after_second,
        "duplicate add should not increase node count"
    );
}

#[test]
fn test_add_invalid_url() {
    let dir = TempDir::new().unwrap();
    let output = dir.path().join("output");
    fs::create_dir_all(&output).unwrap();

    cmd()
        .args([
            "add",
            "not-a-valid-file-or-url",
            "-o",
            output.to_str().unwrap(),
        ])
        .assert()
        .failure();
}

#[test]
fn test_add_updates_graph_json() {
    let (_dir, project, output) = setup_graph_dir();
    let initial_graph = read_graph(&output);
    let initial_nodes = initial_graph["nodes"].as_array().unwrap().len();

    // Add multiple files.
    let f1 = project.join("extra1.md");
    let f2 = project.join("extra2.md");
    fs::write(&f1, "# Extra 1").unwrap();
    fs::write(&f2, "# Extra 2").unwrap();

    cmd()
        .args(["add", f1.to_str().unwrap(), "-o", output.to_str().unwrap()])
        .assert()
        .success();

    cmd()
        .args(["add", f2.to_str().unwrap(), "-o", output.to_str().unwrap()])
        .assert()
        .success();

    let final_graph = read_graph(&output);
    let final_nodes = final_graph["nodes"].as_array().unwrap().len();
    assert!(
        final_nodes >= initial_nodes + 2,
        "should have at least 2 more nodes: {} -> {}",
        initial_nodes,
        final_nodes
    );
}
