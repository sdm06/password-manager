use super::{check_file_size, columns::ColumnIndex, ImportFormat};
use crate::vault::Entry;
use ::csv::ReaderBuilder;
use anyhow::{bail, Context, Result};
use std::path::Path;

/// Detect Proton Pass CSV by its distinctive columns. Everything else is
/// handled by the generic CSV mapper, which covers Bitwarden, LastPass,
/// Chrome, KeePass CSV, 1Password CSV, and similar exports.
pub fn detect_csv_format(path: &Path) -> Result<ImportFormat> {
    check_file_size(path)?;
    let mut reader = ReaderBuilder::new()
        .flexible(true)
        .from_path(path)
        .with_context(|| format!("cannot open CSV file {}", path.display()))?;
    let headers = reader.headers().context("CSV is missing a header row")?;
    let columns = ColumnIndex::new(headers);
    let has = |name: &str| columns.position(&[name]).is_some();

    if has("autofillurls")
        || has("createtime")
        || has("modifytime")
        || (has("type") && has("vault"))
    {
        Ok(ImportFormat::ProtonPassCsv)
    } else {
        Ok(ImportFormat::GenericCsv)
    }
}

pub fn import_generic_csv(path: &Path) -> Result<Vec<Entry>> {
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
    if columns.position(&["name", "title", "account"]).is_none()
        && columns.position(&["password", "loginpassword"]).is_none()
    {
        bail!("CSV has no recognizable name/title or password column");
    }

    let mut entries = Vec::new();
    for (row_index, result) in reader.records().enumerate() {
        let row = result.with_context(|| format!("invalid CSV record at row {}", row_index + 2))?;
        if row.iter().all(str::is_empty) {
            continue;
        }
        let get = |names: &[&str]| columns.value(&row, names);
        let password = get(&["password", "loginpassword"]).to_owned();
        let username = get(&["username", "loginname", "loginusername", "user"])
            .trim()
            .to_owned();
        let url = get(&["url", "website", "loginuri", "loginurl", "uri"])
            .trim()
            .to_owned();
        let name = get(&["name", "title", "account"]).trim().to_owned();
        let name = if name.is_empty() {
            if !url.is_empty() {
                url.clone()
            } else if !username.is_empty() {
                username.clone()
            } else {
                continue;
            }
        } else {
            name
        };

        let kind = {
            let kind = get(&["type"]).trim().to_ascii_lowercase();
            if kind.is_empty() {
                "login".to_owned()
            } else if kind == "securenote" || kind == "secure note" || kind == "note" {
                "note".to_owned()
            } else {
                kind
            }
        };
        let mut entry = Entry::new_login(name, url, username, password);
        entry.kind = kind;
        entry.email = get(&["email"]).trim().to_owned();
        entry.note = get(&["note", "notes", "comments", "extra", "loginnotes"]).to_owned();
        append_custom_fields(&mut entry, get(&["fields"]).trim());
        entry.totp = get(&["totp", "otp", "logintotp", "otpauth"])
            .trim()
            .to_owned();
        entry.autofill_urls = get(&["autofillurls"]).to_owned();
        entry.vault = {
            let vault = get(&["vault", "folder", "grouping", "group", "tags"]).trim();
            if vault.is_empty() {
                "Imported".to_owned()
            } else {
                vault.to_owned()
            }
        };
        let created = get(&["createtime", "created"]).trim();
        if !created.is_empty() {
            entry.create_time = created.to_owned();
        }
        let modified = get(&["modifytime", "modified"]).trim();
        if !modified.is_empty() {
            entry.modify_time = modified.to_owned();
        }
        entries.push(entry);
    }
    Ok(entries)
}

/// Bitwarden keeps custom fields in a JSON-ish `fields` column. Preserve them
/// as readable text rather than dropping data the user may still need.
fn append_custom_fields(entry: &mut Entry, fields: &str) {
    if fields.is_empty() {
        return;
    }
    if !entry.note.is_empty() {
        entry.note.push_str("\n\n");
    }
    entry.note.push_str("Imported custom fields: ");
    entry.note.push_str(fields);
}
