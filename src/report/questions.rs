//! Suggested questions generation — template-based + discovery-based (graph-walking).
//!
//! Template questions use pre-computed analysis (god nodes, communities, surprising edges).
//! Discovery questions walk the graph directly to find AMBIGUOUS edges, bridge nodes,
//! INFERRED edges, isolated nodes, and low-cohesion communities.

use super::community_summary::CommunitySummary;
use super::god_nodes::GodNode;
use super::surprising::SurprisingEdge;
use crate::graph::{Confidence, KnowledgeGraph};
use std::collections::HashSet;

/// Max number of questions returned.
const MAX_QUESTIONS: usize = 7;

/// Category of a suggested investigation question.
pub enum QuestionCategory {
    GodNode,
    Community,
    Surprising,
    Isolation,
    Dependency,
    Ambiguity,
    Bridge,
}

impl std::fmt::Display for QuestionCategory {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::GodNode => write!(f, "god-node"),
            Self::Community => write!(f, "community"),
            Self::Surprising => write!(f, "surprising"),
            Self::Isolation => write!(f, "isolation"),
            Self::Dependency => write!(f, "dependency"),
            Self::Ambiguity => write!(f, "ambiguity"),
            Self::Bridge => write!(f, "bridge"),
        }
    }
}

/// A suggested investigation question with category and rationale.
pub struct SuggestedQuestion {
    pub question: String,
    pub category: QuestionCategory,
    pub why: String,
}

/// Generate questions from pre-computed analysis (template-based, backward-compatible).
pub fn generate_questions(
    god_nodes: &[GodNode],
    communities: &[CommunitySummary],
    surprising: &[SurprisingEdge],
    has_isolated: bool,
) -> Vec<SuggestedQuestion> {
    generate_template_questions(god_nodes, communities, surprising, has_isolated)
}

/// Generate questions from both templates AND direct graph walking (discovery-based).
/// Call this when you have the full KnowledgeGraph available.
pub fn generate_questions_with_discovery(
    god_nodes: &[GodNode],
    communities: &[CommunitySummary],
    surprising: &[SurprisingEdge],
    has_isolated: bool,
    graph: &KnowledgeGraph,
) -> Vec<SuggestedQuestion> {
    let mut seen = HashSet::new();
    let mut questions = Vec::new();

    // Template-based questions first
    for q in generate_template_questions(god_nodes, communities, surprising, has_isolated) {
        if seen.insert(q.question.clone()) {
            questions.push(q);
        }
    }

    // Discovery-based questions from graph walking
    for q in discover_ambiguous_edge_questions(graph) {
        if seen.insert(q.question.clone()) {
            questions.push(q);
        }
    }
    for q in discover_bridge_node_questions(graph) {
        if seen.insert(q.question.clone()) {
            questions.push(q);
        }
    }
    for q in discover_inferred_edge_questions(graph) {
        if seen.insert(q.question.clone()) {
            questions.push(q);
        }
    }
    for q in discover_isolated_node_questions(graph) {
        if seen.insert(q.question.clone()) {
            questions.push(q);
        }
    }

    questions.truncate(MAX_QUESTIONS);
    questions
}

