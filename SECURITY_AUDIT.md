# Security audit — pm 0.1.0

**Date:** 2026-12-12
**Scope:** Rust vault core, CLI, desktop GUI, import/export adapters, packaging scripts, and the existing local vault at `~/personal/vault.pm`.
**Status:** Internal, adversarial review. This is **not** an independent third-party audit.

## Summary

The local vault format and its surrounding code were reviewed for secret disclosure, authentication failures, memory/resource exhaustion, unsafe file handling, and unsafe defaults. The review found no way to decrypt a vault without the master password and no way to make modified ciphertext decrypt successfully. It did find hardening gaps: secrets could leak through `Debug`, the v1 header was not authenticated, import and export paths did not consistently bound memory, and the GUI had no clipboard workflow.

All code-level findings that could be fixed locally are fixed. Remaining items are operational or design limitations, listed under **Residual risks**.

## Assets and threat model

Protected assets:

- Master passwords and entry passwords/TOTP seeds/notes.
- Vault plaintext while unlocked.
- Plaintext CSV exports.

Assumed attacker capabilities:

- Can read, copy, truncate, or modify vault and import files.
- Can supply hostile KeePass, 1Password, pass, XML, ZIP, or CSV inputs.
- Can run other local processes under a different account.
- **Cannot** observe process memory, install a keylogger, or control the OS clipboard without detection.
- **Cannot** brute-force a strong master password offline beyond normal Argon2id cost.

Out of scope for this release: malware on the unlocked machine, compromised OS/keychain, physical memory attacks, and side-channel analysis.

## Cryptographic design

- **KDF:** Argon2id, 64 MiB memory, 3 iterations, 1 lane, 32-byte key.
- **AEAD:** XChaCha20-Poly1305 with a fresh 24-byte nonce and 16-byte salt per save.
- **Envelope:** versioned JSON containing only format/KDF parameters, salt, nonce, and base64 ciphertext.
- **Associated data:** v2 binds the format/version marker, KDF parameters, salt, and nonce to the ciphertext. v1 is still readable for compatibility; its static AAD means header fields are unauthenticated but any change still changes the derived key or nonce and therefore fails AEAD authentication.
- **Atomic writes:** `NamedTempFile` in the destination directory, `fsync`, mode `0600` on Unix, then `persist`/`persist_noclobber`.
- **Zeroization:** plaintext buffers, derived keys, password fields, and form state use `zeroize`/`Zeroizing`. `Entry` and `Vault` have redacted `Debug` implementations and `Entry` zeroizes its fields on drop.

## Findings

| ID | Severity | Finding | Status |
| --- | --- | --- | --- |
| A1 | High | `Entry` and `Vault` derived `Debug`, exposing passwords/TOTP/notes in logs and panic output. | **Fixed** — redacted manual `Debug`; test asserts secrets are absent. |
| A2 | Medium | v1 header fields were not authenticated (static AAD). | **Fixed** — v2 authenticates the header. v1 remains readable; v1 tampering tests pass. |
| A3 | Medium | Vault and import readers could allocate unbounded memory from oversized files; 1PUX decompression and pass recursion had gaps. | **Fixed** — 128 MiB vault cap, 64 MiB import cap, 1PUX decompressed cap, pass symlink skip and depth cap. |
| A4 | Medium | CSV export built plaintext in a `Vec<u8>` that was dropped without zeroization. | **Fixed** — export buffer wrapped in `Zeroizing`. |
| A5 | Medium | The real vault lives in `~/personal` with mode `0775` (`drwxrwxr-x`), a group-writable directory. Other local users in the group could rename or replace the vault (denial of service), though the file itself is `0600` and unreadable. | **Mitigated** — documented below. This audit did not change the user's directory permissions. |
| A6 | Low | Base64 salt/nonce fields were decoded before length validation, allowing needless allocation from a hostile header. | **Fixed** — expected encoded length is checked before decode. |
| A7 | Low | GUI could not copy secrets and had no clipboard auto-clear. | **Fixed** — copy buttons with a 30-second, hash-checked clear; CLI has `copy`/`generate --copy` with configurable timeout. |
| A8 | Low | CSV fields beginning with `=`, `+`, `-`, or `@` can be interpreted as formulas by spreadsheet software. | **Accepted with warning** — export UI and CLI warn users. Values are not rewritten to preserve compatibility. |
| A9 | Low | Concurrent CLI/GUI writers use last-write-wins; one process can overwrite another's changes. | **Open** — documented; file locking or merge is future work. |
| A10 | Info | Best-effort zeroization cannot remove secrets from swap, core dumps, allocator copies, or a hostile OS. Release builds use `panic = "abort"`, which may produce crash dumps. | **Accepted** — documented. |
| A11 | Info | OS clipboard managers may retain copied secrets even after the app clears the current clipboard. | **Accepted** — documented. |
| A12 | Info | No keychain/biometric unlock, sync, or browser integration in this release. | **By design** — future work. |

