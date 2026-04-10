//! E2E tests for KnowledgeGraph operations, types, and serialization.

mod common;

use graphify_rs::graph::{Confidence, Edge, EdgeKind, KnowledgeGraph, Node, NodeKind};
use std::collections::HashMap;
use std::fs;
use tempfile::TempDir;

/// Create a test node with given id and kind.
fn make_node(id: &str, kind: NodeKind) -> Node {
    Node {
        id: id.to_string(),
        label: id.to_string(),
        kind,
        source_file: Some(format!("{id}.rs")),
        source_location: None,
        community: None,
        metadata: HashMap::new(),
    }
}

/// Create a test edge with given kind and confidence.
fn make_edge(kind: EdgeKind, confidence: Confidence) -> Edge {
    Edge {
        kind,
        confidence: confidence.clone(),
        confidence_score: confidence.default_score(),
        weight: confidence.default_score(),
        source_file: None,
        source_location: None,
    }
}

// --- Graph creation ---

#[test]
fn test_new_graph_empty() {
    let g = KnowledgeGraph::new();
    assert_eq!(g.node_count(), 0);
    assert_eq!(g.edge_count(), 0);
}

#[test]
fn test_add_node() {
    let mut g = KnowledgeGraph::new();
    g.add_node(make_node("a", NodeKind::Code));
    assert_eq!(g.node_count(), 1);
}

#[test]
fn test_add_node_returns_index() {
    let mut g = KnowledgeGraph::new();
    let idx = g.add_node(make_node("a", NodeKind::Code));
    // NodeIndex should be valid — we can use it to access the node
    assert!(g.inner().node_weight(idx).is_some());
}

#[test]
fn test_add_duplicate_node_returns_existing() {
    let mut g = KnowledgeGraph::new();
    let idx1 = g.add_node(make_node("a", NodeKind::Code));
    let idx2 = g.add_node(make_node("a", NodeKind::Document));
    assert_eq!(idx1, idx2);
    assert_eq!(g.node_count(), 1);
}

// --- Node retrieval ---

#[test]
fn test_get_node_exists() {
    let mut g = KnowledgeGraph::new();
    g.add_node(make_node("mynode", NodeKind::Document));
    let node = g.get_node("mynode");
    assert!(node.is_some());
    assert_eq!(node.unwrap().label, "mynode");
}

#[test]
fn test_get_node_missing() {
    let g = KnowledgeGraph::new();
    assert!(g.get_node("nonexistent").is_none());
}

// --- Edge operations ---

#[test]
fn test_add_edge_valid() {
    let mut g = KnowledgeGraph::new();
    g.add_node(make_node("a", NodeKind::Code));
    g.add_node(make_node("b", NodeKind::Code));
    let result = g.add_edge("a", "b", make_edge(EdgeKind::Calls, Confidence::Extracted));
    assert!(result.is_some());
    assert_eq!(g.edge_count(), 1);
}

#[test]
fn test_add_edge_missing_source() {
    let mut g = KnowledgeGraph::new();
    g.add_node(make_node("b", NodeKind::Code));
    let result = g.add_edge("a", "b", make_edge(EdgeKind::Calls, Confidence::Extracted));
    assert!(result.is_none());
    assert_eq!(g.edge_count(), 0);
}

#[test]
fn test_add_edge_missing_target() {
    let mut g = KnowledgeGraph::new();
    g.add_node(make_node("a", NodeKind::Code));
    let result = g.add_edge("a", "b", make_edge(EdgeKind::Calls, Confidence::Extracted));
    assert!(result.is_none());
    assert_eq!(g.edge_count(), 0);
}

#[test]
fn test_add_multiple_edges() {
    let mut g = KnowledgeGraph::new();
    g.add_node(make_node("a", NodeKind::Code));
    g.add_node(make_node("b", NodeKind::Code));
    g.add_edge("a", "b", make_edge(EdgeKind::Calls, Confidence::Extracted));
    g.add_edge("a", "b", make_edge(EdgeKind::Imports, Confidence::Inferred));
    assert_eq!(g.edge_count(), 2);
}

// --- Enum variants serialization ---

#[test]
fn test_node_kind_variants() {
    let kinds = vec![
        NodeKind::Code,
        NodeKind::Document,
        NodeKind::Paper,
        NodeKind::Image,
    ];
    for kind in kinds {
        let json = serde_json::to_string(&kind).unwrap();
        let back: NodeKind = serde_json::from_str(&json).unwrap();
        assert_eq!(kind, back);
    }
}