/// Template-based questions from pre-computed analysis results.
fn generate_template_questions(
    god_nodes: &[GodNode],
    communities: &[CommunitySummary],
    surprising: &[SurprisingEdge],
    has_isolated: bool,
) -> Vec<SuggestedQuestion> {
    let mut questions = Vec::new();

    // God node question.
    if let Some(gn) = god_nodes.first() {
        questions.push(SuggestedQuestion {
            question: format!(
                "What role does `{}` play across the codebase? ({} connections)",
                gn.label, gn.degree
            ),
            category: QuestionCategory::GodNode,
            why: format!(
                "{} has {} edges — understanding its role clarifies architecture",
                gn.label, gn.degree
            ),
        });
    }

    // Community interaction question.
    if communities.len() >= 2 {
        questions.push(SuggestedQuestion {
            question: format!(
                "How do community {} ({}) and community {} ({}) interact?",
                communities[0].id, communities[0].label,
                communities[1].id, communities[1].label
            ),
            category: QuestionCategory::Community,
            why: "largest communities may have implicit coupling worth documenting".to_string(),
        });
    }

    // Surprising connection question.
    if let Some(se) = surprising.first() {
        questions.push(SuggestedQuestion {
            question: format!(
                "Why is `{}` connected to `{}`? ({:?}, confidence {:.0}%)",
                se.from, se.to, se.kind, se.confidence_score * 100.0
            ),
            category: QuestionCategory::Surprising,
            why: se.why.clone(),
        });
    }

    // Isolated nodes question.
    if has_isolated {
        questions.push(SuggestedQuestion {
            question: "What are the isolated components and should they be connected?".to_string(),
            category: QuestionCategory::Isolation,
            why: "isolated nodes may indicate missing edges or dead code".to_string(),
        });
    }

    // Flow tracing question (use 2nd god node if available).
    if god_nodes.len() >= 2 {
        questions.push(SuggestedQuestion {
            question: format!(
                "Trace the dependency chain from `{}` to `{}`",
                god_nodes[0].label, god_nodes[1].label
            ),
            category: QuestionCategory::Dependency,
            why: "dependency chains between hubs reveal critical paths".to_string(),
        });
    }

    // Low-cohesion community question.
    if let Some(low_cs) = communities.iter().find(|c| c.cohesion < 0.15 && c.size >= 3) {
        questions.push(SuggestedQuestion {
            question: format!(
                "Community {} ({}) has low cohesion ({:.0}%) \u{2014} should it be split or reorganized?",
                low_cs.id, low_cs.label, low_cs.cohesion * 100.0
            ),
            category: QuestionCategory::Community,
            why: format!(
                "cohesion {:.0}% suggests loosely related nodes grouped together",
                low_cs.cohesion * 100.0
            ),
        });
    }

    // Verify inferred edges on god node.
    if let Some(gn) = god_nodes.get(1) {
        questions.push(SuggestedQuestion {
            question: format!(
                "Verify: are the inferred connections to `{}` accurate?",
                gn.label
            ),
            category: QuestionCategory::GodNode,
            why: "inferred edges on hub nodes amplify errors if wrong".to_string(),
        });
    }

    // Ensure at least one question if graph has data.
    if questions.is_empty() && !god_nodes.is_empty() {
        questions.push(SuggestedQuestion {
            question: "What patterns emerge from the graph structure?".to_string(),
            category: QuestionCategory::Community,
            why: "initial exploration when graph is small".to_string(),
        });
    }

    questions
}

/// Walk edges and generate questions about AMBIGUOUS relationships.
fn discover_ambiguous_edge_questions(graph: &KnowledgeGraph) -> Vec<SuggestedQuestion> {
    let mut questions = Vec::new();
    for (src_id, tgt_id, edge) in graph.edges() {
        if edge.confidence == Confidence::Ambiguous {
            let from_label = graph.get_node(src_id).map(|n| n.label.as_str()).unwrap_or(src_id);
            let to_label = graph.get_node(tgt_id).map(|n| n.label.as_str()).unwrap_or(tgt_id);
            questions.push(SuggestedQuestion {
                question: format!(
                    "What is the exact relationship between `{}` and `{}`? (marked AMBIGUOUS via {:?})",
                    from_label, to_label, edge.kind
                ),
                category: QuestionCategory::Ambiguity,
                why: "ambiguous edges may indicate extraction uncertainty — manual review recommended".to_string(),
            });
        }
    }
    // Limit to 2 ambiguous questions to avoid flooding
    questions.truncate(2);
    questions
}

/// Find nodes whose neighbors span ≥2 communities (bridge nodes).
fn discover_bridge_node_questions(graph: &KnowledgeGraph) -> Vec<SuggestedQuestion> {
    let mut questions = Vec::new();
    for node_id in graph.node_ids() {
        let neighbors = graph.neighbors_undirected(node_id);
        let communities: HashSet<u32> = neighbors
            .iter()
            .filter_map(|n| n.community)
            .collect();
        if communities.len() >= 2 {
            let node_label = graph.get_node(node_id).map(|n| n.label.as_str()).unwrap_or(node_id);
            let comm_list: Vec<String> = communities.iter().map(|c| c.to_string()).collect();
            questions.push(SuggestedQuestion {
                question: format!(
                    "How does `{}` bridge communities {}?",
                    node_label,
                    comm_list.join(", ")
                ),
                category: QuestionCategory::Bridge,
                why: format!(
                    "{} connects {} communities — potential integration point",
                    node_label,
                    communities.len()
                ),
            });
        }
    }
    // Limit to 1 bridge question
    questions.truncate(1);
    questions
}

