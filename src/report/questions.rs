//! Suggested questions generation — template-based from graph topology.

use super::community_summary::CommunitySummary;
use super::god_nodes::GodNode;
use super::surprising::SurprisingEdge;

/// Generate 5-7 suggested questions based on graph entities.
pub fn generate_questions(
    god_nodes: &[GodNode],
    communities: &[CommunitySummary],
    surprising: &[SurprisingEdge],
    has_isolated: bool,
) -> Vec<String> {
    let mut questions = Vec::new();

    // God node question.
    if let Some(gn) = god_nodes.first() {
        questions.push(format!(
            "What role does `{}` play across the codebase? ({} connections)",
            gn.label, gn.degree
        ));
    }

    // Community interaction question.
    if communities.len() >= 2 {
        questions.push(format!(
            "How do community {} ({}) and community {} ({}) interact?",
            communities[0].id, communities[0].label,
            communities[1].id, communities[1].label
        ));
    }

    // Surprising connection question.
    if let Some(se) = surprising.first() {
        questions.push(format!(
            "Why is `{}` connected to `{}`? ({:?}, confidence {:.0}%)",
            se.from,
            se.to,
            se.kind,
            se.confidence_score * 100.0
        ));
    }

    // Isolated nodes question.
    if has_isolated {
        questions.push(
            "What are the isolated components and should they be connected?".to_string(),
        );
    }

    // Flow tracing question (use 2nd god node if available).
    if god_nodes.len() >= 2 {
        questions.push(format!(
            "Trace the dependency chain from `{}` to `{}`",
            god_nodes[0].label, god_nodes[1].label
        ));
    }

    // Low-cohesion community question.
    if let Some(low_cs) = communities.iter().find(|c| c.cohesion < 0.15 && c.size >= 3) {
        questions.push(format!(
            "Community {} ({}) has low cohesion ({:.0}%) \u{2014} should it be split or reorganized?",
            low_cs.id, low_cs.label, low_cs.cohesion * 100.0
        ));
    }

    // Verify inferred edges on god node.
    if let Some(gn) = god_nodes.get(1) {
        questions.push(format!(
            "Verify: are the inferred connections to `{}` accurate?",
            gn.label
        ));
    }

    // Ensure at least one question if graph has data.
    if questions.is_empty() && !god_nodes.is_empty() {
        questions.push("What patterns emerge from the graph structure?".to_string());
    }

    questions
}
