//! Real LLM API integration tests.
//!
//! These tests call actual LLM API endpoints and are marked `#[ignore]` by default.
//! Run with:
//! ```sh
//! ANTHROPIC_AUTH_TOKEN="sk-..." \
//! ANTHROPIC_BASE_URL="https://pikaai.xyz" \
//! OPENAI_API_KEY="sk-..." \
//! OPENAI_BASE_URL="https://pikaai.xyz/v1" \
//! cargo test --test e2e_llm_integration -- --ignored --nocapture
//! ```

use graphify_rs::config::LlmConfig;
use graphify_rs::llm::client::AnthropicClient;
use graphify_rs::llm::gemini::GeminiClient;
use graphify_rs::llm::openai::OpenAiClient;
use graphify_rs::llm::{ExtractionMode, LlmClient};

/// Sample Rust code used for extraction tests.
const SAMPLE_CODE: &str = r#"
pub struct Config {
    pub name: String,
    pub port: u16,
}

impl Config {
    pub fn load() -> Self {
        Config {
            name: "app".into(),
            port: 8080,
        }
    }
}

pub fn start_server(config: &Config) {
    println!("Starting on {}", config.port);
}
"#;

/// Build an LlmConfig reading from env vars (no config file needed).
fn test_config() -> LlmConfig {
    LlmConfig::default()
}

/// Build an LlmConfig for OpenAI, reading model from OPENAI_MODEL env or using a gateway default.
fn test_openai_config() -> LlmConfig {
    let mut config = LlmConfig::default();
    // Override model for OpenAI — the gateway may not support the Rust default model
    if std::env::var("OPENAI_MODEL").is_err() {
        config.model = Some("gpt-4o-mini".to_string());
    }
    config
}

// ============================================================
// Anthropic Tests
// ============================================================

#[tokio::test]
#[ignore] // Requires ANTHROPIC_AUTH_TOKEN
async fn test_anthropic_extraction_normal_mode() {
    let config = test_config();
    let client = AnthropicClient::from_config(&config)
        .expect("Anthropic client should init (set ANTHROPIC_AUTH_TOKEN)");

    let result = client
        .extract_text(SAMPLE_CODE, "sample.rs", ExtractionMode::Normal)
        .await
        .expect("Anthropic extraction should succeed");

    assert!(
        !result.nodes.is_empty(),
        "Should extract at least 1 node, got 0"
    );
    assert!(
        !result.edges.is_empty(),
        "Should extract at least 1 edge, got 0"
    );
    println!(
        "Anthropic Normal: {} nodes, {} edges",
        result.nodes.len(),
        result.edges.len()
    );
}

#[tokio::test]
#[ignore] // Requires ANTHROPIC_AUTH_TOKEN
async fn test_anthropic_extraction_deep_mode() {
    let config = test_config();
    let client = AnthropicClient::from_config(&config)
        .expect("Anthropic client should init");

    let result = client
        .extract_text(SAMPLE_CODE, "sample.rs", ExtractionMode::Deep)
        .await
        .expect("Anthropic deep extraction should succeed");

    assert!(
        !result.nodes.is_empty(),
        "Deep mode should extract at least 1 node"
    );
    println!(
        "Anthropic Deep: {} nodes, {} edges, {} hyperedges",
        result.nodes.len(),
        result.edges.len(),
        result.hyperedges.len()
    );
}

// ============================================================
// OpenAI Tests
// ============================================================

#[tokio::test]
#[ignore] // Requires OPENAI_API_KEY
async fn test_openai_extraction_normal_mode() {
    let config = test_openai_config();
    let client = OpenAiClient::from_config(&config)
        .expect("OpenAI client should init (set OPENAI_API_KEY)");

    let result = client
        .extract_text(SAMPLE_CODE, "sample.rs", ExtractionMode::Normal)
        .await
        .expect("OpenAI extraction should succeed");

    assert!(
        !result.nodes.is_empty(),
        "Should extract at least 1 node, got 0"
    );
    assert!(
        !result.edges.is_empty(),
        "Should extract at least 1 edge, got 0"
    );
    println!(
        "OpenAI Normal: {} nodes, {} edges",
        result.nodes.len(),
        result.edges.len()
    );
}

