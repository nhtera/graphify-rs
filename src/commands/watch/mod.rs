//! Watch command — monitor file changes and rebuild graph incrementally.
//!
//! Uses `notify-debouncer-mini` for cross-platform file watching
//! with configurable debounce. Detects new/modified/deleted files, triggers
//! incremental graph rebuild, and supports graceful Ctrl+C shutdown.

mod watch_events;
mod watch_handler;

use crate::graph::KnowledgeGraph;
use crate::llm::client::AnthropicClient;
use crate::llm::gemini::GeminiClient;
use crate::llm::openai::OpenAiClient;
use crate::config::GlobalConfig;
use crate::parser::ParserRegistry;
use notify_debouncer_mini::notify::RecursiveMode;
use notify_debouncer_mini::new_debouncer;
use std::io::Write;
use std::path::PathBuf;
use std::time::Duration;

/// Arguments for the `watch` subcommand.
#[derive(clap::Args, Debug)]
pub struct WatchArgs {
    /// Path to watch
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Output directory for graph data
    #[arg(short, long, default_value = "./graphify-out", env = "GRAPHIFY_OUTPUT")]
    pub output: PathBuf,

    /// Debounce interval in milliseconds
    #[arg(long, default_value = "3000")]
    pub debounce_ms: u64,
}

/// Write a line to stdout and flush immediately (required for piped output).
pub(crate) fn watch_println(msg: &str) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{msg}");
    let _ = out.flush();
}

pub async fn run(args: WatchArgs) -> anyhow::Result<()> {
    let watch_path = args.path.canonicalize().unwrap_or_else(|_| args.path.clone());
    std::fs::create_dir_all(&args.output)?;
    let output_path = args.output.canonicalize().unwrap_or_else(|_| args.output.clone());

    // Load config and construct LLM client if API key available.
    let config = GlobalConfig::load()?;
    let llm_client: Option<Box<dyn crate::llm::LlmClient>> = match config.llm.provider_name().as_str() {
        "openai" | "gpt" => OpenAiClient::from_config(&config.llm)
            .ok()
            .map(|c| Box::new(c) as Box<dyn crate::llm::LlmClient>),
        "gemini" | "google" => GeminiClient::from_config(&config.llm)
            .ok()
            .map(|c| Box::new(c) as Box<dyn crate::llm::LlmClient>),
        _ => AnthropicClient::from_config(&config.llm)
            .ok()
            .map(|c| Box::new(c) as Box<dyn crate::llm::LlmClient>),
    };

    // Load existing graph or create new.
    let graph_json = output_path.join("graph.json");
    let mut graph = if graph_json.exists() {
        KnowledgeGraph::load_from_json(&graph_json)?
    } else {
        KnowledgeGraph::new()
    };

    let mut registry = ParserRegistry::new();

    // Setup debounced file watcher.
    let (tx, rx) = std::sync::mpsc::channel();
    let debounce_dur = Duration::from_millis(args.debounce_ms);
    let mut debouncer = new_debouncer(debounce_dur, tx)?;
    debouncer
        .watcher()
        .watch(&watch_path, RecursiveMode::Recursive)?;

    watch_println(&format!("Watching {} for changes...", watch_path.display()));

    // Graceful shutdown: Ctrl+C drops the sender to close the channel.
    let (shutdown_tx, shutdown_rx) = std::sync::mpsc::channel::<()>();
    tokio::spawn(async move {
        let _ = tokio::signal::ctrl_c().await;
        drop(shutdown_tx);
    });

    loop {
        // Check for shutdown signal (Disconnected = sender dropped by Ctrl+C handler).
        if matches!(
            shutdown_rx.try_recv(),
            Err(std::sync::mpsc::TryRecvError::Disconnected)
        ) {
            break;
        }

        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(Ok(events)) => {
                let changes = watch_events::filter_events(&events, &output_path);
                if changes.is_empty() {
                    continue;
                }
                watch_handler::handle_changes(
                    &changes,
                    &mut graph,
                    &mut registry,
                    &watch_path,
                    &graph_json,
                    llm_client.as_ref().map(|c| c.as_ref() as &dyn crate::llm::LlmClient),
                )
                .await;
            }
            Ok(Err(err)) => {
                tracing::error!("Watch error: {err}");
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }

    watch_println("Stopping watcher...");
    Ok(())
}
