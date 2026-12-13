//! Filesystem access for vault files: bounded reads, atomic writes, and file
//! permission checks.

use super::crypto;
use anyhow::{bail, Context, Result};
use directories::ProjectDirs;
use std::{
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
};
use zeroize::Zeroizing;

/// Refuse to read vault files larger than this. The limit keeps a hostile or
/// corrupt file from exhausting memory before it is rejected.
pub(crate) const MAX_VAULT_BYTES: u64 = 128 * 1024 * 1024;

/// Public, non-secret metadata about a vault file. This is used by the audit
/// command and never exposes the encrypted payload.
#[derive(Debug, Clone)]
pub struct VaultMetadata {
    pub format: String,
    pub version: u32,
    pub kdf_name: String,
    pub kdf_memory_kib: u32,
    pub kdf_iterations: u32,
    pub kdf_lanes: u32,
    pub salt_bytes: usize,
    pub nonce_bytes: usize,
    pub ciphertext_bytes: usize,
    pub file_bytes: u64,
    pub unix_mode: Option<u32>,
    pub permissions_restricted: Option<bool>,
}

pub fn default_vault_path() -> PathBuf {
    ProjectDirs::from("org", "local", "pm")
        .map(|dirs| dirs.data_dir().join("vault.pm"))
        .unwrap_or_else(|| PathBuf::from("vault.pm"))
}

/// Inspect a vault file without decrypting it or asking for the master
/// password. Only format/KDF metadata and encoded lengths are returned.
pub fn inspect(path: &Path) -> Result<VaultMetadata> {
    let file_metadata =
        fs::metadata(path).with_context(|| format!("cannot read vault {}", path.display()))?;
    let contents = read_contents(path)?;
    let envelope = crypto::inspect(&contents)?;

    #[cfg(unix)]
    let unix_mode = {
        use std::os::unix::fs::PermissionsExt;
        Some(file_metadata.permissions().mode() & 0o777)
    };
    #[cfg(not(unix))]
    let unix_mode = None;
    let permissions_restricted = unix_mode.map(|mode| mode & 0o077 == 0);

    Ok(VaultMetadata {
        format: envelope.format,
        version: envelope.version,
        kdf_name: envelope.kdf_name,
        kdf_memory_kib: envelope.kdf_memory_kib,
        kdf_iterations: envelope.kdf_iterations,
        kdf_lanes: envelope.kdf_lanes,
        salt_bytes: envelope.salt_bytes,
        nonce_bytes: envelope.nonce_bytes,
        ciphertext_bytes: envelope.ciphertext_bytes,
        file_bytes: file_metadata.len(),
        unix_mode,
        permissions_restricted,
    })
}

/// Read a vault file into memory with a hard size bound.
pub(crate) fn read_contents(path: &Path) -> Result<Zeroizing<Vec<u8>>> {
    let metadata =
        fs::metadata(path).with_context(|| format!("cannot read vault {}", path.display()))?;
    if metadata.len() > MAX_VAULT_BYTES {
        bail!("vault file is larger than the supported size limit");
    }

    let file = File::open(path).with_context(|| format!("cannot open vault {}", path.display()))?;
    let mut bytes = Zeroizing::new(Vec::with_capacity(metadata.len() as usize));
    file.take(MAX_VAULT_BYTES + 1)
        .read_to_end(&mut bytes)
        .context("cannot read vault file")?;
    if bytes.len() as u64 > MAX_VAULT_BYTES {
        bail!("vault file is larger than the supported size limit");
    }
    Ok(bytes)
}
