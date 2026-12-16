#[cfg(unix)]
mod pick;
mod prompt;
mod report;

#[cfg(unix)]
use crate::agent;
use crate::{
    clipboard,
    field::CopyField,
    generator,
    importers::{self, proton_csv, ImportFormat, ImportRequest},
    paths,
    vault::{self, Entry},
};
use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand, ValueEnum};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};
use zeroize::Zeroizing;

/// Command-line arguments for `pm`.
#[derive(Debug, Parser)]
#[command(name = "pm", version, about = "A local-first password manager")]
pub struct Args {
    /// Path to the encrypted vault (defaults to PM_VAULT, then the platform data directory)
    #[arg(long, global = true, env = "PM_VAULT", hide_env_values = true)]
    pub vault: Option<PathBuf>,

    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    Init,
    Add {
        #[arg(long)]
        title: String,
        #[arg(long, default_value = "")]
        url: String,
    },
    List,
    Show {
        id: String,
        /// Also print the password and TOTP secret.
        #[arg(long)]
        reveal: bool,
    },
    Edit {
        id: String,
    },
    Remove {
        id: String,
        #[arg(long)]
        yes: bool,
    },
    Generate {
        #[arg(long, default_value_t = 24)]
        length: usize,
        #[arg(long)]
        no_lowercase: bool,
        #[arg(long)]
        no_uppercase: bool,
        #[arg(long)]
        no_digits: bool,
        #[arg(long)]
        no_symbols: bool,
        /// Keep visually ambiguous characters such as I, l, 1, O, and 0.
        #[arg(long)]
        allow_ambiguous: bool,
        /// Copy the generated password instead of printing it.
        #[arg(long)]
        copy: bool,
        /// Seconds before clearing the clipboard; 0 disables auto-clear.
        #[arg(long, default_value_t = 30)]
        clear_after: u64,
    },
    Copy {
        id: String,
        #[arg(long, value_enum, default_value_t = CopyField::Password)]
        field: CopyField,
        /// Seconds before clearing the clipboard; 0 disables auto-clear.
        #[arg(long, default_value_t = 30)]
        clear_after: u64,
    },
    Import {
        file: PathBuf,
        #[arg(long, value_enum, default_value_t = ImportFormat::Auto)]
        format: ImportFormat,
        /// Key file for KeePass KDBX databases.
        #[arg(long)]
        keyfile: Option<PathBuf>,
    },
    ImportProton {
        file: PathBuf,
    },
    ExportProton {
        file: PathBuf,
        #[arg(long)]
        yes: bool,
    },
    /// Print non-secret vault metadata and permission checks.
    Inspect,
    /// Print a short metadata-only status for bars, prompts, and scripts.
    Status {
        #[arg(long, value_enum, default_value_t = StatusFormat::Text)]
        format: StatusFormat,
    },
    /// Ask a running pm-agent to forget the master key immediately.
    #[cfg(unix)]
    Lock,
    /// Copy a field from an entry chosen in a launcher menu.
    #[cfg(unix)]
    Pick {
        #[arg(long, value_enum, default_value_t = CopyField::Password)]
        field: CopyField,
        /// Menu program; auto prefers the Omarchy menu, then fuzzel, wofi, rofi, and fzf.
        #[arg(long, value_enum, default_value_t = pick::Launcher::Auto)]
        launcher: pick::Launcher,
        /// Seconds before clearing the clipboard; 0 disables auto-clear.
        #[arg(long, default_value_t = 30)]
        clear_after: u64,
    },
    /// Print launcher-ready entry metadata as name, username, and id.
    #[cfg(unix)]
    PickList {
        #[arg(long, value_enum, default_value_t = PickListFormat::Text)]
        format: PickListFormat,
    },
    /// Print a shell completion script to stdout.
    Completions {
        #[arg(value_enum)]
        shell: clap_complete::Shell,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum StatusFormat {
    Text,
    Json,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum PickListFormat {
    Text,
    Json,
}

pub fn run(command: Command, path: &Path) -> Result<()> {
    match command {
        Command::Init => {
            let password = prompt::new_master_password()?;
            vault::create(path, password.as_str())?;
            println!("Created encrypted vault at {}", path.display());
        }
        Command::Add { title, url } => {
            let password = prompt::master_password()?;
            let mut data = vault::load(path, password.as_str())?;
            let username = prompt::visible("Username or email (optional): ")?;
            let secret = rpassword::prompt_password("Password: ")?;
            let mut entry = Entry::new_login(title, url, username, secret);
            entry.note = prompt::visible("Note (optional): ")?;
            data.entries.push(entry);
            vault::save(path, &data, password.as_str())?;
            println!("Entry added.");
        }
        Command::List => {
            let password = prompt::master_password()?;
            let data = vault::load(path, password.as_str())?;
            if data.entries.is_empty() {
                println!("Vault is empty.");
                return Ok(());
            }
            for entry in &data.entries {
                println!(
                    "{}\t{}\t{}\t{}",
                    entry.id, entry.kind, entry.name, entry.username
                );
            }
        }
        Command::Show { id, reveal } => {
            let password = prompt::master_password()?;
            let data = vault::load(path, password.as_str())?;
            let entry = find_entry(&data, &id)?;
            println!("Title: {}", entry.name);
            println!("Type: {}", entry.kind);
            println!("URL: {}", entry.url);
            println!("Username: {}", entry.username);
            println!("Email: {}", entry.email);
            if reveal {
                println!("Password: {}", entry.password);
            } else {
                println!("Password: <hidden; use --reveal>");
            }
            if !entry.totp.is_empty() {
                if reveal {
                    println!("TOTP: {}", entry.totp);
                } else {
                    println!("TOTP: <hidden; use --reveal>");
                }
            }
            if !entry.note.is_empty() {
                println!("Note: {}", entry.note);
            }
        }
        Command::Edit { id } => {
            let password = prompt::master_password()?;
            let mut data = vault::load(path, password.as_str())?;
            let entry = data
                .find_mut(&id)
                .with_context(|| format!("no entry with ID {id}"))?;

            let title = prompt::visible_default("Title", &entry.name)?;
            let url = prompt::visible_default("URL", &entry.url)?;
            let username = prompt::visible_default("Username", &entry.username)?;
            let email = prompt::visible_default("Email", &entry.email)?;
            let new_password = prompt::optional_secret("New password (blank keeps current): ")?;
            let new_totp = prompt::optional_secret("New TOTP (blank keeps current): ")?;
            let note = prompt::visible_default("Note", &entry.note)?;

            entry.name = title;
            entry.url = url;
            entry.username = username;
            entry.email = email;
            if let Some(value) = new_password {
                entry.password = value;
            }
            if let Some(value) = new_totp {
                entry.totp = value;
            }
            entry.note = note;
            entry.touch();
            vault::save(path, &data, password.as_str())?;
            println!("Entry updated.");
        }
        Command::Remove { id, yes } => {
            let password = prompt::master_password()?;
            let mut data = vault::load(path, password.as_str())?;
            let name = find_entry(&data, &id)?.name.clone();
            if !yes && !prompt::confirm(&format!("Delete {name:?} permanently?"))? {
                println!("Cancelled.");
                return Ok(());
            }
            data.remove(&id)
                .with_context(|| format!("no entry with ID {id}"))?;
            vault::save(path, &data, password.as_str())?;
            println!("Entry deleted.");
        }
        Command::Generate {
            length,
            no_lowercase,
            no_uppercase,
            no_digits,
            no_symbols,
            allow_ambiguous,
            copy,
            clear_after,
        } => {
            let options = generator::GeneratorOptions {
                length,
                lowercase: !no_lowercase,
                uppercase: !no_uppercase,
                digits: !no_digits,
                symbols: !no_symbols,
                avoid_ambiguous: !allow_ambiguous,
            };
            let secret = generator::generate(&options)?;
            if copy {
                copy_with_autoclear(secret.as_str(), "generated password", clear_after)?;
            } else {
                println!("{}", secret.as_str());
            }
        }
        Command::Copy {
            id,
            field,
            clear_after,
        } => {
            let password = prompt::master_password()?;
            let data = vault::load(path, password.as_str())?;
            let entry = find_entry(&data, &id)?;
            let value = field.value(entry);
            if value.is_empty() {
                bail!("entry has no {}", field.label());
            }
            copy_with_autoclear(value, field.label(), clear_after)?;
        }
        Command::Import {
            file,
            format,
            keyfile,
        } => {
            let file = paths::expand_tilde_path(file);
            let keyfile = keyfile.map(paths::expand_tilde_path);
            let format = if format == ImportFormat::Auto {
                importers::detect_format(&file)?
            } else {
                format
            };
            let source_password = if format == ImportFormat::KeePass {
                let password = Zeroizing::new(rpassword::prompt_password(
                    "KeePass database password (blank if none): ",
                )?);
                if password.is_empty() {
                    None
                } else {
                    Some(password)
                }
            } else {
                None
            };
            import_into_vault(
                path,
                ImportRequest {
                    path: &file,
                    format,
                    password: source_password.as_ref().map(|password| password.as_str()),
                    keyfile: keyfile.as_deref(),
                },
            )?;
        }
        Command::ImportProton { file } => {
            let file = paths::expand_tilde_path(file);
            import_into_vault(
                path,
                ImportRequest {
                    path: &file,
                    format: ImportFormat::ProtonPassCsv,
                    password: None,
                    keyfile: None,
                },
            )?;
        }
        Command::ExportProton { file, yes } => {
            let file = paths::expand_tilde_path(file);
            if file.exists() {
                bail!("refusing to overwrite existing file: {}", file.display());
            }
            if !yes {
                eprintln!(
                    "WARNING: Proton Pass CSV is plaintext and contains all exported passwords."
                );
                eprintln!(
                    "Spreadsheet apps may execute cells beginning with =, +, -, or @; open the file with care."
                );
                if !prompt::confirm(&format!("Write it to {}?", file.display()))? {
                    println!("Export cancelled.");
                    return Ok(());
                }
            }
            let password = prompt::master_password()?;
            let data = vault::load(path, password.as_str())?;
            proton_csv::export_proton_csv(&file, &data)?;
            println!(
                "Exported plaintext CSV to {}. Store it securely and delete it when no longer needed.",
                file.display()
            );
        }
        Command::Status { format } => report::print_status(path, format)?,
        Command::Inspect => report::print_inspect(path)?,
        #[cfg(unix)]
        Command::Lock => {
            if !agent::lock_agent()? {
                println!("pm-agent is not running; no in-memory key to clear.");
            } else {
                println!("pm-agent locked.");
            }
        }
        #[cfg(unix)]
        Command::Pick {
            field,
            launcher,
            clear_after,
        } => pick::pick(path, field, launcher, clear_after)?,
        #[cfg(unix)]
        Command::PickList { format } => pick::pick_list(path, format)?,
        Command::Completions { shell } => print_completions(shell),
    }
    Ok(())
}

/// Print the shell completion script for `shell`.
pub fn print_completions(shell: clap_complete::Shell) {
    use clap::CommandFactory;
    let mut command = Args::command();
    clap_complete::generate(shell, &mut command, "pm", &mut std::io::stdout());
}

/// Import entries and append them to the vault, prompting for the master
/// password only after the source file has been parsed successfully.
fn import_into_vault(vault_path: &Path, request: ImportRequest<'_>) -> Result<()> {
    let summary = importers::import(request)?;
    let count = summary.entries.len();
    let format = summary.format;
    let warnings = summary.warnings;

    let password = prompt::master_password()?;
    let mut data = vault::load(vault_path, password.as_str())?;
    data.extend(summary.entries);
    vault::save(vault_path, &data, password.as_str())?;

    println!("Imported {count} entries as {}.", format.label());
    for warning in warnings {
        eprintln!("warning: {warning}");
    }
    Ok(())
}

fn find_entry<'a>(vault: &'a vault::Vault, id: &str) -> Result<&'a Entry> {
    vault
        .find(id)
        .with_context(|| format!("no entry with ID {id}"))
}

pub(super) fn copy_with_autoclear(value: &str, label: &str, clear_after: u64) -> Result<()> {
    clipboard::copy_text(value)?;
    if clear_after == 0 {
        println!("Copied {label} to the clipboard (auto-clear disabled).");
        return Ok(());
    }
    let hash = clipboard::hash_text(value);
    println!("Copied {label} to the clipboard. It will be cleared in {clear_after}s; press Ctrl-C to leave it in place.");
    std::thread::sleep(Duration::from_secs(clear_after));
    match clipboard::clear_if_unchanged(hash) {
        Ok(true) => println!("Clipboard cleared."),
        Ok(false) => println!("Clipboard changed by another application; left untouched."),
        Err(error) => eprintln!("warning: could not clear the clipboard: {error:#}"),
    }
    Ok(())
}