#[tokio::test]
#[ignore] // Requires OPENAI_API_KEY + OPENAI_BASE_URL
async fn test_openai_custom_base_url() {
    let base_url = std::env::var("OPENAI_BASE_URL")
        .expect("OPENAI_BASE_URL must be set for this test");
    println!("Testing with custom base URL: {base_url}");

    let config = test_openai_config();
    let client = OpenAiClient::from_config(&config)
        .expect("OpenAI client should init with custom base URL");

    let result = client
        .extract_text(SAMPLE_CODE, "sample.rs", ExtractionMode::Normal)
        .await
        .expect("OpenAI extraction with custom base URL should succeed");

    assert!(
        !result.nodes.is_empty(),
        "Custom base URL extraction should produce nodes"
    );
    println!(
        "OpenAI (custom URL) Normal: {} nodes, {} edges",
        result.nodes.len(),
        result.edges.len()
    );
}

// ============================================================
// Gemini Tests
// ============================================================

/// Build an LlmConfig for Gemini from env vars.
fn test_gemini_config() -> LlmConfig {
    let mut config = LlmConfig::default();
    // Use GEMINI_MODEL env if set, otherwise use the default
    if let Ok(model) = std::env::var("GEMINI_MODEL") {
        config.model = Some(model);
    }
    config
}

#[tokio::test]
#[ignore] // Requires GEMINI_API_KEY or GOOGLE_API_KEY
async fn test_gemini_extraction_normal_mode() {
    let config = test_gemini_config();
    let client = GeminiClient::from_config(&config)
        .expect("Gemini client should init (set GEMINI_API_KEY)");

    let result = client
        .extract_text(SAMPLE_CODE, "sample.rs", ExtractionMode::Normal)
        .await
        .expect("Gemini extraction should succeed");

    assert!(
        !result.nodes.is_empty(),
        "Should extract at least 1 node, got 0"
    );
    println!(
        "Gemini Normal: {} nodes, {} edges (input={}, output={})",
        result.nodes.len(),
        result.edges.len(),
        result.input_tokens,
        result.output_tokens
    );
}

#[tokio::test]
#[ignore] // Requires GEMINI_API_KEY or GOOGLE_API_KEY
async fn test_gemini_extraction_deep_mode() {
    let config = test_gemini_config();
    let client = GeminiClient::from_config(&config)
        .expect("Gemini client should init");

    let result = client
        .extract_text(SAMPLE_CODE, "sample.rs", ExtractionMode::Deep)
        .await
        .expect("Gemini deep extraction should succeed");

    assert!(
        !result.nodes.is_empty(),
        "Deep mode should extract at least 1 node"
    );
    println!(
        "Gemini Deep: {} nodes, {} edges, {} hyperedges",
        result.nodes.len(),
        result.edges.len(),
        result.hyperedges.len()
    );
}

#[tokio::test]
#[ignore] // Requires GEMINI_API_KEY or GOOGLE_API_KEY
async fn test_gemini_extraction_produces_valid_nodes() {
    let config = test_gemini_config();
    let client = GeminiClient::from_config(&config)
        .expect("Gemini client should init");

    let result = client
        .extract_text(SAMPLE_CODE, "sample.rs", ExtractionMode::Normal)
        .await
        .expect("Extraction should succeed");

    // Validate node structure
    for node in &result.nodes {
        assert!(!node.id.is_empty(), "Node ID should not be empty");
        assert!(!node.label.is_empty(), "Node label should not be empty");
        assert_eq!(
            node.source_file.as_deref(),
            Some("sample.rs"),
            "Node source_file should match input"
        );
    }

    // Validate edge structure
    for (src, tgt, edge) in &result.edges {
        assert!(!src.is_empty(), "Edge source should not be empty");
        assert!(!tgt.is_empty(), "Edge target should not be empty");
        assert!(
            edge.confidence_score >= 0.0 && edge.confidence_score <= 1.0,
            "Confidence score should be 0.0-1.0, got {}",
            edge.confidence_score
        );
    }

    // Validate token tracking
    assert!(
        result.input_tokens > 0,
        "Input tokens should be > 0, got {}",
        result.input_tokens
    );
    assert!(
        result.output_tokens > 0,
        "Output tokens should be > 0, got {}",
        result.output_tokens
    );

    println!(
        "Gemini validated: {} nodes, {} edges, tokens: {}in/{}out",
        result.nodes.len(),
        result.edges.len(),
        result.input_tokens,
        result.output_tokens
    );
}

#[test]
fn test_gemini_client_requires_api_key() {
    let config = LlmConfig {
        api_key: None,
        provider: Some("gemini".to_string()),
        model: None,
        base_url: None,
        openai_api_key: None,
        openai_base_url: None,
        max_tokens: None,
        timeout_secs: None,
        gemini_api_key: None,
        gemini_base_url: None,
    };

    let result = GeminiClient::from_config(&config);
    if std::env::var("GOOGLE_API_KEY").is_err()
        && std::env::var("GEMINI_API_KEY").is_err()
    {
        assert!(result.is_err(), "Should fail without Gemini API key");
    }
}

