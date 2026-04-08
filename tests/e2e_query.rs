//! E2E tests for the Query command — keyword search, BFS/DFS traversal,
//! token budget, community lookup, and query memory.

mod common;

use graphify_rs::graph::{Confidence, Edge, EdgeKind, KnowledgeGraph, Node, NodeKind};
use tempfile::TempDir;

/// Build a test graph for query tests.
/// 4 nodes, 3 edges, 2 communities.
fn build_query_graph() -> KnowledgeGraph {
    let mut g = KnowledgeGraph::new();
    g.add_node(Node {
        id: "main_py".into(),
        label: "main.py".into(),
        kind: NodeKind::Code,
        source_file: Some("main.py".into()),
        source_location: None,
        community: Some(0),
        metadata: Default::default(),
    });
    g.add_node(Node {
        id: "auth_module".into(),
        label: "auth_module".into(),
        kind: NodeKind::Code,
        source_file: Some("auth.py".into()),
        source_location: None,
        community: Some(0),
        metadata: Default::default(),
    });
    g.add_node(Node {
        id: "database".into(),
        label: "database".into(),
        kind: NodeKind::Code,
        source_file: Some("db.py".into()),
        source_location: None,
        community: Some(1),
        metadata: Default::default(),
    });
    g.add_node(Node {
        id: "readme_md".into(),
        label: "README.md".into(),
        kind: NodeKind::Document,
        source_file: Some("README.md".into()),
        source_location: None,
        community: None,
        metadata: Default::default(),
    });

    g.add_edge("main_py", "auth_module", Edge {
        kind: EdgeKind::Imports,
        confidence: Confidence::Extracted,
        confidence_score: 1.0,
        source_file: Some("main.py".into()),
        source_location: None,
    });
    g.add_edge("auth_module", "database", Edge {
        kind: EdgeKind::Calls,
        confidence: Confidence::Extracted,
        confidence_score: 0.9,
        source_file: Some("auth.py".into()),
        source_location: None,
    });
    g.add_edge("readme_md", "main_py", Edge {
        kind: EdgeKind::Documents,
        confidence: Confidence::Inferred,
        confidence_score: 0.7,
        source_file: None,
        source_location: None,
    });
    g
}

/// Save graph to a temp dir and return the dir path.
fn save_graph(dir: &TempDir, graph: &KnowledgeGraph) -> std::path::PathBuf {
    let graph_dir = dir.path().to_path_buf();
    let graph_json = graph_dir.join("graph.json");
    graph.save_to_json(&graph_json).unwrap();
    graph_dir
}

#[test]
fn test_query_basic() {
    let dir = TempDir::new().unwrap();
    let graph = build_query_graph();
    let graph_dir = save_graph(&dir, &graph);

    let cmd = assert_cmd::Command::cargo_bin(common::bin_name())
        .unwrap()
        .args(["query", "auth", "--graph-dir", graph_dir.to_str().unwrap()])
        .assert()
        .success();

    let stdout = String::from_utf8_lossy(&cmd.get_output().stdout);
    // Should find auth_module and show NODE/EDGE lines.
    assert!(stdout.contains("NODE auth_module"), "should contain auth node");
    assert!(stdout.contains("NODE"), "should have at least one NODE line");
}

#[test]
fn test_query_bfs_traversal() {
    let dir = TempDir::new().unwrap();
    let graph = build_query_graph();
    let graph_dir = save_graph(&dir, &graph);

    // BFS from main_py should find auth_module then database (breadth-first).
    let cmd = assert_cmd::Command::cargo_bin(common::bin_name())
        .unwrap()
        .args(["query", "main", "--graph-dir", graph_dir.to_str().unwrap()])
        .assert()
        .success();

    let stdout = String::from_utf8_lossy(&cmd.get_output().stdout);
    assert!(stdout.contains("NODE main_py"), "should start with main_py");
    assert!(stdout.contains("NODE auth_module"), "BFS should reach auth_module");
}

#[test]
fn test_query_dfs_flag() {
    let dir = TempDir::new().unwrap();
    let graph = build_query_graph();
    let graph_dir = save_graph(&dir, &graph);

    // DFS from main_py with --dfs flag.
    let cmd = assert_cmd::Command::cargo_bin(common::bin_name())
        .unwrap()
        .args([
            "query", "main", "--dfs",
            "--graph-dir", graph_dir.to_str().unwrap(),
        ])
        .assert()
        .success();

    let stdout = String::from_utf8_lossy(&cmd.get_output().stdout);
    assert!(stdout.contains("NODE main_py"), "DFS should start with main_py");
    // DFS follows paths deeply — should still reach auth_module and database.
    assert!(stdout.contains("NODE auth_module"), "DFS should reach auth_module");
}