/// Walk edges and generate verification questions for INFERRED relationships.
fn discover_inferred_edge_questions(graph: &KnowledgeGraph) -> Vec<SuggestedQuestion> {
    let mut questions = Vec::new();
    for (src_id, tgt_id, edge) in graph.edges() {
        if edge.confidence == Confidence::Inferred {
            let from_label = graph.get_node(src_id).map(|n| n.label.as_str()).unwrap_or(src_id);
            let to_label = graph.get_node(tgt_id).map(|n| n.label.as_str()).unwrap_or(tgt_id);
            questions.push(SuggestedQuestion {
                question: format!(
                    "Is it accurate that `{}` {:?} `{}`? (inferred, score: {:.0}%)",
                    from_label, edge.kind, to_label, edge.confidence_score * 100.0
                ),
                category: QuestionCategory::Dependency,
                why: format!(
                    "inferred at {:.0}% confidence — may need human verification",
                    edge.confidence_score * 100.0
                ),
            });
        }
    }
    // Limit to 1 inferred question
    questions.truncate(1);
    questions
}

/// Find nodes with degree ≤ 1 (isolated/near-isolated).
fn discover_isolated_node_questions(graph: &KnowledgeGraph) -> Vec<SuggestedQuestion> {
    let mut questions = Vec::new();
    for node_id in graph.node_ids() {
        let degree = graph.neighbors_undirected(node_id).len();
        if degree == 0 {
            let label = graph.get_node(node_id).map(|n| n.label.as_str()).unwrap_or(node_id);
            questions.push(SuggestedQuestion {
                question: format!(
                    "What should `{}` be connected to? (currently isolated)",
                    label
                ),
                category: QuestionCategory::Isolation,
                why: format!("{} has zero edges — may be dead code or missing links", label),
            });
        }
    }
    // Limit to 2 isolated questions
    questions.truncate(2);
    questions
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::{Edge, EdgeKind, KnowledgeGraph, Node, NodeKind};

    fn node(id: &str, community: Option<u32>) -> Node {
        Node {
            id: id.to_string(),
            label: id.to_string(),
            kind: NodeKind::Code,
            source_file: None,
            source_location: None,
            community,
            metadata: Default::default(),
        }
    }

    fn edge(kind: EdgeKind, confidence: Confidence, score: f64) -> Edge {
        Edge {
            kind,
            confidence,
            confidence_score: score,
            weight: score,
            source_file: None,
            source_location: None,
        }
    }

    #[test]
    fn test_ambiguous_edge_generates_question() {
        let mut g = KnowledgeGraph::new();
        g.add_node(node("a", None));
        g.add_node(node("b", None));
        g.add_edge("a", "b", edge(EdgeKind::ConceptuallyRelatedTo, Confidence::Ambiguous, 0.2));

        let questions = discover_ambiguous_edge_questions(&g);
        assert_eq!(questions.len(), 1);
        assert!(questions[0].question.contains("AMBIGUOUS"));
        assert!(matches!(questions[0].category, QuestionCategory::Ambiguity));
    }

    #[test]
    fn test_bridge_node_generates_question() {
        let mut g = KnowledgeGraph::new();
        g.add_node(node("bridge", Some(0)));
        g.add_node(node("a", Some(0)));
        g.add_node(node("b", Some(1)));
        g.add_edge("bridge", "a", edge(EdgeKind::Calls, Confidence::Extracted, 1.0));
        g.add_edge("bridge", "b", edge(EdgeKind::Calls, Confidence::Extracted, 1.0));

        let questions = discover_bridge_node_questions(&g);
        assert!(!questions.is_empty());
        assert!(questions[0].question.contains("bridge"));
        assert!(matches!(questions[0].category, QuestionCategory::Bridge));
    }

    #[test]
    fn test_isolated_node_generates_question() {
        let mut g = KnowledgeGraph::new();
        g.add_node(node("lonely", None));
        g.add_node(node("connected_a", None));
        g.add_node(node("connected_b", None));
        g.add_edge("connected_a", "connected_b", edge(EdgeKind::Calls, Confidence::Extracted, 1.0));

        let questions = discover_isolated_node_questions(&g);
        assert_eq!(questions.len(), 1);
        assert!(questions[0].question.contains("lonely"));
        assert!(matches!(questions[0].category, QuestionCategory::Isolation));
    }

    #[test]
    fn test_all_extracted_no_discovery_questions() {
        let mut g = KnowledgeGraph::new();
        g.add_node(node("a", Some(0)));
        g.add_node(node("b", Some(0)));
        g.add_edge("a", "b", edge(EdgeKind::Calls, Confidence::Extracted, 1.0));

        let ambiguous = discover_ambiguous_edge_questions(&g);
        let inferred = discover_inferred_edge_questions(&g);
        assert!(ambiguous.is_empty());
        assert!(inferred.is_empty());
    }

    #[test]
    fn test_empty_graph_no_questions() {
        let g = KnowledgeGraph::new();
        let questions = generate_questions_with_discovery(&[], &[], &[], false, &g);
        assert!(questions.is_empty());
    }
}

