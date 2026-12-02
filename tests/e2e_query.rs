//! E2E tests for the Query command — keyword search, BFS/DFS traversal,
//! token budget, community lookup, query memory, path finding, and explain.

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
        weight: 1.0,
        source_file: Some("main.py".into()),
        source_location: None,
    });
    g.add_edge("auth_module", "database", Edge {
        kind: EdgeKind::Calls,
        confidence: Confidence::Extracted,
        confidence_score: 0.9,
        weight: 0.9,
        source_file: Some("auth.py".into()),
        source_location: None,
    });
    g.add_edge("readme_md", "main_py", Edge {
        kind: EdgeKind::Documents,
        confidence: Confidence::Inferred,
        confidence_score: 0.7,
        weight: 0.7,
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
        .args(["query", "search", "auth", "--graph-dir", graph_dir.to_str().unwrap()])
        .assert()
        .success();

    let stdout = String::from_utf8_lossy(&cmd.get_output().stdout);
    assert!(stdout.contains("NODE auth_module"), "should contain auth node");
    assert!(stdout.contains("NODE"), "should have at least one NODE line");
}

#[test]
fn test_query_bfs_traversal() {
    let dir = TempDir::new().unwrap();
    let graph = build_query_graph();
    let graph_dir = save_graph(&dir, &graph);

    let cmd = assert_cmd::Command::cargo_bin(common::bin_name())
        .unwrap()
        .args(["query", "search", "main", "--graph-dir", graph_dir.to_str().unwrap()])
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

    let cmd = assert_cmd::Command::cargo_bin(common::bin_name())
        .unwrap()
        .args([
            "query", "search", "main", "--dfs",
            "--graph-dir", graph_dir.to_str().unwrap(),
        ])
        .assert()
        .success();

    let stdout = String::from_utf8_lossy(&cmd.get_output().stdout);
    assert!(stdout.contains("NODE main_py"), "DFS should start with main_py");
    assert!(stdout.contains("NODE auth_module"), "DFS should reach auth_module");
}

#[test]
fn test_query_token_budget() {
    let dir = TempDir::new().unwrap();
    let graph = build_query_graph();
    let graph_dir = save_graph(&dir, &graph);

    let cmd = assert_cmd::Command::cargo_bin(common::bin_name())
        .unwrap()
        .args([
            "query", "search", "main",
            "--budget", "5",
            "--graph-dir", graph_dir.to_str().unwrap(),
        ])
        .assert()
        .success();

    let stdout = String::from_utf8_lossy(&cmd.get_output().stdout);
    assert!(stdout.contains("NODE"), "should have at least one NODE");
}

#[test]
fn test_query_node_search() {
    let dir = TempDir::new().unwrap();
    let graph = build_query_graph();
    let graph_dir = save_graph(&dir, &graph);

    let cmd = assert_cmd::Command::cargo_bin(common::bin_name())
        .unwrap()
        .args(["query", "search", "DATABASE", "--graph-dir", graph_dir.to_str().unwrap()])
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

    let cmd = assert_cmd::Command::cargo_bin(common::bin_name())
        .unwrap()
        .args(["query", "search", "community 0", "--graph-dir", graph_dir.to_str().unwrap()])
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

    assert_cmd::Command::cargo_bin(common::bin_name())
        .unwrap()
        .args(["query", "search", "test", "--graph-dir", dir.path().to_str().unwrap()])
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
        .args(["query", "search", "anything", "--graph-dir", graph_dir.to_str().unwrap()])
        .assert()
        .success();

    let stdout = String::from_utf8_lossy(&cmd.get_output().stdout);
    assert!(stdout.contains("No matching nodes found"), "empty graph → no results");
}

#[test]
fn test_query_custom_graph_dir() {
    let dir = TempDir::new().unwrap();
    let graph = build_query_graph();

    let custom_dir = dir.path().join("custom");
    std::fs::create_dir_all(&custom_dir).unwrap();
    graph.save_to_json(&custom_dir.join("graph.json")).unwrap();

    let cmd = assert_cmd::Command::cargo_bin(common::bin_name())
        .unwrap()
        .args(["query", "search", "auth", "--graph-dir", custom_dir.to_str().unwrap()])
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
        .args(["query", "search", "auth module", "--graph-dir", graph_dir.to_str().unwrap()])
        .assert()
        .success();

    let memory_dir = graph_dir.join("memory");
    assert!(memory_dir.exists(), "memory directory should be created");

    let entries: Vec<_> = std::fs::read_dir(&memory_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .collect();
    assert!(!entries.is_empty(), "should have at least one memory file");

    let content = std::fs::read_to_string(entries[0].path()).unwrap();
    assert!(content.contains("query:"), "memory file should have frontmatter");
    assert!(content.contains("auth module"), "memory file should contain the query");
    assert!(content.contains("NODE"), "memory file should contain NODE results");
}

// --- Path subcommand tests ---

#[test]
fn test_query_path_basic() {
    let dir = TempDir::new().unwrap();
    let graph = build_query_graph();
    let graph_dir = save_graph(&dir, &graph);

    let cmd = assert_cmd::Command::cargo_bin(common::bin_name())
        .unwrap()
        .args([
            "query", "path", "main_py", "database",
            "--graph-dir", graph_dir.to_str().unwrap(),
        ])
        .assert()
        .success();

    let stdout = String::from_utf8_lossy(&cmd.get_output().stdout);
    assert!(stdout.contains("main.py"), "should show main_py in path");
    assert!(stdout.contains("database"), "should show database in path");
    assert!(stdout.contains("hops"), "should show hop count");
}

#[test]
fn test_query_path_not_found() {
    let dir = TempDir::new().unwrap();
    let mut graph = build_query_graph();
    // Add an isolated node with no edges.
    graph.add_node(Node {
        id: "isolated".into(),
        label: "isolated".into(),
        kind: NodeKind::Code,
        source_file: None,
        source_location: None,
        community: None,
        metadata: Default::default(),
    });
    let graph_dir = save_graph(&dir, &graph);

    let cmd = assert_cmd::Command::cargo_bin(common::bin_name())
        .unwrap()
        .args([
            "query", "path", "database", "isolated",
            "--graph-dir", graph_dir.to_str().unwrap(),
        ])
        .assert()
        .success();

    let stdout = String::from_utf8_lossy(&cmd.get_output().stdout);
    assert!(stdout.contains("No path found"), "should report no path");
}

#[test]
fn test_query_path_same_node() {
    let dir = TempDir::new().unwrap();
    let graph = build_query_graph();
    let graph_dir = save_graph(&dir, &graph);

    let cmd = assert_cmd::Command::cargo_bin(common::bin_name())
        .unwrap()
        .args([
            "query", "path", "main_py", "main_py",
            "--graph-dir", graph_dir.to_str().unwrap(),
        ])
        .assert()
        .success();

    let stdout = String::from_utf8_lossy(&cmd.get_output().stdout);
    assert!(stdout.contains("0 hops"), "same node should be 0 hops");
}

// --- Explain subcommand tests ---

#[test]
fn test_query_explain_basic() {
    let dir = TempDir::new().unwrap();
    let graph = build_query_graph();
    let graph_dir = save_graph(&dir, &graph);

    let cmd = assert_cmd::Command::cargo_bin(common::bin_name())
        .unwrap()
        .args([
            "query", "explain", "main_py",
            "--graph-dir", graph_dir.to_str().unwrap(),
        ])
        .assert()
        .success();

    let stdout = String::from_utf8_lossy(&cmd.get_output().stdout);
    assert!(stdout.contains("main.py"), "should show node label");
    assert!(stdout.contains("Code"), "should show node kind");
    assert!(stdout.contains("Outgoing edges"), "should show outgoing edges");
    assert!(stdout.contains("Imports"), "should show Imports edge kind");
}

#[test]
fn test_query_explain_not_found() {
    let dir = TempDir::new().unwrap();
    let graph = build_query_graph();
    let graph_dir = save_graph(&dir, &graph);

    let cmd = assert_cmd::Command::cargo_bin(common::bin_name())
        .unwrap()
        .args([
            "query", "explain", "nonexistent_node",
            "--graph-dir", graph_dir.to_str().unwrap(),
        ])
        .assert()
        .success();

    let stdout = String::from_utf8_lossy(&cmd.get_output().stdout);
    assert!(stdout.contains("not found"), "should report node not found");
}

#[test]
fn test_query_explain_with_incoming() {
    let dir = TempDir::new().unwrap();
    let graph = build_query_graph();
    let graph_dir = save_graph(&dir, &graph);

    // auth_module has both incoming (from main_py) and outgoing (to database).
    let cmd = assert_cmd::Command::cargo_bin(common::bin_name())
        .unwrap()
        .args([
            "query", "explain", "auth_module",
            "--graph-dir", graph_dir.to_str().unwrap(),
        ])
        .assert()
        .success();

    let stdout = String::from_utf8_lossy(&cmd.get_output().stdout);
    assert!(stdout.contains("Incoming edges"), "should show incoming edges");
    assert!(stdout.contains("Outgoing edges"), "should show outgoing edges");
}

use predicates;

// --- Ambiguous name resolution (issue #4) ---

/// Build a real graph from a project that defines `sync_pod` in two files.
fn build_ambiguous_project() -> (TempDir, std::path::PathBuf) {
    let dir = TempDir::new().unwrap();
    let project = dir.path().join("project");
    let out = dir.path().join("out");
    std::fs::create_dir_all(project.join("src")).unwrap();
    std::fs::write(project.join("a.py"), "def sync_pod():\n    return 1\n").unwrap();
    std::fs::write(
        project.join("src/b.py"),
        "def sync_pod():\n    return 2\n\n\nclass Kubelet:\n    def run(self):\n        return 3\n",
    )
    .unwrap();
    assert_cmd::Command::cargo_bin(common::bin_name())
        .unwrap()
        .args([
            "build",
            project.to_str().unwrap(),
            "-o",
            out.to_str().unwrap(),
            "--no-viz",
            "--force",
        ])
        .assert()
        .success();
    (dir, out)
}

fn explain(out: &std::path::Path, args: &[&str]) -> assert_cmd::assert::Assert {
    let mut a = vec!["query", "explain"];
    a.extend_from_slice(args);
    a.extend_from_slice(&["--graph-dir", out.to_str().unwrap()]);
    assert_cmd::Command::cargo_bin(common::bin_name())
        .unwrap()
        .args(a)
        .assert()
}

#[test]
fn test_query_explain_ambiguous_lists_candidates() {
    let (_dir, out) = build_ambiguous_project();
    let assert = explain(&out, &["sync_pod"]).failure();
    let stderr = String::from_utf8_lossy(&assert.get_output().stderr).to_string();
    assert!(stderr.contains("ambiguous"), "stderr: {stderr}");
    assert!(stderr.contains("a.py:1"), "stderr: {stderr}");
    assert!(stderr.contains("src/b.py:1"), "stderr: {stderr}");
}

#[test]
fn test_query_explain_file_qualified_succeeds() {
    let (_dir, out) = build_ambiguous_project();
    let assert = explain(&out, &["src/b.py::sync_pod"]).success();
    let stdout = String::from_utf8_lossy(&assert.get_output().stdout).to_string();
    assert!(stdout.contains("src/b.py"), "stdout: {stdout}");
    assert!(!stdout.contains("File:     a.py"), "stdout: {stdout}");

    explain(&out, &["b.py::Kubelet.run"]).success();
    explain(&out, &["src/b.py:6"]).success();
    explain(&out, &["sync_pod", "--file", "src/"]).success();
}

#[test]
fn test_query_explain_all_flag() {
    let (_dir, out) = build_ambiguous_project();
    let assert = explain(&out, &["sync_pod", "--all"]).success();
    let stdout = String::from_utf8_lossy(&assert.get_output().stdout).to_string();
    assert_eq!(stdout.matches("=== sync_pod ===").count(), 2, "stdout: {stdout}");
}

/// `path`/`why` endpoints that are ambiguous in different files need one
/// file filter each; `--file` alone cannot disambiguate both.
#[test]
fn test_query_path_and_why_per_endpoint_file_filters() {
    let (_dir, out) = build_ambiguous_project();
    let run = |sub: &str, extra: &[&str]| {
        let mut a = vec!["query", sub, "sync_pod", "sync_pod"];
        a.extend_from_slice(extra);
        a.extend_from_slice(&["--graph-dir", out.to_str().unwrap()]);
        assert_cmd::Command::cargo_bin(common::bin_name()).unwrap().args(a).assert()
    };
    run("path", &["--file", "src/"]).success(); // same node both ends
    run("path", &[]).failure();
    run("path", &["--from-file", "a.py", "--to-file", "src/b.py"]).success();
    run("why", &["--from-file", "a.py", "--to-file", "src/b.py"]).success();
    // --from-file overrides --file for the source only.
    run("why", &["--file", "src/", "--from-file", "a.py"]).success();
}

#[test]
fn test_query_explain_all_not_found_has_no_blank_line() {
    let (_dir, out) = build_ambiguous_project();
    let assert = explain(&out, &["no_such_symbol", "--all"]).success();
    let stdout = String::from_utf8_lossy(&assert.get_output().stdout).to_string();
    assert_eq!(stdout, "Node 'no_such_symbol' not found in the graph.\n");
}
