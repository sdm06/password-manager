# pm

A local-first password manager for macOS, Linux, and Windows, written in Rust. It combines a shared encrypted-vault core, a terminal CLI, a desktop GUI, a password generator, clipboard workflows, and importers for the exports people actually have.

> **Early development:** this project has had an internal security review, not an independent audit. Do not make it the only copy of important credentials. Keep the original password-manager export and a separate encrypted backup until you have verified recovery. See [SECURITY_AUDIT.md](SECURITY_AUDIT.md).

## Design goals

- **Local by default:** the vault is an encrypted file on your device. This release has no account, server, sync, telemetry, browser extension, or network access.
- **One core, two interfaces:** the GUI and CLI share the vault, generator, clipboard, and import logic.
- **Boring security choices:** Argon2id derives an encryption key; XChaCha20-Poly1305 authenticates and encrypts the vault. The project does not implement cryptographic primitives itself.
- **Small, inspectable format:** the payload is versioned JSON. The public envelope contains only format/KDF parameters, salt, nonce, and ciphertext. The v2 header is authenticated as AEAD data.
- **Restrained terminal aesthetic:** charcoal surfaces, warm amber and muted blue accents, monospace labels; no neon-green hacker cliché.

## Project layout

```text
src/
  main.rs            binary entry point and global --vault handling
  cli/               subcommands, prompts, and status/inspect reporting
  gui/               eframe app, views, dialogs, forms, theme, widgets
  importers/         every import adapter, shared CSV columns, Proton CSV export
  vault/             data model, envelope crypto, storage, white-box tests
  clipboard.rs       clipboard copy and safe auto-clear
  file_io.rs         atomic, owner-only file writes for vaults and exports
  generator.rs       password generation and strength estimation
  paths.rs           ~ expansion for user-supplied paths
tests/               public-API integration tests
```

Import and export adapters live together in `src/importers/`; the GUI and CLI only consume the shared `vault`, `generator`, `clipboard`, and `importers` modules.

## Features

- Create, unlock, search, edit, and delete entries in the GUI.
- Add, list, show, edit, remove, copy, and generate passwords from the CLI.
- Install a single `pm` command; `pm init`, `pm list`, `pm copy`, and the rest do not need `cargo` once installed.
- `pm status` prints compact, non-secret vault state for bars, prompts, and scripts; `--format json` emits a Quickshell/Waybar-style module.
- Password generator with configurable length/classes, ambiguous-character filtering, and a rough strength meter.
- Clipboard copy with automatic clear after 30 seconds. The GUI and CLI clear the clipboard only if it still contains the value they copied.
- Import from Proton Pass, Bitwarden, LastPass, Chrome, KeePass, 1Password, and `pass`.
- Export a Proton Pass-compatible CSV after an explicit plaintext warning.
- `pm inspect` reports non-secret format/KDF/permission metadata without prompting for the master password.
- Atomic vault writes, `0600` permissions on Unix, bounded file sizes, zeroized plaintext buffers, and redacted debug output.
- GUI auto-lock after five minutes without input.

### Import formats

| Format | How it is read | Notes |
| --- | --- | --- |
| Proton Pass CSV | Auto-detected by columns | `type`, `name`, `url`, `autofillUrls`, `email`, `username`, `password`, `note`, `totp`, timestamps, `vault` |
| Generic CSV | Header mapping | Bitwarden, LastPass, Chrome, KeePass CSV, 1Password CSV, and similar exports |
| KeePass KDBX | `keepass` crate | Requires the database password and/or key file |
| KeePass XML | Unencrypted XML export | Protected fields are skipped with a warning; decrypt the KDBX instead |
| 1Password 1PUX / JSON | ZIP `export.data` or unpacked JSON | Archived items are imported with a warning |
| `pass` store | `gpg --decrypt` per entry | Requires `gpg` and an unlocked key/agent |

Format auto-detection uses the path, extension, and CSV header row. Use `--format` to override it. Imports are additive: entries are appended, not merged or deduplicated, so verify the result before deleting the source export.

CSV and XML exports are plaintext and may be lossy. Proton's ZIP/PGP-encrypted JSON export and 1Password's newer formats are not yet supported.

## Install

Install a current stable Rust toolchain first, then build and install the release binary as `pm`:

```sh
./scripts/install.sh
pm init
pm
```

The script installs to `~/.local/bin` by default and prints a `PATH` line if that directory is not already available. Use `--prefix DIR` for another location, or `--system` for `/usr/local/bin` (run with `sudo` if that directory is not writable). The default build includes the desktop GUI. To install only the CLI without pulling in `eframe` or the windowing and graphics stack, pass `--cli-only`:

```sh
./scripts/install.sh --cli-only
```

`--cli-only` maps to Cargo's `--no-default-features`, so `cargo install --path . --locked --no-default-features` builds the same CLI-only binary on any platform. Omit the flag to install the GUI-enabled build. On Windows, use `cargo install --path . --locked`; the install script is POSIX-only. `cargo install --path . --locked` also works on macOS/Linux if you prefer Cargo's install directory.

Running `pm` without a subcommand opens the GUI in the default build; a CLI-only build prints help instead. The default vault is in the platform application-data directory. Override it per command with `--vault`, or set `PM_VAULT` once:

```sh
pm --vault ~/personal/vault.pm list
export PM_VAULT=~/personal/vault.pm
pm list
```

CLI examples:

```sh
pm init
pm add --title "Example" --url "https://example.com"
pm list
pm show ENTRY_ID
pm show ENTRY_ID --reveal
pm edit ENTRY_ID
pm remove ENTRY_ID
pm generate --length 32 --copy
pm copy ENTRY_ID --field password
pm import ~/Downloads/export.kdbx --keyfile ~/Downloads/export.key
pm import ~/.password-store
pm import-proton ~/Downloads/proton-pass.csv
pm export-proton ~/Downloads/pm-export.csv
pm status
pm status --format json
pm inspect
```

Master passwords and source-database passwords are prompted for, not accepted as command-line arguments. `copy` and `generate --copy` clear the clipboard after 30 seconds by default; `--clear-after 0` disables that. Exported CSV files contain plaintext secrets; the CLI asks before exporting, and `--yes` suppresses the prompt for deliberate scripts.

For development, replace `pm` with `cargo run --`; for example, `cargo run -- list`. The installed command and the development build use the same code and vault format.

Development checks:

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo check --no-default-features
```

The `gui` Cargo feature is enabled by default. `cargo check --no-default-features`, `cargo test --no-default-features`, and the `--cli-only` installer exercise the CLI-only build.

## GUI

The desktop window is built when the default `gui` Cargo feature is enabled. A CLI-only build (`--no-default-features`) leaves out `eframe` and the windowing and graphics dependencies; running `pm` with no subcommand then prints CLI help instead of opening a window.

The desktop window uses a two-pane layout:

- **Entries pane:** filter by title, username, URL, or email; select an entry or start a new one.
- **Detail pane:** reveal and copy fields, edit an entry, delete it, or open the password generator.
- **Import / Export:** choose a source file or `pass` directory, select a format (or let auto-detection decide), and export CSV after the plaintext warning.
- **Lock:** clears the in-memory vault and form state. The app also locks after five minutes without keyboard or pointer input.

## macOS app bundle

On macOS, `scripts/package-macos.sh` builds an Intel `.app` bundle with the shell-and-key icon and a macOS 12 deployment target at `dist/pm.app`. Use `scripts/package-macos.sh --replace` to rebuild an existing bundle. It ad-hoc signs the local bundle so macOS can validate its integrity; this is not a trusted Developer ID signature and the app is not notarized. Developer ID signing/notarization is required for smooth distribution to other Macs.

The icon is generated by `scripts/make-macos-icon.swift`, which draws a terminal window containing a blue `>_` prompt and an amber key on the app's dark rounded-square background.

## Platform support

The CI workflow is configured to build and test x86_64 macOS (with a macOS 12 deployment target), Apple Silicon macOS, x86_64 Linux, and x86_64 Windows. The Rust core is portable; the desktop build depends on the platform windowing and graphics stack. Run the workflow and test release artifacts on each supported OS before distributing them; a local macOS build alone does not establish cross-platform compatibility.

On Linux, the GUI uses the `x11` and `wayland` features of `eframe`. Clipboard access uses `arboard`, which needs a working X11 or Wayland clipboard owner. CLI-only builds do not need the GUI development packages.

## Security notes and known gaps

- This is an early prototype with an internal review, not an audited security product. Read [SECURITY_AUDIT.md](SECURITY_AUDIT.md).
- The master password cannot be recovered. Back up the encrypted vault and preserve the original import until recovery is verified.
- v1 vaults remain readable. The next successful save upgrades the envelope to v2, which authenticates the header. Keep a backup before the first upgrading save.
- There is no file locking or merge. Do not write the same vault from the CLI and GUI at the same time; the last writer wins.
- Best-effort zeroization does not guarantee removal from swap, crash dumps, allocator copies, or the clipboard. Clipboard managers may retain copied secrets.
- Exported CSV files are unencrypted. Spreadsheet software may execute cells beginning with `=`, `+`, `-`, or `@`. Store exports only in a trusted location and delete them when done.
- OS keychain integration, biometric unlock, sync, attachments, and browser extensions are not implemented.
- The format and KDF parameters may change before a stable release.

## Future work

Intentionally deferred until the vault, format, and security model are reviewed further:

- Sync and multi-device conflict handling, plus file locking/merge for concurrent local writers.
- Browser extensions and autofill integrations.
- OS keychain integration, biometric unlock, and stronger platform-specific secret handling.
- Additional import/export adapters, including Proton's ZIP/PGP-encrypted JSON export.
- Attachments, richer custom fields, and per-entry history.
- **Omarchy/Hyprland and system-wide integration:** a Quickshell bar widget, launcher workflow, `wl-clipboard` support, global hotkeys, and a small clipboard-management helper. See [docs/omarchy.md](docs/omarchy.md).
- Fuzzing, an independent cryptographic/security audit, and release packaging with signed/notarized builds for macOS, Linux, and Windows.

## Documentation

- [SECURITY_AUDIT.md](SECURITY_AUDIT.md) — threat model, findings, tests, and residual risks.
- [docs/omarchy.md](docs/omarchy.md) — planned and available Omarchy/Hyprland and system-wide workflows.