#[test]
fn test_edge_kind_variants() {
    let kinds = vec![
        EdgeKind::Contains,
        EdgeKind::Calls,
        EdgeKind::Imports,
        EdgeKind::ImportsFrom,
        EdgeKind::Implements,
        EdgeKind::Extends,
        EdgeKind::Uses,
        EdgeKind::Cites,
        EdgeKind::ConceptuallyRelatedTo,
        EdgeKind::SharesDataWith,
        EdgeKind::SemanticallySimilarTo,
        EdgeKind::RationaleFor,
        EdgeKind::ParticipatesIn,
        EdgeKind::DependsOn,
        EdgeKind::References,
        EdgeKind::Defines,
        EdgeKind::Tests,
        EdgeKind::Documents,
    ];
    for kind in kinds {
        let json = serde_json::to_string(&kind).unwrap();
        let back: EdgeKind = serde_json::from_str(&json).unwrap();
        assert_eq!(kind, back);
    }
}

#[test]
fn test_confidence_variants() {
    let variants = vec![
        Confidence::Extracted,
        Confidence::Inferred,
        Confidence::Ambiguous,
    ];
    for conf in variants {
        let json = serde_json::to_string(&conf).unwrap();
        let back: Confidence = serde_json::from_str(&json).unwrap();
        assert_eq!(conf, back);
    }
}

// --- Confidence scores ---

#[test]
fn test_confidence_extracted_score() {
    assert!((Confidence::Extracted.default_score() - 1.0).abs() < f64::EPSILON);
}

#[test]
fn test_confidence_inferred_score() {
    assert!((Confidence::Inferred.default_score() - 0.7).abs() < f64::EPSILON);
}

#[test]
fn test_confidence_ambiguous_score() {
    assert!((Confidence::Ambiguous.default_score() - 0.2).abs() < f64::EPSILON);
}

// --- JSON serialization ---

#[test]
fn test_save_to_json_creates_file() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("graph.json");
    let mut g = KnowledgeGraph::new();
    g.add_node(make_node("a", NodeKind::Code));
    g.save_to_json(&path).unwrap();
    assert!(path.exists());
}

#[test]
fn test_save_to_json_valid_json() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("graph.json");
    let mut g = KnowledgeGraph::new();
    g.add_node(make_node("a", NodeKind::Code));
    g.save_to_json(&path).unwrap();
    let content = fs::read_to_string(&path).unwrap();
    let _: serde_json::Value = serde_json::from_str(&content).unwrap();
}

#[test]
fn test_save_to_json_contains_nodes() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("graph.json");
    let mut g = KnowledgeGraph::new();
    g.add_node(make_node("a", NodeKind::Code));
    g.add_node(make_node("b", NodeKind::Document));
    g.save_to_json(&path).unwrap();

    let content = fs::read_to_string(&path).unwrap();
    let val: serde_json::Value = serde_json::from_str(&content).unwrap();
    let nodes = val["nodes"].as_array().unwrap();
    assert_eq!(nodes.len(), 2);
}

#[test]
fn test_save_to_json_contains_edges() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("graph.json");
    let mut g = KnowledgeGraph::new();
    g.add_node(make_node("a", NodeKind::Code));
    g.add_node(make_node("b", NodeKind::Code));
    g.add_edge("a", "b", make_edge(EdgeKind::Calls, Confidence::Extracted));
    g.save_to_json(&path).unwrap();

    let content = fs::read_to_string(&path).unwrap();
    let val: serde_json::Value = serde_json::from_str(&content).unwrap();
    let edges = val["edges"].as_array().unwrap();
    assert_eq!(edges.len(), 1);
    assert_eq!(edges[0]["source"], "a");
    assert_eq!(edges[0]["target"], "b");
}

#[test]
fn test_save_to_json_directed_flag() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("graph.json");
    let g = KnowledgeGraph::new();
    g.save_to_json(&path).unwrap();

    let content = fs::read_to_string(&path).unwrap();
    let val: serde_json::Value = serde_json::from_str(&content).unwrap();
    assert_eq!(val["directed"], true);
}

// --- Petgraph access ---

#[test]
fn test_inner_returns_petgraph() {
    let mut g = KnowledgeGraph::new();
    g.add_node(make_node("a", NodeKind::Code));
    let inner = g.inner();
    assert_eq!(inner.node_count(), 1);
}

#[test]
fn test_default_trait() {
    let g = KnowledgeGraph::default();
    assert_eq!(g.node_count(), 0);
    assert_eq!(g.edge_count(), 0);
}

// --- Serde roundtrip for Node and Edge ---

