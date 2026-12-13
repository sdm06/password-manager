//! User path expansion helpers.

use directories::BaseDirs;
use pm::paths::{expand_tilde, expand_tilde_path};
use std::path::PathBuf;

#[test]
fn expands_home_prefixes() {
    if let Some(home) = BaseDirs::new().map(|dirs| dirs.home_dir().to_path_buf()) {
        assert_eq!(expand_tilde("~"), home);
        assert_eq!(expand_tilde("~/vault.pm"), home.join("vault.pm"));
    }
    assert_eq!(
        expand_tilde("/tmp/vault.pm"),
        PathBuf::from("/tmp/vault.pm")
    );
    assert_eq!(expand_tilde("./vault.pm"), PathBuf::from("./vault.pm"));
    assert_eq!(
        expand_tilde_path(PathBuf::from("./vault.pm")),
        PathBuf::from("./vault.pm")
    );
}
