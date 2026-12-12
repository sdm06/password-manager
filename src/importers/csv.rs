use super::{check_file_size, ImportFormat};
use crate::vault::Entry;
use ::csv::{ReaderBuilder, StringRecord};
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
    let names: Vec<String> = headers.iter().map(normalize).collect();
    let has = |name: &str| names.iter().any(|candidate| candidate == name);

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
    let indexes = HeaderIndexes::new(&headers);
    if indexes.get(&["name", "title", "account"]).is_none()
        && indexes.get(&["password", "loginpassword"]).is_none()
    {
        bail!("CSV has no recognizable name/title or password column");
    }

    let mut entries = Vec::new();
    for (row_index, result) in reader.records().enumerate() {
        let row = result.with_context(|| format!("invalid CSV record at row {}", row_index + 2))?;
        if row.iter().all(str::is_empty) {
            continue;
        }
        let get = |names: &[&str]| indexes.value(&row, names);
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
        let bitwarden_fields = get(&["fields"]).trim();
        if !bitwarden_fields.is_empty() {
            if !entry.note.is_empty() {
                entry.note.push_str("\n\n");
            }
            entry.note.push_str("Imported custom fields: ");
            entry.note.push_str(bitwarden_fields);
        }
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

fn normalize(value: &str) -> String {
    value
        .trim()
        .chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

struct HeaderIndexes {
    headers: Vec<String>,
}

impl HeaderIndexes {
    fn new(headers: &StringRecord) -> Self {
        Self {
            headers: headers.iter().map(normalize).collect(),
        }
    }

    fn get(&self, names: &[&str]) -> Option<usize> {
        self.headers
            .iter()
            .position(|header| names.iter().any(|name| header == &normalize(name)))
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

    fn import(text: &str) -> Vec<Entry> {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("import.csv");
        std::fs::write(&path, text).unwrap();
        import_generic_csv(&path).unwrap()
    }

    #[test]
    fn imports_bitwarden_csv() {
        let entries = import(
            "folder,favorite,type,name,notes,fields,reprompt,login_uri,login_username,login_password,login_totp\nWork,0,login,GitHub,dev account,,0,https://github.com,alice,secret,otpauth://totp/x\n",
        );
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].name, "GitHub");
        assert_eq!(entries[0].username, "alice");
        assert_eq!(entries[0].password, "secret");
        assert_eq!(entries[0].url, "https://github.com");
        assert_eq!(entries[0].vault, "Work");
        assert_eq!(entries[0].totp, "otpauth://totp/x");
    }

    #[test]
    fn imports_lastpass_csv() {
        let entries = import(
            "url,username,password,totp,extra,name,grouping,fav\nhttps://mail.example,alice,secret,,note,Mail,Personal,0\n",
        );
        assert_eq!(entries[0].name, "Mail");
        assert_eq!(entries[0].note, "note");
        assert_eq!(entries[0].vault, "Personal");
    }

    #[test]
    fn imports_chrome_csv() {
        let entries = import(
            "name,url,username,password,note\nExample,https://example.test,alice,secret,a note\n",
        );
        assert_eq!(entries[0].name, "Example");
        assert_eq!(entries[0].note, "a note");
    }

    #[test]
    fn imports_keepass_csv_headers() {
        let entries = import(
            "Account,Login Name,Password,Web Site,Comments\nExample,alice,secret,https://example.test,note\n",
        );
        assert_eq!(entries[0].name, "Example");
        assert_eq!(entries[0].username, "alice");
        assert_eq!(entries[0].url, "https://example.test");
        assert_eq!(entries[0].note, "note");
    }

    #[test]
    fn imports_one_password_csv_headers() {
        let entries = import(
            "Title,Url,Username,Password,OTPAuth,Favorite,Archived,Tags,Notes\nExample,https://example.test,alice,secret,otpauth://totp/x,false,false,Work,note\n",
        );
        assert_eq!(entries[0].name, "Example");
        assert_eq!(entries[0].totp, "otpauth://totp/x");
        assert_eq!(entries[0].vault, "Work");
        assert_eq!(entries[0].note, "note");
    }

    #[test]
    fn detects_proton_pass_csv() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("proton.csv");
        std::fs::write(
            &path,
            "type,name,url,autofillUrls,email,username,password,note,totp,createTime,modifyTime,vault\nlogin,Mail,https://mail.example,,alice@example.com,alice,secret,,,1,2,Personal\n",
        )
        .unwrap();
        assert_eq!(
            detect_csv_format(&path).unwrap(),
            ImportFormat::ProtonPassCsv
        );
    }

    #[test]
    fn detects_generic_csv() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("chrome.csv");
        std::fs::write(
            &path,
            "name,url,username,password,note\nExample,https://example.test,alice,secret,note\n",
        )
        .unwrap();
        assert_eq!(detect_csv_format(&path).unwrap(), ImportFormat::GenericCsv);
    }

    #[test]
    fn skips_empty_rows_and_uses_fallbacks() {
        let entries =
            import("name,url,username,password\n,,,\n,https://example.test,alice,secret\n");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].name, "https://example.test");
    }
}
