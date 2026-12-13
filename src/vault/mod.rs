//! Encrypted local vault storage.
//!
//! [`load`] and [`save`] are the only entry points that touch the master
//! password; [`inspect`] reads public metadata without decrypting anything.

mod crypto;
mod model;
mod storage;

#[cfg(test)]
mod tests;

pub use crypto::CURRENT_VERSION;
pub use model::{Entry, Vault};
pub use storage::{default_vault_path, inspect, VaultMetadata};

use anyhow::{bail, Result};
use std::path::Path;

/// Create a new, empty vault. Refuses to replace an existing file.
pub fn create(path: &Path, password: &str) -> Result<()> {
    if path.exists() {
        bail!("vault already exists at {}", path.display());
    }
    save_inner(path, &Vault::default(), password, false)
}

/// Decrypt and deserialize the vault at `path`.
pub fn load(path: &Path, password: &str) -> Result<Vault> {
    let contents = storage::read_contents(path)?;
    crypto::decrypt(&contents, password)
}

/// Encrypt and persist a vault, replacing any existing file.
pub fn save(path: &Path, vault: &Vault, password: &str) -> Result<()> {
    save_inner(path, vault, password, true)
}

fn save_inner(path: &Path, vault: &Vault, password: &str, overwrite: bool) -> Result<()> {
    let contents = crypto::encrypt(vault, password)?;
    crate::file_io::write_atomic(path, &contents, overwrite)
}