#[test]
fn test_node_serde_roundtrip() {
    let node = make_node("test_node", NodeKind::Paper);
    let json = serde_json::to_string(&node).unwrap();
    let back: Node = serde_json::from_str(&json).unwrap();
    assert_eq!(back.id, "test_node");
    assert_eq!(back.kind, NodeKind::Paper);
}

#[test]
fn test_edge_serde_roundtrip() {
    let edge = make_edge(EdgeKind::Imports, Confidence::Inferred);
    let json = serde_json::to_string(&edge).unwrap();
    let back: Edge = serde_json::from_str(&json).unwrap();
    assert_eq!(back.kind, EdgeKind::Imports);
    assert_eq!(back.confidence, Confidence::Inferred);
}

// --- Previously ignored features (now implemented) ---

#[test]
fn test_load_from_json() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("graph.json");

    // Create and save a graph
    let mut g = KnowledgeGraph::new();
    g.add_node(make_node("alpha", NodeKind::Code));
    g.add_node(make_node("beta", NodeKind::Document));
    g.add_edge(
        "alpha",
        "beta",
        make_edge(EdgeKind::Imports, Confidence::Extracted),
    );
    g.save_to_json(&path).unwrap();

    // Load it back
    let loaded = KnowledgeGraph::load_from_json(&path).unwrap();
    assert_eq!(loaded.node_count(), 2);
    assert_eq!(loaded.edge_count(), 1);
    assert!(loaded.get_node("alpha").is_some());
    assert!(loaded.get_node("beta").is_some());
    assert_eq!(loaded.get_node("alpha").unwrap().kind, NodeKind::Code);

    // Roundtrip: save loaded graph again and compare JSON
    let path2 = dir.path().join("graph2.json");
    loaded.save_to_json(&path2).unwrap();
    let json1: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    let json2: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path2).unwrap()).unwrap();
    assert_eq!(json1, json2, "roundtrip save→load→save should produce identical JSON");
}

#[test]
fn test_remove_node() {
    let mut g = KnowledgeGraph::new();
    g.add_node(make_node("a", NodeKind::Code));
    g.add_node(make_node("b", NodeKind::Code));
    g.add_edge("a", "b", make_edge(EdgeKind::Calls, Confidence::Extracted));

    assert_eq!(g.node_count(), 2);
    assert_eq!(g.edge_count(), 1);

    // Remove node "a" — should also remove its edge
    let removed = g.remove_node("a");
    assert!(removed.is_some());
    assert_eq!(removed.unwrap().id, "a");
    assert_eq!(g.node_count(), 1);
    assert_eq!(g.edge_count(), 0); // edge removed with node
    assert!(g.get_node("a").is_none());
    assert!(g.get_node("b").is_some());

    // Removing non-existent node returns None
    assert!(g.remove_node("nonexistent").is_none());
}

#[test]
fn test_remove_edge() {
    let mut g = KnowledgeGraph::new();
    g.add_node(make_node("a", NodeKind::Code));
    g.add_node(make_node("b", NodeKind::Code));
    let edge_idx = g
        .add_edge("a", "b", make_edge(EdgeKind::Calls, Confidence::Extracted))
        .unwrap();

    assert_eq!(g.edge_count(), 1);

    let removed = g.remove_edge(edge_idx);
    assert!(removed.is_some());
    assert_eq!(g.edge_count(), 0);
    // Nodes should remain
    assert_eq!(g.node_count(), 2);
}

#[test]
fn test_neighbors_undirected() {
    let mut g = KnowledgeGraph::new();
    g.add_node(make_node("a", NodeKind::Code));
    g.add_node(make_node("b", NodeKind::Code));
    g.add_node(make_node("c", NodeKind::Code));
    g.add_node(make_node("d", NodeKind::Code));

    // a -> b (outgoing from a)
    g.add_edge("a", "b", make_edge(EdgeKind::Calls, Confidence::Extracted));
    // c -> a (incoming to a)
    g.add_edge("c", "a", make_edge(EdgeKind::Imports, Confidence::Inferred));
    // d is isolated

    let neighbors = g.neighbors_undirected("a");
    let neighbor_ids: Vec<&str> = neighbors.iter().map(|n| n.id.as_str()).collect();
    assert!(neighbor_ids.contains(&"b"), "should include outgoing neighbor b");
    assert!(neighbor_ids.contains(&"c"), "should include incoming neighbor c");
    assert!(!neighbor_ids.contains(&"d"), "should not include isolated d");
    assert_eq!(neighbors.len(), 2);

    // Non-existent node returns empty
    assert!(g.neighbors_undirected("missing").is_empty());
}

