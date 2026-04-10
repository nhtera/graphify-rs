//! Parse LLM JSON responses into graph nodes and edges.
//!
//! Handles malformed responses gracefully — logs warnings and returns
//! partial results rather than failing the entire extraction.

use crate::graph::{Confidence, Edge, EdgeKind, Node, NodeKind};
use crate::llm::{ExtractionResult, Hyperedge};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};

/// Raw JSON response structure from the LLM.
#[derive(Debug, Deserialize)]
struct LlmResponse {
    #[serde(default)]
    entities: Vec<RawEntity>,
    #[serde(default)]
    relationships: Vec<RawRelationship>,
    #[serde(default)]
    hyperedges: Vec<RawHyperedge>,
}

#[derive(Debug, Deserialize)]
struct RawEntity {
    id: String,
    label: String,
    #[serde(default = "default_entity_kind")]
    kind: String,
}

fn default_entity_kind() -> String {
    "concept".to_string()
}

#[derive(Debug, Deserialize)]
struct RawRelationship {
    source: String,
    target: String,
    relation: String,
    #[serde(default = "default_confidence")]
    confidence: f64,
}

fn default_confidence() -> f64 {
    0.7
}

#[derive(Debug, Deserialize)]
struct RawHyperedge {
    id: String,
    label: String,
    nodes: Vec<String>,
    #[serde(default = "default_confidence")]
    confidence: f64,
}

/// Parse the LLM's JSON text response into an ExtractionResult.
///
/// Tolerant of:
/// - Missing fields (defaults applied)
/// - Unknown relation types (mapped to ConceptuallyRelatedTo)
/// - Invalid confidence values (clamped to 0.0–1.0)
/// - JSON wrapped in markdown code fences (stripped)
pub fn parse_response(json_text: &str, source_file: &str) -> ExtractionResult {
    let cleaned = strip_code_fences(json_text.trim());

    let response: LlmResponse = match serde_json::from_str(&cleaned) {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!("Failed to parse LLM response for {source_file}: {e}");
            return ExtractionResult::default();
        }
    };

    let mut nodes = Vec::new();
    let mut edges = Vec::new();
    let mut entity_ids: HashSet<String> = HashSet::new();

    // Convert entities to nodes
    for entity in &response.entities {
        let id = sanitize_id(&entity.id);
        if id.is_empty() {
            continue;
        }
        entity_ids.insert(id.clone());

        let kind = match entity.kind.to_lowercase().as_str() {
            "code" | "component" | "tool" => NodeKind::Code,
            "paper" | "research" => NodeKind::Paper,
            "image" | "diagram" => NodeKind::Image,
            _ => NodeKind::Document,
        };

        nodes.push(Node {
            id,
            label: entity.label.clone(),
            kind,
            source_file: Some(source_file.to_string()),
            source_location: None,
            community: None,
            metadata: HashMap::new(),
        });
    }

    // Convert relationships to edges
    for rel in &response.relationships {
        let source_id = sanitize_id(&rel.source);
        let target_id = sanitize_id(&rel.target);

        if source_id.is_empty() || target_id.is_empty() {
            continue;
        }

        // Skip edges referencing unknown entities
        if !entity_ids.contains(&source_id) || !entity_ids.contains(&target_id) {
            tracing::debug!(
                "Skipping edge {source_id} -> {target_id}: entity not found in extraction"
            );
            continue;
        }

        let score = rel.confidence.clamp(0.0, 1.0);
        let confidence = score_to_confidence(score);
        let edge_kind = parse_relation_type(&rel.relation);

        edges.push((
            source_id,
            target_id,
            Edge {
                kind: edge_kind,
                confidence,
                confidence_score: score,
                weight: score,
                source_file: Some(source_file.to_string()),
                source_location: None,
            },
        ));
    }

    ExtractionResult {
        nodes,
        edges,
        hyperedges: convert_hyperedges(&response.hyperedges, &entity_ids),
        raw_json: Some(cleaned),
        ..Default::default()
    }
}

/// Map a relation type string to an EdgeKind.
fn parse_relation_type(relation: &str) -> EdgeKind {
    match relation.to_lowercase().replace(['-', ' '], "_").as_str() {
        "cites" => EdgeKind::Cites,
        "conceptually_related_to" | "related_to" | "related" => EdgeKind::ConceptuallyRelatedTo,
        "shares_data_with" | "shares_data" => EdgeKind::SharesDataWith,
        "semantically_similar_to" | "similar_to" | "similar" => EdgeKind::SemanticallySimilarTo,
        "rationale_for" | "justifies" => EdgeKind::RationaleFor,
        "participates_in" | "part_of" => EdgeKind::ParticipatesIn,
        "depends_on" | "dependency" => EdgeKind::DependsOn,
        "references" | "refers_to" => EdgeKind::References,
        "defines" | "definition" => EdgeKind::Defines,
        "documents" | "describes" => EdgeKind::Documents,
        "tests" | "validates" => EdgeKind::Tests,
        "uses" | "utilizes" => EdgeKind::Uses,
        "imports" | "includes" => EdgeKind::Imports,
        "extends" | "inherits" => EdgeKind::Extends,
        "implements" => EdgeKind::Implements,
        "calls" | "invokes" => EdgeKind::Calls,
        "contains" | "has" => EdgeKind::Contains,
        _ => {
            tracing::debug!("Unknown relation type '{relation}', mapping to ConceptuallyRelatedTo");
            EdgeKind::ConceptuallyRelatedTo
        }
    }
}

