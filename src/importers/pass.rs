use super::MAX_IMPORT_BYTES;
use crate::vault::Entry;
use anyhow::{bail, Context, Result};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

pub fn import_pass_store(root: &Path) -> Result<(Vec<Entry>, Vec<String>)> {
    if !root.is_dir() {
        bail!("pass store is not a directory: {}", root.display());
    }
    let mut files = Vec::new();
    collect_gpg_files(root, 0, &mut files)?;
    files.sort();

    if files.is_empty() {
        bail!("no .gpg entries found in {}", root.display());
    }

    let mut entries = Vec::new();
    let mut warnings = Vec::new();
    for path in files {
        match decrypt_file(&path) {
            Ok(text) => entries.push(parse_entry(&text, root, &path)),
            Err(error) => warnings.push(format!(
                "{}: {error:#}",
                path.strip_prefix(root).unwrap_or(&path).display()
            )),
        }
    }

    if entries.is_empty() {
        bail!(
            "no pass entries could be decrypted; is gpg available and is your key unlocked? {}",
            warnings.join("; ")
        );
    }
    Ok((entries, warnings))
}

fn collect_gpg_files(directory: &Path, depth: usize, files: &mut Vec<PathBuf>) -> Result<()> {
    if depth > 64 {
        bail!("pass store directory nesting is too deep");
    }
    let mut children: Vec<_> = fs::read_dir(directory)
        .with_context(|| format!("cannot read {}", directory.display()))?
        .collect::<std::result::Result<Vec<_>, _>>()
        .with_context(|| format!("cannot list {}", directory.display()))?;
    children.sort_by_key(|entry| entry.file_name());

    for child in children {
        let file_type = child
            .file_type()
            .with_context(|| format!("cannot inspect {}", child.path().display()))?;
        let name = child.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') {
            continue;
        }
        // Do not follow symlinks out of the password store.
        if file_type.is_symlink() {
            continue;
        }
        if file_type.is_dir() {
            collect_gpg_files(&child.path(), depth + 1, files)?;
        } else if file_type.is_file() && name.ends_with(".gpg") {
            files.push(child.path());
        }
    }
    Ok(())
}

fn decrypt_file(path: &Path) -> Result<String> {
    let output = Command::new("gpg")
        .arg("--batch")
        .arg("--quiet")
        .arg("--decrypt")
        .arg(path)
        .stdin(Stdio::null())
        .output()
        .with_context(|| "cannot run gpg; install GnuPG to import a pass store")?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        bail!("gpg failed: {}", stderr.trim());
    }
    if output.stdout.len() as u64 > MAX_IMPORT_BYTES {
        bail!(
            "decrypted pass entry is larger than the {} MiB limit",
            MAX_IMPORT_BYTES / (1024 * 1024)
        );
    }
    String::from_utf8(output.stdout).context("decrypted pass entry is not valid UTF-8")
}

/// Parse the decrypted contents of a single `pass` file.
///
/// The entry name is derived from the file path relative to the store root;
/// simple `key: value` lines are mapped onto the usual fields and anything
/// else is kept in the note.
pub fn parse_entry(text: &str, root: &Path, path: &Path) -> Entry {
    let mut lines = text.lines();
    let password = lines.next().unwrap_or_default().to_owned();
    let relative = path.strip_prefix(root).unwrap_or(path);
    let name = relative
        .with_extension("")
        .components()
        .map(|component| component.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join(" / ");
    let name = if name.trim().is_empty() {
        "pass entry".to_owned()
    } else {
        name
    };

    let mut username = String::new();
    let mut email = String::new();
    let mut url = String::new();
    let mut totp = String::new();
    let mut note = String::new();

    for line in lines {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.to_ascii_lowercase().starts_with("otpauth://") {
            totp = trimmed.to_owned();
            continue;
        }
        if let Some((key, value)) = trimmed.split_once(':') {
            let key = key.trim().to_ascii_lowercase();
            let value = value.trim();
            match key.as_str() {
                "username" | "user" | "login" => username = value.to_owned(),
                "email" => email = value.to_owned(),
                "url" | "website" | "site" => url = value.to_owned(),
                "otp" | "totp" | "otpauth" => totp = value.to_owned(),
                "notes" | "note" => {
                    if !note.is_empty() {
                        note.push('\n');
                    }
                    note.push_str(value);
                }
                _ => {
                    if !note.is_empty() {
                        note.push('\n');
                    }
                    note.push_str(trimmed);
                }
            }
        } else {
            if !note.is_empty() {
                note.push('\n');
            }
            note.push_str(trimmed);
        }
    }

    let mut entry = Entry::new_login(name, url, username, password);
    entry.email = email;
    entry.note = note;
    entry.totp = totp;
    entry.vault = "pass".to_owned();
    entry
}
