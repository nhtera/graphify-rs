use clap::Parser;
use graphify_rs::cli::{Cli, Commands};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Initialize tracing
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    let cli = Cli::parse();

    match cli.command {
        Commands::Build(args) => graphify_rs::commands::build::run(args).await,
        Commands::Add(args) => graphify_rs::commands::add::run(args).await,
        Commands::Query(args) => graphify_rs::commands::query::run(args).await,
        Commands::Report(args) => graphify_rs::commands::report::run(args).await,
        Commands::Watch(args) => graphify_rs::commands::watch::run(args).await,
        Commands::Spec(args) => graphify_rs::commands::spec::run(args).await,
        Commands::Lint(args) => graphify_rs::commands::lint::run(args).await,
        Commands::Export(args) => graphify_rs::commands::export::run(args).await,
    }
}
