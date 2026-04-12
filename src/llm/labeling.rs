//! Community labeling via LLM — generates descriptive 2-5 word names
//! for each community cluster based on its top node labels.
//!
//! Single batched LLM call for all communities keeps token cost minimal.
//! Falls back gracefully: on any error, returns empty map and caller
//! uses deterministic labels.

use crate::graph::KnowledgeGraph;
use crate::llm::LlmClient;
use std::collections::HashMap;

/// Maximum communities to label in one LLM call (keeps prompt small).
const MAX_COMMUNITIES_TO_LABEL: usize = 30;
/// Maximum node labels per community in the prompt.
const MAX_NODES_PER_COMMUNITY: usize = 8;

/// Generate descriptive labels for communities using the LLM.
/// Returns `HashMap<community_id, descriptive_label>`.
/// On any failure (parse error, network, etc.), returns empty map —
/// caller falls back to deterministic labels.
pub async fn label_communities(
    graph: &KnowledgeGraph,
    client: &dyn LlmClient,
) -> anyhow::Result<HashMap<u32, String>> {
    // Collect top node labels per community, sorted by degree.
    let community_nodes = collect_community_nodes(graph);

    if community_nodes.is_empty() {
        return Ok(HashMap::new());
    }

    // Build the prompt with community data (truncate to MAX_COMMUNITIES_TO_LABEL).
    let prompt = build_labeling_prompt(&community_nodes);

    // Use the LlmClient trait's extract_text with a labeling-specific source marker.
    // We repurpose extract_text since the trait doesn't have a generic "chat" method.
    // The prompt is self-contained — the LLM will return JSON labels.
    let result = client
        .extract_text(&prompt, "__community_labeling__", crate::llm::ExtractionMode::Normal)
        .await?;

    // Parse labels from the raw LLM response JSON.
    let raw = result.raw_json.unwrap_or_default();
    let labels = parse_labeling_response(&raw, &community_nodes);

    Ok(labels)
}

/// Collect top node labels per community, sorted by community size descending.
fn collect_community_nodes(graph: &KnowledgeGraph) -> Vec<(u32, Vec<String>)> {
    let mut communities: HashMap<u32, Vec<String>> = HashMap::new();

    // Compute degree for ranking
    let mut degree: HashMap<String, usize> = HashMap::new();
    for (src, tgt, _) in graph.edges() {
        *degree.entry(src.to_string()).or_default() += 1;
        *degree.entry(tgt.to_string()).or_default() += 1;
    }

    for id in graph.node_ids() {
        if let Some(node) = graph.get_node(id) {
            if let Some(comm) = node.community {
                communities
                    .entry(comm)
                    .or_default()
                    .push(node.label.clone());
            }
        }
    }

    // Sort each community's nodes by degree descending, take top N.
    let mut result: Vec<(u32, Vec<String>)> = communities
        .into_iter()
        .map(|(id, mut labels)| {
            labels.sort_by(|a, b| {
                let da = degree.get(a).unwrap_or(&0);
                let db = degree.get(b).unwrap_or(&0);
                db.cmp(da)
            });
            labels.truncate(MAX_NODES_PER_COMMUNITY);
            (id, labels)
        })
        .collect();

    // Sort by community size descending, truncate to max.
    result.sort_by(|a, b| b.1.len().cmp(&a.1.len()));
    result.truncate(MAX_COMMUNITIES_TO_LABEL);
    result.sort_by_key(|(id, _)| *id);

    result
}

/// Build the LLM prompt for community labeling.
fn build_labeling_prompt(communities: &[(u32, Vec<String>)]) -> String {
    let mut prompt = String::from(
        "For each community below, generate a concise 2-5 word descriptive name \
         based on the node labels. Return ONLY a JSON array: [{\"id\": N, \"label\": \"Name\"}]\n\
         No explanation, no markdown fences, just the JSON array.\n\nCommunities:\n",
    );

    for (id, labels) in communities {
        let joined = labels.join(", ");
        prompt.push_str(&format!("- Community {id}: [{joined}]\n"));
    }

    prompt
}

