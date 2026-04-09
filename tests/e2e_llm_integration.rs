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
    let config = test_config();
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

    let config = test_config();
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
