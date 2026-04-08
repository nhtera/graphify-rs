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
}

/// LLM integration configuration.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LlmConfig {
    /// API key for the LLM provider (fallback: ANTHROPIC_API_KEY env var).
    pub api_key: Option<String>,
    /// Model identifier (e.g., "claude-sonnet-4-20250514").
    pub model: Option<String>,
    /// Base URL for the LLM API endpoint.
    pub base_url: Option<String>,
    /// Maximum output tokens per request.
    pub max_tokens: Option<usize>,
    /// Timeout per extraction request in seconds.
    pub timeout_secs: Option<u64>,
}

impl LlmConfig {
    /// Resolve API key: config field > ANTHROPIC_API_KEY env var.
    pub fn resolve_api_key(&self) -> Option<String> {
        self.api_key
            .clone()
            .or_else(|| std::env::var("ANTHROPIC_API_KEY").ok())
    }

    /// Model name with default fallback.
    pub fn model_name(&self) -> &str {
        self.model.as_deref().unwrap_or("claude-sonnet-4-20250514")
    }

    /// Base URL with default fallback.
    pub fn api_base_url(&self) -> &str {
        self.base_url
            .as_deref()
            .unwrap_or("https://api.anthropic.com")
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
        }
    }
}

impl GlobalConfig {
    /// Load config from file, falling back to defaults.
    /// CLI args override via builder methods after loading.
    pub fn load() -> anyhow::Result<Self> {
        let config_path = Self::find_config_file();

        let config = match config_path {
            Some(path) => {
                let content = std::fs::read_to_string(&path)?;
                toml::from_str::<GlobalConfig>(&content).unwrap_or_else(|e| {
                    tracing::warn!("Failed to parse config {}: {}", path.display(), e);
                    GlobalConfig::default()
                })
            }
            None => GlobalConfig::default(),
        };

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
