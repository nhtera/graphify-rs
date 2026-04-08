//! E2E tests for the Lint command — graph health checks, fix mode,
//! exit codes, and structured output.

mod common;

use graphify_rs::graph::{Confidence, Edge, EdgeKind, KnowledgeGraph, Node, NodeKind};
use predicates::prelude::*;
use tempfile::TempDir;

/// Build a healthy graph: 4 nodes, 3 edges, 2 communities (each ≥ 3 if we
/// add enough). For "clean" tests we need communities of size ≥ 3 to avoid
/// thin-community warnings. So we use 3 nodes in community 0, 3 in community 1.
fn build_clean_graph() -> KnowledgeGraph {
    let mut g = KnowledgeGraph::new();
    // Community 0: three nodes
    for (id, label, src) in [
        ("mod_a", "mod_a", "a.py"),
        ("mod_b", "mod_b", "b.py"),
        ("mod_c", "mod_c", "c.py"),
    ] {
        g.add_node(Node {
            id: id.into(),
            label: label.into(),
            kind: NodeKind::Code,
            source_file: Some(src.into()),
            source_location: None,
            community: Some(0),
            metadata: Default::default(),
        });
    }
    // Community 1: three nodes
    for (id, label, src) in [
        ("mod_d", "mod_d", "d.py"),
        ("mod_e", "mod_e", "e.py"),
        ("mod_f", "mod_f", "f.py"),
    ] {
        g.add_node(Node {
            id: id.into(),
            label: label.into(),
            kind: NodeKind::Code,
            source_file: Some(src.into()),
            source_location: None,
            community: Some(1),
            metadata: Default::default(),
        });
    }
    // Edges — every node connected
    g.add_edge("mod_a", "mod_b", make_edge(EdgeKind::Calls, Confidence::Extracted, 1.0));
    g.add_edge("mod_b", "mod_c", make_edge(EdgeKind::Imports, Confidence::Extracted, 1.0));
    g.add_edge("mod_a", "mod_c", make_edge(EdgeKind::Uses, Confidence::Inferred, 0.8));
    g.add_edge("mod_d", "mod_e", make_edge(EdgeKind::Calls, Confidence::Extracted, 1.0));
    g.add_edge("mod_e", "mod_f", make_edge(EdgeKind::Imports, Confidence::Extracted, 1.0));
    g.add_edge("mod_d", "mod_f", make_edge(EdgeKind::Uses, Confidence::Inferred, 0.8));
    g
}

fn make_edge(kind: EdgeKind, confidence: Confidence, score: f64) -> Edge {
    Edge {
        kind,
        confidence,
        confidence_score: score,
        weight: score,
        source_file: None,
        source_location: None,
    }
}

fn save_graph(dir: &TempDir, graph: &KnowledgeGraph) -> std::path::PathBuf {
    let graph_dir = dir.path().to_path_buf();
    graph.save_to_json(&graph_dir.join("graph.json")).unwrap();
    graph_dir
}

fn lint_cmd(graph_dir: &std::path::Path) -> assert_cmd::Command {
    let mut cmd = assert_cmd::Command::cargo_bin(common::bin_name()).unwrap();
    cmd.args(["lint", "--graph-dir", graph_dir.to_str().unwrap()]);
    cmd
}

#[test]
fn test_lint_clean_graph() {
    let dir = TempDir::new().unwrap();
    let graph = build_clean_graph();
    let graph_dir = save_graph(&dir, &graph);

    lint_cmd(&graph_dir)
        .assert()
        .success()
        .stdout(predicate::str::contains("Health Score: 100/100"))
        .stdout(predicate::str::contains("[ERROR]").not());
}

#[test]
fn test_lint_dangling_edges() {
    let dir = TempDir::new().unwrap();
    let graph_dir = dir.path().to_path_buf();

    // Write raw JSON with an edge referencing a non-existent node.
    let raw_json = r#"{
        "directed": true,
        "nodes": [
            {"id":"a","label":"a","kind":"code","source_file":null,"source_location":null,"community":null,"metadata":{}},
            {"id":"b","label":"b","kind":"code","source_file":null,"source_location":null,"community":null,"metadata":{}}
        ],
        "edges": [
            {"source":"a","target":"b","kind":"calls","confidence":"EXTRACTED","confidence_score":1.0,"source_file":null,"source_location":null},
            {"source":"a","target":"missing_node","kind":"calls","confidence":"EXTRACTED","confidence_score":1.0,"source_file":null,"source_location":null}
        ]
    }"#;
    std::fs::write(graph_dir.join("graph.json"), raw_json).unwrap();

    lint_cmd(&graph_dir)
        .assert()
        .failure()
        .stdout(predicate::str::contains("[ERROR]"))
        .stdout(predicate::str::contains("dangling"));
}

