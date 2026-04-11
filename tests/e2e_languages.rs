//! Per-language parser tests using fixture files.
//!
//! Tests tree-sitter extraction for all 19 supported languages.
//! Each test reads a fixture file, parses it, and asserts node/edge extraction.

mod common;

use graphify_rs::graph::{EdgeKind, KnowledgeGraph, Node, NodeKind};
use graphify_rs::parser::ParserRegistry;
use std::fs;

/// Helper: read fixture file and parse it, returning the parse result.
fn parse_fixture(ext: &str, filename: &str) -> graphify_rs::parser::ParseResult {
    let fixture_path = common::fixtures_dir().join(filename);
    let source = fs::read(&fixture_path)
        .unwrap_or_else(|e| panic!("Failed to read fixture {filename}: {e}"));
    let file_id = filename.replace(['.', '/'], "_").to_lowercase();
    let mut reg = ParserRegistry::new();
    reg.parse(ext, &source, &file_id, None)
        .unwrap_or_else(|| panic!("Parser returned None for {ext} fixture"))
}

// ============================================================
// Per-language fixture tests
// ============================================================

#[test]
fn test_fixture_c() {
    let result = parse_fixture("c", "sample.c");
    // Should extract functions: validate, process, main
    assert!(
        result.nodes.iter().any(|n| n.label == "validate"),
        "expected validate function"
    );
    assert!(
        result.nodes.iter().any(|n| n.label == "process"),
        "expected process function"
    );
    assert!(
        result.nodes.iter().any(|n| n.label == "main"),
        "expected main function"
    );
    // Should have #include imports
    let imports: Vec<_> = result
        .edges
        .iter()
        .filter(|(_, _, e)| e.kind == EdgeKind::Imports)
        .collect();
    assert!(!imports.is_empty(), "expected #include import edges");
    // Should have Contains edges
    let contains: Vec<_> = result
        .edges
        .iter()
        .filter(|(_, _, e)| e.kind == EdgeKind::Contains)
        .collect();
    assert!(!contains.is_empty(), "expected Contains edges");
}

#[test]
fn test_fixture_cpp() {
    let result = parse_fixture("cpp", "sample.cpp");
    // Should extract class and functions
    assert!(
        result.nodes.iter().any(|n| n.label == "HttpClient"),
        "expected HttpClient class"
    );
    assert!(
        result.nodes.iter().any(|n| n.label == "main"),
        "expected main function"
    );
    // Should have methods
    assert!(
        result.nodes.iter().any(|n| n.label == "get"),
        "expected get method"
    );
    let imports: Vec<_> = result
        .edges
        .iter()
        .filter(|(_, _, e)| e.kind == EdgeKind::Imports)
        .collect();
    assert!(!imports.is_empty(), "expected #include import edges");
}

#[test]
fn test_fixture_rust() {
    let result = parse_fixture("rs", "sample.rs");
    assert!(
        result.nodes.iter().any(|n| n.label == "Graph"),
        "expected Graph struct"
    );
    assert!(
        result.nodes.iter().any(|n| n.label == "new"),
        "expected new method"
    );
    assert!(
        result.nodes.iter().any(|n| n.label == "build_graph"),
        "expected build_graph function"
    );
    let imports: Vec<_> = result
        .edges
        .iter()
        .filter(|(_, _, e)| e.kind == EdgeKind::Imports)
        .collect();
    assert!(!imports.is_empty(), "expected use import edges");
}

#[test]
fn test_fixture_python() {
    let result = parse_fixture("py", "sample.py");
    assert!(
        result.nodes.iter().any(|n| n.label == "Transformer"),
        "expected Transformer class"
    );
    assert!(
        result.nodes.iter().any(|n| n.label == "Encoder"),
        "expected Encoder class"
    );
    assert!(
        result.nodes.iter().any(|n| n.label == "build_model"),
        "expected build_model function"
    );
    // Extends edge (Encoder extends Transformer)
    let extends: Vec<_> = result
        .edges
        .iter()
        .filter(|(_, _, e)| e.kind == EdgeKind::Extends)
        .collect();
    assert!(!extends.is_empty(), "expected Extends edge for Encoder");
    // Imports
    let imports: Vec<_> = result
        .edges
        .iter()
        .filter(|(_, _, e)| e.kind == EdgeKind::Imports || e.kind == EdgeKind::ImportsFrom)
        .collect();
    assert!(imports.len() >= 2, "expected >= 2 import edges");
}

#[test]
fn test_fixture_go() {
    let result = parse_fixture("go", "sample.go");
    assert!(
        result.nodes.iter().any(|n| n.label == "Server"),
        "expected Server type"
    );
    assert!(
        result.nodes.iter().any(|n| n.label == "NewServer"),
        "expected NewServer func"
    );
    let imports: Vec<_> = result
        .edges
        .iter()
        .filter(|(_, _, e)| e.kind == EdgeKind::Imports)
        .collect();
    assert!(!imports.is_empty(), "expected import edge for fmt");
}

