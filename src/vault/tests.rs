//! White-box tests for the vault envelope. These need access to the private
//! envelope and KDF types, so they stay inside the crate; the public behavior
//! is covered by `tests/vault.rs`.

use super::{
    crypto::{
        self, new_vault_kdf, Envelope, KdfHeader, AAD_V1, FORMAT, MAX_KDF_ITERATIONS,
        MAX_KDF_LANES, MAX_KDF_MEMORY_KIB, MIN_KDF_MEMORY_KIB, NONCE_BYTES, SALT_BYTES,
        VERSION_LEGACY,
    },
    storage::MAX_VAULT_BYTES,
    *,
};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use chacha20poly1305::{
    aead::{Aead, KeyInit, Payload},
    XChaCha20Poly1305, XNonce,
};
use rand::{rngs::OsRng, RngCore};
use std::{
    fs::{self, File},
    path::Path,
};
use zeroize::Zeroizing;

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

fn write_json(path: &Path, value: &serde_json::Value) {
    fs::write(path, serde_json::to_vec(value).unwrap()).unwrap();
}

fn write_legacy_v1(path: &Path, vault: &Vault, password: &str) {
    let mut salt = [0u8; SALT_BYTES];
    let mut nonce = [0u8; NONCE_BYTES];
    OsRng.fill_bytes(&mut salt);
    OsRng.fill_bytes(&mut nonce);
    let kdf = new_vault_kdf();
    let key = crypto::derive_key(password, &salt, &kdf).unwrap();
    let cipher = XChaCha20Poly1305::new_from_slice(key.as_ref()).unwrap();
    let plaintext = Zeroizing::new(serde_json::to_vec(vault).unwrap());
    let ciphertext = cipher
        .encrypt(
            XNonce::from_slice(&nonce),
            Payload {
                msg: &plaintext,
                aad: AAD_V1,
            },
        )
        .unwrap();
    let envelope = Envelope {
        format: FORMAT.to_owned(),
        version: VERSION_LEGACY,
        kdf,
        salt: BASE64.encode(salt),
        nonce: BASE64.encode(nonce),
        ciphertext: BASE64.encode(ciphertext),
    };
    write_json(path, &serde_json::to_value(envelope).unwrap());
}

#[test]
fn legacy_v1_vault_still_loads() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("vault.pm");
    let vault = test_vault();
    let password = "test master password";
    write_legacy_v1(&path, &vault, password);

    let loaded = load(&path, password).unwrap();
    assert_eq!(loaded.entries[0].password, "correct horse battery staple");
}

#[test]
fn legacy_v1_tampering_is_detected() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("vault.pm");
    let password = "test master password";
    write_legacy_v1(&path, &test_vault(), password);
    let original = read_json(&path);

    for field in ["salt", "nonce", "ciphertext"] {
        let mut tampered = original.clone();
        let value = tampered[field].as_str().unwrap().to_owned();
        let mut bytes = BASE64.decode(value).unwrap();
        bytes[0] ^= 0x01;
        tampered[field] = BASE64.encode(bytes).into();
        write_json(&path, &tampered);
        assert!(load(&path, password).is_err(), "tampered v1 {field} loaded");
    }

    write_json(&path, &original);
    assert!(load(&path, password).is_ok());
}

#[test]
fn tampering_with_header_or_ciphertext_fails() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("vault.pm");
    let password = "test master password";
    save(&path, &test_vault(), password).unwrap();
    let original = read_json(&path);

    for field in ["salt", "nonce", "ciphertext"] {
        let mut tampered = original.clone();
        let value = tampered[field].as_str().unwrap().to_owned();
        let mut bytes = BASE64.decode(value).unwrap();
        bytes[0] ^= 0x01;
        tampered[field] = BASE64.encode(bytes).into();
        write_json(&path, &tampered);
        assert!(load(&path, password).is_err(), "tampered {field} loaded");
    }

    let mut tampered = original.clone();
    tampered["kdf"]["memory_kib"] = serde_json::json!(MIN_KDF_MEMORY_KIB + 1024);
    write_json(&path, &tampered);
    assert!(load(&path, password).is_err());

    let mut tampered = original.clone();
    tampered["version"] = serde_json::json!(VERSION_LEGACY);
    write_json(&path, &tampered);
    assert!(load(&path, password).is_err());

    let mut tampered = original.clone();
    tampered["format"] = serde_json::json!("not-pm-vault");
    write_json(&path, &tampered);
    assert!(load(&path, password).is_err());

    write_json(&path, &original);
    assert!(load(&path, password).is_ok());
}

#[test]
fn random_ciphertext_mutations_fail_without_panicking() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("vault.pm");
    let password = "test master password";
    save(&path, &test_vault(), password).unwrap();
    let original = read_json(&path);
    let ciphertext = BASE64
        .decode(original["ciphertext"].as_str().unwrap())
        .unwrap();

    let mut state = 0x1234_5678_9abc_def0u64;
    for _ in 0..12 {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let index = (state as usize) % ciphertext.len();
        let bit = 1u8 << ((state >> 32) as u8 % 8);
        let mut mutated = ciphertext.clone();
        mutated[index] ^= bit;

        let mut tampered = original.clone();
        tampered["ciphertext"] = BASE64.encode(mutated).into();
        write_json(&path, &tampered);
        assert!(load(&path, password).is_err());
    }
}

#[test]
fn rejects_oversized_files_before_reading_them() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("vault.pm");
    let file = File::create(&path).unwrap();
    file.set_len(MAX_VAULT_BYTES + 1).unwrap();

    assert!(load(&path, "test master password").is_err());
    assert!(inspect(&path).is_err());
}

#[test]
fn rejects_out_of_range_kdf_parameters() {
    for (memory_kib, iterations, lanes) in [
        (u32::MAX, 3, 1),
        (MIN_KDF_MEMORY_KIB - 1, 3, 1),
        (MAX_KDF_MEMORY_KIB + 1, 3, 1),
        (MIN_KDF_MEMORY_KIB, 0, 1),
        (MIN_KDF_MEMORY_KIB, MAX_KDF_ITERATIONS + 1, 1),
        (MIN_KDF_MEMORY_KIB, 3, 0),
        (MIN_KDF_MEMORY_KIB, 3, MAX_KDF_LANES + 1),
    ] {
        let kdf = KdfHeader {
            name: "argon2id".to_owned(),
            memory_kib,
            iterations,
            lanes,
        };
        assert!(crypto::validate_kdf(&kdf).is_err());
    }
}
