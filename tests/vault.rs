//! Public behavior of the encrypted vault: round trips, metadata inspection,
//! and safe handling of damaged files.

use pm::vault::{self, Entry, Vault};
use std::{
    fs::{self, OpenOptions},
    io::{Seek, SeekFrom},
    path::Path,
};

fn test_vault() -> Vault {
    let mut vault = Vault::default();
    vault.entries.push(Entry::new_login(
        "example".to_owned(),
        "https://example.test".to_owned(),
        "alice".to_owned(),
        "correct horse battery staple".to_owned(),
    ));
    vault
}

fn read_json(path: &Path) -> serde_json::Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

#[test]
fn vault_round_trips_and_rejects_wrong_password() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("vault.pm");
    let vault = test_vault();

    vault::save(&path, &vault, "test master password").unwrap();
    assert_eq!(read_json(&path)["version"], vault::CURRENT_VERSION);
    let loaded = vault::load(&path, "test master password").unwrap();
    assert_eq!(loaded.entries.len(), 1);
    assert_eq!(loaded.entries[0].password, "correct horse battery staple");
    assert!(vault::load(&path, "wrong password").is_err());
}

#[test]
fn inspect_reports_metadata_without_the_password() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("vault.pm");
    vault::save(&path, &test_vault(), "test master password").unwrap();

    let metadata = vault::inspect(&path).unwrap();
    assert_eq!(metadata.format, "pm-vault");
    assert_eq!(metadata.version, vault::CURRENT_VERSION);
    assert_eq!(metadata.kdf_name, "argon2id");
    assert_eq!(metadata.salt_bytes, 16);
    assert_eq!(metadata.nonce_bytes, 24);
    assert!(metadata.ciphertext_bytes > 16);
    assert!(metadata.file_bytes > 0);
}

#[test]
fn create_does_not_replace_an_existing_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("vault.pm");
    fs::write(&path, b"keep this file").unwrap();

    assert!(vault::create(&path, "test master password").is_err());
    assert_eq!(fs::read(path).unwrap(), b"keep this file");
}

#[test]
fn rejects_truncated_and_malformed_files() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("vault.pm");
    let password = "test master password";

    fs::write(&path, b"").unwrap();
    assert!(vault::load(&path, password).is_err());
    fs::write(&path, b"{").unwrap();
    assert!(vault::load(&path, password).is_err());
    fs::write(&path, b"not json at all").unwrap();
    assert!(vault::load(&path, password).is_err());

    vault::save(&path, &test_vault(), password).unwrap();
    let length = fs::metadata(&path).unwrap().len();
    let mut file = OpenOptions::new().write(true).open(&path).unwrap();
    file.set_len(length / 2).unwrap();
    file.seek(SeekFrom::Start(0)).unwrap();
    assert!(vault::load(&path, password).is_err());
}

#[test]
fn search_matches_key_fields_and_empty_queries_return_everything() {
    let vault = test_vault();
    assert_eq!(vault.search("").count(), 1);
    assert_eq!(vault.search("exam").count(), 1);
    assert_eq!(vault.search("alice").count(), 1);
    assert_eq!(vault.search("EXAMPLE.TEST").count(), 1);
    assert_eq!(vault.search("github").count(), 0);
}

#[test]
fn debug_output_redacts_secrets() {
    let entry = test_vault().entries.remove(0);
    let rendered = format!("{entry:?}");
    assert!(rendered.contains("example"));
    assert!(!rendered.contains("correct horse battery staple"));
    assert!(!rendered.contains("alice"));
    assert!(rendered.contains("<redacted>"));
}

#[test]
fn vault_helpers_find_remove_and_extend_entries() {
    let mut vault = Vault::default();
    vault.extend(test_vault().entries);
    let id = vault.entries[0].id.clone();

    assert!(vault.find(&id).is_some());
    assert_eq!(vault.find_mut(&id).unwrap().name, "example");
    assert_eq!(vault.remove(&id).unwrap().name, "example");
    assert!(vault.entries.is_empty());
    assert!(vault.remove(&id).is_none());
}