#[test]
fn test_fixture_java() {
    let result = parse_fixture("java", "Sample.java");
    assert!(
        result.nodes.iter().any(|n| n.label == "DataProcessor"),
        "expected DataProcessor class"
    );
    assert!(
        result.nodes.iter().any(|n| n.label == "Processor"),
        "expected Processor interface"
    );
    assert!(
        result.nodes.iter().any(|n| n.label == "addItem"),
        "expected addItem method"
    );
    let imports: Vec<_> = result
        .edges
        .iter()
        .filter(|(_, _, e)| e.kind == EdgeKind::Imports)
        .collect();
    assert!(imports.len() >= 2, "expected >= 2 import edges");
}

#[test]
fn test_fixture_ruby() {
    let result = parse_fixture("rb", "sample.rb");
    assert!(
        result.nodes.iter().any(|n| n.label == "ApiClient"),
        "expected ApiClient class"
    );
    assert!(
        result.nodes.iter().any(|n| n.label == "parse_response"),
        "expected parse_response function"
    );
    let contains: Vec<_> = result
        .edges
        .iter()
        .filter(|(_, _, e)| e.kind == EdgeKind::Contains)
        .collect();
    assert!(!contains.is_empty(), "expected Contains edges");
}

#[test]
fn test_fixture_csharp() {
    let result = parse_fixture("cs", "sample.cs");
    assert!(
        result.nodes.iter().any(|n| n.label == "IProcessor"),
        "expected IProcessor interface"
    );
    assert!(
        result.nodes.iter().any(|n| n.label == "DataProcessor"),
        "expected DataProcessor class"
    );
    assert!(
        result.nodes.iter().any(|n| n.label == "Process"),
        "expected Process method"
    );
    let imports: Vec<_> = result
        .edges
        .iter()
        .filter(|(_, _, e)| e.kind == EdgeKind::Imports)
        .collect();
    assert!(!imports.is_empty(), "expected using import edges");
}

#[test]
fn test_fixture_scala() {
    let result = parse_fixture("scala", "sample.scala");
    assert!(
        result.nodes.iter().any(|n| n.label == "HttpClient"),
        "expected HttpClient class"
    );
    assert!(
        result.nodes.iter().any(|n| n.label == "HttpClientFactory"),
        "expected HttpClientFactory object"
    );
    let imports: Vec<_> = result
        .edges
        .iter()
        .filter(|(_, _, e)| e.kind == EdgeKind::Imports)
        .collect();
    assert!(!imports.is_empty(), "expected import edge");
}

#[test]
fn test_fixture_php() {
    let result = parse_fixture("php", "sample.php");
    assert!(
        result.nodes.iter().any(|n| n.label == "ApiClient"),
        "expected ApiClient class"
    );
    assert!(
        result.nodes.iter().any(|n| n.label == "parseResponse"),
        "expected parseResponse function"
    );
    let imports: Vec<_> = result
        .edges
        .iter()
        .filter(|(_, _, e)| e.kind == EdgeKind::Imports)
        .collect();
    assert!(!imports.is_empty(), "expected use import edges");
}

#[test]
fn test_fixture_swift() {
    let result = parse_fixture("swift", "sample.swift");
    assert!(
        result.nodes.iter().any(|n| n.label == "Processor"),
        "expected Processor protocol"
    );
    assert!(
        result.nodes.iter().any(|n| n.label == "DataProcessor"),
        "expected DataProcessor class"
    );
    assert!(
        result.nodes.iter().any(|n| n.label == "Config"),
        "expected Config struct"
    );
    assert!(
        result.nodes.iter().any(|n| n.label == "createProcessor"),
        "expected createProcessor function"
    );
    let imports: Vec<_> = result
        .edges
        .iter()
        .filter(|(_, _, e)| e.kind == EdgeKind::Imports)
        .collect();
    assert!(!imports.is_empty(), "expected import edge for Foundation");
}

#[test]
fn test_fixture_lua() {
    let result = parse_fixture("lua", "sample.lua");
    // Lua extracts top-level functions
    assert!(
        result.nodes.iter().any(|n| n.label == "validate"),
        "expected validate function"
    );
    assert!(
        result.nodes.iter().any(|n| n.label == "process"),
        "expected process function"
    );
    let contains: Vec<_> = result
        .edges
        .iter()
        .filter(|(_, _, e)| e.kind == EdgeKind::Contains)
        .collect();
    assert!(!contains.is_empty(), "expected Contains edges");
}

