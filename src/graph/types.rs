//! Node, Edge, and supporting types for the knowledge graph.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Kind of node in the knowledge graph.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NodeKind {
    Code,
    Document,
    Paper,
    Image,
    /// Docstrings, NOTE/HACK/TODO/FIXME/WHY/RATIONALE comments.
    Rationale,
    /// Cross-community meta-node representing an emergent domain.
    Domain,
}

/// Confidence level for edges — how certain is this relationship.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Confidence {
    /// Explicitly found in source (import, call, citation). Score = 1.0.
    Extracted,
    /// Reasonably deduced by LLM. Score = 0.4–0.9.
    Inferred,
    /// Uncertain, flagged for review. Score = 0.1–0.3.
    Ambiguous,
}

impl Confidence {
    /// Default score for this confidence level.
    pub fn default_score(&self) -> f64 {
        match self {
            Confidence::Extracted => 1.0,
            Confidence::Inferred => 0.7,
            Confidence::Ambiguous => 0.2,
        }
    }

    /// The serialized name (`EXTRACTED`, `INFERRED`, `AMBIGUOUS`).
    pub fn as_str(&self) -> &'static str {
        match self {
            Confidence::Extracted => "EXTRACTED",
            Confidence::Inferred => "INFERRED",
            Confidence::Ambiguous => "AMBIGUOUS",
        }
    }
}

/// Relationship type between nodes.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EdgeKind {
    // Structural (from AST)
    Contains,
    Calls,
    Imports,
    ImportsFrom,
    Implements,
    Extends,
    Uses,

    // Semantic (from LLM)
    Cites,
    ConceptuallyRelatedTo,
    SharesDataWith,
    SemanticallySimilarTo,
    RationaleFor,
    ParticipatesIn,

    // General
    DependsOn,
    References,
    Defines,
    Tests,
    Documents,
}

/// A node in the knowledge graph.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Node {
    /// Unique stable identifier (snake_case, e.g., "main_rs_parse_args").
    pub id: String,
    /// Human-readable label.
    pub label: String,
    /// Node classification.
    pub kind: NodeKind,
    /// Relative path to source file.
    pub source_file: Option<String>,
    /// Line number in source (e.g., "L42").
    pub source_location: Option<String>,
    /// Community ID assigned by clustering (None until clustered).
    pub community: Option<u32>,
    /// Arbitrary key-value metadata (author, community labels, etc.).
    #[serde(default)]
    pub metadata: HashMap<String, String>,
}

/// An edge in the knowledge graph.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Edge {
    /// Relationship type.
    pub kind: EdgeKind,
    /// Confidence classification.
    pub confidence: Confidence,
    /// Numeric confidence score (0.0–1.0).
    pub confidence_score: f64,
    /// Edge weight for graph algorithms (default 1.0, set from confidence_score).
    #[serde(default = "default_weight")]
    pub weight: f64,
    /// Source file where relationship was found.
    pub source_file: Option<String>,
    /// Line location in source.
    pub source_location: Option<String>,
}

/// Default weight for edges (used by serde deserialization of old JSON).
fn default_weight() -> f64 {
    1.0
}

/// Node ID of the file node for a repo-relative path (`src/a.ts` ->
/// `src_a_ts`). Every place that creates or looks up file nodes uses this.
pub fn file_node_id(rel_path: &str) -> String {
    rel_path.replace(['/', '\\', '.'], "_").to_lowercase()
}

/// Generate a deterministic, content-addressable node ID from parts.
/// Matches Python's `_make_id()` for cross-version graph compatibility.
/// Concatenates parts, strips non-alphanumeric chars (except underscore),
/// converts to lowercase.
pub fn make_id(parts: &[&str]) -> String {
    let combined = parts.join("_");
    combined
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '_' {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect::<String>()
        .split('_')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("_")
}
