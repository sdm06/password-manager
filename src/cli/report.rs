//! Human- and machine-readable reporting for the `status` and `inspect`
//! subcommands.

use super::StatusFormat;
use crate::vault::{self, CURRENT_VERSION};
use anyhow::Result;
use std::path::Path;

pub(super) fn print_status(path: &Path, format: StatusFormat) -> Result<()> {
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
    let legacy = metadata.version < CURRENT_VERSION;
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

pub(super) fn print_inspect(path: &Path) -> Result<()> {
    let metadata = vault::inspect(path)?;
    println!("Path: {}", path.display());
    println!("Format: {}", metadata.format);
    println!("Version: {}", metadata.version);
    println!(
        "KDF: {} (memory {} KiB, iterations {}, lanes {})",
        metadata.kdf_name, metadata.kdf_memory_kib, metadata.kdf_iterations, metadata.kdf_lanes
    );
    println!(
        "Salt: {} bytes; nonce: {} bytes; ciphertext: {} bytes; file: {} bytes",
        metadata.salt_bytes, metadata.nonce_bytes, metadata.ciphertext_bytes, metadata.file_bytes
    );
    if let Some(mode) = metadata.unix_mode {
        println!("Unix mode: {mode:04o}");
    }
    if metadata.permissions_restricted == Some(false) {
        eprintln!("warning: vault permissions allow group or other access; use chmod 600");
    }
    if metadata.version < CURRENT_VERSION {
        println!(
            "Note: legacy vault version {}; the next save upgrades it to version {}.",
            metadata.version, CURRENT_VERSION
        );
    }
    Ok(())
}
