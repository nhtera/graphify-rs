//! E2E tests for the Report command — 8 tests covering all report sections.

mod common;

use graphify_rs::graph::{Confidence, Edge, EdgeKind, KnowledgeGraph, Node, NodeKind};
use graphify_rs::report::generate_report;
use tempfile::TempDir;

fn make_node(id: &str, kind: NodeKind, community: Option<u32>) -> Node {
    Node {
        id: id.to_string(),
        label: id.to_string(),
        kind,
        source_file: Some(format!("{id}.rs")),
        source_location: None,
        community,
        metadata: Default::default(),
    }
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

/// Build a test graph with 2 communities, god nodes, surprising edges, and gaps.
fn build_report_graph() -> KnowledgeGraph {
    let mut g = KnowledgeGraph::new();

    // Community 0: code cluster (4 nodes)
    g.add_node(make_node("main_py", NodeKind::Code, Some(0)));
    g.add_node(make_node("lib_rs", NodeKind::Code, Some(0)));
    g.add_node(make_node("utils_py", NodeKind::Code, Some(0)));
    g.add_node(make_node("config_rs", NodeKind::Code, Some(0)));

    // Community 1: doc cluster (3 nodes)
    g.add_node(make_node("readme_md", NodeKind::Document, Some(1)));
    g.add_node(make_node("guide_md", NodeKind::Document, Some(1)));
    g.add_node(make_node("api_docs", NodeKind::Document, Some(1)));

    // Isolated node (no community, degree 0)
    g.add_node(make_node("orphan_txt", NodeKind::Document, None));

    // Thin community 2 (only 2 nodes)
    g.add_node(make_node("test_a", NodeKind::Code, Some(2)));
    g.add_node(make_node("test_b", NodeKind::Code, Some(2)));

    // Edges within community 0 (make main_py a god node)
    g.add_edge("main_py", "lib_rs", make_edge(EdgeKind::Imports, Confidence::Extracted, 1.0));
    g.add_edge("main_py", "utils_py", make_edge(EdgeKind::Imports, Confidence::Extracted, 1.0));
    g.add_edge("main_py", "config_rs", make_edge(EdgeKind::Imports, Confidence::Extracted, 1.0));
    g.add_edge("lib_rs", "utils_py", make_edge(EdgeKind::Calls, Confidence::Extracted, 0.9));

    // Edges within community 1
    g.add_edge("readme_md", "guide_md", make_edge(EdgeKind::Documents, Confidence::Extracted, 1.0));
    g.add_edge("readme_md", "api_docs", make_edge(EdgeKind::Documents, Confidence::Extracted, 1.0));

    // Cross-community surprising edge (ambiguous, low score)
    g.add_edge(
        "api_docs",
        "lib_rs",
        make_edge(EdgeKind::ConceptuallyRelatedTo, Confidence::Ambiguous, 0.2),
    );

    // Another cross-community edge (inferred)
    g.add_edge(
        "guide_md",
        "main_py",
        make_edge(EdgeKind::Documents, Confidence::Inferred, 0.5),
    );

    // Edge in thin community
    g.add_edge("test_a", "test_b", make_edge(EdgeKind::Calls, Confidence::Extracted, 1.0));

    // Hyperedge: 3 nodes all import lib_rs
    // main_py->lib_rs already exists, add more
    g.add_edge("config_rs", "lib_rs", make_edge(EdgeKind::Imports, Confidence::Extracted, 0.9));
    g.add_edge("utils_py", "lib_rs", make_edge(EdgeKind::Imports, Confidence::Extracted, 0.8));

    g
}

#[test]
fn test_report_generates_markdown() {
    let dir = TempDir::new().unwrap();
    let output = dir.path().join("GRAPH_REPORT.md");
    let graph = build_report_graph();

    generate_report(&graph, &output).unwrap();

    let content = std::fs::read_to_string(&output).unwrap();
    assert!(content.contains("# Knowledge Graph Report"));
    assert!(content.contains("## Summary"));
    assert!(content.contains("## God Nodes"));
    assert!(content.contains("## Surprising Connections"));
    assert!(content.contains("## Communities"));
    assert!(content.contains("## Gaps & Issues"));
    assert!(content.contains("## Suggested Questions"));
}

#[test]
fn test_report_god_nodes() {
    let dir = TempDir::new().unwrap();
    let output = dir.path().join("report.md");
    let graph = build_report_graph();

    generate_report(&graph, &output).unwrap();

    let content = std::fs::read_to_string(&output).unwrap();
    // main_py has the most connections (6 edges: 3 imports out + 1 inferred in + more)
    assert!(content.contains("**main_py**"), "Should list main_py as god node");
    assert!(content.contains("edges"), "Should show edge count");
}

#[test]
fn test_report_communities() {
    let dir = TempDir::new().unwrap();
    let output = dir.path().join("report.md");
    let graph = build_report_graph();

    generate_report(&graph, &output).unwrap();

    let content = std::fs::read_to_string(&output).unwrap();
    assert!(content.contains("### Community 0"), "Should have community 0 section");
    assert!(content.contains("### Community 1"), "Should have community 1 section");
    assert!(content.contains("Cohesion:"), "Should show cohesion score");
    assert!(content.contains("Top nodes:"), "Should show top nodes");
    assert!(content.contains("Size:"), "Should show community size");
}

#[test]
fn test_report_surprising_connections() {
    let dir = TempDir::new().unwrap();
    let output = dir.path().join("report.md");
    let graph = build_report_graph();

    generate_report(&graph, &output).unwrap();

    let content = std::fs::read_to_string(&output).unwrap();
    // The ambiguous cross-community edge should be listed
    assert!(
        content.contains("Ambiguous") || content.contains("Inferred"),
        "Should list low-confidence or cross-community edges"
    );
}

#[test]
fn test_report_gaps() {
    let dir = TempDir::new().unwrap();
    let output = dir.path().join("report.md");
    let graph = build_report_graph();

    generate_report(&graph, &output).unwrap();

    let content = std::fs::read_to_string(&output).unwrap();
    // orphan_txt has degree 0
    assert!(
        content.contains("orphan_txt"),
        "Should list isolated orphan node"
    );
    // Community 2 has only 2 nodes
    assert!(
        content.contains("Community 2"),
        "Should flag thin community 2"
    );
}

#[test]
fn test_report_suggested_questions() {
    let dir = TempDir::new().unwrap();
    let output = dir.path().join("report.md");
    let graph = build_report_graph();

    generate_report(&graph, &output).unwrap();

    let content = std::fs::read_to_string(&output).unwrap();
    // Should have numbered questions
    assert!(content.contains("1."), "Should have at least one question");
    // God node question references main_py
    assert!(
        content.contains("main_py") || content.contains("lib_rs"),
        "Questions should reference actual graph entities"
    );
    // Isolated node question
    assert!(
        content.contains("isolated"),
        "Should ask about isolated components"
    );
}

#[test]
fn test_report_custom_output() {
    let dir = TempDir::new().unwrap();
    let custom = dir.path().join("custom").join("my_report.md");
    let graph = build_report_graph();

    // Create parent dir
    std::fs::create_dir_all(custom.parent().unwrap()).unwrap();
    generate_report(&graph, &custom).unwrap();

    assert!(custom.exists(), "Should write to custom path");
    let content = std::fs::read_to_string(&custom).unwrap();
    assert!(content.contains("# Knowledge Graph Report"));
}

#[test]
fn test_report_hyperedges() {
    let dir = TempDir::new().unwrap();
    let output = dir.path().join("report.md");
    let graph = build_report_graph();

    generate_report(&graph, &output).unwrap();

    let content = std::fs::read_to_string(&output).unwrap();
    // lib_rs is imported by main_py, config_rs, utils_py (3+ edges of Imports kind)
    assert!(
        content.contains("lib_rs") && content.contains("Imports"),
        "Should detect hyperedge pattern for lib_rs with 3+ import sources"
    );
}
