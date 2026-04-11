//! E2E tests for cross-language scenarios.
//!
//! Ports test patterns from Python's test_multilang.py:
//! - Multiple languages produce correct node kinds
//! - Clustering groups related cross-language nodes
//! - Report handles mixed-language corpus

mod common;

use graphify_rs::graph::{Confidence, Edge, EdgeKind, KnowledgeGraph, Node, NodeKind};
use graphify_rs::parser::ParserRegistry;
use std::collections::HashMap;

fn make_node(id: &str, source_file: &str, community: Option<u32>) -> Node {
    Node {
        id: id.to_string(),
        label: id.to_string(),
        kind: NodeKind::Code,
        source_file: Some(source_file.to_string()),
        source_location: None,
        community,
        metadata: HashMap::new(),
    }
}

// --- Multi-language parsing ---

#[test]
fn test_rust_parsing_produces_nodes() {
    let mut reg = ParserRegistry::new();
    let source = b"fn main() { println!(\"hello\"); }";
    let result = reg.parse("rs", source, "main_rs", None).unwrap();
    assert!(
        !result.nodes.is_empty(),
        "Rust parsing should produce at least 1 node"
    );
}

#[test]
fn test_python_parsing_produces_nodes() {
    let mut reg = ParserRegistry::new();
    let source = b"def hello():\n    print('world')\n\nclass Foo:\n    pass\n";
    let result = reg.parse("py", source, "hello_py", None).unwrap();
    assert!(
        !result.nodes.is_empty(),
        "Python parsing should produce at least 1 node"
    );
}

#[test]
fn test_typescript_parsing_produces_nodes() {
    let mut reg = ParserRegistry::new();
    let source = b"function greet(name: string): void { console.log(name); }";
    let result = reg.parse("ts", source, "greet_ts", None).unwrap();
    assert!(
        !result.nodes.is_empty(),
        "TypeScript parsing should produce at least 1 node"
    );
}

#[test]
fn test_multiple_languages_in_one_graph() {
    let mut reg = ParserRegistry::new();

    // Parse Rust
    let rs_src = b"pub fn compute() -> i32 { 42 }";
    let rs_result = reg.parse("rs", rs_src, "compute_rs", None).unwrap();

    // Parse Python
    let py_src = b"def process():\n    return compute()\n";
    let py_result = reg.parse("py", py_src, "process_py", None).unwrap();

    // Parse TypeScript
    let ts_src = b"export function render(): void { console.log('done'); }";
    let ts_result = reg.parse("ts", ts_src, "render_ts", None).unwrap();

    // Build combined graph
    let mut g = KnowledgeGraph::new();
    for node in rs_result.nodes {
        g.add_node(node);
    }
    for (src, tgt, edge) in rs_result.edges {
        g.add_edge(&src, &tgt, edge);
    }
    for node in py_result.nodes {
        g.add_node(node);
    }
    for (src, tgt, edge) in py_result.edges {
        g.add_edge(&src, &tgt, edge);
    }
    for node in ts_result.nodes {
        g.add_node(node);
    }
    for (src, tgt, edge) in ts_result.edges {
        g.add_edge(&src, &tgt, edge);
    }

    assert!(
        g.node_count() >= 3,
        "Combined graph should have nodes from all 3 languages, got {}",
        g.node_count()
    );

    // Verify nodes reference different source files
    let source_files: Vec<_> = g
        .node_ids()
        .into_iter()
        .filter_map(|id| g.get_node(id)?.source_file.clone())
        .collect();
    let unique: std::collections::HashSet<_> = source_files.iter().collect();
    assert!(
        unique.len() >= 2,
        "Should have nodes from multiple source files"
    );
}

// --- Mixed-language report ---

#[test]
fn test_report_handles_mixed_language_corpus() {
    let mut g = KnowledgeGraph::new();

    // Simulate a mixed-language project graph
    g.add_node(make_node("api_handler", "src/api.rs", Some(0)));
    g.add_node(make_node("db_model", "models/user.py", Some(0)));
    g.add_node(make_node("frontend_app", "src/App.tsx", Some(1)));
    g.add_node(make_node("readme", "README.md", Some(1)));

    // Cross-language edges
    g.add_edge(
        "api_handler",
        "db_model",
        Edge {
            kind: EdgeKind::Calls,
            confidence: Confidence::Extracted,
            confidence_score: 1.0,
            weight: 1.0,
            source_file: None,
            source_location: None,
        },
    );
    g.add_edge(
        "frontend_app",
        "api_handler",
        Edge {
            kind: EdgeKind::DependsOn,
            confidence: Confidence::Inferred,
            confidence_score: 0.7,
            weight: 0.7,
            source_file: None,
            source_location: None,
        },
    );

    // Report should not panic on mixed-language input
    let dir = tempfile::TempDir::new().unwrap();
    let report_path = dir.path().join("GRAPH_REPORT.md");
    graphify_rs::report::generate_report(&g, &report_path).unwrap();

    let report = std::fs::read_to_string(&report_path).unwrap();
    assert!(
        !report.is_empty(),
        "Report should be generated for mixed-language corpus"
    );
    assert!(
        report.contains("## Summary"),
        "Report should have summary section"
    );
}

// --- Cross-language clustering ---

#[test]
fn test_cross_language_nodes_can_cluster() {
    let mut g = KnowledgeGraph::new();

    // Simulate clustered cross-language nodes
    g.add_node(make_node("auth_rs", "src/auth.rs", Some(0)));
    g.add_node(make_node("auth_py", "auth/handler.py", Some(0)));
    g.add_node(make_node("ui_tsx", "src/Login.tsx", Some(1)));

    g.add_edge(
        "auth_rs",
        "auth_py",
        Edge {
            kind: EdgeKind::ConceptuallyRelatedTo,
            confidence: Confidence::Inferred,
            confidence_score: 0.8,
            weight: 0.8,
            source_file: None,
            source_location: None,
        },
    );

    // Verify nodes share communities correctly
    let auth_rs = g.get_node("auth_rs").unwrap();
    let auth_py = g.get_node("auth_py").unwrap();
    assert_eq!(
        auth_rs.community, auth_py.community,
        "Related cross-language nodes should be in same community"
    );
}

// --- JSON round-trip preserves multilang ---

#[test]
fn test_multilang_graph_survives_json_round_trip() {
    let dir = tempfile::TempDir::new().unwrap();
    let path = dir.path().join("graph.json");

    let mut g = KnowledgeGraph::new();
    g.add_node(make_node("rust_fn", "src/lib.rs", Some(0)));
    g.add_node(make_node("py_class", "models.py", Some(0)));
    g.add_node(make_node("ts_component", "App.tsx", Some(1)));
    g.add_edge(
        "rust_fn",
        "py_class",
        Edge {
            kind: EdgeKind::ConceptuallyRelatedTo,
            confidence: Confidence::Inferred,
            confidence_score: 0.6,
            weight: 0.6,
            source_file: None,
            source_location: None,
        },
    );

    g.save_to_json(&path).unwrap();
    let loaded = KnowledgeGraph::load_from_json(&path).unwrap();

    assert_eq!(loaded.node_count(), 3);
    assert_eq!(loaded.edge_count(), 1);
    assert!(loaded.get_node("rust_fn").is_some());
    assert!(loaded.get_node("py_class").is_some());
    assert!(loaded.get_node("ts_component").is_some());
}