#[test]
fn test_lint_isolated_nodes() {
    let dir = TempDir::new().unwrap();
    let mut graph = KnowledgeGraph::new();
    // Two connected nodes
    graph.add_node(Node {
        id: "connected_a".into(),
        label: "connected_a".into(),
        kind: NodeKind::Code,
        source_file: None,
        source_location: None,
        community: Some(0),
        metadata: Default::default(),
    });
    graph.add_node(Node {
        id: "connected_b".into(),
        label: "connected_b".into(),
        kind: NodeKind::Code,
        source_file: None,
        source_location: None,
        community: Some(0),
        metadata: Default::default(),
    });
    graph.add_edge("connected_a", "connected_b", make_edge(EdgeKind::Calls, Confidence::Extracted, 1.0));

    // One isolated node (no edges)
    graph.add_node(Node {
        id: "lonely_node".into(),
        label: "lonely_node".into(),
        kind: NodeKind::Code,
        source_file: None,
        source_location: None,
        community: None,
        metadata: Default::default(),
    });
    let graph_dir = save_graph(&dir, &graph);

    lint_cmd(&graph_dir)
        .assert()
        .failure()
        .stdout(predicate::str::contains("[WARN]"))
        .stdout(predicate::str::contains("isolated"))
        .stdout(predicate::str::contains("lonely_node"));
}

#[test]
fn test_lint_thin_communities() {
    let dir = TempDir::new().unwrap();
    let mut graph = KnowledgeGraph::new();
    // Community 5 with only 2 nodes
    graph.add_node(Node {
        id: "thin_a".into(),
        label: "thin_a".into(),
        kind: NodeKind::Code,
        source_file: None,
        source_location: None,
        community: Some(5),
        metadata: Default::default(),
    });
    graph.add_node(Node {
        id: "thin_b".into(),
        label: "thin_b".into(),
        kind: NodeKind::Code,
        source_file: None,
        source_location: None,
        community: Some(5),
        metadata: Default::default(),
    });
    graph.add_edge("thin_a", "thin_b", make_edge(EdgeKind::Calls, Confidence::Extracted, 1.0));
    let graph_dir = save_graph(&dir, &graph);

    lint_cmd(&graph_dir)
        .assert()
        .failure()
        .stdout(predicate::str::contains("[WARN]"))
        .stdout(predicate::str::contains("consider merging"));
}

#[test]
fn test_lint_high_ambiguity() {
    let dir = TempDir::new().unwrap();
    let mut graph = KnowledgeGraph::new();
    for id in ["n1", "n2", "n3", "n4"] {
        graph.add_node(Node {
            id: id.into(),
            label: id.into(),
            kind: NodeKind::Code,
            source_file: None,
            source_location: None,
            community: Some(0),
            metadata: Default::default(),
        });
    }
    // 3 out of 4 edges are AMBIGUOUS (75% > 20%)
    graph.add_edge("n1", "n2", make_edge(EdgeKind::Calls, Confidence::Ambiguous, 0.2));
    graph.add_edge("n2", "n3", make_edge(EdgeKind::Calls, Confidence::Ambiguous, 0.2));
    graph.add_edge("n3", "n4", make_edge(EdgeKind::Calls, Confidence::Ambiguous, 0.2));
    graph.add_edge("n1", "n4", make_edge(EdgeKind::Calls, Confidence::Extracted, 1.0));
    let graph_dir = save_graph(&dir, &graph);

    lint_cmd(&graph_dir)
        .assert()
        .failure()
        .stdout(predicate::str::contains("[WARN]"))
        .stdout(predicate::str::contains("ambiguity").or(predicate::str::contains("AMBIGUOUS")));
}

