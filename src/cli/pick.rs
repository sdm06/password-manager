//! `pm pick` and `pm pick-list`: unlock once, choose an entry in a launcher
//! menu, and copy one field. The master password is never an argument.

use super::{copy_with_autoclear, prompt, PickListFormat};
use crate::{
    agent::{self, EntryMeta, Reply, Request},
    field::CopyField,
    vault::{self, Vault},
};
use anyhow::{bail, Context, Result};
use clap::ValueEnum;
use std::{
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

/// The menu program `pm pick` uses to choose an entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Launcher {
    /// Prefer the Omarchy menu, then fuzzel, wofi, rofi, and fzf.
    Auto,
    /// The Quickshell Omarchy menu (`omarchy-menu-select`).
    Omarchy,
    Fuzzel,
    Wofi,
    Rofi,
    Fzf,
}

enum Source {
    Agent,
    Local(Box<Vault>),
}

struct Selection {
    entries: Vec<EntryMeta>,
    source: Source,
}

pub(super) fn pick_list(path: &Path, format: PickListFormat) -> Result<()> {
    let selection = load(path)?;
    match format {
        PickListFormat::Text => {
            let mut stdout = std::io::stdout().lock();
            for entry in &selection.entries {
                writeln!(
                    stdout,
                    "{}\t{}\t{}",
                    one_line(&entry.name),
                    one_line(&entry.username),
                    entry.id
                )?;
            }
        }
        PickListFormat::Json => {
            println!("{}", serde_json::to_string_pretty(&selection.entries)?);
        }
    }
    Ok(())
}

pub(super) fn pick(
    path: &Path,
    field: CopyField,
    launcher: Launcher,
    clear_after: u64,
) -> Result<()> {
    let mut selection = load(path)?;
    if selection.entries.is_empty() {
        bail!("vault has no entries to pick from");
    }
    // Keep the menu deterministic without exposing more than the launcher needs.
    selection.entries.sort_by(|left, right| {
        left.name
            .to_lowercase()
            .cmp(&right.name.to_lowercase())
            .then_with(|| left.username.cmp(&right.username))
    });

    let Some(id) = choose(&selection.entries, launcher)? else {
        return Ok(());
    };
    let Some(meta) = selection.entries.iter().find(|entry| entry.id == id) else {
        bail!("the launcher returned an unknown entry");
    };
    let name = if meta.name.trim().is_empty() {
        "untitled entry".to_owned()
    } else {
        meta.name.clone()
    };

    match selection.source {
        Source::Agent => {
            let reply = agent::request(&Request::Copy {
                id: id.clone(),
                field,
                clear_after,
            })?;
            if !reply.ok {
                bail!(
                    "{}",
                    reply.error.unwrap_or_else(|| "copy failed".to_owned())
                );
            }
            if clear_after == 0 {
                eprintln!(
                    "Copied {} from {name} (auto-clear disabled).",
                    field.label()
                );
            } else {
                eprintln!(
                    "Copied {} from {name}. It will be cleared in {clear_after}s.",
                    field.label()
                );
            }
        }
        Source::Local(vault) => {
            let entry = vault
                .find(&id)
                .with_context(|| format!("no entry with ID {id}"))?;
            let value = field.value(entry).to_owned();
            if value.is_empty() {
                bail!("entry has no {}", field.label());
            }
            copy_with_autoclear(&value, field.label(), clear_after)?;
        }
    }
    Ok(())
}

fn load(path: &Path) -> Result<Selection> {
    match agent::try_request(&Request::List)? {
        Some(reply) if reply.ok => Ok(Selection {
            entries: reply.entries()?,
            source: Source::Agent,
        }),
        Some(reply) => {
            if !is_locked_reply(&reply) {
                bail!(
                    "{}",
                    reply
                        .error
                        .unwrap_or_else(|| "pm-agent refused the request".to_owned())
                );
            }
            let password = prompt::master_password()?;
            let unlock = agent::request(&Request::Unlock {
                password: password.as_str().to_owned(),
            })?;
            if !unlock.ok {
                bail!(
                    "{}",
                    unlock
                        .error
                        .unwrap_or_else(|| "pm-agent could not unlock the vault".to_owned())
                );
            }
            let list = agent::request(&Request::List)?;
            if !list.ok {
                bail!(
                    "{}",
                    list.error
                        .unwrap_or_else(|| "pm-agent could not list entries".to_owned())
                );
            }
            Ok(Selection {
                entries: list.entries()?,
                source: Source::Agent,
            })
        }
        None => {
            let password = prompt::master_password()?;
            let vault = vault::load(path, password.as_str())?;
            let entries = vault.entries.iter().map(EntryMeta::from).collect();
            Ok(Selection {
                entries,
                source: Source::Local(Box::new(vault)),
            })
        }
    }
}

