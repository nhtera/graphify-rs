//! Global configuration with CLI > env > file > defaults precedence.
//!
//! Config file: `./graphify.toml` or `~/.config/graphify-rs/config.toml`

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Global configuration for graphify-rs.
#[derive(Debug, Clone, Serialize, Deserialize)]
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

/// LLM integration configuration (fields are optional; LLM features deferred).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LlmConfig {
    /// API key for the LLM provider.
    pub api_key: Option<String>,
    /// Model identifier (e.g., "claude-3-sonnet").
    pub model: Option<String>,
    /// Base URL for the LLM API endpoint.
    pub base_url: Option<String>,
    /// Maximum tokens per request.
    pub max_tokens: Option<usize>,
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