#[test]
fn test_lint_schema_validation() {
    let dir = TempDir::new().unwrap();
    let mut graph = KnowledgeGraph::new();
    // Node with empty label
    graph.add_node(Node {
        id: "bad_node".into(),
        label: "".into(),
        kind: NodeKind::Code,
        source_file: None,
        source_location: None,
        community: None,
        metadata: Default::default(),
    });
    // Need another node for an edge
    graph.add_node(Node {
        id: "ok_node".into(),
        label: "ok_node".into(),
        kind: NodeKind::Code,
        source_file: None,
        source_location: None,
        community: None,
        metadata: Default::default(),
    });
    graph.add_edge("bad_node", "ok_node", make_edge(EdgeKind::Calls, Confidence::Extracted, 1.0));
    let graph_dir = save_graph(&dir, &graph);

    lint_cmd(&graph_dir)
        .assert()
        .failure()
        .stdout(predicate::str::contains("[ERROR]"))
        .stdout(predicate::str::contains("empty label"));
}

#[test]
fn test_lint_fix_flag() {
    let dir = TempDir::new().unwrap();
    let mut graph = KnowledgeGraph::new();
    // Community 0 with 3 connected nodes
    for id in ["a", "b", "c"] {
        graph.add_node(Node {
            id: id.into(),
            label: id.into(),
            kind: NodeKind::Code,
            source_file: None,
            source_location: None,
            community: Some(0),
            metadata: Default::default(),
        });
    }
    graph.add_edge("a", "b", make_edge(EdgeKind::Calls, Confidence::Extracted, 1.0));
    graph.add_edge("b", "c", make_edge(EdgeKind::Imports, Confidence::Extracted, 1.0));

    // One isolated node (no community, no edges)
    graph.add_node(Node {
        id: "orphan".into(),
        label: "orphan".into(),
        kind: NodeKind::Code,
        source_file: None,
        source_location: None,
        community: None,
        metadata: Default::default(),
    });
    let graph_dir = save_graph(&dir, &graph);

    // Run with --fix
    let mut cmd = assert_cmd::Command::cargo_bin(common::bin_name()).unwrap();
    cmd.args(["lint", "--fix", "--graph-dir", graph_dir.to_str().unwrap()])
        .assert()
        .success()
        .stdout(predicate::str::contains("Fixed"));

    // Reload graph and verify orphan got a community.
    let fixed_graph = KnowledgeGraph::load_from_json(&graph_dir.join("graph.json")).unwrap();
    let orphan = fixed_graph.get_node("orphan").unwrap();
    assert!(orphan.community.is_some(), "orphan should have community after fix");
}

#[test]
fn test_lint_exit_code_on_issues() {
    let dir = TempDir::new().unwrap();
    let mut graph = KnowledgeGraph::new();
    // Isolated node → WARN → exit 1
    graph.add_node(Node {
        id: "solo".into(),
        label: "solo".into(),
        kind: NodeKind::Code,
        source_file: None,
        source_location: None,
        community: None,
        metadata: Default::default(),
    });
    let graph_dir = save_graph(&dir, &graph);

    lint_cmd(&graph_dir)
        .assert()
        .failure(); // exit code != 0
}

#[test]
fn test_lint_no_graph_error() {
    let dir = TempDir::new().unwrap();

    lint_cmd(dir.path())
        .assert()
        .failure()
        .stderr(predicate::str::contains("No graph found"));
}

#[test]
fn test_lint_report_format() {
    let dir = TempDir::new().unwrap();
    let mut graph = KnowledgeGraph::new();
    // Mixed issues: isolated + thin community
    graph.add_node(Node {
        id: "x".into(),
        label: "x".into(),
        kind: NodeKind::Code,
        source_file: None,
        source_location: None,
        community: Some(9),
        metadata: Default::default(),
    });
    graph.add_node(Node {
        id: "y".into(),
        label: "y".into(),
        kind: NodeKind::Code,
        source_file: None,
        source_location: None,
        community: Some(9),
        metadata: Default::default(),
    });
    graph.add_edge("x", "y", make_edge(EdgeKind::Calls, Confidence::Extracted, 1.0));
    // Isolated node
    graph.add_node(Node {
        id: "z".into(),
        label: "z".into(),
        kind: NodeKind::Code,
        source_file: None,
        source_location: None,
        community: None,
        metadata: Default::default(),
    });
    let graph_dir = save_graph(&dir, &graph);

    lint_cmd(&graph_dir)
        .assert()
        .failure()
        .stdout(predicate::str::contains("Graph Health Check"))
        .stdout(predicate::str::contains("Health Score"))
        .stdout(predicate::str::contains("[WARN]"))
        .stdout(predicate::str::contains("[INFO]"));
}
