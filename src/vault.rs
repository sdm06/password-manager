use anyhow::{anyhow, bail, Context, Result};
use argon2::{Algorithm, Argon2, Params, Version};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use chacha20poly1305::{
    aead::{Aead, KeyInit, Payload},
    XChaCha20Poly1305, XNonce,
};
use directories::ProjectDirs;
use rand::{rngs::OsRng, RngCore};
use serde::{Deserialize, Serialize};
use std::{
    fmt,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
};
use zeroize::{Zeroize, Zeroizing};

const FORMAT: &str = "pm-vault";
/// Version 1 used a static associated-data value and did not authenticate the
/// public envelope header. Version 2 authenticates the header as AEAD data.
const VERSION_LEGACY: u32 = 1;
const VERSION: u32 = 2;
/// Current on-disk envelope version. Older files are loaded and upgraded on
/// the next save.
pub const CURRENT_VERSION: u32 = VERSION;
const AAD_V1: &[u8] = b"pm-vault:v1";
const KEY_BYTES: usize = 32;
const SALT_BYTES: usize = 16;
const NONCE_BYTES: usize = 24;
#[cfg_attr(test, allow(dead_code))]
const ARGON_MEMORY_KIB: u32 = 64 * 1024;
#[cfg_attr(test, allow(dead_code))]
const ARGON_ITERATIONS: u32 = 3;
const ARGON_LANES: u32 = 1;
const MIN_KDF_MEMORY_KIB: u32 = 19 * 1024;
const MAX_KDF_MEMORY_KIB: u32 = 256 * 1024;
const MAX_KDF_ITERATIONS: u32 = 10;
const MAX_KDF_LANES: u32 = 16;
const MAX_VAULT_BYTES: u64 = 128 * 1024 * 1024;

// Keep unit tests fast while leaving the production KDF parameters unchanged.
#[cfg(not(test))]
const TEST_KDF_MEMORY_KIB: u32 = ARGON_MEMORY_KIB;
#[cfg(not(test))]
const TEST_KDF_ITERATIONS: u32 = ARGON_ITERATIONS;
#[cfg(test)]
const TEST_KDF_MEMORY_KIB: u32 = MIN_KDF_MEMORY_KIB;
#[cfg(test)]
const TEST_KDF_ITERATIONS: u32 = 1;

#[derive(Default, Serialize, Deserialize)]
pub struct Vault {
    pub entries: Vec<Entry>,
}

impl fmt::Debug for Vault {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Vault")
            .field(
                "entries",
                &format_args!("{} entry/entries", self.entries.len()),
            )
            .finish()
    }
}

#[derive(Default, Serialize, Deserialize)]
pub struct Entry {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub name: String,
    pub url: String,
    #[serde(rename = "autofillUrls")]
    pub autofill_urls: String,
    pub email: String,
    pub username: String,
    pub password: String,
    pub note: String,
    pub totp: String,
    #[serde(rename = "createTime")]
    pub create_time: String,
    #[serde(rename = "modifyTime")]
    pub modify_time: String,
    pub vault: String,
}

impl fmt::Debug for Entry {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Secrets and personally identifying fields must never appear through
        // Debug formatting, including accidental `dbg!` calls or panic logs.
        formatter
            .debug_struct("Entry")
            .field("id", &self.id)
            .field("kind", &self.kind)
            .field("name", &self.name)
            .field("url", &self.url)
            .field("autofill_urls", &"<redacted>")
            .field("email", &"<redacted>")
            .field("username", &"<redacted>")
            .field("password", &"<redacted>")
            .field("note", &"<redacted>")
            .field("totp", &"<redacted>")
            .field("create_time", &self.create_time)
            .field("modify_time", &self.modify_time)
            .field("vault", &self.vault)
            .finish()
    }
}

impl Entry {
    pub fn new_login(name: String, url: String, username: String, password: String) -> Self {
        let now = now_unix_seconds();
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            kind: "login".to_owned(),
            name,
            url,
            autofill_urls: String::new(),
            email: String::new(),
            username,
            password,
            note: String::new(),
            totp: String::new(),
            create_time: now.clone(),
            modify_time: now,
            vault: "Personal".to_owned(),
        }
    }

    /// Mark the entry as modified. Call this after changing any user-visible
    /// field so exports and future sync can reason about updates.
    pub fn touch(&mut self) {
        self.modify_time = now_unix_seconds();
    }
}

impl Drop for Entry {
    fn drop(&mut self) {
        self.password.zeroize();
        self.totp.zeroize();
        self.note.zeroize();
        self.username.zeroize();
        self.email.zeroize();
        self.url.zeroize();
        self.autofill_urls.zeroize();
    }
}

