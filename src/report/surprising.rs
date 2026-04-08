//! Surprising connection detection — cross-community or low-confidence edges.

use crate::graph::{Confidence, EdgeKind, KnowledgeGraph};

/// A surprising or unexpected edge in the graph.
pub struct SurprisingEdge {
    pub from: String,
    pub to: String,
    pub kind: EdgeKind,
    pub confidence: Confidence,
    /// Original confidence score (for display).
    pub confidence_score: f64,
    /// Computed surprise metric (lower = more surprising, for sorting only).
    pub surprise: f64,
}

/// Find top `top_n` surprising connections.
/// Priority: cross-community edges, then AMBIGUOUS (low score first), then INFERRED.
/// EXTRACTED edges with high scores are considered normal and skipped.
pub fn find_surprising(graph: &KnowledgeGraph, top_n: usize) -> Vec<SurprisingEdge> {
    let mut candidates: Vec<SurprisingEdge> = Vec::new();

    for (src, tgt, edge) in graph.edges() {
        // Skip purely extracted high-confidence edges — they're expected.
        if edge.confidence == Confidence::Extracted && edge.confidence_score >= 0.8 {
            continue;
        }

        let src_node = graph.get_node(src);
        let tgt_node = graph.get_node(tgt);

        // Cross-community edges are more surprising.
        let cross_community = match (src_node, tgt_node) {
            (Some(s), Some(t)) => match (s.community, t.community) {
                (Some(a), Some(b)) => a != b,
                _ => false,
            },
            _ => false,
        };

        // Compute surprise score: lower confidence = more surprising.
        // Cross-community gets a bonus (lower = more surprising).
        let surprise = if cross_community {
            edge.confidence_score * 0.5
        } else {
            edge.confidence_score
        };

        candidates.push(SurprisingEdge {
            from: src.to_string(),
            to: tgt.to_string(),
            kind: edge.kind.clone(),
            confidence: edge.confidence.clone(),
            confidence_score: edge.confidence_score,
            surprise,
        });
    }

    // Sort: lowest surprise score first (most surprising).
    // Tie-break: AMBIGUOUS before INFERRED before EXTRACTED.
    candidates.sort_by(|a, b| {
        let conf_ord = |c: &Confidence| -> u8 {
            match c {
                Confidence::Ambiguous => 0,
                Confidence::Inferred => 1,
                Confidence::Extracted => 2,
            }
        };
        a.surprise
            .partial_cmp(&b.surprise)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(conf_ord(&a.confidence).cmp(&conf_ord(&b.confidence)))
            .then(a.from.cmp(&b.from))
    });

    candidates.truncate(top_n);
    candidates
}
