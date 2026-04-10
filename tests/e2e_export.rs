//! E2E tests for the Export command — 6 formats + validation.

mod common;

use graphify_rs::export::{export_graph, ExportFormat};
use graphify_rs::graph::{Confidence, Edge, EdgeKind, KnowledgeGraph, Node, NodeKind};
use std::path::Path;
use tempfile::TempDir;

fn make_node(id: &str, community: Option<u32>) -> Node {
    Node {
        id: id.to_string(),
        label: id.to_string(),
        kind: NodeKind::Code,
        source_file: Some(format!("{id}.rs")),
        source_location: None,
        community,
        metadata: Default::default(),
    }
}

fn make_edge(kind: EdgeKind) -> Edge {
    Edge {
        kind,
        confidence: Confidence::Extracted,
        confidence_score: 1.0,
        weight: 1.0,
        source_file: None,
        source_location: None,
    }
}

/// Build a small test graph with 2 communities.
fn build_test_graph() -> KnowledgeGraph {
    let mut g = KnowledgeGraph::new();
    g.add_node(make_node("main_py", Some(0)));
    g.add_node(make_node("lib_rs", Some(0)));
    g.add_node(make_node("index_ts", Some(1)));
    g.add_node(make_node("readme_md", None));

    g.add_edge("main_py", "lib_rs", make_edge(EdgeKind::Imports));
    g.add_edge("readme_md", "main_py", make_edge(EdgeKind::Documents));
    g.add_edge(
        "index_ts",
        "lib_rs",
        Edge {
            kind: EdgeKind::ConceptuallyRelatedTo,
            confidence: Confidence::Ambiguous,
            confidence_score: 0.2,
            weight: 0.2,
            source_file: None,
            source_location: None,
        },
    );
    g
}

#[test]
fn test_export_json() {
    let dir = TempDir::new().unwrap();
    let output = dir.path().join("graph.json");
    let graph = build_test_graph();

    export_graph(&graph, &ExportFormat::Json, &output).unwrap();

    let content = std::fs::read_to_string(&output).unwrap();
    let json: serde_json::Value = serde_json::from_str(&content).unwrap();

    assert_eq!(json["directed"], true);
    assert!(json["nodes"].is_array());
    assert!(json["edges"].is_array());
    assert_eq!(json["nodes"].as_array().unwrap().len(), 4);
    assert_eq!(json["edges"].as_array().unwrap().len(), 3);
}

#[test]
fn test_export_json_default_format() {
    // Verify ExportFormat parsing defaults work
    let format = ExportFormat::from_str_loose("json").unwrap();
    assert_eq!(format, ExportFormat::Json);

    // Also test that empty/missing defaults to json in the command args
    let format = ExportFormat::from_str_loose("JSON").unwrap();
    assert_eq!(format, ExportFormat::Json);
}

#[test]
fn test_export_html() {
    let dir = TempDir::new().unwrap();
    let output = dir.path().join("graph.html");
    let graph = build_test_graph();

    export_graph(&graph, &ExportFormat::Html, &output).unwrap();

    let content = std::fs::read_to_string(&output).unwrap();
    assert!(content.contains("<!DOCTYPE html>"));
    assert!(content.contains("vis-network"));
    assert!(content.contains("main_py"));
}

#[test]
fn test_export_html_valid_structure() {
    let dir = TempDir::new().unwrap();
    let output = dir.path().join("graph.html");
    let graph = build_test_graph();

    export_graph(&graph, &ExportFormat::Html, &output).unwrap();

    let content = std::fs::read_to_string(&output).unwrap();

    // Has vis.js script tag
    assert!(content.contains("<script"), "Should contain script tags");
    // Has node/edge data
    assert!(content.contains("nodesData"), "Should contain node dataset");
    assert!(content.contains("edgesData"), "Should contain edge dataset");
    // Dark theme colors
    assert!(content.contains("#1a1a2e"), "Should have dark background");
    // Community palette colors
    assert!(content.contains("#4e79a7"), "Should have community palette color");
    // Search input
    assert!(content.contains("search"), "Should have search functionality");
    // Physics toggle
    assert!(
        content.contains("toggle-physics"),
        "Should have physics toggle"
    );
}

#[test]
fn test_export_graphml() {
    let dir = TempDir::new().unwrap();
    let output = dir.path().join("graph.graphml");
    let graph = build_test_graph();

    export_graph(&graph, &ExportFormat::GraphMl, &output).unwrap();

    let content = std::fs::read_to_string(&output).unwrap();
    assert!(content.contains("<graphml"));
    assert!(content.contains("<node id="));
    assert!(content.contains("<edge "));
}