#[derive(Serialize, Deserialize)]
struct Envelope {
    format: String,
    version: u32,
    kdf: KdfHeader,
    salt: String,
    nonce: String,
    ciphertext: String,
}

#[derive(Serialize, Deserialize)]
struct KdfHeader {
    name: String,
    memory_kib: u32,
    iterations: u32,
    lanes: u32,
}

/// Public, non-secret metadata about a vault file. This is used by the audit
/// command and never exposes the encrypted payload.
#[derive(Debug, Clone)]
pub struct VaultMetadata {
    pub format: String,
    pub version: u32,
    pub kdf_name: String,
    pub kdf_memory_kib: u32,
    pub kdf_iterations: u32,
    pub kdf_lanes: u32,
    pub salt_bytes: usize,
    pub nonce_bytes: usize,
    pub ciphertext_bytes: usize,
    pub file_bytes: u64,
    pub unix_mode: Option<u32>,
    pub permissions_restricted: Option<bool>,
}

pub fn default_vault_path() -> PathBuf {
    ProjectDirs::from("org", "local", "pm")
        .map(|dirs| dirs.data_dir().join("vault.pm"))
        .unwrap_or_else(|| PathBuf::from("vault.pm"))
}

pub fn create(path: &Path, password: &str) -> Result<()> {
    if path.exists() {
        bail!("vault already exists at {}", path.display());
    }
    save_inner(path, &Vault::default(), password, false)
}

pub fn load(path: &Path, password: &str) -> Result<Vault> {
    let envelope = read_envelope(path)?;
    validate_header(&envelope)?;

    let salt = decode_fixed::<SALT_BYTES>(&envelope.salt, "salt")?;
    let nonce = decode_fixed::<NONCE_BYTES>(&envelope.nonce, "nonce")?;
    let ciphertext = BASE64
        .decode(&envelope.ciphertext)
        .context("vault ciphertext is malformed")?;
    if ciphertext.len() < 16 {
        bail!("vault ciphertext is too short");
    }

    let key = derive_key(password, &salt, &envelope.kdf)?;
    let cipher = XChaCha20Poly1305::new_from_slice(key.as_ref())
        .map_err(|_| anyhow!("could not initialize encryption"))?;
    let aad = associated_data(&envelope)?;
    let plaintext = Zeroizing::new(
        cipher
            .decrypt(
                XNonce::from_slice(&nonce),
                Payload {
                    msg: &ciphertext,
                    aad: &aad,
                },
            )
            .map_err(|_| anyhow!("incorrect master password or damaged vault"))?,
    );
    serde_json::from_slice(plaintext.as_slice()).context("decrypted vault data is invalid")
}

/// Inspect a vault file without decrypting it or asking for the master
/// password. Only format/KDF metadata and encoded lengths are returned.
pub fn inspect(path: &Path) -> Result<VaultMetadata> {
    let file_metadata =
        fs::metadata(path).with_context(|| format!("cannot read vault {}", path.display()))?;
    let envelope = read_envelope(path)?;
    validate_header(&envelope)?;
    let salt = decode_fixed::<SALT_BYTES>(&envelope.salt, "salt")?;
    let nonce = decode_fixed::<NONCE_BYTES>(&envelope.nonce, "nonce")?;
    let ciphertext = BASE64
        .decode(&envelope.ciphertext)
        .context("vault ciphertext is malformed")?;
    #[cfg(unix)]
    let unix_mode = {
        use std::os::unix::fs::PermissionsExt;
        Some(file_metadata.permissions().mode() & 0o777)
    };
    #[cfg(not(unix))]
    let unix_mode = None;
    let permissions_restricted = unix_mode.map(|mode| mode & 0o077 == 0);

    Ok(VaultMetadata {
        format: envelope.format,
        version: envelope.version,
        kdf_name: envelope.kdf.name,
        kdf_memory_kib: envelope.kdf.memory_kib,
        kdf_iterations: envelope.kdf.iterations,
        kdf_lanes: envelope.kdf.lanes,
        salt_bytes: salt.len(),
        nonce_bytes: nonce.len(),
        ciphertext_bytes: ciphertext.len(),
        file_bytes: file_metadata.len(),
        unix_mode,
        permissions_restricted,
    })
}

pub fn save(path: &Path, vault: &Vault, password: &str) -> Result<()> {
    save_inner(path, vault, password, true)
}