## Adversarial test results

`cargo test` runs 40 tests: focused white-box unit tests plus integration tests under `tests/`. Security-relevant coverage:

- Round-trip encryption/decryption and wrong-password rejection.
- Legacy v1 vault load.
- v1 tampering with salt, nonce, and ciphertext.
- v2 tampering with format, version, KDF parameters, salt, nonce, and ciphertext.
- Twelve deterministic random ciphertext bit flips; every mutation is rejected without panicking.
- Empty, truncated, non-JSON, and half-length vault files.
- Oversized vault files rejected before reading.
- KDF parameter bounds (memory, iterations, lanes) reject hostile values.
- `create` never replaces an existing file.
- Metadata-only inspection without a password.
- Redacted `Debug` output.
- CSV import (quoted fields) and no-clobber export.
- Password generator: length, class coverage, ambiguous-character exclusion, unique output, option validation.
- KeePass XML, KeePass KDBX, 1Password JSON/1PUX, pass entry parsing, and Bitwarden/LastPass/Chrome/KeePass/1Password CSV mappings.
- Path `~` expansion and clipboard hash stability.

Commands:

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

All pass locally on macOS x86_64 with Rust 1.100.1.

## Real vault review (`~/personal/vault.pm`)

Checked without asking for, guessing, or printing the master password. This was the audit-time snapshot:

```text
Path: ~/personal/vault.pm
Format: pm-vault
Version: 1
KDF: argon2id (memory 65536 KiB, iterations 3, lanes 1)
Salt: 16 bytes; nonce: 24 bytes; ciphertext: 328 bytes; file: 636 bytes
Unix mode: 0600
SHA-256: e0948cabe71260a28c2ce8435e21c855f8c6484a934f687805ae4282e98263d6
Owner: <user>:staff
Parent: ~/personal  drwxrwxr-x  <user>:staff
```

A deliberately wrong password was supplied through a pseudo-terminal:

```text
Master password:
Error: incorrect master password or damaged vault
```

The command exited non-zero. The vault hash was unchanged before and after the audit. No vault content or secret was printed; `inspect` reports only public metadata and encoded lengths.

A further robustness run created 60 mutated or truncated copies of the real vault in a temporary directory and ran `inspect` on each. Every case exited with status 0 or 1; there were no panics, hangs, or unexpected exit codes. Mutation or truncation never yielded decrypted data.

A later metadata-only check shows the vault has since been saved as the authenticated v2 format:

```text
Version: 2
Salt: 16 bytes; nonce: 24 bytes; ciphertext: 587 bytes; file: 980 bytes
Unix mode: 0600
SHA-256: 3048dfea81ffa72aa4dc331a9efceb0c20141651c115da57f8c7265ccc27973a
```

This is the expected upgrade after a normal save. `pm status` and `pm inspect` continue to report metadata only and never ask for the master password.

## Residual risks and recommendations

1. **Restrict the vault directory.** `chmod 700 ~/personal` (or move the vault to the default app-data directory, which is under `~/Library/Application Support` with mode `0700`) prevents group members from renaming or replacing the vault. This audit did not change user files.
2. **Keep an offline backup.** The master password is unrecoverable. Test restoration before relying on the vault as the only copy.
3. **Avoid concurrent writers** until file locking or change merging exists. Do not edit the same vault from the CLI and GUI at the same time.
4. **Treat CSV exports as compromised material.** Delete them after use; do not open them in spreadsheet software that evaluates formulas.
5. **Do not rely on clipboard auto-clear against clipboard-history tools.** Prefer revealing a secret only long enough to use it, or paste directly into the target application.
6. **Calibrate KDF parameters** on the slowest supported device before a stable release. Current parameters are deliberately conservative but fixed.
7. **Obtain an independent audit** and add fuzzing (`cargo fuzz`), memory-protection experiments (`mlock`/`VirtualLock`), a locking/merge design, and signed/notarized release builds before recommending the tool for high-value credentials.
8. **Consider a hardened release profile** for core dumps and swap exposure. Best-effort zeroization is not a substitute for OS-level memory protection.

## Reproducing the audit

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
pm --vault ~/personal/vault.pm inspect
pm --vault ~/personal/vault.pm status
```

`inspect` never prompts for the password. To confirm wrong-password rejection without exposing a real secret, use a synthetic vault or a deliberately fake password under a pseudo-terminal.
