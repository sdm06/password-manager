use anyhow::Result;
use clap::Parser;
#[cfg(feature = "gui")]
use pm::gui;
use pm::{cli, vault};

fn main() -> Result<()> {
    let args = cli::Args::parse();
    let path = args
        .vault
        .map(pm::paths::expand_tilde_path)
        .unwrap_or_else(vault::default_vault_path);

    match args.command {
        Some(command) => cli::run(command, &path),
        #[cfg(feature = "gui")]
        None => gui::run(path),
        #[cfg(not(feature = "gui"))]
        None => {
            use clap::CommandFactory;
            cli::Args::command().print_help()?;
            println!();
            Ok(())
        }
    }
}