fn save_inner(path: &Path, vault: &Vault, password: &str, overwrite: bool) -> Result<()> {
    let mut salt = [0u8; SALT_BYTES];
    let mut nonce = [0u8; NONCE_BYTES];
    OsRng.fill_bytes(&mut salt);
    OsRng.fill_bytes(&mut nonce);

    let kdf = KdfHeader {
        name: "argon2id".to_owned(),
        memory_kib: TEST_KDF_MEMORY_KIB,
        iterations: TEST_KDF_ITERATIONS,
        lanes: ARGON_LANES,
    };
    let key = derive_key(password, &salt, &kdf)?;
    let cipher = XChaCha20Poly1305::new_from_slice(key.as_ref())
        .map_err(|_| anyhow!("could not initialize encryption"))?;
    let plaintext = Zeroizing::new(serde_json::to_vec(vault).context("could not serialize vault")?);

    let mut envelope = Envelope {
        format: FORMAT.to_owned(),
        version: VERSION,
        kdf,
        salt: BASE64.encode(salt),
        nonce: BASE64.encode(nonce),
        ciphertext: String::new(),
    };
    let aad = associated_data(&envelope)?;
    let ciphertext = cipher
        .encrypt(
            XNonce::from_slice(&nonce),
            Payload {
                msg: &plaintext,
                aad: &aad,
            },
        )
        .map_err(|_| anyhow!("could not encrypt vault"))?;
    envelope.ciphertext = BASE64.encode(ciphertext);

    let serialized = serde_json::to_vec(&envelope).context("could not encode vault file")?;
    atomic_write(path, &serialized, overwrite)
}

fn read_envelope(path: &Path) -> Result<Envelope> {
    let metadata =
        fs::metadata(path).with_context(|| format!("cannot read vault {}", path.display()))?;
    if metadata.len() > MAX_VAULT_BYTES {
        bail!("vault file is larger than the supported size limit");
    }
    let file = File::open(path).with_context(|| format!("cannot open vault {}", path.display()))?;
    let mut bytes = Zeroizing::new(Vec::with_capacity(metadata.len() as usize));
    file.take(MAX_VAULT_BYTES + 1)
        .read_to_end(&mut bytes)
        .context("cannot read vault file")?;
    if bytes.len() as u64 > MAX_VAULT_BYTES {
        bail!("vault file is larger than the supported size limit");
    }
    serde_json::from_slice(bytes.as_slice()).context("vault file is invalid or damaged")
}

fn validate_header(envelope: &Envelope) -> Result<()> {
    if envelope.format != FORMAT {
        bail!("unsupported vault format");
    }
    if envelope.version != VERSION && envelope.version != VERSION_LEGACY {
        bail!("unsupported vault version");
    }
    if envelope.kdf.name != "argon2id" {
        bail!("unsupported key derivation function");
    }
    validate_kdf(&envelope.kdf)
}

/// Version 1 used one static AAD value. Version 2 binds the public header
/// fields to the ciphertext, so modifications to the header fail
/// authentication even if they would otherwise leave the key or nonce usable.
fn associated_data(envelope: &Envelope) -> Result<Vec<u8>> {
    match envelope.version {
        VERSION_LEGACY => Ok(AAD_V1.to_vec()),
        VERSION => Ok(header_aad(envelope)),
        _ => bail!("unsupported vault version"),
    }
}

fn header_aad(envelope: &Envelope) -> Vec<u8> {
    let header = format!(
        "pm-vault:v2\nargon2id\n{}\n{}\n{}\n{}\n{}",
        envelope.kdf.memory_kib,
        envelope.kdf.iterations,
        envelope.kdf.lanes,
        envelope.salt,
        envelope.nonce
    );
    header.into_bytes()
}

fn validate_kdf(kdf: &KdfHeader) -> Result<()> {
    // Bound parameters before doing expensive work on potentially hostile files.
    if !(MIN_KDF_MEMORY_KIB..=MAX_KDF_MEMORY_KIB).contains(&kdf.memory_kib)
        || !(1..=MAX_KDF_ITERATIONS).contains(&kdf.iterations)
        || !(1..=MAX_KDF_LANES).contains(&kdf.lanes)
    {
        bail!("vault has unsafe or unsupported key-derivation parameters");
    }
    Ok(())
}

fn derive_key(password: &str, salt: &[u8], kdf: &KdfHeader) -> Result<Zeroizing<[u8; KEY_BYTES]>> {
    validate_kdf(kdf)?;
    let params = Params::new(kdf.memory_kib, kdf.iterations, kdf.lanes, Some(KEY_BYTES))
        .map_err(|error| anyhow!("invalid key-derivation parameters: {error:?}"))?;
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut key = Zeroizing::new([0u8; KEY_BYTES]);
    argon2
        .hash_password_into(password.as_bytes(), salt, key.as_mut())
        .map_err(|error| anyhow!("key derivation failed: {error:?}"))?;
    Ok(key)
}

