use super::read_to_string_limited;
use crate::vault::Entry;
use anyhow::{anyhow, bail, Context, Result};
use keepass::{db::GroupRef, Database, DatabaseKey};
use std::{fs::File, path::Path};

const STANDARD_FIELDS: [&str; 6] = ["Title", "UserName", "Password", "URL", "Notes", "otp"];

pub fn import_kdbx(
    path: &Path,
    password: Option<&str>,
    keyfile: Option<&Path>,
) -> Result<(Vec<Entry>, Vec<String>)> {
    if password.is_none() && keyfile.is_none() {
        bail!("KeePass import needs a database password and/or a key file");
    }
    let bytes = super::read_limited(path)?;
    let mut reader = bytes.as_slice();

    let mut key = DatabaseKey::new();
    if let Some(password) = password {
        key = key.with_password(password);
    }
    if let Some(keyfile) = keyfile {
        let mut file =
            File::open(keyfile).with_context(|| format!("cannot open {}", keyfile.display()))?;
        key = key
            .with_keyfile(&mut file)
            .with_context(|| format!("cannot read key file {}", keyfile.display()))?;
    }

    let database = Database::open(&mut reader, key)
        .map_err(|error| anyhow!("cannot open KeePass database: {error}"))?;
    let mut entries = Vec::new();
    let mut warnings = Vec::new();
    let recycle_id = database.recycle_bin().map(|group| group.id());
    let mut path = Vec::new();
    walk_group(
        &database.root(),
        &mut path,
        recycle_id,
        &mut entries,
        &mut warnings,
    );
    if entries.is_empty() {
        warnings.push("KeePass database contained no importable entries".to_owned());
    }
    Ok((entries, warnings))
}

fn walk_group(
    group: &GroupRef<'_>,
    path: &mut Vec<String>,
    recycle_id: Option<keepass::db::GroupId>,
    entries: &mut Vec<Entry>,
    warnings: &mut Vec<String>,
) {
    if recycle_id.is_some_and(|recycle| recycle == group.id()) {
        warnings.push("Skipped the KeePass recycle bin".to_owned());
        return;
    }
    let group_name = group.name.trim();
    if !group_name.is_empty() {
        path.push(group_name.to_owned());
    }
    for entry in group.entries() {
        entries.push(convert_entry(&entry, path));
    }
    for child in group.groups() {
        walk_group(&child, path, recycle_id, entries, warnings);
    }
    if !group_name.is_empty() {
        path.pop();
    }
}

fn convert_entry(entry_ref: &keepass::db::EntryRef<'_>, path: &[String]) -> Entry {
    let title = entry_ref
        .get_title()
        .unwrap_or("Untitled")
        .trim()
        .to_owned();
    let username = entry_ref.get_username().unwrap_or_default().to_owned();
    let password = entry_ref.get_password().unwrap_or_default().to_owned();
    let url = entry_ref.get_url().unwrap_or_default().to_owned();
    let note = entry_ref.get("Notes").unwrap_or_default().to_owned();
    let totp = entry_ref.get_raw_otp_value().unwrap_or_default().to_owned();

    let mut entry = Entry::new_login(title, url, username, password);
    entry.note = note;
    entry.totp = totp;
    entry.vault = path
        .iter()
        .rev()
        .find(|part| !part.is_empty())
        .cloned()
        .unwrap_or_else(|| "KeePass".to_owned());

    let mut custom: Vec<(String, String)> = entry_ref
        .fields
        .iter()
        .filter(|(key, _)| !STANDARD_FIELDS.contains(&key.as_str()))
        .map(|(key, value)| (key.clone(), value.as_str().to_owned()))
        .collect();
    custom.sort_by(|left, right| left.0.cmp(&right.0));
    for (key, value) in custom {
        if value.is_empty() {
            continue;
        }
        if !entry.note.is_empty() {
            entry.note.push('\n');
        }
        entry.note.push_str(&key);
        entry.note.push_str(": ");
        entry.note.push_str(&value);
    }
    entry
}

pub fn import_xml(path: &Path) -> Result<(Vec<Entry>, Vec<String>)> {
    let text = read_to_string_limited(path)?;
    let document = roxmltree::Document::parse(&text).context("KeePass XML is not valid XML")?;
    let root = document
        .descendants()
        .find(|node| node.has_tag_name("KeePassFile"))
        .context("KeePass XML is missing KeePassFile")?;
    let root_group = root
        .descendants()
        .find(|node| node.has_tag_name("Root"))
        .and_then(|node| node.children().find(|child| child.has_tag_name("Group")))
        .context("KeePass XML is missing its root group")?;

    let mut entries = Vec::new();
    let mut warnings = Vec::new();
    let mut path = Vec::new();
    walk_xml_group(root_group, &mut path, &mut entries, &mut warnings);
    if entries.is_empty() {
        warnings.push("KeePass XML contained no importable entries".to_owned());
    }
    Ok((entries, warnings))
}

