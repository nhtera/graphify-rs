use clap::Parser;
use graphify_rs::cli::{Cli, Commands};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();

    // Initialize tracing — MCP serve command must write to stderr
    // to avoid corrupting the JSON-RPC protocol on stdout.
    let is_serve = matches!(cli.command, Commands::Serve(_));
    if is_serve {
        tracing_subscriber::fmt()
            .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
            .with_writer(std::io::stderr)
            .init();
    } else {
        tracing_subscriber::fmt()
            .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
            .init();
    }

    // Warn if installed skills are from a different version.
    graphify_rs::commands::install::check_skill_versions();

    match cli.command {
        Commands::Build(args) => graphify_rs::commands::build::run(args).await,
        Commands::Add(args) => graphify_rs::commands::add::run(args).await,
        Commands::Query(args) => graphify_rs::commands::query::run(args).await,
        Commands::Report(args) => graphify_rs::commands::report::run(args).await,
        Commands::Watch(args) => graphify_rs::commands::watch::run(args).await,
        Commands::Spec(args) => graphify_rs::commands::spec::run(args).await,
        Commands::Lint(args) => graphify_rs::commands::lint::run(args).await,
        Commands::Export(args) => graphify_rs::commands::export::run(args).await,
        Commands::Hooks(args) => graphify_rs::commands::hooks::run(args).await,
        Commands::Install(args) => graphify_rs::commands::install::run(args).await,
        Commands::Uninstall(args) => graphify_rs::commands::uninstall::run(args).await,
        Commands::Serve(args) => graphify_rs::commands::serve::run(args).await,
        Commands::Bench(args) => graphify_rs::commands::bench::run(args).await,
        Commands::Validate(args) => graphify_rs::commands::validate::run(args).await,
        Commands::SaveResult(args) => graphify_rs::commands::save_result::run(args).await,
        Commands::Eval(args) => graphify_rs::commands::eval::run(args).await,
    }
}
