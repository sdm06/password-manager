//! Atomic, permission-restricted file writes shared by the vault and exports.
//!
//! Writing through a temporary file in the destination directory means a crash
//! or full disk cannot leave a half-written secret behind, and new secret
//! files are restricted to the owner on Unix.

use anyhow::{Context, Result};
use std::{
    fs::{self, File, OpenOptions},
    io::Write,
    path::Path,
};

/// Write `contents` to `path` atomically.
///
/// When `overwrite` is false the write fails if the destination exists. New
/// files are created with owner-only permissions on Unix, and both the file
/// and its directory are synced before returning.
pub(crate) fn write_atomic(path: &Path, contents: &[u8], overwrite: bool) -> Result<()> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent).with_context(|| format!("cannot create {}", parent.display()))?;

    let mut temp =
        tempfile::NamedTempFile::new_in(parent).context("cannot create temporary file")?;
    temp.write_all(contents)
        .context("cannot write temporary file")?;
    temp.as_file()
        .sync_all()
        .context("cannot sync temporary file")?;
    restrict_to_owner(temp.as_file())?;

    let persisted = if overwrite {
        temp.persist(path).map(|_| ())
    } else {
        temp.persist_noclobber(path).map(|_| ())
    };
    persisted
        .map_err(|error| error.error)
        .with_context(|| format!("cannot atomically write {}", path.display()))?;

    if let Ok(directory) = OpenOptions::new().read(true).open(parent) {
        let _ = directory.sync_all();
    }
    Ok(())
}

#[cfg(unix)]
fn restrict_to_owner(file: &File) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    file.set_permissions(fs::Permissions::from_mode(0o600))
        .context("cannot restrict file permissions")
}

#[cfg(not(unix))]
fn restrict_to_owner(_file: &File) -> Result<()> {
    Ok(())
}
