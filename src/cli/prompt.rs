//! Interactive terminal input helpers.

use crate::generator;
use anyhow::{bail, Result};
use std::io::{self, Write};
use zeroize::Zeroizing;

/// Prompt for a visible, single-line value.
pub(super) fn visible(prompt: &str) -> Result<String> {
    print!("{prompt}");
    io::stdout().flush()?;
    let mut value = String::new();
    io::stdin().read_line(&mut value)?;
    Ok(value.trim_end_matches(['\r', '\n']).to_owned())
}

/// Prompt for a visible value, keeping `current` when the answer is blank.
pub(super) fn visible_default(label: &str, current: &str) -> Result<String> {
    let value = visible(&format!("{label} [{current}]: "))?;
    if value.is_empty() {
        Ok(current.to_owned())
    } else {
        Ok(value)
    }
}

/// Prompt for a secret, returning `None` when the answer is blank.
pub(super) fn optional_secret(prompt: &str) -> Result<Option<String>> {
    let value = rpassword::prompt_password(prompt)?;
    if value.is_empty() {
        Ok(None)
    } else {
        Ok(Some(value))
    }
}

/// Prompt for the master password used to unlock or re-save a vault.
pub(super) fn master_password() -> Result<Zeroizing<String>> {
    Ok(Zeroizing::new(rpassword::prompt_password(
        "Master password: ",
    )?))
}

/// Prompt for a new master password, validate it, and ask for confirmation.
pub(super) fn new_master_password() -> Result<Zeroizing<String>> {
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

/// Ask a yes/no question on stderr. Only `y` and `yes` are accepted.
pub(super) fn confirm(question: &str) -> Result<bool> {
    eprint!("{question} [y/N] ");
    io::stderr().flush()?;
    let mut answer = String::new();
    io::stdin().read_line(&mut answer)?;
    Ok(matches!(
        answer.trim().to_ascii_lowercase().as_str(),
        "y" | "yes"
    ))
}