/// Map confidence score to Confidence enum level.
fn score_to_confidence(score: f64) -> Confidence {
    if score >= 0.9 {
        Confidence::Extracted
    } else if score >= 0.4 {
        Confidence::Inferred
    } else {
        Confidence::Ambiguous
    }
}

/// Sanitize entity ID: lowercase, replace non-alphanumeric with underscore.
fn sanitize_id(raw: &str) -> String {
    raw.trim()
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '_' { c } else { '_' })
        .collect::<String>()
        .trim_matches('_')
        .to_string()
}

/// Strip markdown code fences from LLM output (```json ... ```).
fn strip_code_fences(text: &str) -> String {
    let text = text.trim();
    if text.starts_with("```") {
        let after_first = text
            .find('\n')
            .map(|i| &text[i + 1..])
            .unwrap_or(text);
        if let Some(end) = after_first.rfind("```") {
            return after_first[..end].trim().to_string();
        }
    }
    text.to_string()
}

/// Convert raw hyperedges from LLM response, filtering to valid entity IDs.
/// Hyperedges with fewer than 2 valid node references are dropped.
fn convert_hyperedges(raw: &[RawHyperedge], entity_ids: &HashSet<String>) -> Vec<Hyperedge> {
    raw.iter()
        .filter_map(|he| {
            let id = sanitize_id(&he.id);
            if id.is_empty() || he.nodes.is_empty() {
                return None;
            }

            let node_ids: Vec<String> = he
                .nodes
                .iter()
                .map(|n| sanitize_id(n))
                .filter(|n| entity_ids.contains(n))
                .collect();

            // Need at least 2 valid nodes for a meaningful hyperedge.
            if node_ids.len() < 2 {
                return None;
            }

            let score = he.confidence.clamp(0.0, 1.0);
            Some(Hyperedge {
                id,
                label: he.label.clone(),
                node_ids,
                confidence: score_to_confidence(score),
                confidence_score: score,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_valid_response() {
        let json = r#"{
            "entities": [
                {"id": "rest_api", "label": "REST API", "kind": "concept"},
                {"id": "database", "label": "Database", "kind": "component"}
            ],
            "relationships": [
                {"source": "rest_api", "target": "database", "relation": "depends_on", "confidence": 0.9}
            ]
        }"#;

        let result = parse_response(json, "design.md");
        assert_eq!(result.nodes.len(), 2);
        assert_eq!(result.edges.len(), 1);
        assert_eq!(result.nodes[0].id, "rest_api");
        assert_eq!(result.edges[0].2.kind, EdgeKind::DependsOn);
    }

    #[test]
    fn test_parse_with_code_fences() {
        let json = "```json\n{\"entities\": [], \"relationships\": []}\n```";
        let result = parse_response(json, "test.md");
        assert!(result.nodes.is_empty());
        assert!(result.edges.is_empty());
    }

    #[test]
    fn test_parse_malformed_returns_empty() {
        let result = parse_response("not json at all", "bad.md");
        assert!(result.nodes.is_empty());
        assert!(result.edges.is_empty());
    }

    #[test]
    fn test_confidence_mapping() {
        assert_eq!(score_to_confidence(1.0), Confidence::Extracted);
        assert_eq!(score_to_confidence(0.7), Confidence::Inferred);
        assert_eq!(score_to_confidence(0.2), Confidence::Ambiguous);
    }

    #[test]
    fn test_sanitize_id() {
        assert_eq!(sanitize_id("REST API"), "rest_api");
        assert_eq!(sanitize_id("  my-concept  "), "my_concept");
        assert_eq!(sanitize_id("CamelCase"), "camelcase");
    }

    #[test]
    fn test_unknown_relation_maps_to_default() {
        assert_eq!(
            parse_relation_type("some_unknown_thing"),
            EdgeKind::ConceptuallyRelatedTo
        );
    }

    #[test]
    fn test_skip_edges_with_missing_entities() {
        let json = r#"{
            "entities": [{"id": "a", "label": "A", "kind": "concept"}],
            "relationships": [
                {"source": "a", "target": "nonexistent", "relation": "uses", "confidence": 0.8}
            ]
        }"#;
        let result = parse_response(json, "test.md");
        assert_eq!(result.nodes.len(), 1);
        assert_eq!(result.edges.len(), 0);
    }

    #[test]
    fn test_parse_hyperedges() {
        let json = r#"{
            "entities": [
                {"id": "auth", "label": "Auth Module"},
                {"id": "jwt", "label": "JWT Library"},
                {"id": "session", "label": "Session Store"}
            ],
            "relationships": [],
            "hyperedges": [
                {"id": "auth_stack", "label": "Authentication Stack",
                 "nodes": ["auth", "jwt", "session"], "confidence": 0.85}
            ]
        }"#;
        let result = parse_response(json, "design.md");
        assert_eq!(result.hyperedges.len(), 1);
        assert_eq!(result.hyperedges[0].node_ids.len(), 3);
        assert_eq!(result.hyperedges[0].confidence, Confidence::Inferred);
    }

    #[test]
    fn test_hyperedge_filters_unknown_entities() {
        let json = r#"{
            "entities": [{"id": "a", "label": "A"}],
            "hyperedges": [
                {"id": "he1", "label": "Group", "nodes": ["a", "nonexistent"], "confidence": 0.7}
            ]
        }"#;
        let result = parse_response(json, "test.md");
        // Only 1 valid node ("a"), needs 2+ → filtered out.
        assert_eq!(result.hyperedges.len(), 0);
    }
}