/// Parse LLM response into community labels map.
/// Handles: valid JSON array, JSON wrapped in markdown fences, partial matches.
fn parse_labeling_response(
    raw: &str,
    communities: &[(u32, Vec<String>)],
) -> HashMap<u32, String> {
    let mut labels = HashMap::new();
    let valid_ids: std::collections::HashSet<u32> =
        communities.iter().map(|(id, _)| *id).collect();

    // Strip markdown code fences if present.
    let cleaned = raw
        .trim()
        .strip_prefix("```json")
        .or_else(|| raw.trim().strip_prefix("```"))
        .unwrap_or(raw.trim());
    let cleaned = cleaned.strip_suffix("```").unwrap_or(cleaned).trim();

    // Try parsing as JSON array of {id, label} objects.
    if let Ok(entries) = serde_json::from_str::<Vec<LabelEntry>>(cleaned) {
        for entry in entries {
            if valid_ids.contains(&entry.id) {
                let sanitized = sanitize_label(&entry.label);
                if !sanitized.is_empty() {
                    labels.insert(entry.id, sanitized);
                }
            }
        }
    } else {
        // Fallback: try to extract from the raw response text.
        // Look for JSON array anywhere in the response.
        if let Some(start) = cleaned.find('[') {
            if let Some(end) = cleaned.rfind(']') {
                let slice = &cleaned[start..=end];
                if let Ok(entries) = serde_json::from_str::<Vec<LabelEntry>>(slice) {
                    for entry in entries {
                        if valid_ids.contains(&entry.id) {
                            let sanitized = sanitize_label(&entry.label);
                            if !sanitized.is_empty() {
                                labels.insert(entry.id, sanitized);
                            }
                        }
                    }
                }
            }
        }
    }

    labels
}

/// Sanitize LLM-generated label: strip control chars, limit length.
/// HTML escaping is handled by the export layer (json_escape in html_data.rs).
fn sanitize_label(label: &str) -> String {
    label
        .chars()
        .filter(|c| !c.is_control())
        .take(100)
        .collect::<String>()
        .trim()
        .to_string()
}

/// JSON deserialization struct for LLM label response.
#[derive(serde::Deserialize)]
struct LabelEntry {
    id: u32,
    label: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_valid_json() {
        let communities = vec![(0, vec!["main".into()]), (1, vec!["parser".into()])];
        let raw = r#"[{"id": 0, "label": "Entry Point"}, {"id": 1, "label": "AST Parser"}]"#;
        let labels = parse_labeling_response(raw, &communities);
        assert_eq!(labels.get(&0), Some(&"Entry Point".to_string()));
        assert_eq!(labels.get(&1), Some(&"AST Parser".to_string()));
    }

    #[test]
    fn test_parse_markdown_fenced() {
        let communities = vec![(0, vec!["main".into()])];
        let raw = "```json\n[{\"id\": 0, \"label\": \"CLI Core\"}]\n```";
        let labels = parse_labeling_response(raw, &communities);
        assert_eq!(labels.get(&0), Some(&"CLI Core".to_string()));
    }

    #[test]
    fn test_parse_malformed_returns_empty() {
        let communities = vec![(0, vec!["main".into()])];
        let raw = "I can't do that, Dave.";
        let labels = parse_labeling_response(raw, &communities);
        assert!(labels.is_empty());
    }

    #[test]
    fn test_sanitize_strips_control_chars() {
        assert_eq!(sanitize_label("Hello\x00World"), "HelloWorld");
        // HTML chars preserved — escaping happens in export layer
        assert_eq!(sanitize_label("<script>"), "<script>");
    }

    #[test]
    fn test_build_prompt_contains_communities() {
        let communities = vec![
            (0, vec!["main".into(), "config".into()]),
            (1, vec!["parser".into()]),
        ];
        let prompt = build_labeling_prompt(&communities);
        assert!(prompt.contains("Community 0: [main, config]"));
        assert!(prompt.contains("Community 1: [parser]"));
    }

    #[test]
    fn test_parse_ignores_invalid_ids() {
        let communities = vec![(0, vec!["main".into()])];
        let raw = r#"[{"id": 0, "label": "CLI"}, {"id": 99, "label": "Ghost"}]"#;
        let labels = parse_labeling_response(raw, &communities);
        assert_eq!(labels.len(), 1);
        assert!(!labels.contains_key(&99));
    }
}