fn walk_xml_group(
    node: roxmltree::Node<'_, '_>,
    path: &mut Vec<String>,
    entries: &mut Vec<Entry>,
    warnings: &mut Vec<String>,
) {
    let group_name = child_text(node, "Name");
    if !group_name.trim().is_empty() {
        path.push(group_name.trim().to_owned());
    }

    for entry_node in node.children().filter(|child| child.has_tag_name("Entry")) {
        let mut fields = std::collections::HashMap::new();
        for string_node in entry_node
            .children()
            .filter(|child| child.has_tag_name("String"))
        {
            let key = child_text(string_node, "Key");
            let value_node = string_node
                .children()
                .find(|child| child.has_tag_name("Value"));
            let Some(value_node) = value_node else {
                continue;
            };
            if value_node
                .attribute("Protected")
                .is_some_and(|value| value.eq_ignore_ascii_case("true"))
            {
                warnings.push(format!(
                    "Skipped protected KeePass XML field {key:?}; decrypt the database instead"
                ));
                continue;
            }
            fields.insert(key, value_node.text().unwrap_or_default().to_owned());
        }

        let title = fields
            .remove("Title")
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| "Untitled".to_owned());
        let username = fields.remove("UserName").unwrap_or_default();
        let password = fields.remove("Password").unwrap_or_default();
        let url = fields.remove("URL").unwrap_or_default();
        let note = fields.remove("Notes").unwrap_or_default();
        let totp = fields
            .remove("otp")
            .or_else(|| fields.remove("TOTP"))
            .unwrap_or_default();

        let mut entry = Entry::new_login(title, url, username, password);
        entry.note = note;
        entry.totp = totp;
        entry.vault = path
            .iter()
            .rev()
            .find(|part| !part.is_empty())
            .cloned()
            .unwrap_or_else(|| "KeePass".to_owned());

        let mut custom: Vec<(String, String)> = fields.into_iter().collect();
        custom.sort_by(|left, right| left.0.cmp(&right.0));
        for (key, value) in custom {
            if value.trim().is_empty() {
                continue;
            }
            if !entry.note.is_empty() {
                entry.note.push('\n');
            }
            entry.note.push_str(&key);
            entry.note.push_str(": ");
            entry.note.push_str(&value);
        }
        entries.push(entry);
    }

    for group_node in node.children().filter(|child| child.has_tag_name("Group")) {
        walk_xml_group(group_node, path, entries, warnings);
    }

    if !group_name.trim().is_empty() {
        path.pop();
    }
}

fn child_text(node: roxmltree::Node<'_, '_>, name: &str) -> String {
    node.children()
        .find(|child| child.has_tag_name(name))
        .and_then(|child| child.text())
        .unwrap_or_default()
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imports_keepass_xml_export() {
        let xml = r#"<?xml version="1.0" encoding="utf-8"?>
<KeePassFile>
  <Root>
    <Group>
      <Name>Root</Name>
      <Group>
        <Name>Work</Name>
        <Entry>
          <String><Key>Title</Key><Value>Example</Value></String>
          <String><Key>UserName</Key><Value>alice</Value></String>
          <String><Key>Password</Key><Value>secret</Value></String>
          <String><Key>URL</Key><Value>https://example.test</Value></String>
          <String><Key>Notes</Key><Value>a note</Value></String>
          <String><Key>otp</Key><Value>otpauth://totp/x</Value></String>
          <String><Key>Custom</Key><Value>custom value</Value></String>
        </Entry>
      </Group>
    </Group>
  </Root>
</KeePassFile>
"#;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("keepass.xml");
        std::fs::write(&path, xml).unwrap();

        let (entries, warnings) = import_xml(&path).unwrap();
        assert!(warnings.is_empty());
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].name, "Example");
        assert_eq!(entries[0].username, "alice");
        assert_eq!(entries[0].password, "secret");
        assert_eq!(entries[0].vault, "Work");
        assert!(entries[0].note.contains("a note"));
        assert!(entries[0].note.contains("Custom: custom value"));
    }

    #[test]
    fn rejects_invalid_keepass_xml() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("keepass.xml");
        std::fs::write(&path, "<not-keepass/>").unwrap();
        assert!(import_xml(&path).is_err());
    }

    #[test]
    fn imports_keepass_kdbx_database() {
        use keepass::db::fields;
        use std::fs::File;

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("keepass.kdbx");
        let mut database = Database::new();
        {
            let mut root = database.root_mut();
            let mut group = root.add_group();
            group.name = "Work".to_owned();
            let mut entry = group.add_entry();
            entry.set_unprotected(fields::TITLE, "Example");
            entry.set_unprotected(fields::USERNAME, "alice");
            entry.set_protected(fields::PASSWORD, "secret");
            entry.set_unprotected(fields::URL, "https://example.test");
            entry.set_unprotected(fields::NOTES, "a note");
        }
        let mut file = File::create(&path).unwrap();
        database
            .save(
                &mut file,
                DatabaseKey::new().with_password("database-password"),
            )
            .unwrap();
        drop(file);

        let (entries, warnings) = import_kdbx(&path, Some("database-password"), None).unwrap();
        assert!(warnings.is_empty());
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].name, "Example");
        assert_eq!(entries[0].username, "alice");
        assert_eq!(entries[0].password, "secret");
        assert_eq!(entries[0].url, "https://example.test");
        assert_eq!(entries[0].vault, "Work");
        assert_eq!(entries[0].note, "a note");

        assert!(import_kdbx(&path, Some("wrong-password"), None).is_err());
        assert!(import_kdbx(&path, None, None).is_err());
    }
}