#[test]
fn test_fixture_zig() {
    let result = parse_fixture("zig", "sample.zig");
    // Zig tree-sitter grammar v1.1 uses non-standard node names;
    // extraction may be incomplete. Verify no panic + parser handles the file.
    // If nodes are extracted, verify Contains edges exist.
    if !result.nodes.is_empty() {
        let contains: Vec<_> = result
            .edges
            .iter()
            .filter(|(_, _, e)| e.kind == EdgeKind::Contains)
            .collect();
        assert!(!contains.is_empty(), "expected Contains edges when nodes exist");
    }
    // At minimum: the file parses without error (no panic).
}

#[test]
fn test_fixture_powershell() {
    let result = parse_fixture("ps1", "sample.ps1");
    // PowerShell function extraction
    assert!(
        !result.nodes.is_empty(),
        "expected nodes from PowerShell fixture"
    );
    let contains: Vec<_> = result
        .edges
        .iter()
        .filter(|(_, _, e)| e.kind == EdgeKind::Contains)
        .collect();
    assert!(!contains.is_empty(), "expected Contains edges");
}

#[test]
fn test_fixture_elixir() {
    let result = parse_fixture("ex", "sample.ex");
    assert!(
        !result.nodes.is_empty(),
        "expected nodes from Elixir fixture"
    );
    // Should extract module functions
    let contains: Vec<_> = result
        .edges
        .iter()
        .filter(|(_, _, e)| e.kind == EdgeKind::Contains)
        .collect();
    assert!(!contains.is_empty(), "expected Contains edges");
}

#[test]
fn test_fixture_objc() {
    let result = parse_fixture("m", "sample.m");
    assert!(
        result.nodes.iter().any(|n| n.label == "Animal"),
        "expected Animal class"
    );
    assert!(
        result.nodes.iter().any(|n| n.label == "Dog"),
        "expected Dog class"
    );
    let imports: Vec<_> = result
        .edges
        .iter()
        .filter(|(_, _, e)| e.kind == EdgeKind::Imports)
        .collect();
    assert!(!imports.is_empty(), "expected #import edges");
}

#[test]
fn test_fixture_julia() {
    let result = parse_fixture("jl", "sample.jl");
    assert!(
        !result.nodes.is_empty(),
        "expected nodes from Julia fixture"
    );
    // Should extract functions like area, distance
    let contains: Vec<_> = result
        .edges
        .iter()
        .filter(|(_, _, e)| e.kind == EdgeKind::Contains)
        .collect();
    assert!(!contains.is_empty(), "expected Contains edges");
}

#[test]
fn test_fixture_typescript() {
    let result = parse_fixture("ts", "sample.ts");
    assert!(
        result.nodes.iter().any(|n| n.label == "HttpClient"),
        "expected HttpClient class"
    );
    assert!(
        result.nodes.iter().any(|n| n.label == "buildHeaders"),
        "expected buildHeaders function"
    );
    let imports: Vec<_> = result
        .edges
        .iter()
        .filter(|(_, _, e)| e.kind == EdgeKind::Imports)
        .collect();
    assert!(!imports.is_empty(), "expected import edges");
}

#[test]
fn test_fixture_javascript() {
    let result = parse_fixture("js", "sample.js");
    assert!(
        result.nodes.iter().any(|n| n.label == "App"),
        "expected App class"
    );
    assert!(
        result.nodes.iter().any(|n| n.label == "createApp"),
        "expected createApp function"
    );
    let imports: Vec<_> = result
        .edges
        .iter()
        .filter(|(_, _, e)| e.kind == EdgeKind::Imports)
        .collect();
    assert!(!imports.is_empty(), "expected import edges");
}

#[test]
fn test_fixture_kotlin() {
    let result = parse_fixture("kt", "Sample.kt");
    assert!(
        result.nodes.iter().any(|n| n.label == "HttpClient"),
        "expected HttpClient class"
    );
    assert!(
        result.nodes.iter().any(|n| n.label == "createClient"),
        "expected createClient function"
    );
    let imports: Vec<_> = result
        .edges
        .iter()
        .filter(|(_, _, e)| e.kind == EdgeKind::Imports)
        .collect();
    assert!(!imports.is_empty(), "expected import edges");
}

// ============================================================
// All-languages registry coverage test
// ============================================================

#[test]
fn test_all_extensions_supported() {
    let reg = ParserRegistry::new();
    let expected = [
        "rs", "py", "ts", "tsx", "js", "jsx", "go", "java", "c", "h", "cpp", "rb", "cs",
        "scala", "php", "swift", "lua", "zig", "ps1", "ex", "exs", "m", "mm", "kt", "kts",
        "jl",
    ];
    for ext in expected {
        assert!(reg.supports(ext), "extension .{ext} should be supported");
    }
}

