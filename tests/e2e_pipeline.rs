//! E2E integration test — validates the full pipeline:
//! build → report → export (json, html) → query
//! on a multi-language fixture project (Rust, Python, TypeScript).

mod common;

use assert_cmd::Command;
use predicates::prelude::*;
use std::fs;
use tempfile::TempDir;

fn cmd() -> Command {
    Command::cargo_bin(common::bin_name()).expect("binary exists")
}

/// Path to the multi-language fixture project.
fn fixture_path() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("multi_lang_project")
}

/// Read graph.json and return parsed JSON value.
fn read_graph(output: &std::path::Path) -> serde_json::Value {
    let content = fs::read_to_string(output.join("graph.json")).unwrap();
    serde_json::from_str(&content).unwrap()
}

#[test]
fn test_full_pipeline_build_report_export_query() {
    let dir = TempDir::new().unwrap();
    let output = dir.path().join("output");
    let fixture = fixture_path();

    // ── Step 1: Build graph from multi-language fixture ──
    cmd()
        .args([
            "build",
            fixture.to_str().unwrap(),
            "-o",
            output.to_str().unwrap(),
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("Built graph"));

    assert!(output.join("graph.json").exists(), "graph.json must exist after build");

    // ── Step 2: Verify graph has nodes from all 3 languages + edges ──
    let graph = read_graph(&output);
    let nodes = graph["nodes"].as_array().unwrap();
    let edges = graph["edges"].as_array().unwrap();

    // 6 files = at minimum 6 file nodes, plus symbol nodes from AST
    assert!(
        nodes.len() >= 6,
        "expected at least 6 nodes (file + symbols), got {}",
        nodes.len()
    );

    // Verify nodes from each language exist (by source_file path content)
    let all_sources: Vec<&str> = nodes
        .iter()
        .filter_map(|n| n["source_file"].as_str())
        .collect();

    let has_rust = all_sources.iter().any(|s| s.contains("lib.rs") || s.contains("main.rs"));
    let has_python = all_sources.iter().any(|s| s.contains(".py"));
    let has_typescript = all_sources.iter().any(|s| s.contains(".ts") || s.contains(".tsx"));

    assert!(has_rust, "graph should have Rust nodes; sources: {all_sources:?}");
    assert!(has_python, "graph should have Python nodes; sources: {all_sources:?}");
    assert!(has_typescript, "graph should have TypeScript nodes; sources: {all_sources:?}");

    // AST parser should produce Contains edges (file→function/struct)
    assert!(
        !edges.is_empty(),
        "graph should have edges from AST parsing"
    );

    let has_contains = edges.iter().any(|e| e["kind"].as_str() == Some("contains"));
    assert!(has_contains, "should have Contains edges from AST parser");

    // ── Step 3: Generate report ──
    cmd()
        .args([
            "report",
            "-g",
            output.to_str().unwrap(),
            "-v",
        ])
        .assert()
        .success();

    let report_path = output.join("GRAPH_REPORT.md");
    assert!(report_path.exists(), "GRAPH_REPORT.md must exist after report");

    let report = fs::read_to_string(&report_path).unwrap();
    assert!(report.contains("# Knowledge Graph Report"), "report should have title");
    assert!(report.contains("## Summary"), "report should have Summary section");
    assert!(report.contains("## God Nodes"), "report should have God Nodes section");
    assert!(report.contains("## Communities"), "report should have Communities section");
    assert!(report.contains("## Gaps & Issues"), "report should have Gaps section");

    // ── Step 4: Export JSON ──
    let json_export = output.join("export.json");
    cmd()
        .args([
            "export",
            "-g",
            output.to_str().unwrap(),
            "-f",
            "json",
            "-o",
            json_export.to_str().unwrap(),
        ])
        .assert()
        .success();

    assert!(json_export.exists(), "JSON export file must exist");
    let json_content = fs::read_to_string(&json_export).unwrap();
    let json_val: serde_json::Value = serde_json::from_str(&json_content).unwrap();
    assert!(json_val["nodes"].is_array(), "JSON export should have nodes array");
    assert!(json_val["edges"].is_array(), "JSON export should have edges array");
    assert_eq!(json_val["directed"], true, "JSON export should be directed graph");

    // ── Step 5: Export HTML ──
    let html_export = output.join("export.html");
    cmd()
        .args([
            "export",
            "-g",
            output.to_str().unwrap(),
            "-f",
            "html",
            "-o",
            html_export.to_str().unwrap(),
        ])
        .assert()
        .success();

    assert!(html_export.exists(), "HTML export file must exist");
    let html_content = fs::read_to_string(&html_export).unwrap();
    assert!(html_content.contains("vis-network"), "HTML should use vis.js");
    assert!(html_content.contains("<!DOCTYPE html>"), "HTML should be valid document");

    // ── Step 6: Query ──
    cmd()
        .args([
            "query",
            "search",
            "what functions exist",
            "-g",
            output.to_str().unwrap(),
        ])
        .assert()
        .success()
        .stdout(predicate::str::is_empty().not());
}

#[test]
fn test_pipeline_graph_persistence() {
    // Verify graph data persists correctly: build → save → load → export
    let dir = TempDir::new().unwrap();
    let output = dir.path().join("output");
    let fixture = fixture_path();

    // Build
    cmd()
        .args([
            "build",
            fixture.to_str().unwrap(),
            "-o",
            output.to_str().unwrap(),
        ])
        .assert()
        .success();

    let graph_before = read_graph(&output);
    let nodes_before = graph_before["nodes"].as_array().unwrap().len();
    let edges_before = graph_before["edges"].as_array().unwrap().len();

    // Export JSON (triggers load from disk)
    let json_export = output.join("persisted.json");
    cmd()
        .args([
            "export",
            "-g",
            output.to_str().unwrap(),
            "-f",
            "json",
            "-o",
            json_export.to_str().unwrap(),
        ])
        .assert()
        .success();

    let exported: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&json_export).unwrap()).unwrap();
    let nodes_after = exported["nodes"].as_array().unwrap().len();
    let edges_after = exported["edges"].as_array().unwrap().len();

    assert_eq!(
        nodes_before, nodes_after,
        "node count should be preserved: {nodes_before} vs {nodes_after}"
    );
    assert_eq!(
        edges_before, edges_after,
        "edge count should be preserved: {edges_before} vs {edges_after}"
    );
}

