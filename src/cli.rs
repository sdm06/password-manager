use crate::{
    clipboard, generator,
    importers::{self, ImportFormat, ImportRequest},
    paths, proton_csv,
    vault::{self, Entry, Vault},
};
use anyhow::{bail, Context, Result};
use clap::{Subcommand, ValueEnum};
use std::{
    io::{self, Write},
    path::{Path, PathBuf},
    time::Duration,
};
use zeroize::Zeroizing;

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
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum StatusFormat {
    Text,
    Json,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum CopyField {
    Password,
    Username,
    Email,
    Url,
    Totp,
    Note,
}

impl CopyField {
    fn label(self) -> &'static str {
        match self {
            Self::Password => "password",
            Self::Username => "username",
            Self::Email => "email",
            Self::Url => "URL",
            Self::Totp => "TOTP",
            Self::Note => "note",
        }
    }
}

pub fn run(command: Command, path: &Path) -> Result<()> {
    match command {
        Command::Init => {
            let password = prompt_new_password()?;
            vault::create(path, password.as_str())?;
            println!("Created encrypted vault at {}", path.display());
        }
        Command::Add { title, url } => {
            let password = prompt_master_password()?;
            let mut data = vault::load(path, password.as_str())?;
            let username = prompt_visible("Username or email (optional): ")?;
            let secret = rpassword::prompt_password("Password: ")?;
            let mut entry = Entry::new_login(title, url, username, secret);
            let note = prompt_visible("Note (optional): ")?;
            entry.note = note;
            data.entries.push(entry);
            vault::save(path, &data, password.as_str())?;
            println!("Entry added.");
        }
        Command::List => {
            let password = prompt_master_password()?;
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
            let password = prompt_master_password()?;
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
            let password = prompt_master_password()?;
            let mut data = vault::load(path, password.as_str())?;
            let entry = data
                .entries
                .iter_mut()
                .find(|entry| entry.id == id)
                .with_context(|| format!("no entry with ID {id}"))?;

            let title = prompt_visible_default("Title", &entry.name)?;
            let url = prompt_visible_default("URL", &entry.url)?;
            let username = prompt_visible_default("Username", &entry.username)?;
            let email = prompt_visible_default("Email", &entry.email)?;
            let new_password = prompt_optional_secret("New password (blank keeps current): ")?;
            let new_totp = prompt_optional_secret("New TOTP (blank keeps current): ")?;
            let note = prompt_visible_default("Note", &entry.note)?;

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
            let password = prompt_master_password()?;
            let mut data = vault::load(path, password.as_str())?;
            let index = data
                .entries
                .iter()
                .position(|entry| entry.id == id)
                .with_context(|| format!("no entry with ID {id}"))?;
            let name = data.entries[index].name.clone();
            if !yes {
                eprint!("Delete {name:?} permanently? [y/N] ");
                io::stderr().flush()?;
                let mut answer = String::new();
                io::stdin().read_line(&mut answer)?;
                if !matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
                    println!("Cancelled.");
                    return Ok(());
                }
            }
            data.entries.remove(index);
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
            let password = prompt_master_password()?;
            let data = vault::load(path, password.as_str())?;
            let entry = find_entry(&data, &id)?;
            let value = match field {
                CopyField::Password => &entry.password,
                CopyField::Username => &entry.username,
                CopyField::Email => &entry.email,
                CopyField::Url => &entry.url,
                CopyField::Totp => &entry.totp,
                CopyField::Note => &entry.note,
            };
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
            let detected = if format == ImportFormat::Auto {
                importers::detect_format(&file)?
            } else {
                format
            };
            let source_password = if detected == ImportFormat::KeePass {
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
            let summary = importers::import(ImportRequest {
                path: &file,
                format,
                password: source_password.as_ref().map(|password| password.as_str()),
                keyfile: keyfile.as_deref(),
            })?;
            let count = summary.entries.len();
            let password = prompt_master_password()?;
            let mut data = vault::load(path, password.as_str())?;
            data.entries.extend(summary.entries);
            vault::save(path, &data, password.as_str())?;
            println!("Imported {count} entries as {}.", summary.format.label());
            for warning in summary.warnings {
                eprintln!("warning: {warning}");
            }
        }
        Command::ImportProton { file } => {
            let file = paths::expand_tilde_path(file);
            let summary = importers::import(ImportRequest {
                path: &file,
                format: ImportFormat::ProtonPassCsv,
                password: None,
                keyfile: None,
            })?;
            let count = summary.entries.len();
            let password = prompt_master_password()?;
            let mut data = vault::load(path, password.as_str())?;
            data.entries.extend(summary.entries);
            vault::save(path, &data, password.as_str())?;
            println!("Imported {count} entries from Proton Pass CSV.");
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
                eprint!("Write it to {}? [y/N] ", file.display());
                io::stderr().flush()?;
                let mut answer = String::new();
                io::stdin().read_line(&mut answer)?;
                if !matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
                    println!("Export cancelled.");
                    return Ok(());
                }
            }
            let password = prompt_master_password()?;
            let data: Vault = vault::load(path, password.as_str())?;
            proton_csv::export_proton_csv(&file, &data)?;
            println!(
                "Exported plaintext CSV to {}. Store it securely and delete it when no longer needed.",
                file.display()
            );
        }
        Command::Status { format } => {
            print_status(path, format)?;
        }
        Command::Inspect => {
            let metadata = vault::inspect(path)?;
            println!("Path: {}", path.display());
            println!("Format: {}", metadata.format);
            println!("Version: {}", metadata.version);
            println!(
                "KDF: {} (memory {} KiB, iterations {}, lanes {})",
                metadata.kdf_name,
                metadata.kdf_memory_kib,
                metadata.kdf_iterations,
                metadata.kdf_lanes
            );
            println!(
                "Salt: {} bytes; nonce: {} bytes; ciphertext: {} bytes; file: {} bytes",
                metadata.salt_bytes,
                metadata.nonce_bytes,
                metadata.ciphertext_bytes,
                metadata.file_bytes
            );
            if let Some(mode) = metadata.unix_mode {
                println!("Unix mode: {mode:04o}");
            }
            if metadata.permissions_restricted == Some(false) {
                eprintln!("warning: vault permissions allow group or other access; use chmod 600");
            }
            if metadata.version < vault::CURRENT_VERSION {
                println!(
                    "Note: legacy vault version {}; the next save upgrades it to version {}.",
                    metadata.version,
                    vault::CURRENT_VERSION
                );
            }
        }
    }
    Ok(())
}

