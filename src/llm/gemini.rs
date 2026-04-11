//! Google Gemini HTTP client implementing the LlmClient trait.
//!
//! Uses the Gemini REST API (generateContent endpoint) via reqwest. Handles:
//! - API key from config/env (GOOGLE_API_KEY or GEMINI_API_KEY)
//! - Rate limiting with exponential backoff (429 retry)
//! - Request timeouts
//! - Vision/multimodal (base64 image content via inlineData)

use crate::config::LlmConfig;
use crate::llm::extraction::parse_response;
use crate::llm::prompt::{image_extraction_prompt, text_extraction_prompt, SYSTEM_PROMPT};
use crate::llm::{ExtractionMode, ExtractionResult, LlmClient};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// Google Gemini API client.
pub struct GeminiClient {
    http: Client,
    api_key: String,
    model: String,
    base_url: String,
    max_tokens: usize,
}

impl GeminiClient {
    /// Create a new client from LlmConfig.
    /// Returns Err if no API key is available.
    pub fn from_config(config: &LlmConfig) -> anyhow::Result<Self> {
        let api_key = config
            .resolve_gemini_api_key()
            .ok_or_else(|| {
                anyhow::anyhow!(
                    "No Gemini API key found. Set GOOGLE_API_KEY or GEMINI_API_KEY env var"
                )
            })?;

        let http = Client::builder().timeout(config.timeout()).build()?;

        let model = config
            .model
            .clone()
            .or_else(|| std::env::var("GEMINI_MODEL").ok())
            .unwrap_or_else(|| "gemini-3.1-flash-lite-preview".to_string());

        let base_url = config
            .gemini_base_url
            .clone()
            .or_else(|| std::env::var("GEMINI_BASE_URL").ok())
            .unwrap_or_else(|| "https://generativelanguage.googleapis.com".to_string());

        Ok(Self {
            http,
            api_key,
            model,
            base_url,
            max_tokens: config.max_output_tokens(),
        })
    }

    /// Send a generateContent request with retry on 429/5xx.
    async fn send_request(&self, contents: Vec<Content>) -> anyhow::Result<GeminiResponse> {
        // Use header-based auth to avoid API key in URL (prevents accidental logging).
        let url = format!(
            "{}/v1beta/models/{}:generateContent",
            self.base_url, self.model
        );

        let body = GeminiRequest {
            system_instruction: Some(SystemInstruction {
                parts: vec![Part::Text {
                    text: SYSTEM_PROMPT.to_string(),
                }],
            }),
            contents,
            generation_config: GenerationConfig {
                max_output_tokens: self.max_tokens,
            },
        };

        let mut retries = 0u32;
        let max_retries = 3;

        loop {
            let resp = self
                .http
                .post(&url)
                .header("content-type", "application/json")
                .header("x-goog-api-key", &self.api_key)
                .json(&body)
                .send()
                .await?;

            let status = resp.status();

            if status.is_success() {
                let body_text = resp.text().await?;
                let parsed: GeminiResponse = serde_json::from_str(&body_text).map_err(|e| {
                    tracing::debug!("Gemini response body: {body_text}");
                    anyhow::anyhow!("Failed to parse Gemini response: {e}")
                })?;
                return Ok(parsed);
            }

            let code = status.as_u16();
            let is_retryable = code == 429 || (500..=503).contains(&code);
            if is_retryable && retries < max_retries {
                retries += 1;
                let delay = Duration::from_secs(2u64.pow(retries));
                tracing::warn!(
                    "Gemini API error {code}, retry {retries}/{max_retries} after {delay:?}"
                );
                tokio::time::sleep(delay).await;
                continue;
            }

            let error_body = resp.text().await.unwrap_or_default();
            anyhow::bail!("Gemini API error {status}: {error_body}");
        }
    }
}

/// Max input text size (characters). ~100K chars ≈ 25K tokens.
const MAX_INPUT_CHARS: usize = 100_000;

#[async_trait::async_trait]
impl LlmClient for GeminiClient {
    async fn extract_text(
        &self,
        text: &str,
        source_file: &str,
        mode: ExtractionMode,
    ) -> anyhow::Result<ExtractionResult> {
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

        let contents = vec![Content {
            role: "user".to_string(),
            parts: vec![Part::Text { text: user_prompt }],
        }];

        let response = self.send_request(contents).await?;
        let response_text = response.first_text();
        let usage = response.usage_metadata.unwrap_or_default();

        let mut result = parse_response(&response_text, source_file);
        result.input_tokens = usage.prompt_token_count;
        result.output_tokens = usage.candidates_token_count;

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

        let contents = vec![Content {
            role: "user".to_string(),
            parts: vec![
                Part::InlineData {
                    inline_data: InlineData {
                        mime_type: mime_type.to_string(),
                        data: b64,
                    },
                },
                Part::Text { text: user_prompt },
            ],
        }];

        let response = self.send_request(contents).await?;
        let response_text = response.first_text();
        let usage = response.usage_metadata.unwrap_or_default();

        let mut result = parse_response(&response_text, source_file);
        result.input_tokens = usage.prompt_token_count;
        result.output_tokens = usage.candidates_token_count;

        Ok(result)
    }
}

// --- Gemini API request/response types ---

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct GeminiRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    system_instruction: Option<SystemInstruction>,
    contents: Vec<Content>,
    generation_config: GenerationConfig,
}

#[derive(Serialize)]
struct SystemInstruction {
    parts: Vec<Part>,
}

#[derive(Serialize)]
struct Content {
    role: String,
    parts: Vec<Part>,
}

#[derive(Serialize)]
#[serde(untagged)]
enum Part {
    Text {
        text: String,
    },
    InlineData {
        #[serde(rename = "inlineData")]
        inline_data: InlineData,
    },
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct InlineData {
    mime_type: String,
    data: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct GenerationConfig {
    max_output_tokens: usize,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GeminiResponse {
    #[serde(default)]
    candidates: Vec<Candidate>,
    #[serde(default)]
    usage_metadata: Option<UsageMetadata>,
}

impl GeminiResponse {
    /// Extract the first text content from the response.
    fn first_text(&self) -> String {
        self.candidates
            .first()
            .and_then(|c| c.content.parts.first())
            .map(|p| {
                let ResponsePart::Text { text } = p;
                text.clone()
            })
            .unwrap_or_default()
    }
}

#[derive(Deserialize)]
struct Candidate {
    content: ResponseContent,
}

#[derive(Deserialize)]
struct ResponseContent {
    #[serde(default)]
    parts: Vec<ResponsePart>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum ResponsePart {
    Text { text: String },
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct UsageMetadata {
    #[serde(default)]
    prompt_token_count: u32,
    #[serde(default)]
    candidates_token_count: u32,
}
