//! Vault data model and the operations that do not touch the filesystem.

use serde::{Deserialize, Serialize};
use std::fmt;
use zeroize::Zeroize;

/// The decrypted contents of a vault. This is what gets serialized before
/// encryption and never touches the disk in plaintext.
#[derive(Default, Serialize, Deserialize)]
pub struct Vault {
    pub entries: Vec<Entry>,
}

impl Vault {
    /// Look an entry up by its stable identifier.
    pub fn find(&self, id: &str) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.id == id)
    }

    /// Look an entry up by identifier for in-place editing.
    pub fn find_mut(&mut self, id: &str) -> Option<&mut Entry> {
        self.entries.iter_mut().find(|entry| entry.id == id)
    }

    /// Remove an entry by identifier, returning it when it existed.
    pub fn remove(&mut self, id: &str) -> Option<Entry> {
        let index = self.entries.iter().position(|entry| entry.id == id)?;
        Some(self.entries.remove(index))
    }

    /// Entries whose title, username, URL, or email contains `query`,
    /// case-insensitively. An empty query returns every entry.
    pub fn search<'a>(&'a self, query: &str) -> impl Iterator<Item = &'a Entry> + 'a {
        let needle = query.trim().to_lowercase();
        self.entries
            .iter()
            .filter(move |entry| needle.is_empty() || entry.matches(&needle))
    }
}

impl Extend<Entry> for Vault {
    fn extend<T: IntoIterator<Item = Entry>>(&mut self, entries: T) {
        self.entries.extend(entries);
    }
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

    /// Whether the entry's searchable fields contain an already-lowercased
    /// needle.
    fn matches(&self, needle: &str) -> bool {
        [&self.name, &self.username, &self.url, &self.email]
            .into_iter()
            .any(|field| field.to_lowercase().contains(needle))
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

fn now_unix_seconds() -> String {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs().to_string())
        .unwrap_or_default()
}
