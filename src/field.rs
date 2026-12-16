//! Entry fields that can be copied by the CLI, GUI, and local agent.

use crate::vault::Entry;
use serde::{Deserialize, Serialize};

/// A user-visible field of a vault entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "snake_case")]
pub enum CopyField {
    Password,
    Username,
    Email,
    Url,
    Totp,
    Note,
}

impl CopyField {
    /// Human-readable name used in prompts and status messages.
    pub fn label(self) -> &'static str {
        match self {
            Self::Password => "password",
            Self::Username => "username",
            Self::Email => "email",
            Self::Url => "URL",
            Self::Totp => "TOTP",
            Self::Note => "note",
        }
    }

    /// The field's value in `entry`.
    pub fn value(self, entry: &Entry) -> &str {
        match self {
            Self::Password => &entry.password,
            Self::Username => &entry.username,
            Self::Email => &entry.email,
            Self::Url => &entry.url,
            Self::Totp => &entry.totp,
            Self::Note => &entry.note,
        }
    }
}
