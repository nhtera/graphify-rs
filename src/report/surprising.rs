//! Surprising connection detection — composite scoring across multiple dimensions.

use crate::graph::{Confidence, EdgeKind, KnowledgeGraph};
use std::collections::HashMap;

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
}

/// Find top `top_n` surprising connections using composite scoring.
///
/// Composite score factors:
/// - confidence: lower confidence → more surprising
/// - file-type crossing: different NodeKind → more surprising
/// - community crossing: different community → more surprising
/// - peripheral→hub jump: low-degree node connected to high-degree node → more surprising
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
            // Peripheral = low degree, hub = high degree.
            // Score high when low-degree connects to high-degree.
            let ratio = (hi - lo) / max_degree;
            // Only count if the low end is truly peripheral (bottom 25%).
            if lo / max_degree < 0.25 {
                ratio
            } else {
                ratio * 0.3 // Reduced weight when both are mid-degree.
            }
        } else {
            0.0
        };

        // Composite: weighted sum of all factors.
        let surprise = confidence_factor * 0.35
            + type_crossing * 0.2
            + community_crossing * 0.25
            + hub_jump * 0.2;

        candidates.push(SurprisingEdge {
            from: src.to_string(),
            to: tgt.to_string(),
            kind: edge.kind.clone(),
            confidence: edge.confidence.clone(),
            confidence_score: edge.confidence_score,
            surprise,
        });
    }

    // Sort: highest composite surprise first.
    // Tie-break: AMBIGUOUS before INFERRED before EXTRACTED.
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
