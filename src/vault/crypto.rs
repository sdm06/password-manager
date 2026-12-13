//! Envelope format, key derivation, and authenticated encryption.
//!
//! The on-disk format is a small JSON envelope holding the public KDF
//! parameters plus a Base64 ciphertext. Only the envelope is ever plaintext;
//! the vault itself is encrypted with XChaCha20-Poly1305 and a key derived from
//! the master password with Argon2id.

use super::model::Vault;
use anyhow::{anyhow, bail, Context, Result};
use argon2::{Algorithm, Argon2, Params, Version};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use chacha20poly1305::{
    aead::{Aead, KeyInit, Payload},
    XChaCha20Poly1305, XNonce,
};
use rand::{rngs::OsRng, RngCore};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

pub(crate) const FORMAT: &str = "pm-vault";
/// Version 1 used a static associated-data value and did not authenticate the
/// public envelope header. Version 2 authenticates the header as AEAD data.
pub(crate) const VERSION_LEGACY: u32 = 1;
pub(crate) const VERSION: u32 = 2;
pub(crate) const AAD_V1: &[u8] = b"pm-vault:v1";

const KEY_BYTES: usize = 32;
pub(crate) const SALT_BYTES: usize = 16;
pub(crate) const NONCE_BYTES: usize = 24;

const ARGON_LANES: u32 = 1;
pub(crate) const MIN_KDF_MEMORY_KIB: u32 = 19 * 1024;
pub(crate) const MAX_KDF_MEMORY_KIB: u32 = 256 * 1024;
pub(crate) const MAX_KDF_ITERATIONS: u32 = 10;
pub(crate) const MAX_KDF_LANES: u32 = 16;

/// Cost of the KDF used for newly written vaults. Unit tests use the minimum
/// accepted values so the suite stays fast without weakening real vaults.
#[cfg(not(test))]
const NEW_VAULT_MEMORY_KIB: u32 = 64 * 1024;
#[cfg(not(test))]
const NEW_VAULT_ITERATIONS: u32 = 3;
#[cfg(test)]
const NEW_VAULT_MEMORY_KIB: u32 = MIN_KDF_MEMORY_KIB;
#[cfg(test)]
const NEW_VAULT_ITERATIONS: u32 = 1;

/// Current on-disk envelope version. Older files are loaded and upgraded on
/// the next save.
pub const CURRENT_VERSION: u32 = VERSION;

#[derive(Serialize, Deserialize)]
pub(crate) struct Envelope {
    pub(crate) format: String,
    pub(crate) version: u32,
    pub(crate) kdf: KdfHeader,
    pub(crate) salt: String,
    pub(crate) nonce: String,
    pub(crate) ciphertext: String,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct KdfHeader {
    pub(crate) name: String,
    pub(crate) memory_kib: u32,
    pub(crate) iterations: u32,
    pub(crate) lanes: u32,
}

/// Public, non-secret metadata decoded from an envelope.
pub(crate) struct EnvelopeMetadata {
    pub(crate) format: String,
    pub(crate) version: u32,
    pub(crate) kdf_name: String,
    pub(crate) kdf_memory_kib: u32,
    pub(crate) kdf_iterations: u32,
    pub(crate) kdf_lanes: u32,
    pub(crate) salt_bytes: usize,
    pub(crate) nonce_bytes: usize,
    pub(crate) ciphertext_bytes: usize,
}

/// Encrypt a vault with the current envelope version and KDF parameters.
pub(crate) fn encrypt(vault: &Vault, password: &str) -> Result<Vec<u8>> {
    let mut salt = [0u8; SALT_BYTES];
    let mut nonce = [0u8; NONCE_BYTES];
    OsRng.fill_bytes(&mut salt);
    OsRng.fill_bytes(&mut nonce);

    let kdf = new_vault_kdf();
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

    serde_json::to_vec(&envelope).context("could not encode vault file")
}

/// Decrypt and deserialize a vault from raw envelope bytes.
pub(crate) fn decrypt(contents: &[u8], password: &str) -> Result<Vault> {
    let envelope: Envelope =
        serde_json::from_slice(contents).context("vault file is invalid or damaged")?;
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

/// Decode the public envelope metadata without asking for the master password.
pub(crate) fn inspect(contents: &[u8]) -> Result<EnvelopeMetadata> {
    let envelope: Envelope =
        serde_json::from_slice(contents).context("vault file is invalid or damaged")?;
    validate_header(&envelope)?;

    let salt = decode_fixed::<SALT_BYTES>(&envelope.salt, "salt")?;
    let nonce = decode_fixed::<NONCE_BYTES>(&envelope.nonce, "nonce")?;
    let ciphertext = BASE64
        .decode(&envelope.ciphertext)
        .context("vault ciphertext is malformed")?;

    Ok(EnvelopeMetadata {
        format: envelope.format,
        version: envelope.version,
        kdf_name: envelope.kdf.name,
        kdf_memory_kib: envelope.kdf.memory_kib,
        kdf_iterations: envelope.kdf.iterations,
        kdf_lanes: envelope.kdf.lanes,
        salt_bytes: salt.len(),
        nonce_bytes: nonce.len(),
        ciphertext_bytes: ciphertext.len(),
    })
}

/// KDF parameters to embed in new vaults.
pub(crate) fn new_vault_kdf() -> KdfHeader {
    KdfHeader {
        name: "argon2id".to_owned(),
        memory_kib: NEW_VAULT_MEMORY_KIB,
        iterations: NEW_VAULT_ITERATIONS,
        lanes: ARGON_LANES,
    }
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

pub(crate) fn validate_kdf(kdf: &KdfHeader) -> Result<()> {
    // Bound parameters before doing expensive work on potentially hostile files.
    if !(MIN_KDF_MEMORY_KIB..=MAX_KDF_MEMORY_KIB).contains(&kdf.memory_kib)
        || !(1..=MAX_KDF_ITERATIONS).contains(&kdf.iterations)
        || !(1..=MAX_KDF_LANES).contains(&kdf.lanes)
    {
        bail!("vault has unsafe or unsupported key-derivation parameters");
    }
    Ok(())
}

pub(crate) fn derive_key(
    password: &str,
    salt: &[u8],
    kdf: &KdfHeader,
) -> Result<Zeroizing<[u8; KEY_BYTES]>> {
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
