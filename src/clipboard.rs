use anyhow::{Context, Result};
use arboard::Clipboard;
use std::hash::{DefaultHasher, Hash, Hasher};

/// Copy text to the operating system clipboard.
pub fn copy_text(text: &str) -> Result<()> {
    let mut clipboard = Clipboard::new().context("cannot access the system clipboard")?;
    clipboard
        .set_text(text.to_owned())
        .context("cannot write to the system clipboard")
}

/// Read the current clipboard text. Returns `Ok(None)` when the clipboard
/// contains no text or another application owns a non-text selection.
pub fn read_text() -> Result<Option<String>> {
    let mut clipboard = Clipboard::new().context("cannot access the system clipboard")?;
    match clipboard.get_text() {
        Ok(text) => Ok(Some(text)),
        Err(arboard::Error::ContentNotAvailable) => Ok(None),
        Err(error) => Err(error).context("cannot read the system clipboard"),
    }
}

/// Clear the clipboard only if it still contains the value identified by
/// `expected_hash`. This avoids wiping unrelated text the user copied in the
/// meantime without retaining the secret itself in the GUI state.
pub fn clear_if_unchanged(expected_hash: u64) -> Result<bool> {
    if read_text()?.is_some_and(|text| hash_text(&text) == expected_hash) {
        copy_text("")?;
        Ok(true)
    } else {
        Ok(false)
    }
}

/// Stable in-process hash used only to detect whether our clipboard value is
/// still present. It is not used as a security primitive.
pub fn hash_text(text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_are_stable_and_distinguish_values() {
        assert_eq!(hash_text("secret"), hash_text("secret"));
        assert_ne!(hash_text("secret"), hash_text("secret2"));
        assert_ne!(hash_text(""), hash_text("secret"));
    }
}