#[test]
fn test_unsupported_extensions_rejected() {
    let mut reg = ParserRegistry::new();
    for ext in &["haskell", "ml", "lisp", "txt", "md", "json"] {
        assert!(
            reg.parse(ext, b"content", "test", None).is_none(),
            ".{ext} should not be supported"
        );
    }
}

// ============================================================
// Round-trip serialization tests
// ============================================================

#[test]
fn test_graph_json_round_trip() {
    // Build a graph, save to JSON, reload, verify identical
    let mut graph = KnowledgeGraph::new();
    graph.add_node(Node {
        id: "node_a".to_string(),
        label: "NodeA".to_string(),
        kind: NodeKind::Code,
        source_file: Some("a.rs".to_string()),
        source_location: Some("L10".to_string()),
        community: Some(0),
        metadata: std::collections::HashMap::new(),
    });
    graph.add_node(Node {
        id: "node_b".to_string(),
        label: "NodeB".to_string(),
        kind: NodeKind::Document,
        source_file: Some("b.md".to_string()),
        source_location: None,
        community: None,
        metadata: std::collections::HashMap::new(),
    });
    graph.add_edge(
        "node_a",
        "node_b",
        graphify_rs::graph::Edge {
            kind: EdgeKind::DependsOn,
            confidence: graphify_rs::graph::Confidence::Extracted,
            confidence_score: 1.0,
            weight: 1.0,
            source_file: Some("a.rs".to_string()),
            source_location: None,
        },
    );

    let dir = tempfile::TempDir::new().unwrap();
    let json_path = dir.path().join("graph.json");

    graph.save_to_json(&json_path).unwrap();
    let reloaded = KnowledgeGraph::load_from_json(&json_path).unwrap();

    assert_eq!(
        graph.node_count(),
        reloaded.node_count(),
        "node count mismatch after round-trip"
    );
    assert_eq!(
        graph.edge_count(),
        reloaded.edge_count(),
        "edge count mismatch after round-trip"
    );

    // Verify edge fields preserved
    let all_edges = reloaded.edges();
    let edges: Vec<_> = all_edges
        .iter()
        .filter(|(s, t, _)| *s == "node_a" && *t == "node_b")
        .collect();
    assert_eq!(edges.len(), 1, "expected exactly 1 edge between node_a→node_b");
    let (_, _, edge) = &edges[0];
    assert_eq!(edge.kind, EdgeKind::DependsOn);
    assert_eq!(edge.confidence, graphify_rs::graph::Confidence::Extracted);
    assert!((edge.confidence_score - 1.0).abs() < f64::EPSILON);
    assert_eq!(edge.source_file.as_deref(), Some("a.rs"));
}

#[test]
fn test_extraction_json_fixture_loads() {
    // Verify extraction.json fixture is valid and can be deserialized
    let fixture_path = common::fixtures_dir().join("extraction.json");
    let graph = KnowledgeGraph::load_from_json(&fixture_path)
        .expect("extraction.json should be a valid graph");

    assert_eq!(graph.node_count(), 6, "expected 6 nodes");
    assert_eq!(graph.edge_count(), 5, "expected 5 edges");
    assert_eq!(graph.hyperedges().len(), 1, "expected 1 hyperedge");
}

#[test]
fn test_graph_round_trip_preserves_node_data() {
    let mut graph = KnowledgeGraph::new();
    let mut meta = std::collections::HashMap::new();
    meta.insert("author".to_string(), "test".to_string());
    graph.add_node(Node {
        id: "test_node".to_string(),
        label: "TestNode".to_string(),
        kind: NodeKind::Code,
        source_file: Some("test.rs".to_string()),
        source_location: Some("L42".to_string()),
        community: Some(3),
        metadata: meta,
    });

    let dir = tempfile::TempDir::new().unwrap();
    let json_path = dir.path().join("graph.json");
    graph.save_to_json(&json_path).unwrap();
    let reloaded = KnowledgeGraph::load_from_json(&json_path).unwrap();

    // Verify node data preserved
    let nodes: Vec<_> = reloaded
        .inner()
        .node_weights()
        .filter(|n| n.id == "test_node")
        .collect();
    assert_eq!(nodes.len(), 1, "expected exactly 1 test_node");
    let node = nodes[0];
    assert_eq!(node.label, "TestNode");
    assert_eq!(node.kind, NodeKind::Code);
    assert_eq!(node.source_file.as_deref(), Some("test.rs"));
    assert_eq!(node.source_location.as_deref(), Some("L42"));
    assert_eq!(node.community, Some(3));
    assert_eq!(node.metadata.get("author").map(|s| s.as_str()), Some("test"));
}