fn is_locked_reply(reply: &Reply) -> bool {
    reply
        .error
        .as_deref()
        .is_some_and(|error| error.contains("locked"))
}

fn choose(entries: &[EntryMeta], launcher: Launcher) -> Result<Option<String>> {
    let launcher = if launcher == Launcher::Auto {
        detect_launcher()?
    } else {
        launcher
    };
    let (program, arguments, omarchy) = launcher_command(launcher);
    let mut command = Command::new(program);
    command
        .args(arguments)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit());
    let mut child = command
        .spawn()
        .with_context(|| format!("cannot start {program}; install it or choose --launcher"))?;
    let mut labels = std::collections::HashMap::new();
    {
        let stdin = child
            .stdin
            .as_mut()
            .context("cannot open the launcher's input")?;
        for entry in entries {
            let name = if entry.name.trim().is_empty() {
                "untitled entry".to_owned()
            } else {
                one_line(&entry.name)
            };
            if omarchy {
                let base = if entry.username.trim().is_empty() {
                    name
                } else {
                    format!("{name} — {}", one_line(&entry.username))
                };
                let mut label = base.clone();
                let mut copy = 2;
                while labels.contains_key(&label) {
                    label = format!("{base} ({copy})");
                    copy += 1;
                }
                labels.insert(label.clone(), entry.id.clone());
                let kind = if entry.kind.trim().is_empty() {
                    "entry".to_owned()
                } else {
                    one_line(&entry.kind)
                };
                // The leading glyph is shown but stripped from the result.
                writeln!(stdin, "\u{f084}\t{label}\t{kind}")?;
            } else {
                writeln!(stdin, "{name}\t{}\t{}", one_line(&entry.username), entry.id)?;
            }
        }
    }
    let output = child
        .wait_with_output()
        .with_context(|| format!("{program} did not exit cleanly"))?;
    if !output.status.success() {
        return Ok(None);
    }
    let line = String::from_utf8_lossy(&output.stdout);
    let line = line.trim_end_matches(['\r', '\n']);
    if line.is_empty() {
        return Ok(None);
    }
    let id = if omarchy {
        // omarchy-menu-select returns the label and its subtext without the icon.
        let label = line.split('\t').next().unwrap_or(line);
        match labels.get(label) {
            Some(id) => id.clone(),
            None => return Ok(None),
        }
    } else {
        // fuzzel, wofi, rofi, and fzf return the whole row, with the id last.
        line.rsplit('\t').next().unwrap_or(line).trim().to_owned()
    };
    if id.is_empty() {
        Ok(None)
    } else {
        Ok(Some(id))
    }
}

fn detect_launcher() -> Result<Launcher> {
    for (launcher, program) in [
        (Launcher::Omarchy, "omarchy-menu-select"),
        (Launcher::Fuzzel, "fuzzel"),
        (Launcher::Wofi, "wofi"),
        (Launcher::Rofi, "rofi"),
        (Launcher::Fzf, "fzf"),
    ] {
        if available(program) {
            return Ok(launcher);
        }
    }
    bail!("no launcher found; install fuzzel, wofi, rofi, or fzf, or use `pm pick-list`")
}

fn launcher_command(launcher: Launcher) -> (&'static str, Vec<&'static str>, bool) {
    match launcher {
        Launcher::Omarchy => ("omarchy-menu-select", vec!["pm"], true),
        Launcher::Fuzzel => ("fuzzel", vec!["--dmenu", "--prompt=pm > "], false),
        Launcher::Wofi => ("wofi", vec!["--dmenu", "--prompt", "pm"], false),
        Launcher::Rofi => ("rofi", vec!["-dmenu", "-p", "pm"], false),
        Launcher::Fzf => (
            "fzf",
            vec![
                "--delimiter",
                "\t",
                "--with-nth",
                "1..2",
                "--prompt",
                "pm > ",
            ],
            false,
        ),
        Launcher::Auto => unreachable!("auto is resolved before building the command"),
    }
}

fn available(program: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|paths| {
        std::env::split_paths(&paths).any(|directory| directory.join(program).is_file())
    })
}

fn one_line(value: &str) -> String {
    let mut output = String::new();
    for (count, character) in value.chars().enumerate() {
        if count >= 160 {
            output.push('…');
            break;
        }
        match character {
            '\t' | '\n' | '\r' => output.push(' '),
            character if character.is_control() => {}
            character => output.push(character),
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::one_line;

    #[test]
    fn flattens_menu_fields() {
        assert_eq!(one_line("Git\nHub\twork"), "Git Hub work");
        assert_eq!(one_line("   "), "   ");
        assert!(one_line(&"x".repeat(400)).chars().count() <= 161);
    }
}
