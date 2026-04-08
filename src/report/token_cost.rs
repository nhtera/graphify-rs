//! Token cost display — read LLM extraction token usage from tracker output.

use std::path::Path;

/// Token usage summary from LLM extraction.
pub struct TokenCost {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub total_tokens: u64,
}

/// Try to read token cost from the LLM tracker file in graph_dir.
/// Returns None if no tracker file exists (extraction not run via LLM).
pub fn read_token_cost(graph_dir: &Path) -> Option<TokenCost> {
    let tracker_path = graph_dir.join("llm_usage.json");
    let content = std::fs::read_to_string(&tracker_path).ok()?;
    let json: serde_json::Value = serde_json::from_str(&content).ok()?;

    let input = json.get("input_tokens")?.as_u64()?;
    let output = json.get("output_tokens")?.as_u64()?;

    Some(TokenCost {
        input_tokens: input,
        output_tokens: output,
        total_tokens: input + output,
    })
}
