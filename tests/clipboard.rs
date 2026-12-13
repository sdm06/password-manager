//! Clipboard change detection.

use pm::clipboard::hash_text;

#[test]
fn hashes_are_stable_and_distinguish_values() {
    assert_eq!(hash_text("secret"), hash_text("secret"));
    assert_ne!(hash_text("secret"), hash_text("secret2"));
    assert_ne!(hash_text(""), hash_text("secret"));
}