#[test]
fn test_query_token_budget() {
    let dir = TempDir::new().unwrap();
    let graph = build_query_graph();
    let graph_dir = save_graph(&dir, &graph);

    // Very small budget — should truncate.
    let cmd = assert_cmd::Command::cargo_bin(common::bin_name())
        .unwrap()
        .args([
            "query", "main",
            "--budget", "5",
            "--graph-dir", graph_dir.to_str().unwrap(),
        ])
        .assert()
        .success();

    let stdout = String::from_utf8_lossy(&cmd.get_output().stdout);
    // With budget=5, might only fit 1 node. Should show at least the seed.
    assert!(stdout.contains("NODE"), "should have at least one NODE");
}

#[test]
fn test_query_node_search() {
    let dir = TempDir::new().unwrap();
    let graph = build_query_graph();
    let graph_dir = save_graph(&dir, &graph);

    // Search for "database" — case-insensitive match.
    let cmd = assert_cmd::Command::cargo_bin(common::bin_name())
        .unwrap()
        .args(["query", "DATABASE", "--graph-dir", graph_dir.to_str().unwrap()])
        .assert()
        .success();

    let stdout = String::from_utf8_lossy(&cmd.get_output().stdout);
    assert!(stdout.contains("NODE database"), "case-insensitive match on 'DATABASE'");
}

#[test]
fn test_query_community_lookup() {
    let dir = TempDir::new().unwrap();
    let graph = build_query_graph();
    let graph_dir = save_graph(&dir, &graph);

    // "community 0" should return main_py and auth_module.
    let cmd = assert_cmd::Command::cargo_bin(common::bin_name())
        .unwrap()
        .args(["query", "community 0", "--graph-dir", graph_dir.to_str().unwrap()])
        .assert()
        .success();

    let stdout = String::from_utf8_lossy(&cmd.get_output().stdout);
    assert!(stdout.contains("NODE main_py"), "community 0 should have main_py");
    assert!(stdout.contains("NODE auth_module"), "community 0 should have auth_module");
    assert!(!stdout.contains("NODE database"), "database is community 1");
}

#[test]
fn test_query_no_graph_error() {
    let dir = TempDir::new().unwrap();

    // No graph.json in the dir — should error.
    assert_cmd::Command::cargo_bin(common::bin_name())
        .unwrap()
        .args(["query", "test", "--graph-dir", dir.path().to_str().unwrap()])
        .assert()
        .failure()
        .stderr(predicates::str::contains("No graph found"));
}

#[test]
fn test_query_empty_graph() {
    let dir = TempDir::new().unwrap();
    let graph = KnowledgeGraph::new();
    let graph_dir = save_graph(&dir, &graph);

    let cmd = assert_cmd::Command::cargo_bin(common::bin_name())
        .unwrap()
        .args(["query", "anything", "--graph-dir", graph_dir.to_str().unwrap()])
        .assert()
        .success();

    let stdout = String::from_utf8_lossy(&cmd.get_output().stdout);
    assert!(stdout.contains("No matching nodes found"), "empty graph → no results");
}

#[test]
fn test_query_custom_graph_dir() {
    let dir = TempDir::new().unwrap();
    let graph = build_query_graph();

    // Save to a custom subdirectory.
    let custom_dir = dir.path().join("custom");
    std::fs::create_dir_all(&custom_dir).unwrap();
    graph.save_to_json(&custom_dir.join("graph.json")).unwrap();

    let cmd = assert_cmd::Command::cargo_bin(common::bin_name())
        .unwrap()
        .args(["query", "auth", "--graph-dir", custom_dir.to_str().unwrap()])
        .assert()
        .success();

    let stdout = String::from_utf8_lossy(&cmd.get_output().stdout);
    assert!(stdout.contains("NODE auth_module"), "should work with custom graph dir");
}

#[test]
fn test_query_memory() {
    let dir = TempDir::new().unwrap();
    let graph = build_query_graph();
    let graph_dir = save_graph(&dir, &graph);

    assert_cmd::Command::cargo_bin(common::bin_name())
        .unwrap()
        .args(["query", "auth module", "--graph-dir", graph_dir.to_str().unwrap()])
        .assert()
        .success();

    // Check that memory file was created.
    let memory_dir = graph_dir.join("memory");
    assert!(memory_dir.exists(), "memory directory should be created");

    let entries: Vec<_> = std::fs::read_dir(&memory_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .collect();
    assert!(!entries.is_empty(), "should have at least one memory file");

    // Verify memory file content.
    let content = std::fs::read_to_string(entries[0].path()).unwrap();
    assert!(content.contains("query:"), "memory file should have frontmatter");
    assert!(content.contains("auth module"), "memory file should contain the query");
    assert!(content.contains("NODE"), "memory file should contain NODE results");
}

use predicates;
