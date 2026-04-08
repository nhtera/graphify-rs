//! Ambiguous edge listing — collect all AMBIGUOUS edges for manual review.

use crate::graph::{Confidence, EdgeKind, KnowledgeGraph};

/// An ambiguous edge entry for the report.
pub struct AmbiguousEdge {
    pub from: String,
    pub to: String,
    pub kind: EdgeKind,
    pub confidence_score: f64,
}

/// Collect all AMBIGUOUS edges from the graph, sorted by score ascending.
pub fn find_ambiguous_edges(graph: &KnowledgeGraph) -> Vec<AmbiguousEdge> {
    let mut edges: Vec<AmbiguousEdge> = graph
        .edges()
        .iter()
        .filter(|(_, _, e)| e.confidence == Confidence::Ambiguous)
        .map(|(src, tgt, e)| AmbiguousEdge {
            from: src.to_string(),
            to: tgt.to_string(),
            kind: e.kind.clone(),
            confidence_score: e.confidence_score,
        })
        .collect();

    edges.sort_by(|a, b| {
        a.confidence_score
            .partial_cmp(&b.confidence_score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.from.cmp(&b.from))
    });
    edges
}