// ============================================================
// Token Tracking
// ============================================================

#[tokio::test]
#[ignore] // Requires ANTHROPIC_AUTH_TOKEN or OPENAI_API_KEY
async fn test_token_tracking_real_response() {
    let config = test_config();

    // Try Anthropic first, fall back to OpenAI
    let result = if let Ok(client) = AnthropicClient::from_config(&config) {
        client
            .extract_text(SAMPLE_CODE, "sample.rs", ExtractionMode::Normal)
            .await
            .expect("Extraction should succeed for token tracking test")
    } else {
        let client = OpenAiClient::from_config(&config)
            .expect("At least one LLM client should be available");
        client
            .extract_text(SAMPLE_CODE, "sample.rs", ExtractionMode::Normal)
            .await
            .expect("Extraction should succeed for token tracking test")
    };

    assert!(
        result.input_tokens > 0,
        "Input tokens should be > 0, got {}",
        result.input_tokens
    );
    assert!(
        result.output_tokens > 0,
        "Output tokens should be > 0, got {}",
        result.output_tokens
    );
    println!(
        "Token tracking: input={}, output={}",
        result.input_tokens, result.output_tokens
    );
}

// ============================================================
// Error Handling Tests (no API keys needed — test graceful failures)
// ============================================================

#[test]
fn test_anthropic_client_requires_api_key() {
    // Clear env vars to ensure no key is found
    let config = LlmConfig {
        api_key: None,
        provider: Some("anthropic".to_string()),
        model: None,
        base_url: None,
        openai_api_key: None,
        openai_base_url: None,
        max_tokens: None,
        timeout_secs: None,
        gemini_api_key: None,
        gemini_base_url: None,
    };

    // If ANTHROPIC_API_KEY and ANTHROPIC_AUTH_TOKEN are set in env,
    // the client will succeed. We're testing the config-level resolution.
    let result = AnthropicClient::from_config(&config);
    if std::env::var("ANTHROPIC_API_KEY").is_err()
        && std::env::var("ANTHROPIC_AUTH_TOKEN").is_err()
    {
        assert!(result.is_err(), "Should fail without API key");
    }
}

#[test]
fn test_openai_client_requires_api_key() {
    let config = LlmConfig {
        api_key: None,
        provider: Some("openai".to_string()),
        model: None,
        base_url: None,
        openai_api_key: None,
        openai_base_url: None,
        max_tokens: None,
        timeout_secs: None,
        gemini_api_key: None,
        gemini_base_url: None,
    };

    let result = OpenAiClient::from_config(&config);
    if std::env::var("OPENAI_API_KEY").is_err() {
        assert!(result.is_err(), "Should fail without OpenAI API key");
    }
}

#[tokio::test]
#[ignore] // Requires network but uses invalid key
async fn test_anthropic_invalid_key_returns_error() {
    let config = LlmConfig {
        api_key: Some("sk-invalid-key-12345".to_string()),
        provider: Some("anthropic".to_string()),
        model: Some("claude-haiku-4.5".to_string()),
        base_url: std::env::var("ANTHROPIC_BASE_URL").ok(),
        openai_api_key: None,
        openai_base_url: None,
        max_tokens: Some(256),
        timeout_secs: Some(30),
        gemini_api_key: None,
        gemini_base_url: None,
    };

    let client = AnthropicClient::from_config(&config).unwrap();
    let result = client
        .extract_text("Hello world", "test.txt", ExtractionMode::Normal)
        .await;

    assert!(
        result.is_err(),
        "Invalid API key should produce an error, not panic"
    );
}

#[tokio::test]
#[ignore] // Requires network
async fn test_openai_invalid_key_returns_error() {
    let config = LlmConfig {
        api_key: None,
        provider: Some("openai".to_string()),
        model: Some("gpt-4.1-nano".to_string()),
        base_url: None,
        openai_api_key: Some("sk-invalid-key-12345".to_string()),
        openai_base_url: std::env::var("OPENAI_BASE_URL").ok(),
        max_tokens: Some(256),
        timeout_secs: Some(30),
        gemini_api_key: None,
        gemini_base_url: None,
    };

    let client = OpenAiClient::from_config(&config).unwrap();
    let result = client
        .extract_text("Hello world", "test.txt", ExtractionMode::Normal)
        .await;

    assert!(
        result.is_err(),
        "Invalid API key should produce an error, not panic"
    );
}

