use directories::BaseDirs;
use std::path::PathBuf;

/// Expand a leading `~` or `~/` in a user-supplied path. GUI text fields do not
/// get shell expansion, so this keeps documented paths like
/// `~/.password-store` working in both interfaces.
pub fn expand_tilde(value: &str) -> PathBuf {
    let value = value.trim();
    let home = || BaseDirs::new().map(|dirs| dirs.home_dir().to_path_buf());
    if value == "~" {
        if let Some(home) = home() {
            return home;
        }
    }
    if let Some(rest) = value.strip_prefix("~/") {
        if let Some(home) = home() {
            return home.join(rest);
        }
    }
    PathBuf::from(value)
}

/// Expand `~` in an existing `PathBuf` without disturbing non-UTF-8 paths or
/// paths that do not start with a home prefix.
pub fn expand_tilde_path(path: PathBuf) -> PathBuf {
    match path.to_str() {
        Some(text) if text == "~" || text.starts_with("~/") => expand_tilde(text),
        _ => path,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
