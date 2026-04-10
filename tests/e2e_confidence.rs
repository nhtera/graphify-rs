//! E2E tests for confidence score propagation through the pipeline.
//!
//! Ports test patterns from Python's test_confidence.py:
//! - EXTRACTED edges get score 1.0
//! - INFERRED edges get score 0.4–0.9
//! - AMBIGUOUS edges get score 0.1–0.3
//! - Confidence survives JSON serialization round-trip
//! - Export preserves confidence_score on edges

mod common;

use graphify_rs::graph::{Confidence, Edge, EdgeKind, KnowledgeGraph, Node, NodeKind};
use std::collections::HashMap;
use tempfile::TempDir;

fn make_node(id: &str) -> Node {
    Node {
        id: id.to_string(),
        label: id.to_string(),
        kind: NodeKind::Code,
        source_file: Some(format!("{id}.rs")),
        source_location: None,
        community: Some(0),
        metadata: HashMap::new(),
    }
}

fn make_edge(confidence: Confidence) -> Edge {
    Edge {
        kind: EdgeKind::Calls,
        confidence: confidence.clone(),
        confidence_score: confidence.default_score(),
        weight: confidence.default_score(),
        source_file: None,
        source_location: None,
    }
}

// --- Confidence default scores ---

#[test]
fn test_extracted_default_score() {
    assert_eq!(Confidence::Extracted.default_score(), 1.0);
}

#[test]
fn test_inferred_default_score() {
    let score = Confidence::Inferred.default_score();
    assert!(
        (0.4..=0.9).contains(&score),
        "INFERRED default score {score} should be in 0.4–0.9"
    );
}

#[test]
fn test_ambiguous_default_score() {
    let score = Confidence::Ambiguous.default_score();
    assert!(
        (0.1..=0.3).contains(&score),
        "AMBIGUOUS default score {score} should be in 0.1–0.3"
    );
}

// --- Edge confidence propagation ---

#[test]
fn test_edge_carries_confidence_score() {
    let mut g = KnowledgeGraph::new();
    g.add_node(make_node("a"));
    g.add_node(make_node("b"));
    g.add_edge("a", "b", make_edge(Confidence::Inferred));

    let edges = g.edges();
    assert_eq!(edges.len(), 1);
    let (_, _, edge) = &edges[0];
    assert_eq!(edge.confidence, Confidence::Inferred);
    assert_eq!(edge.confidence_score, Confidence::Inferred.default_score());
}

#[test]
fn test_multiple_confidence_levels_coexist() {
    let mut g = KnowledgeGraph::new();
    g.add_node(make_node("a"));
    g.add_node(make_node("b"));
    g.add_node(make_node("c"));
    g.add_edge("a", "b", make_edge(Confidence::Extracted));
    g.add_edge("b", "c", make_edge(Confidence::Ambiguous));

    let edges = g.edges();
    assert_eq!(edges.len(), 2);

    let extracted: Vec<_> = edges
        .iter()
        .filter(|(_, _, e)| e.confidence == Confidence::Extracted)
        .collect();
    let ambiguous: Vec<_> = edges
        .iter()
        .filter(|(_, _, e)| e.confidence == Confidence::Ambiguous)
        .collect();
    assert_eq!(extracted.len(), 1);
    assert_eq!(ambiguous.len(), 1);
    assert!(extracted[0].2.confidence_score > ambiguous[0].2.confidence_score);
}

// --- JSON round-trip ---

#[test]
fn test_confidence_survives_json_round_trip() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("graph.json");

    let mut g = KnowledgeGraph::new();
    g.add_node(make_node("x"));
    g.add_node(make_node("y"));
    g.add_edge(
        "x",
        "y",
        Edge {
            kind: EdgeKind::Imports,
            confidence: Confidence::Ambiguous,
            confidence_score: 0.15,
            weight: 0.15,
            source_file: Some("test.rs".to_string()),
            source_location: None,
        },
    );

    g.save_to_json(&path).unwrap();
    let loaded = KnowledgeGraph::load_from_json(&path).unwrap();

    let edges = loaded.edges();
    assert_eq!(edges.len(), 1);
    let (_, _, edge) = &edges[0];
    assert_eq!(edge.confidence, Confidence::Ambiguous);
    assert!((edge.confidence_score - 0.15).abs() < f64::EPSILON);
}

#[test]
fn test_confidence_serde_names() {
    // Verify serde rename: SCREAMING_SNAKE_CASE
    let json = serde_json::to_string(&Confidence::Extracted).unwrap();
    assert_eq!(json, "\"EXTRACTED\"");

    let json = serde_json::to_string(&Confidence::Inferred).unwrap();
    assert_eq!(json, "\"INFERRED\"");

    let json = serde_json::to_string(&Confidence::Ambiguous).unwrap();
    assert_eq!(json, "\"AMBIGUOUS\"");
}

// --- Export preserves confidence ---

#[test]
fn test_json_export_preserves_confidence() {
    let dir = TempDir::new().unwrap();
    let output = dir.path().join("graph.json");

    let mut g = KnowledgeGraph::new();
    g.add_node(make_node("a"));
    g.add_node(make_node("b"));
    g.add_edge("a", "b", make_edge(Confidence::Inferred));

    graphify_rs::export::export_graph(
        &g,
        &graphify_rs::export::ExportFormat::Json,
        &output,
    )
    .unwrap();

    let content = std::fs::read_to_string(&output).unwrap();
    let json: serde_json::Value = serde_json::from_str(&content).unwrap();
    let edges = json["edges"].as_array().unwrap();
    assert_eq!(edges.len(), 1);
    assert_eq!(edges[0]["confidence"], "INFERRED");
    assert!(edges[0]["confidence_score"].as_f64().unwrap() > 0.0);
}
