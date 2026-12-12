use super::{read_to_string_limited, MAX_IMPORT_BYTES};
use crate::vault::Entry;
use anyhow::{bail, Context, Result};
use serde::Deserialize;
#[cfg(test)]
use std::io::Write;
use std::{fs::File, io::Read, path::Path};

#[derive(Deserialize)]
struct ExportData {
    #[serde(default)]
    accounts: Vec<Account>,
}

#[derive(Deserialize)]
struct Account {
    #[serde(default)]
    vaults: Vec<ExportVault>,
}

#[derive(Deserialize)]
struct ExportVault {
    #[serde(default)]
    attrs: VaultAttrs,
    #[serde(default)]
    items: Vec<Item>,
}

#[derive(Deserialize, Default)]
struct VaultAttrs {
    #[serde(default)]
    name: String,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct Item {
    #[serde(default)]
    category_uuid: String,
    #[serde(default)]
    created_at: Option<i64>,
    #[serde(default)]
    updated_at: Option<i64>,
    #[serde(default)]
    state: String,
    #[serde(default)]
    details: Details,
    #[serde(default)]
    overview: Overview,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct Details {
    #[serde(default)]
    login_fields: Vec<LoginField>,
    #[serde(default)]
    notes_plain: String,
    #[serde(default)]
    sections: Vec<Section>,
    #[serde(default)]
    password: Option<serde_json::Value>,
}

#[derive(Deserialize, Default)]
struct LoginField {
    #[serde(default)]
    value: serde_json::Value,
    #[serde(default)]
    designation: String,
    #[serde(default)]
    name: String,
}

#[derive(Deserialize, Default)]
struct Section {
    #[serde(default)]
    title: String,
    #[serde(default)]
    fields: Vec<SectionField>,
}

#[derive(Deserialize, Default)]
struct SectionField {
    #[serde(default)]
    title: String,
    #[serde(default)]
    id: String,
    #[serde(default)]
    value: serde_json::Value,
}

#[derive(Deserialize, Default)]
struct Overview {
    #[serde(default)]
    title: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    urls: Vec<OverviewUrl>,
}

#[derive(Deserialize, Default)]
struct OverviewUrl {
    #[serde(default)]
    url: String,
}

pub fn import_1pux(path: &Path) -> Result<(Vec<Entry>, Vec<String>)> {
    super::check_file_size(path)?;
    let file = File::open(path).with_context(|| format!("cannot open {}", path.display()))?;
    let mut archive =
        zip::ZipArchive::new(file).context("1Password export is not a valid 1PUX ZIP archive")?;
    let data = archive
        .by_name("export.data")
        .context("1PUX archive is missing export.data")?;
    let mut bytes = Vec::new();
    data.take(MAX_IMPORT_BYTES + 1)
        .read_to_end(&mut bytes)
        .context("cannot read 1PUX export.data")?;
    if bytes.len() as u64 > MAX_IMPORT_BYTES {
        bail!(
            "1PUX export.data is larger than the {} MiB limit",
            MAX_IMPORT_BYTES / (1024 * 1024)
        );
    }
    let text = String::from_utf8(bytes).context("1PUX export.data is not valid UTF-8")?;
    parse_export_data(&text)
}

pub fn import_json(path: &Path) -> Result<(Vec<Entry>, Vec<String>)> {
    parse_export_data(&read_to_string_limited(path)?)
}

fn parse_export_data(text: &str) -> Result<(Vec<Entry>, Vec<String>)> {
    let export: ExportData =
        serde_json::from_str(text).context("1Password export.data is not valid JSON")?;
    if export.accounts.is_empty() {
        bail!("1Password export contains no accounts");
    }

    let mut entries = Vec::new();
    let mut warnings = Vec::new();
    let mut archived = 0usize;
    for account in export.accounts {
        for vault in account.vaults {
            let vault_name = if vault.attrs.name.trim().is_empty() {
                "1Password".to_owned()
            } else {
                vault.attrs.name.trim().to_owned()
            };
            for item in vault.items {
                if item.state.eq_ignore_ascii_case("archived") {
                    archived += 1;
                }
                if let Some(entry) = convert_item(item, &vault_name) {
                    entries.push(entry);
                }
            }
        }
    }
    if archived > 0 {
        warnings.push(format!(
            "Imported {archived} archived 1Password item(s); review them before use"
        ));
    }
    if entries.is_empty() {
        warnings.push("1Password export contained no importable items".to_owned());
    }
    Ok((entries, warnings))
}

fn convert_item(item: Item, vault_name: &str) -> Option<Entry> {
    let mut title = item.overview.title.trim().to_owned();
    if title.is_empty() {
        title = "Untitled".to_owned();
    }
    let url = if !item.overview.url.trim().is_empty() {
        item.overview.url.trim().to_owned()
    } else {
        item.overview
            .urls
            .iter()
            .find(|url| !url.url.trim().is_empty())
            .map(|url| url.url.trim().to_owned())
            .unwrap_or_default()
    };

    let mut username = String::new();
    let mut password = item
        .details
        .password
        .as_ref()
        .map(value_string)
        .unwrap_or_default();
    let mut email = String::new();
    let mut totp = String::new();
    let mut custom = Vec::new();

    for field in &item.details.login_fields {
        let value = value_string(&field.value);
        match field.designation.trim().to_ascii_lowercase().as_str() {
            "username" => username = value,
            "password" => password = value,
            _ => {
                let label = field.name.trim();
                if label.to_ascii_lowercase().contains("otp")
                    || label.to_ascii_lowercase().contains("one-time")
                {
                    if !value.is_empty() {
                        totp = value;
                    }
                } else if !value.is_empty() {
                    custom.push((label.to_owned(), value));
                }
            }
        }
    }

    for section in &item.details.sections {
        for field in &section.fields {
            let value = value_string(&field.value);
            if value.is_empty() {
                continue;
            }
            let label = if !field.title.trim().is_empty() {
                field.title.trim()
            } else {
                field.id.trim()
            };
            let normalized = format!("{} {}", field.title, field.id).to_ascii_lowercase();
            if normalized.contains("one-time")
                || normalized.contains("totp")
                || normalized.contains("otp")
            {
                totp = value;
            } else if normalized.contains("username") || normalized.contains("user name") {
                if username.is_empty() {
                    username = value;
                }
            } else if normalized.contains("password") {
                if password.is_empty() {
                    password = value;
                }
            } else if normalized.contains("email") {
                if email.is_empty() {
                    email = value;
                }
            } else {
                let label = if label.is_empty() {
                    section.title.trim()
                } else {
                    label
                };
                if !label.is_empty() {
                    custom.push((label.to_owned(), value));
                }
            }
        }
    }

    let mut note = item.details.notes_plain.trim().to_owned();
    custom.sort_by(|left, right| left.0.cmp(&right.0));
    for (label, value) in custom {
        if !note.is_empty() {
            note.push('\n');
        }
        note.push_str(&label);
        note.push_str(": ");
        note.push_str(&value);
    }

    let kind = if item.category_uuid == "001"
        || !username.is_empty()
        || !password.is_empty()
        || !url.is_empty()
    {
        "login"
    } else {
        "note"
    };

    let mut entry = Entry::new_login(title, url, username, password);
    entry.kind = kind.to_owned();
    entry.email = email;
    entry.note = note;
    entry.totp = totp;
    entry.vault = vault_name.to_owned();
    if let Some(created) = item.created_at {
        entry.create_time = created.to_string();
    }
    if let Some(updated) = item.updated_at {
        entry.modify_time = updated.to_string();
    }
    Some(entry)
}

fn value_string(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::String(value) => value.clone(),
        serde_json::Value::Number(value) => value.to_string(),
        serde_json::Value::Bool(value) => value.to_string(),
        serde_json::Value::Object(values) => {
            for key in [
                "concealed",
                "string",
                "url",
                "email",
                "menu",
                "phone",
                "date",
                "monthYear",
                "creditCardNumber",
                "creditCardType",
            ] {
                if let Some(serde_json::Value::String(value)) = values.get(key) {
                    return value.clone();
                }
            }
            values
                .values()
                .find_map(serde_json::Value::as_str)
                .unwrap_or_default()
                .to_owned()
        }
        _ => String::new(),
    }
}

/// Write a synthetic 1PUX archive for tests and for exercising the importer.
#[cfg(test)]
fn write_test_1pux(path: &Path, data: &str) {
    let file = File::create(path).unwrap();
    let mut writer = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    writer.start_file("export.data", options).unwrap();
    writer.write_all(data.as_bytes()).unwrap();
    writer.finish().unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{
      "accounts": [{
        "attrs": {"accountName": "Test"},
        "vaults": [{
          "attrs": {"name": "Personal"},
          "items": [{
            "uuid": "item1",
            "categoryUuid": "001",
            "createdAt": 1614298956,
            "updatedAt": 1635346445,
            "state": "active",
            "details": {
              "loginFields": [
                {"value": "alice", "designation": "username"},
                {"value": "secret", "designation": "password"}
              ],
              "notesPlain": "a note",
              "sections": [{
                "title": "Security",
                "name": "security",
                "fields": [{
                  "title": "one-time password",
                  "id": "totp",
                  "value": {"concealed": "otpauth://totp/example?secret=ABC"}
                }, {
                  "title": "PIN",
                  "id": "pin",
                  "value": {"concealed": "1234"}
                }]
              }]
            },
            "overview": {
              "title": "Example",
              "url": "https://example.test",
              "urls": []
            }
          }, {
            "uuid": "item2",
            "categoryUuid": "005",
            "state": "archived",
            "details": {"password": "old-secret", "notesPlain": ""},
            "overview": {"title": "Old Password", "url": "", "urls": []}
          }]
        }]
      }]
    }"#;

    #[test]
    fn imports_1password_export_data() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("export.data.json");
        std::fs::write(&path, SAMPLE).unwrap();

        let (entries, warnings) = import_json(&path).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].name, "Example");
        assert_eq!(entries[0].username, "alice");
        assert_eq!(entries[0].password, "secret");
        assert_eq!(entries[0].vault, "Personal");
        assert!(entries[0].note.contains("a note"));
        assert!(entries[0].note.contains("PIN: 1234"));
        assert!(entries[0].totp.contains("otpauth://totp/"));
        assert_eq!(entries[1].password, "old-secret");
        assert!(warnings.iter().any(|warning| warning.contains("archived")));
    }

    #[test]
    fn imports_1pux_zip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("export.1pux");
        write_test_1pux(&path, SAMPLE);

        let (entries, _) = import_1pux(&path).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].name, "Example");
    }

    #[test]
    fn rejects_invalid_1pux() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bad.1pux");
        std::fs::write(&path, b"not a zip").unwrap();
        assert!(import_1pux(&path).is_err());
    }
}