#[test]
fn test_graph_merge() {
    let mut g1 = KnowledgeGraph::new();
    g1.add_node(make_node("a", NodeKind::Code));
    g1.add_node(make_node("b", NodeKind::Code));
    g1.add_edge("a", "b", make_edge(EdgeKind::Calls, Confidence::Extracted));

    let mut g2 = KnowledgeGraph::new();
    g2.add_node(make_node("b", NodeKind::Document)); // duplicate ID — should be deduped
    g2.add_node(make_node("c", NodeKind::Paper));
    g2.add_edge(
        "b",
        "c",
        make_edge(EdgeKind::References, Confidence::Inferred),
    );

    g1.merge(&g2);

    // Node dedup: a, b (kept from g1), c
    assert_eq!(g1.node_count(), 3);
    // Edges accumulated: a->b + b->c
    assert_eq!(g1.edge_count(), 2);
    // b should retain its original kind from g1 (Code, not Document)
    assert_eq!(g1.get_node("b").unwrap().kind, NodeKind::Code);
    assert!(g1.get_node("c").is_some());
}

// --- Hyperedge support ---

#[test]
fn test_add_hyperedge() {
    let mut g = KnowledgeGraph::new();
    g.add_node(make_node("a", NodeKind::Code));
    g.add_node(make_node("b", NodeKind::Code));
    g.add_node(make_node("c", NodeKind::Code));

    g.add_hyperedge(graphify_rs::llm::Hyperedge {
        id: "auth_stack".to_string(),
        label: "Authentication Stack".to_string(),
        node_ids: vec!["a".to_string(), "b".to_string(), "c".to_string()],
        confidence: Confidence::Inferred,
        confidence_score: 0.8,
    });

    assert_eq!(g.hyperedges().len(), 1);
    assert_eq!(g.hyperedges()[0].label, "Authentication Stack");
    assert_eq!(g.hyperedges()[0].node_ids.len(), 3);
}

#[test]
fn test_hyperedge_json_round_trip() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("graph.json");

    let mut g = KnowledgeGraph::new();
    g.add_node(make_node("x", NodeKind::Code));
    g.add_node(make_node("y", NodeKind::Document));
    g.add_node(make_node("z", NodeKind::Paper));
    g.add_edge("x", "y", make_edge(EdgeKind::Calls, Confidence::Extracted));

    g.add_hyperedge(graphify_rs::llm::Hyperedge {
        id: "data_flow".to_string(),
        label: "Data Flow Pipeline".to_string(),
        node_ids: vec!["x".to_string(), "y".to_string(), "z".to_string()],
        confidence: Confidence::Inferred,
        confidence_score: 0.75,
    });

    g.save_to_json(&path).unwrap();
    let loaded = KnowledgeGraph::load_from_json(&path).unwrap();

    assert_eq!(loaded.hyperedges().len(), 1);
    assert_eq!(loaded.hyperedges()[0].id, "data_flow");
    assert_eq!(loaded.hyperedges()[0].label, "Data Flow Pipeline");
    assert_eq!(loaded.hyperedges()[0].node_ids.len(), 3);
    assert_eq!(loaded.hyperedges()[0].confidence, Confidence::Inferred);
    assert!((loaded.hyperedges()[0].confidence_score - 0.75).abs() < f64::EPSILON);
}

#[test]
fn test_hyperedge_appears_in_json_output() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("graph.json");

    let mut g = KnowledgeGraph::new();
    g.add_node(make_node("a", NodeKind::Code));
    g.add_node(make_node("b", NodeKind::Code));
    g.add_node(make_node("c", NodeKind::Code));

    g.add_hyperedge(graphify_rs::llm::Hyperedge {
        id: "test_he".to_string(),
        label: "Test Group".to_string(),
        node_ids: vec!["a".to_string(), "b".to_string(), "c".to_string()],
        confidence: Confidence::Extracted,
        confidence_score: 1.0,
    });

    g.save_to_json(&path).unwrap();
    let content = fs::read_to_string(&path).unwrap();
    let json: serde_json::Value = serde_json::from_str(&content).unwrap();

    assert!(json["hyperedges"].is_array(), "JSON should have hyperedges array");
    let hes = json["hyperedges"].as_array().unwrap();
    assert_eq!(hes.len(), 1);
    assert_eq!(hes[0]["id"], "test_he");
    assert_eq!(hes[0]["label"], "Test Group");
    assert_eq!(hes[0]["node_ids"].as_array().unwrap().len(), 3);
}