fn decode_fixed<const N: usize>(value: &str, label: &str) -> Result<[u8; N]> {
    // Reject wrong-length encodings before allocating the decoded buffer.
    let expected = N.div_ceil(3) * 4;
    if value.len() != expected {
        bail!("vault {label} has an invalid length");
    }
    let decoded = BASE64
        .decode(value)
        .with_context(|| format!("vault {label} is malformed"))?;
    decoded
        .try_into()
        .map_err(|_| anyhow!("vault {label} has an invalid length"))
}

fn now_unix_seconds() -> String {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs().to_string())
        .unwrap_or_default()
}

fn atomic_write(path: &Path, contents: &[u8], overwrite: bool) -> Result<()> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent).with_context(|| format!("cannot create {}", parent.display()))?;

    let mut temp =
        tempfile::NamedTempFile::new_in(parent).context("cannot create temporary vault file")?;
    temp.write_all(contents)
        .context("cannot write temporary vault file")?;
    temp.as_file()
        .sync_all()
        .context("cannot sync temporary vault file")?;
    restrict_file_permissions(temp.as_file())?;
    let persisted = if overwrite {
        temp.persist(path).map(|_| ())
    } else {
        temp.persist_noclobber(path).map(|_| ())
    };
    persisted
        .map_err(|error| error.error)
        .with_context(|| format!("cannot atomically write {}", path.display()))?;
    if let Ok(directory) = OpenOptions::new().read(true).open(parent) {
        let _ = directory.sync_all();
    }
    Ok(())
}

#[cfg(unix)]
fn restrict_file_permissions(file: &File) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    file.set_permissions(fs::Permissions::from_mode(0o600))
        .context("cannot restrict vault file permissions")
}

#[cfg(not(unix))]
fn restrict_file_permissions(_file: &File) -> Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Seek, SeekFrom};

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

    #[test]
    fn vault_round_trips_and_rejects_wrong_password() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vault.pm");
        let vault = test_vault();

        save(&path, &vault, "test master password").unwrap();
        assert_eq!(read_json(&path)["version"], VERSION);
        let loaded = load(&path, "test master password").unwrap();
        assert_eq!(loaded.entries.len(), 1);
        assert_eq!(loaded.entries[0].password, "correct horse battery staple");
        assert!(load(&path, "wrong password").is_err());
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

    fn write_legacy_v1(path: &Path, vault: &Vault, password: &str) {
        let mut salt = [0u8; SALT_BYTES];
        let mut nonce = [0u8; NONCE_BYTES];
        OsRng.fill_bytes(&mut salt);
        OsRng.fill_bytes(&mut nonce);
        let kdf = KdfHeader {
            name: "argon2id".to_owned(),
            memory_kib: TEST_KDF_MEMORY_KIB,
            iterations: TEST_KDF_ITERATIONS,
            lanes: ARGON_LANES,
        };
        let key = derive_key(password, &salt, &kdf).unwrap();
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
    fn inspect_reports_metadata_without_the_password() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vault.pm");
        save(&path, &test_vault(), "test master password").unwrap();

        let metadata = inspect(&path).unwrap();
        assert_eq!(metadata.format, FORMAT);
        assert_eq!(metadata.version, VERSION);
        assert_eq!(metadata.kdf_name, "argon2id");
        assert_eq!(metadata.salt_bytes, SALT_BYTES);
        assert_eq!(metadata.nonce_bytes, NONCE_BYTES);
        assert!(metadata.ciphertext_bytes > 16);
        assert!(metadata.file_bytes > 0);
    }

    #[test]
    fn create_does_not_replace_an_existing_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vault.pm");
        fs::write(&path, b"keep this file").unwrap();

        assert!(create(&path, "test master password").is_err());
        assert_eq!(fs::read(path).unwrap(), b"keep this file");
    }

    #[test]
    fn rejects_truncated_and_malformed_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vault.pm");
        let password = "test master password";

        fs::write(&path, b"").unwrap();
        assert!(load(&path, password).is_err());
        fs::write(&path, b"{").unwrap();
        assert!(load(&path, password).is_err());
        fs::write(&path, b"not json at all").unwrap();
        assert!(load(&path, password).is_err());

        save(&path, &test_vault(), password).unwrap();
        let length = fs::metadata(&path).unwrap().len();
        let mut file = OpenOptions::new().write(true).open(&path).unwrap();
        file.set_len(length / 2).unwrap();
        file.seek(SeekFrom::Start(0)).unwrap();
        assert!(load(&path, password).is_err());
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
            assert!(validate_kdf(&kdf).is_err());
        }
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
}