fn find_entry<'a>(vault: &'a Vault, id: &str) -> Result<&'a Entry> {
    vault
        .entries
        .iter()
        .find(|entry| entry.id == id)
        .with_context(|| format!("no entry with ID {id}"))
}

fn print_status(path: &Path, format: StatusFormat) -> Result<()> {
    if !path.exists() {
        let text = "pm  missing";
        let tooltip = format!("No vault at {}. Run `pm init`.", path.display());
        match format {
            StatusFormat::Text => println!("{text} · {tooltip}"),
            StatusFormat::Json => println!(
                "{}",
                serde_json::json!({
                    "text": text,
                    "tooltip": tooltip,
                    "class": "missing",
                    "path": path.display().to_string(),
                    "exists": false,
                })
            ),
        }
        return Ok(());
    }

    let metadata = match vault::inspect(path) {
        Ok(metadata) => metadata,
        Err(error) => {
            if matches!(format, StatusFormat::Json) {
                println!(
                    "{}",
                    serde_json::json!({
                        "text": "pm  error",
                        "tooltip": format!("{error:#}"),
                        "class": "error",
                        "path": path.display().to_string(),
                        "exists": true,
                    })
                );
                return Ok(());
            }
            return Err(error);
        }
    };

    let mode = metadata
        .unix_mode
        .map(|mode| format!("{mode:04o}"))
        .unwrap_or_else(|| "n/a".to_owned());
    let legacy = metadata.version < vault::CURRENT_VERSION;
    let insecure = metadata.permissions_restricted == Some(false);
    let (text, class) = if legacy {
        ("pm  upgrade", "legacy")
    } else if insecure {
        ("pm  insecure", "insecure")
    } else {
        ("pm  locked", "locked")
    };
    let tooltip = format!(
        "{} · vault v{} · mode {} · {} bytes",
        path.display(),
        metadata.version,
        mode,
        metadata.file_bytes
    );

    match format {
        StatusFormat::Text => println!(
            "{text} · v{} · mode {mode} · {}",
            metadata.version,
            path.display()
        ),
        StatusFormat::Json => println!(
            "{}",
            serde_json::json!({
                "text": text,
                "tooltip": tooltip,
                "class": class,
                "path": path.display().to_string(),
                "exists": true,
                "version": metadata.version,
                "legacy": legacy,
                "permissions": mode,
                "restricted": metadata.permissions_restricted,
            })
        ),
    }
    Ok(())
}

fn copy_with_autoclear(value: &str, label: &str, clear_after: u64) -> Result<()> {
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

fn prompt_visible(prompt: &str) -> Result<String> {
    print!("{prompt}");
    io::stdout().flush()?;
    let mut value = String::new();
    io::stdin().read_line(&mut value)?;
    Ok(value.trim_end_matches(['\r', '\n']).to_owned())
}

fn prompt_visible_default(label: &str, current: &str) -> Result<String> {
    let value = prompt_visible(&format!("{label} [{current}]: "))?;
    if value.is_empty() {
        Ok(current.to_owned())
    } else {
        Ok(value)
    }
}

fn prompt_optional_secret(prompt: &str) -> Result<Option<String>> {
    let value = rpassword::prompt_password(prompt)?;
    if value.is_empty() {
        Ok(None)
    } else {
        Ok(Some(value))
    }
}

fn prompt_master_password() -> Result<Zeroizing<String>> {
    Ok(Zeroizing::new(rpassword::prompt_password(
        "Master password: ",
    )?))
}

fn prompt_new_password() -> Result<Zeroizing<String>> {
    let password = Zeroizing::new(rpassword::prompt_password("New master password: ")?);
    if password.len() < 12 {
        bail!("master password must be at least 12 bytes long");
    }
    let strength = generator::strength(password.as_str());
    if strength.score < 3 {
        eprintln!(
            "warning: this master password looks {} ({} bits estimated); consider a longer one",
            strength.label, strength.bits
        );
    }
    let confirmation = Zeroizing::new(rpassword::prompt_password("Confirm master password: ")?);
    if password.as_str() != confirmation.as_str() {
        bail!("master passwords do not match");
    }
    Ok(password)
}