// ============================================================
// Anthropic Extraction Validation (requires API key)
// ============================================================

#[tokio::test]
#[ignore] // Requires ANTHROPIC_AUTH_TOKEN
async fn test_anthropic_extraction_produces_valid_nodes() {
    let config = test_config();
    let client = AnthropicClient::from_config(&config)
        .expect("Anthropic client should init");

    let result = client
        .extract_text(SAMPLE_CODE, "sample.rs", ExtractionMode::Normal)
        .await
        .expect("Extraction should succeed");

    // Validate node structure
    for node in &result.nodes {
        assert!(!node.id.is_empty(), "Node ID should not be empty");
        assert!(!node.label.is_empty(), "Node label should not be empty");
        assert_eq!(
            node.source_file.as_deref(),
            Some("sample.rs"),
            "Node source_file should match input"
        );
    }

    // Validate edge structure
    for (src, tgt, edge) in &result.edges {
        assert!(!src.is_empty(), "Edge source should not be empty");
        assert!(!tgt.is_empty(), "Edge target should not be empty");
        assert!(
            edge.confidence_score >= 0.0 && edge.confidence_score <= 1.0,
            "Confidence score should be 0.0-1.0, got {}",
            edge.confidence_score
        );
    }

    println!("Validated {} nodes, {} edges", result.nodes.len(), result.edges.len());
}

#[tokio::test]
#[ignore] // Requires OPENAI_API_KEY
async fn test_openai_extraction_produces_valid_nodes() {
    let config = test_openai_config();
    let client = OpenAiClient::from_config(&config)
        .expect("OpenAI client should init");

    let result = client
        .extract_text(SAMPLE_CODE, "sample.rs", ExtractionMode::Normal)
        .await
        .expect("Extraction should succeed");

    for node in &result.nodes {
        assert!(!node.id.is_empty(), "Node ID should not be empty");
        assert!(!node.label.is_empty(), "Node label should not be empty");
    }

    for (src, tgt, edge) in &result.edges {
        assert!(!src.is_empty(), "Edge source should not be empty");
        assert!(!tgt.is_empty(), "Edge target should not be empty");
        assert!(
            edge.confidence_score >= 0.0 && edge.confidence_score <= 1.0,
            "Confidence score should be 0.0-1.0, got {}",
            edge.confidence_score
        );
    }

    println!("Validated {} nodes, {} edges", result.nodes.len(), result.edges.len());
}

// ============================================================
// Extraction Response Parsing (no API needed)
// ============================================================

#[test]
fn test_parse_response_with_valid_json() {
    use graphify_rs::llm::extraction::parse_response;

    let json = r#"{
        "entities": [
            {"id": "config", "label": "Config", "kind": "component"},
            {"id": "server", "label": "Server", "kind": "code"}
        ],
        "relationships": [
            {"source": "server", "target": "config", "relation": "uses", "confidence": 0.9}
        ]
    }"#;

    let result = parse_response(json, "test.rs");
    assert_eq!(result.nodes.len(), 2);
    assert_eq!(result.edges.len(), 1);
    assert_eq!(result.nodes[0].id, "config");
    assert_eq!(result.nodes[1].id, "server");
}

#[test]
fn test_parse_response_with_malformed_json() {
    use graphify_rs::llm::extraction::parse_response;

    let result = parse_response("this is not json", "bad.txt");
    assert!(result.nodes.is_empty(), "Malformed JSON should return empty nodes");
    assert!(result.edges.is_empty(), "Malformed JSON should return empty edges");
}

#[test]
fn test_parse_response_with_code_fences() {
    use graphify_rs::llm::extraction::parse_response;

    let json = "```json\n{\"entities\": [{\"id\": \"a\", \"label\": \"A\"}], \"relationships\": []}\n```";
    let result = parse_response(json, "fenced.md");
    assert_eq!(result.nodes.len(), 1, "Should parse JSON inside code fences");
}

#[test]
fn test_parse_response_validates_confidence_range() {
    use graphify_rs::llm::extraction::parse_response;

    let json = r#"{
        "entities": [
            {"id": "a", "label": "A"},
            {"id": "b", "label": "B"}
        ],
        "relationships": [
            {"source": "a", "target": "b", "relation": "uses", "confidence": 1.5}
        ]
    }"#;

    let result = parse_response(json, "test.rs");
    assert_eq!(result.edges.len(), 1);
    assert!(
        result.edges[0].2.confidence_score <= 1.0,
        "Confidence should be clamped to 1.0, got {}",
        result.edges[0].2.confidence_score
    );
}
