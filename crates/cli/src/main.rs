use agent_core::{bench, chat, index};
use anyhow::Result;
use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Debug, Parser)]
#[command(name = "toki")]
#[command(about = "Rust-native coding agent CLI")]
struct Cli {
    #[arg(long, default_value = "config/default.toml")]
    config: PathBuf,
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    Chat,
    Resume { session_id: String },
    Index { query: String },
    Bench,
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt::init();
    let cli = Cli::parse();
    match cli.command {
        Commands::Chat => chat(&cli.config, None).await?,
        Commands::Resume { session_id } => chat(&cli.config, Some(session_id)).await?,
        Commands::Index { query } => index(&cli.config, &query)?,
        Commands::Bench => bench(),
    }
    Ok(())
}
