use anyhow::Result;
use clap::Parser;
use pm::{cli, gui, vault};
use std::path::PathBuf;

#[derive(Debug, Parser)]
#[command(name = "pm", version, about = "A local-first password manager")]
struct Args {
    /// Path to the encrypted vault (defaults to PM_VAULT, then the platform data directory)
    #[arg(long, global = true, env = "PM_VAULT", hide_env_values = true)]
    vault: Option<PathBuf>,

    #[command(subcommand)]
    command: Option<cli::Command>,
}

fn main() -> Result<()> {
    let args = Args::parse();
    let path = args
        .vault
        .map(pm::paths::expand_tilde_path)
        .unwrap_or_else(vault::default_vault_path);

    match args.command {
        Some(command) => cli::run(command, &path),
        None => gui::run(path),
    }
}
