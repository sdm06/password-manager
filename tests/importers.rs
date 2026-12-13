//! Importers: CSV variants, KeePass XML/KDBX, 1Password JSON/1PUX, and the
//! Proton Pass CSV exporter.

use pm::importers::{self, csv, keepass, one_password, pass, proton_csv, ImportFormat};
use pm::vault::{Entry, Vault};
use std::{fs, path::Path};

fn import_csv(text: &str) -> Vec<Entry> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("import.csv");
    fs::write(&path, text).unwrap();
    csv::import_generic_csv(&path).unwrap()
}

fn write_csv(name: &str, text: &str) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(name);
    fs::write(&path, text).unwrap();
    (dir, path)
}

#[test]
fn imports_bitwarden_csv() {
    let entries = import_csv(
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
    let entries = import_csv(
        "url,username,password,totp,extra,name,grouping,fav\nhttps://mail.example,alice,secret,,note,Mail,Personal,0\n",
    );
    assert_eq!(entries[0].name, "Mail");
    assert_eq!(entries[0].note, "note");
    assert_eq!(entries[0].vault, "Personal");
}

#[test]
fn imports_chrome_csv() {
    let entries = import_csv(
        "name,url,username,password,note\nExample,https://example.test,alice,secret,a note\n",
    );
    assert_eq!(entries[0].name, "Example");
    assert_eq!(entries[0].note, "a note");
}

#[test]
fn imports_keepass_csv_headers() {
    let entries = import_csv(
        "Account,Login Name,Password,Web Site,Comments\nExample,alice,secret,https://example.test,note\n",
    );
    assert_eq!(entries[0].name, "Example");
    assert_eq!(entries[0].username, "alice");
    assert_eq!(entries[0].url, "https://example.test");
    assert_eq!(entries[0].note, "note");
}

#[test]
fn imports_one_password_csv_headers() {
    let entries = import_csv(
        "Title,Url,Username,Password,OTPAuth,Favorite,Archived,Tags,Notes\nExample,https://example.test,alice,secret,otpauth://totp/x,false,false,Work,note\n",
    );
    assert_eq!(entries[0].name, "Example");
    assert_eq!(entries[0].totp, "otpauth://totp/x");
    assert_eq!(entries[0].vault, "Work");
    assert_eq!(entries[0].note, "note");
}

#[test]
fn detects_proton_pass_csv() {
    let (_dir, path) = write_csv(
        "proton.csv",
        "type,name,url,autofillUrls,email,username,password,note,totp,createTime,modifyTime,vault\nlogin,Mail,https://mail.example,,alice@example.com,alice,secret,,,1,2,Personal\n",
    );
    assert_eq!(
        csv::detect_csv_format(&path).unwrap(),
        ImportFormat::ProtonPassCsv
    );
    assert_eq!(
        importers::detect_format(&path).unwrap(),
        ImportFormat::ProtonPassCsv
    );
}

#[test]
fn detects_generic_csv() {
    let (_dir, path) = write_csv(
        "chrome.csv",
        "name,url,username,password,note\nExample,https://example.test,alice,secret,note\n",
    );
    assert_eq!(
        csv::detect_csv_format(&path).unwrap(),
        ImportFormat::GenericCsv
    );
}

#[test]
fn skips_empty_rows_and_uses_fallbacks() {
    let entries =
        import_csv("name,url,username,password\n,,,\n,https://example.test,alice,secret\n");
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].name, "https://example.test");
}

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
    let (_dir, path) = write_csv("keepass.xml", xml);

    let (entries, warnings) = keepass::import_xml(&path).unwrap();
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
    let (_dir, path) = write_csv("keepass.xml", "<not-keepass/>");
    assert!(keepass::import_xml(&path).is_err());
}

