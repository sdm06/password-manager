pub mod csv;
pub mod keepass;
pub mod one_password;
pub mod pass;

use crate::{proton_csv, vault::Entry};
use anyhow::{bail, Context, Result};
use clap::ValueEnum;
use std::{fs::File, io::Read, path::Path};

/// Import files are read into memory by some adapters, so keep a firm upper
/// bound to avoid memory exhaustion from a hostile or accidentally huge file.
pub const MAX_IMPORT_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, ValueEnum)]
pub enum ImportFormat {
    /// Detect the format from the path, extension, and CSV header row.
    #[default]
    #[value(name = "auto")]
    Auto,
    /// Proton Pass CSV export.
    #[value(name = "proton-csv")]
    ProtonPassCsv,
    /// Generic CSV: Bitwarden, LastPass, Chrome, KeePass CSV, 1Password CSV, etc.
    #[value(name = "csv")]
    GenericCsv,
    /// KeePass KDB/KDBX database (password and/or key file).
    #[value(name = "keepass")]
    KeePass,
    /// Unencrypted KeePass XML export.
    #[value(name = "keepass-xml")]
    KeePassXml,
    /// 1Password 1PUX ZIP export.
    #[value(name = "1pux")]
    OnePassword1pux,
    /// Unpacked 1Password export.data JSON file.
    #[value(name = "1password-json")]
    OnePasswordJson,
    /// A `pass` password-store directory (requires `gpg`).
    #[value(name = "pass")]
    PassStore,
}

impl ImportFormat {
    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto-detect",
            Self::ProtonPassCsv => "Proton Pass CSV",
            Self::GenericCsv => "Generic CSV",
            Self::KeePass => "KeePass KDBX",
            Self::KeePassXml => "KeePass XML",
            Self::OnePassword1pux => "1Password 1PUX",
            Self::OnePasswordJson => "1Password JSON",
            Self::PassStore => "pass store",
        }
    }
}

pub struct ImportRequest<'a> {
    pub path: &'a Path,
    pub format: ImportFormat,
    pub password: Option<&'a str>,
    pub keyfile: Option<&'a Path>,
}

pub struct ImportSummary {
    pub format: ImportFormat,
    pub entries: Vec<Entry>,
    pub warnings: Vec<String>,
}

impl ImportSummary {
    fn new(format: ImportFormat, entries: Vec<Entry>) -> Self {
        Self {
            format,
            entries,
            warnings: Vec::new(),
        }
    }

    fn with_warnings(mut self, warnings: Vec<String>) -> Self {
        self.warnings = warnings;
        self
    }
}

pub fn import(request: ImportRequest<'_>) -> Result<ImportSummary> {
    let format = if request.format == ImportFormat::Auto {
        detect_format(request.path)?
    } else {
        request.format
    };

    match format {
        ImportFormat::Auto => unreachable!("auto is resolved above"),
        ImportFormat::ProtonPassCsv => {
            check_file_size(request.path)?;
            let entries = proton_csv::import_proton_csv(request.path)?;
            Ok(ImportSummary::new(format, entries))
        }
        ImportFormat::GenericCsv => {
            check_file_size(request.path)?;
            let entries = csv::import_generic_csv(request.path)?;
            Ok(ImportSummary::new(format, entries))
        }
        ImportFormat::KeePass => {
            check_file_size(request.path)?;
            let (entries, warnings) =
                keepass::import_kdbx(request.path, request.password, request.keyfile)?;
            Ok(ImportSummary::new(format, entries).with_warnings(warnings))
        }
        ImportFormat::KeePassXml => {
            check_file_size(request.path)?;
            let (entries, warnings) = keepass::import_xml(request.path)?;
            Ok(ImportSummary::new(format, entries).with_warnings(warnings))
        }
        ImportFormat::OnePassword1pux => {
            check_file_size(request.path)?;
            let (entries, warnings) = one_password::import_1pux(request.path)?;
            Ok(ImportSummary::new(format, entries).with_warnings(warnings))
        }
        ImportFormat::OnePasswordJson => {
            check_file_size(request.path)?;
            let (entries, warnings) = one_password::import_json(request.path)?;
            Ok(ImportSummary::new(format, entries).with_warnings(warnings))
        }
        ImportFormat::PassStore => {
            let (entries, warnings) = pass::import_pass_store(request.path)?;
            Ok(ImportSummary::new(format, entries).with_warnings(warnings))
        }
    }
}

pub fn detect_format(path: &Path) -> Result<ImportFormat> {
    if path.is_dir() {
        return Ok(ImportFormat::PassStore);
    }
    if !path.exists() {
        bail!("import path does not exist: {}", path.display());
    }
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match extension.as_str() {
        "kdbx" | "kdb" => Ok(ImportFormat::KeePass),
        "1pux" => Ok(ImportFormat::OnePassword1pux),
        "xml" => Ok(ImportFormat::KeePassXml),
        "csv" => csv::detect_csv_format(path),
        "json" => Ok(ImportFormat::OnePasswordJson),
        _ => bail!(
            "cannot detect import format for {}; use --format to choose one",
            path.display()
        ),
    }
}

pub(crate) fn check_file_size(path: &Path) -> Result<()> {
    let metadata =
        std::fs::metadata(path).with_context(|| format!("cannot read {}", path.display()))?;
    if metadata.len() > MAX_IMPORT_BYTES {
        bail!(
            "import file is larger than the {} MiB limit",
            MAX_IMPORT_BYTES / (1024 * 1024)
        );
    }
    Ok(())
}

pub(crate) fn read_limited(path: &Path) -> Result<Vec<u8>> {
    check_file_size(path)?;
    let file = File::open(path).with_context(|| format!("cannot open {}", path.display()))?;
    let mut bytes = Vec::with_capacity(
        std::fs::metadata(path)
            .map(|metadata| metadata.len() as usize)
            .unwrap_or_default(),
    );
    file.take(MAX_IMPORT_BYTES + 1)
        .read_to_end(&mut bytes)
        .with_context(|| format!("cannot read {}", path.display()))?;
    if bytes.len() as u64 > MAX_IMPORT_BYTES {
        bail!(
            "import file is larger than the {} MiB limit",
            MAX_IMPORT_BYTES / (1024 * 1024)
        );
    }
    Ok(bytes)
}

pub(crate) fn read_to_string_limited(path: &Path) -> Result<String> {
    let bytes = read_limited(path)?;
    String::from_utf8(bytes).with_context(|| format!("{} is not valid UTF-8 text", path.display()))
}
