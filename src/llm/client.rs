//! Anthropic Claude HTTP client implementing the LlmClient trait.
//!
//! Calls the Claude Messages API via reqwest. Handles:
//! - API key from config/env
//! - Rate limiting with exponential backoff (429 retry)
//! - Request timeouts
//! - Vision/multimodal (base64 image content)

use crate::config::LlmConfig;
use crate::llm::extraction::parse_response;
use crate::llm::prompt::{
    image_extraction_prompt, text_extraction_prompt, SYSTEM_PROMPT,
};
use crate::llm::{ExtractionMode, ExtractionResult, LlmClient};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// Claude Messages API client.
pub struct AnthropicClient {
    http: Client,
    api_key: String,
    model: String,
    base_url: String,
    max_tokens: usize,
}

impl AnthropicClient {
    /// Create a new client from LlmConfig.
    /// Returns Err if no API key is available.
    pub fn from_config(config: &LlmConfig) -> anyhow::Result<Self> {
        let api_key = config
            .resolve_api_key()
            .ok_or_else(|| anyhow::anyhow!(
                "No API key found. Set ANTHROPIC_API_KEY env var or llm.api_key in graphify.toml"
            ))?;

        let http = Client::builder()
            .timeout(config.timeout())
            .build()?;

        Ok(Self {
            http,
            api_key,
            model: config.model_name(),
            base_url: config.api_base_url(),
            max_tokens: config.max_output_tokens(),
        })
    }

    /// Send a messages API request with retry on 429.
    async fn send_request(
        &self,
        messages: Vec<Message>,
    ) -> anyhow::Result<ApiResponse> {
        let url = format!("{}/v1/messages", self.base_url);
        let body = ApiRequest {
            model: &self.model,
            max_tokens: self.max_tokens,
            system: SYSTEM_PROMPT,
            messages,
        };

        let mut retries = 0u32;
        let max_retries = 3;

        loop {
            let resp = self
                .http
                .post(&url)
                .header("x-api-key", &self.api_key)
                .header("anthropic-version", "2023-06-01")
                .header("content-type", "application/json")
                .json(&body)
                .send()
                .await?;

            let status = resp.status();

            if status.is_success() {
                return Ok(resp.json::<ApiResponse>().await?);
            }

            // Rate limited or server error — retry with exponential backoff
            let code = status.as_u16();
            let is_retryable = code == 429 || (500..=503).contains(&code);
            if is_retryable && retries < max_retries {
                retries += 1;
                let delay = Duration::from_secs(2u64.pow(retries));
                tracing::warn!(
                    "API error {code}, retry {retries}/{max_retries} after {delay:?}"
                );
                tokio::time::sleep(delay).await;
                continue;
            }

            let error_body = resp.text().await.unwrap_or_default();
            anyhow::bail!("Claude API error {status}: {error_body}");
        }
    }

    /// Extract text content from the API response.
    fn extract_text_content(response: &ApiResponse) -> String {
        response
            .content
            .iter()
            .filter_map(|block| {
                if block.content_type == "text" {
                    Some(block.text.as_deref().unwrap_or(""))
                } else {
                    None
                }
            })
            .collect::<Vec<_>>()
            .join("")
    }
}

/// Max input text size (characters) to send to the API. ~100K chars ≈ 25K tokens.
const MAX_INPUT_CHARS: usize = 100_000;

#[async_trait::async_trait]
impl LlmClient for AnthropicClient {
    async fn extract_text(
        &self,
        text: &str,
        source_file: &str,
        mode: ExtractionMode,
    ) -> anyhow::Result<ExtractionResult> {
        // Guard against oversized inputs
        let truncated = if text.len() > MAX_INPUT_CHARS {
            tracing::warn!(
                "{source_file}: truncating {len} chars to {MAX_INPUT_CHARS}",
                len = text.len()
            );
            // Find a safe UTF-8 boundary at or before MAX_INPUT_CHARS.
            let boundary = text
                .char_indices()
                .take_while(|(i, _)| *i < MAX_INPUT_CHARS)
                .last()
                .map(|(i, c)| i + c.len_utf8())
                .unwrap_or(0);
            &text[..boundary]
        } else {
            text
        };

        let user_prompt = text_extraction_prompt(truncated, source_file, mode);

        let messages = vec![Message {
            role: "user",
            content: MessageContent::Text(user_prompt),
        }];

        let response = self.send_request(messages).await?;
        let response_text = Self::extract_text_content(&response);

        let mut result = parse_response(&response_text, source_file);
        result.input_tokens = response.usage.input_tokens;
        result.output_tokens = response.usage.output_tokens;

        Ok(result)
    }

    async fn extract_image(
        &self,
        image_data: &[u8],
        mime_type: &str,
        source_file: &str,
        mode: ExtractionMode,
    ) -> anyhow::Result<ExtractionResult> {
        let b64 = base64::Engine::encode(
            &base64::engine::general_purpose::STANDARD,
            image_data,
        );
        let user_prompt = image_extraction_prompt(source_file, mode);

        let messages = vec![Message {
            role: "user",
            content: MessageContent::Blocks(vec![
                ContentBlock {
                    content_type: "image".to_string(),
                    source: Some(ImageSource {
                        source_type: "base64".to_string(),
                        media_type: mime_type.to_string(),
                        data: b64,
                    }),
                    text: None,
                },
                ContentBlock {
                    content_type: "text".to_string(),
                    source: None,
                    text: Some(user_prompt),
                },
            ]),
        }];

        let response = self.send_request(messages).await?;
        let response_text = Self::extract_text_content(&response);

        let mut result = parse_response(&response_text, source_file);
        result.input_tokens = response.usage.input_tokens;
        result.output_tokens = response.usage.output_tokens;

        Ok(result)
    }
}

// --- API request/response types ---

#[derive(Serialize)]
struct ApiRequest<'a> {
    model: &'a str,
    max_tokens: usize,
    system: &'a str,
    messages: Vec<Message>,
}

#[derive(Serialize)]
struct Message {
    role: &'static str,
    content: MessageContent,
}

#[derive(Serialize)]
#[serde(untagged)]
enum MessageContent {
    Text(String),
    Blocks(Vec<ContentBlock>),
}

#[derive(Serialize, Deserialize)]
struct ContentBlock {
    #[serde(rename = "type")]
    content_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    source: Option<ImageSource>,
    #[serde(skip_serializing_if = "Option::is_none")]
    text: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct ImageSource {
    #[serde(rename = "type")]
    source_type: String,
    media_type: String,
    data: String,
}

#[derive(Deserialize)]
struct ApiResponse {
    content: Vec<ContentBlock>,
    usage: Usage,
}

#[derive(Deserialize)]
struct Usage {
    input_tokens: u32,
    output_tokens: u32,
}