#[test]
fn imports_keepass_kdbx_database() {
    use ::keepass::db::fields;
    use ::keepass::{Database, DatabaseKey};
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

    let (entries, warnings) = keepass::import_kdbx(&path, Some("database-password"), None).unwrap();
    assert!(warnings.is_empty());
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].name, "Example");
    assert_eq!(entries[0].username, "alice");
    assert_eq!(entries[0].password, "secret");
    assert_eq!(entries[0].url, "https://example.test");
    assert_eq!(entries[0].vault, "Work");
    assert_eq!(entries[0].note, "a note");

    assert!(keepass::import_kdbx(&path, Some("wrong-password"), None).is_err());
    assert!(keepass::import_kdbx(&path, None, None).is_err());
}

#[test]
fn parses_pass_entry_metadata() {
    let entry = pass::parse_entry(
        "secret\nusername: alice\nemail: alice@example.test\nurl: https://example.test\notpauth://totp/example?secret=ABC\nnotes: first line\nsecond line\n",
        Path::new("/store"),
        Path::new("/store/Work/Example.gpg"),
    );
    assert_eq!(entry.name, "Work / Example");
    assert_eq!(entry.password, "secret");
    assert_eq!(entry.username, "alice");
    assert_eq!(entry.email, "alice@example.test");
    assert_eq!(entry.url, "https://example.test");
    assert!(entry.totp.starts_with("otpauth://"));
    assert!(entry.note.contains("first line"));
    assert!(entry.note.contains("second line"));
}

#[test]
fn uses_a_readable_name_for_top_level_pass_entries() {
    let entry = pass::parse_entry(
        "secret\n",
        Path::new("/store"),
        Path::new("/store/Example.gpg"),
    );
    assert_eq!(entry.name, "Example");
    assert_eq!(entry.vault, "pass");
}

const SAMPLE_1PASSWORD: &str = r#"{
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
    let (_dir, path) = write_csv("export.data.json", SAMPLE_1PASSWORD);

    let (entries, warnings) = one_password::import_json(&path).unwrap();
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
    write_test_1pux(&path, SAMPLE_1PASSWORD);

    let (entries, _) = one_password::import_1pux(&path).unwrap();
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].name, "Example");
}

#[test]
fn rejects_invalid_1pux() {
    let (_dir, path) = write_csv("bad.1pux", "not a zip");
    assert!(one_password::import_1pux(&path).is_err());
}

#[test]
fn imports_proton_pass_csv_with_quoted_fields() {
    let (_dir, path) = write_csv(
        "proton.csv",
        "type,name,url,autofillUrls,email,username,password,note,totp,createTime,modifyTime,vault\nlogin,Mail,https://mail.example,\"[{\"\"url\"\":\"\"https://mail.example\"\",\"\"mode\"\":0}]\",alice@example.com,alice,secret,\"line one, line two\",,1,2,Personal\n",
    );

    let entries = proton_csv::import_proton_csv(&path).unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].name, "Mail");
    assert_eq!(entries[0].email, "alice@example.com");
    assert_eq!(entries[0].password, "secret");
    assert_eq!(entries[0].note, "line one, line two");
    assert_eq!(entries[0].vault, "Personal");
}

#[test]
fn export_does_not_replace_an_existing_file() {
    let (_dir, path) = write_csv("out.csv", "preserve existing file");
    let vault = Vault::default();

    assert!(proton_csv::export_proton_csv(&path, &vault).is_err());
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
    proton_csv::export_proton_csv(&path, &vault).unwrap();
    let mut reader = csv_reader(&path);
    assert_eq!(
        reader.headers().unwrap().iter().collect::<Vec<_>>(),
        [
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
        ]
    );
    let row = reader.records().next().unwrap().unwrap();
    assert_eq!(&row[6], "secret");
}

fn csv_reader(path: &Path) -> ::csv::Reader<fs::File> {
    ::csv::Reader::from_path(path).unwrap()
}

fn write_test_1pux(path: &Path, data: &str) {
    use std::io::Write;

    let file = fs::File::create(path).unwrap();
    let mut writer = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    writer.start_file("export.data", options).unwrap();
    writer.write_all(data.as_bytes()).unwrap();
    writer.finish().unwrap();
}