#[test]
fn test_pipeline_multi_language_symbols() {
    // Verify AST parser extracts symbols from all 3 languages
    let dir = TempDir::new().unwrap();
    let output = dir.path().join("output");
    let fixture = fixture_path();

    cmd()
        .args([
            "build",
            fixture.to_str().unwrap(),
            "-o",
            output.to_str().unwrap(),
        ])
        .assert()
        .success();

    let graph = read_graph(&output);
    let nodes = graph["nodes"].as_array().unwrap();

    // Collect all node labels for inspection
    let labels: Vec<&str> = nodes.iter().filter_map(|n| n["label"].as_str()).collect();

    // Rust symbols: lib.rs has Config struct + init_config fn + process_data fn + validate fn
    let has_rust_fn = labels
        .iter()
        .any(|l| l.contains("init_config") || l.contains("process_data"));
    assert!(
        has_rust_fn,
        "should extract Rust function symbols; labels: {labels:?}"
    );

    // Python symbols: utils.py has clean_text fn + parse_csv fn + DataProcessor class
    let has_python_fn = labels
        .iter()
        .any(|l| l.contains("clean_text") || l.contains("parse_csv") || l.contains("DataProcessor"));
    assert!(
        has_python_fn,
        "should extract Python function/class symbols; labels: {labels:?}"
    );

    // TypeScript symbols: app.ts has createApp fn + addItem fn
    let has_ts_fn = labels
        .iter()
        .any(|l| l.contains("createApp") || l.contains("addItem") || l.contains("Card"));
    assert!(
        has_ts_fn,
        "should extract TypeScript function symbols; labels: {labels:?}"
    );
}
