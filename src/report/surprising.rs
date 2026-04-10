//! Surprising connection detection — composite scoring across 8 dimensions.
//!
//! Matches Python's 8-factor scoring: confidence, type crossing, community crossing,
//! hub jump, cross-directory, semantic boost, confidence tier, inverse weight.

use crate::graph::{Confidence, EdgeKind, KnowledgeGraph};
use std::collections::HashMap;
use std::path::Path;

/// A surprising or unexpected edge in the graph.
pub struct SurprisingEdge {
    pub from: String,
    pub to: String,
    pub kind: EdgeKind,
    pub confidence: Confidence,
    /// Original confidence score (for display).
    pub confidence_score: f64,
    /// Computed composite surprise score (higher = more surprising).
    pub surprise: f64,
    /// Human-readable explanation of why this edge is surprising.
    pub why: String,
}

/// Find top `top_n` surprising connections using 8-factor composite scoring.
///
/// Factors and weights:
/// 1. Confidence (20%) — lower confidence → more surprising
/// 2. Type crossing (15%) — different NodeKind → surprising
/// 3. Community crossing (15%) — different community → surprising
/// 4. Hub jump (10%) — peripheral→hub degree jump (extra weight if src is peripheral)
/// 5. Cross-directory (15%) — different source directories → surprising
/// 6. Semantic boost (10%) — SemanticallySimilarTo edges get extra surprise
/// 7. Confidence tier (10%) — AMBIGUOUS > INFERRED > EXTRACTED
/// 8. Inverse weight (5%) — lower edge weight → more surprising
///
/// Post-processing multipliers (matching Python):
/// - Cross-file bonus: 1.15x when source files differ
/// - Cross-type bonus: 1.10x when node kinds differ
/// - Semantic similarity multiplier: 1.2x for SemanticallySimilarTo edges
pub fn find_surprising(graph: &KnowledgeGraph, top_n: usize) -> Vec<SurprisingEdge> {
    // Pre-compute degree map for hub detection.
    let mut degree: HashMap<&str, usize> = HashMap::new();
    for (src, tgt, _) in graph.edges() {
        *degree.entry(src).or_default() += 1;
        *degree.entry(tgt).or_default() += 1;
    }

    let max_degree = degree.values().copied().max().unwrap_or(1).max(1) as f64;

    let mut candidates: Vec<SurprisingEdge> = Vec::new();

    for (src, tgt, edge) in graph.edges() {
        // Skip purely extracted high-confidence edges — they're expected.
        if edge.confidence == Confidence::Extracted && edge.confidence_score >= 0.8 {
            continue;
        }

        let src_node = graph.get_node(src);
        let tgt_node = graph.get_node(tgt);

        // Factor 1: confidence (inverted — lower confidence = higher surprise).
        let confidence_factor = 1.0 - edge.confidence_score;

        // Factor 2: file-type crossing (different NodeKind = 1.0, same = 0.0).
        let type_crossing = match (src_node, tgt_node) {
            (Some(s), Some(t)) => {
                if std::mem::discriminant(&s.kind) != std::mem::discriminant(&t.kind) {
                    1.0
                } else {
                    0.0
                }
            }
            _ => 0.0,
        };

        // Factor 3: community crossing (different community = 1.0, same = 0.0).
        let community_crossing = match (src_node, tgt_node) {
            (Some(s), Some(t)) => match (s.community, t.community) {
                (Some(a), Some(b)) if a != b => 1.0,
                _ => 0.0,
            },
            _ => 0.0,
        };

        // Factor 4: peripheral→hub jump (high ratio of degree difference).
        let src_deg = *degree.get(src).unwrap_or(&0) as f64;
        let tgt_deg = *degree.get(tgt).unwrap_or(&0) as f64;
        let hub_jump = if max_degree > 1.0 {
            let (lo, hi) = if src_deg < tgt_deg {
                (src_deg, tgt_deg)
            } else {
                (tgt_deg, src_deg)
            };
            let ratio = (hi - lo) / max_degree;
            if lo / max_degree < 0.25 {
                ratio
            } else {
                ratio * 0.3
            }
        } else {
            0.0
        };

        // Factor 5: cross-directory (different source directories).
        let dir_crossing = match (src_node, tgt_node) {
            (Some(s), Some(t)) => {
                let s_dir = s
                    .source_file
                    .as_deref()
                    .and_then(|f| Path::new(f).parent());
                let t_dir = t
                    .source_file
                    .as_deref()
                    .and_then(|f| Path::new(f).parent());
                match (s_dir, t_dir) {
                    (Some(a), Some(b)) if a != b => 1.0,
                    _ => 0.0,
                }
            }
            _ => 0.0,
        };

        // Factor 6: semantic similarity boost.
        let semantic_boost = if edge.kind == EdgeKind::SemanticallySimilarTo {
            0.5
        } else {
            0.0
        };

        // Factor 7: confidence tier bonus (AMBIGUOUS most surprising).
        let confidence_tier = match edge.confidence {
            Confidence::Ambiguous => 1.0,
            Confidence::Inferred => 0.67,
            Confidence::Extracted => 0.33,
        };

        // Factor 8: inverse weight (lower weight = more surprising).
        let weight_surprise = 1.0 - edge.weight.clamp(0.0, 1.0);

        // 8-factor composite.
        let mut surprise = confidence_factor * 0.20
            + type_crossing * 0.15
            + community_crossing * 0.15
            + hub_jump * 0.10
            + dir_crossing * 0.15
            + semantic_boost * 0.10
            + confidence_tier * 0.10
            + weight_surprise * 0.05;

        // Post-processing multipliers (matching Python's richer scoring):
        // Cross-file bonus: edges spanning different source files are more surprising.
        let cross_file = match (src_node, tgt_node) {
            (Some(s), Some(t)) => s.source_file != t.source_file,
            _ => false,
        };
        if cross_file {
            surprise *= 1.15;
        }

        // Cross-type bonus: edges between different node kinds.
        if type_crossing > 0.0 {
            surprise *= 1.10;
        }

        // Semantic similarity multiplier: SemanticallySimilarTo is inherently surprising.
        if edge.kind == EdgeKind::SemanticallySimilarTo {
            surprise *= 1.20;
        }

        // Build human-readable why explanation from active factors.
        let mut reasons: Vec<&str> = Vec::new();
        if community_crossing > 0.5 {
            reasons.push("bridges separate communities");
        }
        if type_crossing > 0.5 {
            reasons.push("crosses node types");
        }
        if dir_crossing > 0.5 {
            reasons.push("crosses directories");
        }
        if edge.confidence == Confidence::Ambiguous {
            reasons.push("ambiguous confidence");
        } else if edge.confidence == Confidence::Inferred {
            reasons.push("inferred by LLM");
        }
        if hub_jump > 0.5 {
            reasons.push("peripheral-to-hub jump");
        }
        if matches!(edge.kind, EdgeKind::SemanticallySimilarTo) {
            reasons.push("semantic similarity (unexpected)");
        }
        let why = if reasons.is_empty() {
            "low-confidence cross-reference".to_string()
        } else {
            reasons.join(", ")
        };

        candidates.push(SurprisingEdge {
            from: src.to_string(),
            to: tgt.to_string(),
            kind: edge.kind.clone(),
            confidence: edge.confidence.clone(),
            confidence_score: edge.confidence_score,
            surprise,
            why,
        });
    }

    // Sort: highest composite surprise first.
    candidates.sort_by(|a, b| {
        let conf_ord = |c: &Confidence| -> u8 {
            match c {
                Confidence::Ambiguous => 0,
                Confidence::Inferred => 1,
                Confidence::Extracted => 2,
            }
        };
        b.surprise
            .partial_cmp(&a.surprise)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(conf_ord(&a.confidence).cmp(&conf_ord(&b.confidence)))
            .then(a.from.cmp(&b.from))
    });

    candidates.truncate(top_n);
    candidates
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::{Edge, KnowledgeGraph, Node, NodeKind};

    #[test]
    fn test_cross_directory_surprise() {
        let mut g = KnowledgeGraph::new();
        g.add_node(Node {
            id: "a".into(),
            label: "handler".into(),
            kind: NodeKind::Code,
            source_file: Some("src/api/handler.rs".into()),
            source_location: None,
            community: Some(0),
            metadata: Default::default(),
        });
        g.add_node(Node {
            id: "b".into(),
            label: "model".into(),
            kind: NodeKind::Code,
            source_file: Some("src/db/models.rs".into()),
            source_location: None,
            community: Some(1),
            metadata: Default::default(),
        });
        g.add_edge(
            "a",
            "b",
            Edge {
                kind: EdgeKind::DependsOn,
                confidence: Confidence::Inferred,
                confidence_score: 0.5,
                weight: 0.5,
                source_file: None,
                source_location: None,
            },
        );

        let results = find_surprising(&g, 10);
        assert!(!results.is_empty());
        // Cross-directory + cross-community + low confidence → high surprise.
        assert!(results[0].surprise > 0.3);
    }
}
