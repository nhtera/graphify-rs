//! Global configuration with CLI > env > file > defaults precedence.
//!
//! Config file: `./graphify.toml` or `~/.config/graphify-rs/config.toml`

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Global configuration for graphify-rs.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GlobalConfig {
    /// Output directory for graph data.
    pub output_dir: PathBuf,
    /// Number of worker threads (None = auto-detect).
    pub jobs: Option<usize>,
    /// Enable verbose logging.
    pub verbose: bool,
    /// Log level filter (e.g., "info", "debug", "trace").
    pub log_level: String,
    /// LLM integration settings (optional, deferred).
    #[serde(default)]
    pub llm: LlmConfig,
    /// Video/audio transcription settings.
    #[serde(default)]
    pub video: VideoConfig,
}

/// Video/audio transcription configuration.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct VideoConfig {
    /// Whisper model name (default: "base").
    pub whisper_model: Option<String>,
    /// Domain-aware prompt for Whisper transcription.
    pub whisper_prompt: Option<String>,
    /// Language hint for Whisper (e.g., "en", "ja").
    pub whisper_language: Option<String>,
}

impl VideoConfig {
    /// Whisper model: config > GRAPHIFY_WHISPER_MODEL env > "base".
    pub fn model(&self) -> &str {
        if let Some(ref m) = self.whisper_model {
            return m.as_str();
        }
        if let Ok(m) = std::env::var("GRAPHIFY_WHISPER_MODEL") {
            return Box::leak(m.into_boxed_str());
        }
        "base"
    }

    /// Whisper prompt: config > GRAPHIFY_WHISPER_PROMPT env > None.
    pub fn prompt(&self) -> Option<&str> {
        if let Some(ref p) = self.whisper_prompt {
            return Some(p.as_str());
        }
        if let Ok(p) = std::env::var("GRAPHIFY_WHISPER_PROMPT") {
            return Some(Box::leak(p.into_boxed_str()));
        }
        None
    }

    /// Language hint: config > GRAPHIFY_WHISPER_LANG env > None.
    pub fn language(&self) -> Option<&str> {
        if let Some(ref l) = self.whisper_language {
            return Some(l.as_str());
        }
        if let Ok(l) = std::env::var("GRAPHIFY_WHISPER_LANG") {
            return Some(Box::leak(l.into_boxed_str()));
        }
        None
    }
}

/// LLM integration configuration.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LlmConfig {
    /// LLM provider: "anthropic" (default) or "openai".
    pub provider: Option<String>,
    /// API key for the LLM provider (fallback: ANTHROPIC_API_KEY env var).
    pub api_key: Option<String>,
    /// OpenAI API key (fallback: OPENAI_API_KEY env var).
    pub openai_api_key: Option<String>,
    /// Model identifier (e.g., "claude-sonnet-4-20250514" or "gpt-4o").
    pub model: Option<String>,
    /// Base URL for the LLM API endpoint.
    pub base_url: Option<String>,
    /// Base URL for OpenAI API endpoint.
    pub openai_base_url: Option<String>,
    /// Maximum output tokens per request.
    pub max_tokens: Option<usize>,
    /// Timeout per extraction request in seconds.
    pub timeout_secs: Option<u64>,
}

impl LlmConfig {
    /// Resolve the configured provider name: config field > LLM_PROVIDER env > "anthropic".
    pub fn provider_name(&self) -> &str {
        if let Some(ref p) = self.provider {
            return p.as_str();
        }
        if let Ok(p) = std::env::var("LLM_PROVIDER") {
            // Leak to get a &str with 'static-like lifetime for match below.
            // This is fine — called once during init.
            return Box::leak(p.into_boxed_str());
        }
        "anthropic"
    }

    /// Resolve API key: config field > ANTHROPIC_API_KEY > ANTHROPIC_AUTH_TOKEN env vars.
    pub fn resolve_api_key(&self) -> Option<String> {
        self.api_key
            .clone()
            .or_else(|| std::env::var("ANTHROPIC_API_KEY").ok())
            .or_else(|| std::env::var("ANTHROPIC_AUTH_TOKEN").ok())
    }

