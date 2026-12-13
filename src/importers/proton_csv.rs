use super::{check_file_size, columns::ColumnIndex};
use crate::vault::{Entry, Vault};
use anyhow::{bail, Context, Result};
use csv::{ReaderBuilder, WriterBuilder};
use std::path::Path;
use zeroize::Zeroizing;

const HEADERS: [&str; 12] = [
    "type",
    "name",
    "url",
    "autofillUrls",
    "email",
    "username",
    "password",
    "note",
    "totp",
    "createTime",
    "modifyTime",
    "vault",
];

pub fn import_proton_csv(path: &Path) -> Result<Vec<Entry>> {
    check_file_size(path)?;
    let mut reader = ReaderBuilder::new()
        .flexible(true)
        .from_path(path)
        .with_context(|| format!("cannot open CSV file {}", path.display()))?;
    let headers = reader
        .headers()
        .context("CSV is missing a header row")?
        .clone();
    let columns = ColumnIndex::new(&headers);
    if columns.position(&["name", "title"]).is_none() {
        bail!("CSV is missing the Proton Pass 'name' column");
    }

    let mut entries = Vec::new();
    for (row_index, result) in reader.records().enumerate() {
        let row = result.with_context(|| format!("invalid CSV record at row {}", row_index + 2))?;
        if row.iter().all(str::is_empty) {
            continue;
        }
        let get = |names: &[&str]| columns.value(&row, names).to_owned();
        let name = get(&["name", "title"]);
        if name.trim().is_empty() {
            continue;
        }
        let kind = get(&["type"]);
        let kind = if kind.is_empty() {
            "login".to_owned()
        } else {
            kind
        };
        let mut entry = Entry {
            id: uuid::Uuid::new_v4().to_string(),
            kind,
            name,
            url: get(&["url"]),
            autofill_urls: get(&["autofillUrls"]),
            email: get(&["email"]),
            username: get(&["username"]),
            password: get(&["password"]),
            note: get(&["note", "notes"]),
            totp: get(&["totp", "otpauth"]),
            create_time: get(&["createTime", "created"]),
            modify_time: get(&["modifyTime", "modified"]),
            vault: get(&["vault"]),
        };
        if entry.url.is_empty() {
            entry.url = first_autofill_url(&entry.autofill_urls).unwrap_or_default();
        }
        entries.push(entry);
    }
    Ok(entries)
}

pub fn export_proton_csv(path: &Path, vault: &Vault) -> Result<()> {
    let mut writer = WriterBuilder::new().from_writer(Vec::new());
    writer
        .write_record(HEADERS)
        .context("cannot create CSV header")?;
    for entry in &vault.entries {
        writer
            .write_record([
                entry.kind.as_str(),
                entry.name.as_str(),
                entry.url.as_str(),
                entry.autofill_urls.as_str(),
                entry.email.as_str(),
                entry.username.as_str(),
                entry.password.as_str(),
                entry.note.as_str(),
                entry.totp.as_str(),
                entry.create_time.as_str(),
                entry.modify_time.as_str(),
                entry.vault.as_str(),
            ])
            .context("cannot encode CSV entry")?;
    }
    let bytes = Zeroizing::new(writer.into_inner().context("cannot finalize CSV data")?);
    write_plaintext_export(path, bytes.as_slice())
}

fn first_autofill_url(raw: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(raw).ok()?;
    value
        .as_array()?
        .first()?
        .get("url")?
        .as_str()
        .map(str::to_owned)
}

fn write_plaintext_export(path: &Path, contents: &[u8]) -> Result<()> {
    if path.exists() {
        bail!("refusing to overwrite existing file: {}", path.display());
    }
    crate::file_io::write_atomic(path, contents, false)
}
