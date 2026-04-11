//! OpenAI GPT HTTP client implementing the LlmClient trait.
//!
//! Calls the OpenAI Chat Completions API via reqwest. Handles:
//! - API key from config/env (OPENAI_API_KEY)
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

/// OpenAI Chat Completions API client.
pub struct OpenAiClient {
    http: Client,
    api_key: String,
    model: String,
    base_url: String,
    max_tokens: usize,
}

impl OpenAiClient {
    /// Create a new client from LlmConfig.
    /// Returns Err if no API key is available.
    pub fn from_config(config: &LlmConfig) -> anyhow::Result<Self> {
        let api_key = config
            .resolve_openai_api_key()
            .ok_or_else(|| anyhow::anyhow!(
                "No OpenAI API key found. Set OPENAI_API_KEY env var or llm.openai_api_key in graphify.toml"
            ))?;

        let http = Client::builder()
            .timeout(config.timeout())
            .build()?;

        let model = config.model.clone()
            .or_else(|| std::env::var("OPENAI_MODEL").ok())
            .unwrap_or_else(|| "gpt-4o-mini".to_string());

        Ok(Self {
            http,
            api_key,
            model,
            base_url: config.openai_base_url(),
            max_tokens: config.max_output_tokens(),
        })
    }

    /// Send a chat completions request with retry on 429.
    async fn send_request(
        &self,
        messages: Vec<ChatMessage>,
    ) -> anyhow::Result<ChatResponse> {
        let url = format!("{}/v1/chat/completions", self.base_url);
        let body = ChatRequest {
            model: &self.model,
            max_tokens: self.max_tokens,
            stream: false,
            messages,
        };

        let mut retries = 0u32;
        let max_retries = 3;

        loop {
            let resp = self
                .http
                .post(&url)
                .header("Authorization", format!("Bearer {}", self.api_key))
                .header("content-type", "application/json")
                .json(&body)
                .send()
                .await?;

            let status = resp.status();

            if status.is_success() {
                let body = resp.text().await?;
                let parsed: ChatResponse = serde_json::from_str(&body)
                    .map_err(|e| {
                        tracing::debug!("OpenAI response body: {body}");
                        anyhow::anyhow!("Failed to parse OpenAI response: {e}")
                    })?;
                return Ok(parsed);
            }

            let code = status.as_u16();
            let is_retryable = code == 429 || (500..=503).contains(&code);
            if is_retryable && retries < max_retries {
                retries += 1;
                let delay = Duration::from_secs(2u64.pow(retries));
                tracing::warn!(
                    "OpenAI API error {code}, retry {retries}/{max_retries} after {delay:?}"
                );
                tokio::time::sleep(delay).await;
                continue;
            }

            let error_body = resp.text().await.unwrap_or_default();
            anyhow::bail!("OpenAI API error {status}: {error_body}");
        }
    }
}

/// Max input text size (characters) to send to the API. ~100K chars ≈ 25K tokens.
const MAX_INPUT_CHARS: usize = 100_000;

#[async_trait::async_trait]
impl LlmClient for OpenAiClient {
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

        let messages = vec![
            ChatMessage {
                role: "system",
                content: ChatContent::Text(SYSTEM_PROMPT.to_string()),
            },
            ChatMessage {
                role: "user",
                content: ChatContent::Text(user_prompt),
            },
        ];

        let response = self.send_request(messages).await?;
        let response_text = response.first_content();

        let mut result = parse_response(&response_text, source_file);
        result.input_tokens = response.usage.prompt_tokens;
        result.output_tokens = response.usage.completion_tokens;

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

        let image_url = format!("data:{mime_type};base64,{b64}");

        let messages = vec![
            ChatMessage {
                role: "system",
                content: ChatContent::Text(SYSTEM_PROMPT.to_string()),
            },
            ChatMessage {
                role: "user",
                content: ChatContent::Parts(vec![
                    ContentPart::ImageUrl {
                        image_url: ImageUrlObj { url: image_url },
                    },
                    ContentPart::Text { text: user_prompt },
                ]),
            },
        ];

        let response = self.send_request(messages).await?;
        let response_text = response.first_content();

        let mut result = parse_response(&response_text, source_file);
        result.input_tokens = response.usage.prompt_tokens;
        result.output_tokens = response.usage.completion_tokens;

        Ok(result)
    }
}

// --- API request/response types ---

#[derive(Serialize)]
struct ChatRequest<'a> {
    model: &'a str,
    max_tokens: usize,
    stream: bool,
    messages: Vec<ChatMessage>,
}

#[derive(Serialize)]
struct ChatMessage {
    role: &'static str,
    content: ChatContent,
}

#[derive(Serialize)]
#[serde(untagged)]
enum ChatContent {
    Text(String),
    Parts(Vec<ContentPart>),
}

#[derive(Serialize)]
#[serde(tag = "type")]
enum ContentPart {
    #[serde(rename = "text")]
    Text { text: String },
    #[serde(rename = "image_url")]
    ImageUrl { image_url: ImageUrlObj },
}

#[derive(Serialize)]
struct ImageUrlObj {
    url: String,
}

#[derive(Deserialize)]
struct ChatResponse {
    choices: Vec<Choice>,
    #[serde(default)]
    usage: Usage,
}

impl ChatResponse {
    fn first_content(&self) -> String {
        self.choices
            .first()
            .map(|c| c.message.content.clone())
            .unwrap_or_default()
    }
}

#[derive(Deserialize)]
struct Choice {
    message: ResponseMessage,
}

#[derive(Deserialize)]
struct ResponseMessage {
    #[serde(default)]
    content: String,
}

#[derive(Deserialize, Default)]
struct Usage {
    #[serde(default)]
    prompt_tokens: u32,
    #[serde(default)]
    completion_tokens: u32,
}