    /// Resolve OpenAI API key: config field > OPENAI_API_KEY env var.
    pub fn resolve_openai_api_key(&self) -> Option<String> {
        self.openai_api_key
            .clone()
            .or_else(|| std::env::var("OPENAI_API_KEY").ok())
    }

    /// Model name: config > ANTHROPIC_DEFAULT_SONNET_MODEL env > default.
    pub fn model_name(&self) -> &str {
        if let Some(ref m) = self.model {
            return m.as_str();
        }
        if let Ok(m) = std::env::var("ANTHROPIC_DEFAULT_SONNET_MODEL") {
            return Box::leak(m.into_boxed_str());
        }
        "claude-sonnet-4-20250514"
    }

    /// Base URL with default fallback. Config > ANTHROPIC_BASE_URL env > default.
    pub fn api_base_url(&self) -> &str {
        if let Some(ref url) = self.base_url {
            return url.as_str();
        }
        if let Ok(url) = std::env::var("ANTHROPIC_BASE_URL") {
            return Box::leak(url.into_boxed_str());
        }
        "https://api.anthropic.com"
    }

    /// OpenAI base URL: config > OPENAI_BASE_URL env > default.
    pub fn openai_base_url(&self) -> &str {
        if let Some(ref url) = self.openai_base_url {
            return url.as_str();
        }
        if let Ok(url) = std::env::var("OPENAI_BASE_URL") {
            // Strip trailing "/v1" if present — we add it in the client.
            let trimmed = url.trim_end_matches("/v1").to_string();
            return Box::leak(trimmed.into_boxed_str());
        }
        "https://api.openai.com"
    }

    /// Max output tokens with default.
    pub fn max_output_tokens(&self) -> usize {
        self.max_tokens.unwrap_or(4096)
    }

    /// Timeout per request with default (60s).
    pub fn timeout(&self) -> std::time::Duration {
        std::time::Duration::from_secs(self.timeout_secs.unwrap_or(60))
    }
}

impl Default for GlobalConfig {
    fn default() -> Self {
        Self {
            output_dir: PathBuf::from("./graph_data"),
            jobs: None,
            verbose: false,
            log_level: "info".to_string(),
            llm: LlmConfig::default(),
            video: VideoConfig::default(),
        }
    }
}

impl GlobalConfig {
    /// Load config from file, then apply env var overrides.
    /// Precedence: CLI args (via builder methods) > env vars > config file > defaults.
    pub fn load() -> anyhow::Result<Self> {
        let config_path = Self::find_config_file();

        let mut config = match config_path {
            Some(path) => {
                let content = std::fs::read_to_string(&path)?;
                toml::from_str::<GlobalConfig>(&content).unwrap_or_else(|e| {
                    tracing::warn!("Failed to parse config {}: {}", path.display(), e);
                    GlobalConfig::default()
                })
            }
            None => GlobalConfig::default(),
        };

        // Apply environment variable overrides (between config file and CLI args).
        if let Ok(output) = std::env::var("GRAPHIFY_OUTPUT") {
            config.output_dir = PathBuf::from(output);
        }
        if let Ok(jobs) = std::env::var("GRAPHIFY_JOBS") {
            if let Ok(n) = jobs.parse::<usize>() {
                config.jobs = Some(n);
            }
        }

        Ok(config)
    }

    /// Override output directory (from CLI args).
    pub fn with_output_dir(mut self, output: PathBuf) -> Self {
        self.output_dir = output;
        self
    }

    /// Override job count (from CLI args).
    pub fn with_jobs(mut self, jobs: Option<usize>) -> Self {
        if jobs.is_some() {
            self.jobs = jobs;
        }
        self
    }

    /// Override verbose flag (from CLI args).
    pub fn with_verbose(mut self, verbose: bool) -> Self {
        if verbose {
            self.verbose = true;
        }
        self
    }

    /// Search for config file in standard locations.
    fn find_config_file() -> Option<PathBuf> {
        // 1. ./graphify.toml (project-local)
        let local = PathBuf::from("graphify.toml");
        if local.exists() {
            return Some(local);
        }

        // 2. ~/.config/graphify-rs/config.toml (XDG)
        if let Some(config_dir) = dirs::config_dir() {
            let xdg = config_dir.join("graphify-rs/config.toml");
            if xdg.exists() {
                return Some(xdg);
            }
        }

        None
    }
}
