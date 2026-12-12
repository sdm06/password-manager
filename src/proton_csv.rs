use crate::vault::{Entry, Vault};
use anyhow::{bail, Context, Result};
use csv::{ReaderBuilder, StringRecord, WriterBuilder};
use std::{fs, io::Write, path::Path};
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
    crate::importers::check_file_size(path)?;
    let mut reader = ReaderBuilder::new()
        .flexible(true)
        .from_path(path)
        .with_context(|| format!("cannot open CSV file {}", path.display()))?;
    let headers = reader
        .headers()
        .context("CSV is missing a header row")?
        .clone();
    let indexes = HeaderIndexes::new(&headers);
    if indexes.get(&["name", "title"]).is_none() {
        bail!("CSV is missing the Proton Pass 'name' column");
    }

    let mut entries = Vec::new();
    for (row_index, result) in reader.records().enumerate() {
        let row = result.with_context(|| format!("invalid CSV record at row {}", row_index + 2))?;
        if row.iter().all(str::is_empty) {
            continue;
        }
        let get = |names: &[&str]| indexes.value(&row, names).to_owned();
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
            autofill_urls: get(&["autofillurls"]),
            email: get(&["email"]),
            username: get(&["username"]),
            password: get(&["password"]),
            note: get(&["note", "notes"]),
            totp: get(&["totp", "otpauth"]),
            create_time: get(&["createtime", "created"]),
            modify_time: get(&["modifytime", "modified"]),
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
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent)
            .with_context(|| format!("cannot create {}", parent.display()))?;
    }
    let mut temp = tempfile::NamedTempFile::new_in(
        path.parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or(Path::new(".")),
    )
    .context("cannot create temporary export file")?;
    temp.write_all(contents)
        .context("cannot write CSV export")?;
    restrict_file_permissions(temp.as_file())?;
    temp.persist_noclobber(path)
        .map_err(|error| error.error)
        .with_context(|| format!("cannot write CSV export to {}", path.display()))?;
    Ok(())
}

#[cfg(unix)]
fn restrict_file_permissions(file: &std::fs::File) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    file.set_permissions(std::fs::Permissions::from_mode(0o600))
        .context("cannot restrict export file permissions")
}

#[cfg(not(unix))]
fn restrict_file_permissions(_file: &std::fs::File) -> Result<()> {
    Ok(())
}

struct HeaderIndexes {
    headers: Vec<String>,
}

impl HeaderIndexes {
    fn new(headers: &StringRecord) -> Self {
        Self {
            headers: headers
                .iter()
                .map(|header| header.trim().to_ascii_lowercase())
                .collect(),
        }
    }

    fn get(&self, names: &[&str]) -> Option<usize> {
        self.headers
            .iter()
            .position(|header| names.iter().any(|name| header == name))
    }

    fn value<'a>(&self, row: &'a StringRecord, names: &[&str]) -> &'a str {
        self.get(names)
            .and_then(|index| row.get(index))
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imports_proton_pass_csv_with_quoted_fields() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("proton.csv");
        fs::write(
            &path,
            "type,name,url,autofillUrls,email,username,password,note,totp,createTime,modifyTime,vault\nlogin,Mail,https://mail.example,\"[{\"\"url\"\":\"\"https://mail.example\"\",\"\"mode\"\":0}]\",alice@example.com,alice,secret,\"line one, line two\",,1,2,Personal\n",
        )
        .unwrap();

        let entries = import_proton_csv(&path).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].name, "Mail");
        assert_eq!(entries[0].email, "alice@example.com");
        assert_eq!(entries[0].password, "secret");
        assert_eq!(entries[0].note, "line one, line two");
        assert_eq!(entries[0].vault, "Personal");
    }

    #[test]
    fn export_does_not_replace_an_existing_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("out.csv");
        fs::write(&path, b"preserve existing file").unwrap();
        let vault = Vault::default();

        assert!(export_proton_csv(&path, &vault).is_err());
        assert_eq!(fs::read(path).unwrap(), b"preserve existing file");
    }

    #[test]
    fn exports_proton_pass_header_and_secrets() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("out.csv");
        let mut vault = Vault::default();
        vault.entries.push(Entry::new_login(
            "Mail".into(),
            "https://mail.example".into(),
            "alice".into(),
            "secret".into(),
        ));
        export_proton_csv(&path, &vault).unwrap();
        let mut reader = ReaderBuilder::new().from_path(path).unwrap();
        assert_eq!(
            reader.headers().unwrap().iter().collect::<Vec<_>>(),
            HEADERS
        );
        let row = reader.records().next().unwrap().unwrap();
        assert_eq!(&row[6], "secret");
    }
}
