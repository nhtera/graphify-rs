//! System and user prompt templates for LLM knowledge extraction.
//!
//! Two modes: `normal` (conservative) and `deep` (aggressive inference).
//! LLM returns JSON with `entities[]` and `relationships[]`.

use crate::llm::ExtractionMode;

/// System prompt instructing the LLM to act as a knowledge graph extraction agent.
pub const SYSTEM_PROMPT: &str = r#"You are a knowledge graph extraction agent. Your task is to extract entities and relationships from the provided content and return them as structured JSON.

RULES:
1. Extract concrete, meaningful entities (concepts, definitions, components, people, tools).
2. Extract relationships between entities with specific relation types.
3. Assign a confidence score (0.0-1.0) to each relationship.
4. Return ONLY valid JSON — no markdown, no explanation, no code fences.
5. Entity IDs must be lowercase snake_case (e.g., "machine_learning", "rest_api").
6. Keep entity labels concise but descriptive.

RESPONSE FORMAT:
{
  "entities": [
    {"id": "entity_id", "label": "Entity Label", "kind": "concept|definition|component|person|tool"}
  ],
  "relationships": [
    {"source": "entity_id_1", "target": "entity_id_2", "relation": "relation_type", "confidence": 0.8}
  ]
}

VALID RELATION TYPES:
- cites, conceptually_related_to, shares_data_with
- semantically_similar_to, rationale_for, participates_in
- depends_on, references, defines, documents

HYPEREDGES:
Also extract "hyperedges" — group relationships connecting 3+ entities that participate in a shared concept, workflow, or subsystem.
Example: all classes in an authentication flow, all functions in a data pipeline, all modules in a microservice.

Include hyperedges in your response:
{
  "entities": [...],
  "relationships": [...],
  "hyperedges": [
    {"id": "hyperedge_id", "label": "Group Label", "nodes": ["entity_id_1", "entity_id_2", "entity_id_3"], "confidence": 0.8}
  ]
}
"#;

/// Build the user prompt for text extraction.
pub fn text_extraction_prompt(content: &str, source_file: &str, mode: ExtractionMode) -> String {
    let mode_instruction = match mode {
        ExtractionMode::Normal => NORMAL_MODE_INSTRUCTION,
        ExtractionMode::Deep => DEEP_MODE_INSTRUCTION,
    };

    format!(
        "Extract entities and relationships from this file.\n\
         Source: {source_file}\n\n\
         {mode_instruction}\n\n\
         ---\n\
         {content}\n\
         ---\n\n\
         Return ONLY the JSON object with \"entities\", \"relationships\", and \"hyperedges\" arrays."
    )
}

/// Build the user prompt for image extraction (vision/multimodal).
pub fn image_extraction_prompt(source_file: &str, mode: ExtractionMode) -> String {
    let mode_instruction = match mode {
        ExtractionMode::Normal => NORMAL_MODE_INSTRUCTION,
        ExtractionMode::Deep => DEEP_MODE_INSTRUCTION,
    };

    format!(
        "Analyze this image and extract entities and relationships.\n\
         Source: {source_file}\n\n\
         {mode_instruction}\n\n\
         Identify: diagrams, labels, components, data flows, annotations.\n\
         Return ONLY the JSON object with \"entities\", \"relationships\", and \"hyperedges\" arrays."
    )
}

const NORMAL_MODE_INSTRUCTION: &str = "\
MODE: normal (conservative)\n\
- Extract only explicitly stated concepts and direct relationships.\n\
- Confidence scores should reflect certainty from the text.\n\
- Do NOT infer connections that aren't clearly supported by the content.\n\
- Aim for precision over recall.";

const DEEP_MODE_INSTRUCTION: &str = "\
MODE: deep (aggressive inference)\n\
- Extract all explicit concepts AND infer cross-concept connections.\n\
- Identify design rationale, architectural decisions, and implicit dependencies.\n\
- Find semantic similarity between concepts even if not directly stated.\n\
- Infer relationships from context, proximity, and domain knowledge.\n\
- Lower confidence scores (0.3-0.6) are acceptable for inferred connections.\n\
- Aim for recall over precision — flag uncertain links as low-confidence.";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_system_prompt_contains_json_format() {
        assert!(SYSTEM_PROMPT.contains("entities"));
        assert!(SYSTEM_PROMPT.contains("relationships"));
        assert!(SYSTEM_PROMPT.contains("confidence"));
        assert!(SYSTEM_PROMPT.contains("hyperedges"));
    }

    #[test]
    fn test_normal_prompt_conservative() {
        let prompt = text_extraction_prompt("some content", "readme.md", ExtractionMode::Normal);
        assert!(prompt.contains("normal"));
        assert!(prompt.contains("conservative"));
        assert!(prompt.contains("readme.md"));
        assert!(prompt.contains("some content"));
    }

    #[test]
    fn test_deep_prompt_aggressive() {
        let prompt = text_extraction_prompt("some content", "notes.md", ExtractionMode::Deep);
        assert!(prompt.contains("deep"));
        assert!(prompt.contains("aggressive"));
        assert!(prompt.contains("infer"));
    }

    #[test]
    fn test_image_prompt() {
        let prompt = image_extraction_prompt("diagram.png", ExtractionMode::Normal);
        assert!(prompt.contains("image"));
        assert!(prompt.contains("diagram.png"));
    }
}
