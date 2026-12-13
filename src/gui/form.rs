//! Mutable form state for creating and editing entries.

use crate::vault::Entry;
use zeroize::{Zeroize, Zeroizing};

#[derive(Default)]
pub(super) struct EntryForm {
    pub(super) kind: String,
    pub(super) name: String,
    pub(super) url: String,
    pub(super) username: String,
    pub(super) email: String,
    pub(super) password: Zeroizing<String>,
    pub(super) note: String,
    pub(super) totp: String,
}

impl EntryForm {
    pub(super) fn from_entry(entry: &Entry) -> Self {
        Self {
            kind: entry.kind.clone(),
            name: entry.name.clone(),
            url: entry.url.clone(),
            username: entry.username.clone(),
            email: entry.email.clone(),
            password: Zeroizing::new(entry.password.clone()),
            note: entry.note.clone(),
            totp: entry.totp.clone(),
        }
    }

    pub(super) fn clear(&mut self) {
        self.kind.zeroize();
        self.name.zeroize();
        self.url.zeroize();
        self.username.zeroize();
        self.email.zeroize();
        self.password.zeroize();
        self.note.zeroize();
        self.totp.zeroize();
    }

    /// Turn the form into a brand-new entry.
    pub(super) fn into_entry(self) -> Entry {
        let mut entry = Entry::new_login(
            self.name.trim().to_owned(),
            self.url.trim().to_owned(),
            self.username.trim().to_owned(),
            String::new(),
        );
        self.copy_into(&mut entry);
        entry
    }

    /// Apply the form to an existing entry and mark it as modified.
    pub(super) fn apply_to(&self, entry: &mut Entry) {
        self.copy_into(entry);
        entry.touch();
    }

    fn copy_into(&self, entry: &mut Entry) {
        entry.kind = normalized_kind(&self.kind);
        entry.name = self.name.trim().to_owned();
        entry.url = self.url.trim().to_owned();
        entry.username = self.username.trim().to_owned();
        entry.email = self.email.trim().to_owned();
        entry.password = self.password.to_string();
        entry.note = self.note.clone();
        entry.totp = self.totp.trim().to_owned();
    }
}

impl Drop for EntryForm {
    fn drop(&mut self) {
        self.clear();
    }
}

fn normalized_kind(kind: &str) -> String {
    let kind = kind.trim();
    if kind.is_empty() {
        "login".to_owned()
    } else {
        kind.to_owned()
    }
}
