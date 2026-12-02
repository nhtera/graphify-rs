//! CLI command implementations.
//!
//! Each command is a separate module with:
//! - `XxxArgs` struct (clap derive)
//! - `pub async fn run(args: XxxArgs) -> anyhow::Result<()>`

pub mod add;
pub mod bench;
pub mod build;
pub mod build_discovery;
pub mod build_llm_extraction;
pub mod build_progress;
pub mod eval;
pub mod export;
pub mod hooks;
pub mod install;
pub mod install_hooks;
pub mod install_templates;
pub mod lint;
pub mod query;
pub mod report;
pub mod save_result;
pub mod serve;
pub mod spec;
pub mod spec_community;
pub mod spec_god_node;
pub mod spec_index;
pub mod uninstall;
pub mod validate;
pub mod watch;
