//! Validate command — check extraction results and graph data for schema conformance.
//!
//! Validates:
//! - Extraction results have required `entities` and `relationships` fields
//! - All edge references point to existing nodes
//! - No empty IDs or labels
//! - Confidence scores within [0.0, 1.0]

use crate::graph::KnowledgeGraph;
use std::path::PathBuf;

/// Arguments for the `validate` subcommand.
#[derive(clap::Args, Debug)]
pub struct ValidateArgs {
    /// Path to graphify-out directory
    #[arg(default_value = "./graphify-out")]
    pub path: PathBuf,

    /// Verbose output — show all validated items
    #[arg(short, long)]
    pub verbose: bool,
}

/// Validation issue found during checking.
#[derive(Debug)]
pub struct Issue {
    severity: Severity,
    message: String,
}

#[derive(Debug)]
pub enum Severity {
    Error,
    Warning,
}

pub async fn run(args: ValidateArgs) -> anyhow::Result<()> {
    let graph_path = args.path.join("graph.json");
    if !graph_path.exists() {
        anyhow::bail!(
            "No graph.json found at {}. Run `build` first.",
            graph_path.display()
        );
    }

    let graph = KnowledgeGraph::load_from_json(&graph_path)?;
    let issues = validate_graph(&graph);

    let errors = issues.iter().filter(|i| matches!(i.severity, Severity::Error)).count();
    let warnings = issues.iter().filter(|i| matches!(i.severity, Severity::Warning)).count();

    if args.verbose || !issues.is_empty() {
        for issue in &issues {
            let prefix = match issue.severity {
                Severity::Error => "\u{2717}",
                Severity::Warning => "\u{26a0}",
            };
            println!("  {prefix} {}", issue.message);
        }
    }

    println!(
        "\n\u{2713} Validated graph: {} nodes, {} edges — {} errors, {} warnings",
        graph.node_count(),
        graph.edge_count(),
        errors,
        warnings
    );

    if errors > 0 {
        anyhow::bail!("{errors} validation errors found");
    }

    Ok(())
}

/// Validate a knowledge graph for schema conformance.
pub fn validate_graph(graph: &KnowledgeGraph) -> Vec<Issue> {
    let mut issues = Vec::new();

    // Check nodes
    for node in graph.inner().node_weights() {
        if node.id.is_empty() {
            issues.push(Issue {
                severity: Severity::Error,
                message: format!("Node with empty ID (label: {:?})", node.label),
            });
        }
        if node.label.is_empty() {
            issues.push(Issue {
                severity: Severity::Warning,
                message: format!("Node '{}' has empty label", node.id),
            });
        }
    }

    // Check edges — all sources/targets must reference existing nodes
    for (src, tgt, edge) in graph.edges() {
        if graph.get_node(src).is_none() {
            issues.push(Issue {
                severity: Severity::Error,
                message: format!("Dangling edge source: '{src}' -> '{tgt}' ({:?})", edge.kind),
            });
        }
        if graph.get_node(tgt).is_none() {
            issues.push(Issue {
                severity: Severity::Error,
                message: format!("Dangling edge target: '{src}' -> '{tgt}' ({:?})", edge.kind),
            });
        }
        if !(0.0..=1.0).contains(&edge.confidence_score) {
            issues.push(Issue {
                severity: Severity::Warning,
                message: format!(
                    "Edge '{src}' -> '{tgt}' confidence {:.2} outside [0,1]",
                    edge.confidence_score
                ),
            });
        }
        if !(0.0..=1.0).contains(&edge.weight) {
            issues.push(Issue {
                severity: Severity::Warning,
                message: format!(
                    "Edge '{src}' -> '{tgt}' weight {:.2} outside [0,1]",
                    edge.weight
                ),
            });
        }
    }

    issues
}

/// Validate an LLM extraction result before merging into graph.
/// Returns a list of issues. Empty list = valid extraction.
pub fn validate_extraction(json_text: &str) -> Vec<String> {
    let mut problems = Vec::new();

    let value: serde_json::Value = match serde_json::from_str(json_text) {
        Ok(v) => v,
        Err(e) => {
            problems.push(format!("Invalid JSON: {e}"));
            return problems;
        }
    };

    // Must be an object
    let obj = match value.as_object() {
        Some(o) => o,
        None => {
            problems.push("Extraction must be a JSON object".to_string());
            return problems;
        }
    };

    // Check entities array
    match obj.get("entities") {
        Some(v) if v.is_array() => {
            for (i, entity) in v.as_array().unwrap().iter().enumerate() {
                if entity.get("id").and_then(|v| v.as_str()).unwrap_or("").is_empty() {
                    problems.push(format!("Entity [{i}] missing 'id' field"));
                }
                if entity.get("label").and_then(|v| v.as_str()).unwrap_or("").is_empty() {
                    problems.push(format!("Entity [{i}] missing 'label' field"));
                }
            }
        }
        Some(_) => problems.push("'entities' must be an array".to_string()),
        None => problems.push("Missing 'entities' field".to_string()),
    }

    // Check relationships array
    match obj.get("relationships") {
        Some(v) if v.is_array() => {
            for (i, rel) in v.as_array().unwrap().iter().enumerate() {
                if rel.get("source").and_then(|v| v.as_str()).unwrap_or("").is_empty() {
                    problems.push(format!("Relationship [{i}] missing 'source'"));
                }
                if rel.get("target").and_then(|v| v.as_str()).unwrap_or("").is_empty() {
                    problems.push(format!("Relationship [{i}] missing 'target'"));
                }
                if rel.get("relation").and_then(|v| v.as_str()).unwrap_or("").is_empty() {
                    problems.push(format!("Relationship [{i}] missing 'relation'"));
                }
            }
        }
        Some(_) => problems.push("'relationships' must be an array".to_string()),
        None => {} // relationships field is optional
    }

    problems
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::{Confidence, Edge, EdgeKind, KnowledgeGraph, Node, NodeKind};

    #[test]
    fn test_validate_empty_graph() {
        let g = KnowledgeGraph::new();
        let issues = validate_graph(&g);
        assert!(issues.is_empty());
    }

    #[test]
    fn test_validate_good_graph() {
        let mut g = KnowledgeGraph::new();
        g.add_node(Node {
            id: "a".into(),
            label: "Module A".into(),
            kind: NodeKind::Code,
            source_file: None,
            source_location: None,
            community: None,
            metadata: Default::default(),
        });
        g.add_node(Node {
            id: "b".into(),
            label: "Module B".into(),
            kind: NodeKind::Code,
            source_file: None,
            source_location: None,
            community: None,
            metadata: Default::default(),
        });
        g.add_edge("a", "b", Edge {
            kind: EdgeKind::DependsOn,
            confidence: Confidence::Extracted,
            confidence_score: 0.9,
            weight: 0.9,
            source_file: None,
            source_location: None,
        });
        let issues = validate_graph(&g);
        assert!(issues.is_empty());
    }

    #[test]
    fn test_validate_extraction_valid() {
        let json = r#"{"entities":[{"id":"a","label":"A"}],"relationships":[]}"#;
        assert!(validate_extraction(json).is_empty());
    }

    #[test]
    fn test_validate_extraction_missing_entities() {
        let json = r#"{"relationships":[]}"#;
        let problems = validate_extraction(json);
        assert!(problems.iter().any(|p| p.contains("entities")));
    }

    #[test]
    fn test_validate_extraction_invalid_json() {
        let problems = validate_extraction("not json");
        assert!(!problems.is_empty());
    }
}