#[test]
fn test_export_graphml_valid_xml() {
    let dir = TempDir::new().unwrap();
    let output = dir.path().join("graph.graphml");
    let graph = build_test_graph();

    export_graph(&graph, &ExportFormat::GraphMl, &output).unwrap();

    let content = std::fs::read_to_string(&output).unwrap();

    // Valid XML header
    assert!(
        content.starts_with("<?xml version=\"1.0\""),
        "Should start with XML declaration"
    );
    // Namespace
    assert!(
        content.contains("graphml.graphdrawing.org"),
        "Should have graphml namespace"
    );
    // Key definitions for node/edge attributes
    assert!(
        content.contains(r#"<key id="label""#),
        "Should define label key"
    );
    assert!(
        content.contains(r#"<key id="edge_kind""#),
        "Should define edge_kind key"
    );
    // Data elements
    assert!(
        content.contains(r#"<data key="label">"#),
        "Should have label data"
    );
    // Proper closing
    assert!(
        content.contains("</graphml>"),
        "Should close graphml tag"
    );
}

#[test]
fn test_export_obsidian() {
    let dir = TempDir::new().unwrap();
    let output = dir.path().join("vault");
    let graph = build_test_graph();

    export_graph(&graph, &ExportFormat::Obsidian, &output).unwrap();

    // Should create directory with index.md
    assert!(output.join("index.md").exists(), "Should have index.md");
    // Should have community files (prefixed with _COMMUNITY_)
    let entries: Vec<_> = std::fs::read_dir(&output)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| {
            e.file_name()
                .to_string_lossy()
                .starts_with("_COMMUNITY_")
        })
        .collect();
    assert!(
        !entries.is_empty(),
        "Should have at least one _COMMUNITY_ file"
    );
    // Should have .obsidian/graph.json
    assert!(
        output.join(".obsidian").join("graph.json").exists(),
        "Should have .obsidian/graph.json"
    );
}

#[test]
fn test_export_obsidian_node_files() {
    let dir = TempDir::new().unwrap();
    let output = dir.path().join("vault");
    let graph = build_test_graph();

    export_graph(&graph, &ExportFormat::Obsidian, &output).unwrap();

    // index.md should contain wiki links to communities
    let index = std::fs::read_to_string(output.join("index.md")).unwrap();
    assert!(
        index.contains("[[_COMMUNITY_"),
        "Index should link to community files with _COMMUNITY_ prefix"
    );

    // Find first community file and verify it has wiki links + metadata
    let comm_file = std::fs::read_dir(&output)
        .unwrap()
        .filter_map(|e| e.ok())
        .find(|e| {
            e.file_name()
                .to_string_lossy()
                .starts_with("_COMMUNITY_")
        })
        .expect("Should have at least one community file");
    let comm_content = std::fs::read_to_string(comm_file.path()).unwrap();
    assert!(
        comm_content.contains("[["),
        "Community file should have wiki links"
    );
    // Should have YAML frontmatter
    assert!(
        comm_content.starts_with("---"),
        "Community file should have YAML frontmatter"
    );
    // Should have Dataview query
    assert!(
        comm_content.contains("```dataview"),
        "Community file should have Dataview query"
    );
}

#[test]
fn test_export_obsidian_frontmatter_and_tags() {
    let dir = TempDir::new().unwrap();
    let output = dir.path().join("vault");
    let graph = build_test_graph();

    export_graph(&graph, &ExportFormat::Obsidian, &output).unwrap();

    // God-node files should have YAML frontmatter with tags
    let god_file = std::fs::read_dir(&output)
        .unwrap()
        .filter_map(|e| e.ok())
        .find(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            name.ends_with(".md")
                && !name.starts_with("_COMMUNITY_")
                && name != "index.md"
        })
        .expect("Should have at least one god-node file");
    let content = std::fs::read_to_string(god_file.path()).unwrap();

    // YAML frontmatter
    assert!(content.starts_with("---"), "Should start with YAML frontmatter");
    assert!(content.contains("source_file:"), "Should have source_file in frontmatter");
    assert!(content.contains("type:"), "Should have type in frontmatter");
    assert!(content.contains("community:"), "Should have community in frontmatter");
    assert!(content.contains("tags:"), "Should have tags in frontmatter");
    assert!(content.contains("graphify/"), "Should have graphify/ tags");
    assert!(content.contains("community/"), "Should have community/ tags");
}

#[test]
fn test_export_obsidian_graph_json() {
    let dir = TempDir::new().unwrap();
    let output = dir.path().join("vault");
    let graph = build_test_graph();

    export_graph(&graph, &ExportFormat::Obsidian, &output).unwrap();

    // .obsidian/graph.json should exist and be valid JSON
    let graph_json_path = output.join(".obsidian").join("graph.json");
    assert!(graph_json_path.exists(), ".obsidian/graph.json should exist");

    let content = std::fs::read_to_string(&graph_json_path).unwrap();
    let json: serde_json::Value = serde_json::from_str(&content).unwrap();
    assert!(
        json["colorGroups"].is_array(),
        "graph.json should have colorGroups array"
    );
}

#[test]
fn test_export_obsidian_inter_community_edges() {
    let dir = TempDir::new().unwrap();
    let output = dir.path().join("vault");
    let graph = build_test_graph();

    export_graph(&graph, &ExportFormat::Obsidian, &output).unwrap();

    // At least one community file should have inter-community edges
    // (index_ts in comm 1 connects to lib_rs in comm 0)
    let mut found_cross_edges = false;
    for entry in std::fs::read_dir(&output).unwrap().filter_map(|e| e.ok()) {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with("_COMMUNITY_") {
            let content = std::fs::read_to_string(entry.path()).unwrap();
            if content.contains("Connections to other communities") {
                found_cross_edges = true;
                break;
            }
        }
    }
    assert!(
        found_cross_edges,
        "At least one community should show inter-community edges"
    );
}

#[test]
fn test_export_neo4j_cypher() {
    let dir = TempDir::new().unwrap();
    let output = dir.path().join("graph.cypher");
    let graph = build_test_graph();

    export_graph(&graph, &ExportFormat::Neo4j, &output).unwrap();

    let content = std::fs::read_to_string(&output).unwrap();
    assert!(content.contains("MERGE"), "Should use MERGE statements");
    assert!(content.contains("main_py"), "Should contain node IDs");
}

#[test]
fn test_export_neo4j_valid_cypher() {
    let dir = TempDir::new().unwrap();
    let output = dir.path().join("graph.cypher");
    let graph = build_test_graph();

    export_graph(&graph, &ExportFormat::Neo4j, &output).unwrap();

    let content = std::fs::read_to_string(&output).unwrap();

    // Node creation
    assert!(
        content.contains("MERGE (n:"),
        "Should create nodes with MERGE"
    );
    assert!(
        content.contains("id: '"),
        "Should have id property"
    );
    assert!(
        content.contains("label: '"),
        "Should have label property"
    );

    // Relationship creation
    assert!(
        content.contains("MATCH (a {id:"),
        "Should match nodes for relationships"
    );
    assert!(
        content.contains("MERGE (a)-["),
        "Should create relationships"
    );
    assert!(
        content.contains("confidence:"),
        "Should have confidence property on edges"
    );
}

#[test]
fn test_export_svg() {
    // SVG requires graphviz `dot` to be installed.
    // Skip if not available rather than failing the test suite.
    let dot_available = std::process::Command::new("dot")
        .arg("-V")
        .output()
        .is_ok();

    if !dot_available {
        eprintln!("Skipping SVG test: graphviz 'dot' not found");
        return;
    }

    let dir = TempDir::new().unwrap();
    let output = dir.path().join("graph.svg");
    let graph = build_test_graph();

    export_graph(&graph, &ExportFormat::Svg, &output).unwrap();

    let content = std::fs::read_to_string(&output).unwrap();
    assert!(content.contains("<svg"), "Should produce SVG output");
}

#[test]
fn test_export_custom_output_path() {
    let dir = TempDir::new().unwrap();
    let custom_path = dir.path().join("custom").join("output").join("my_graph.json");
    let graph = build_test_graph();

    // Parent dir doesn't exist yet — export_graph writes to a path,
    // but the caller (command) creates dirs. Test at the module level.
    std::fs::create_dir_all(custom_path.parent().unwrap()).unwrap();
    export_graph(&graph, &ExportFormat::Json, &custom_path).unwrap();

    assert!(custom_path.exists(), "Should write to custom path");
    let content = std::fs::read_to_string(&custom_path).unwrap();
    let json: serde_json::Value = serde_json::from_str(&content).unwrap();
    assert_eq!(json["nodes"].as_array().unwrap().len(), 4);
}

#[test]
fn test_export_no_graph_error() {
    // ExportFormat parsing works, but loading a missing graph should fail.
    let result = KnowledgeGraph::load_from_json(Path::new("/nonexistent/graph.json"));
    assert!(result.is_err(), "Should fail when graph.json doesn't exist");
}

#[test]
fn test_export_invalid_format() {
    // Invalid format string should return None
    assert!(
        ExportFormat::from_str_loose("foobar").is_none(),
        "Invalid format should return None"
    );
    assert!(
        ExportFormat::from_str_loose("xml").is_none(),
        "'xml' is not a valid format (use 'graphml')"
    );

    // Valid format names should be listed
    let names = ExportFormat::valid_names();
    assert!(names.contains(&"json"));
    assert!(names.contains(&"html"));
    assert!(names.contains(&"graphml"));
    assert!(names.contains(&"obsidian"));
    assert!(names.contains(&"svg"));
    assert!(names.contains(&"neo4j"));
}
