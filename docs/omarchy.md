# Omarchy, Hyprland, Quickshell, and system-wide integration

This document targets **Omarchy 4 (Quattro) and later**, where the bar, launcher, menus, notifications, on-screen displays, panels, lock screen, and polkit agent run inside the Quickshell-based Omarchy shell. Omarchy 3.x used Waybar and separate components; those Waybar recipes are not used here.

The same ideas apply to other Wayland compositors, but paths and commands below assume Omarchy defaults.

## Available today

- Install the `pm` command from a checkout:

  ```sh
  ./scripts/install.sh
  pm init
  ```

  The script installs to `~/.local/bin` by default. Omarchy keeps that directory on `PATH`. For a different location use `./scripts/install.sh --prefix DIR`; `--system` installs to `/usr/local/bin`. Add `--cli-only` to skip the GUI and its windowing/graphics dependencies.

- `pm` uses Argon2id + XChaCha20-Poly1305 and a local vault file. The default Linux vault is under `~/.local/share/pm/`. Set `PM_VAULT` once instead of repeating `--vault`:

  ```sh
  export PM_VAULT="${XDG_DATA_HOME:-$HOME/.local/share}/pm/vault.pm"
  pm init
  pm list
  ```

- The GUI works under Wayland or X11 through `eframe`. On Omarchy 4, Hyprland rules are Lua. Add this to `~/.config/hypr/windows.lua` and make sure `hyprland.lua` loads it with `require("hypr.windows")`:

  ```lua
  -- ~/.config/hypr/windows.lua
  o.window({ class = "^pm$" }, {
    float = true,
    center = true,
    size = { 1040, 720 },
  })
  ```

  Run `hyprctl clients` while `pm` is open if the class differs on your build. Older Hyprland/Omarchy releases use the earlier `windowrulev2` or `windowrule` syntax instead of `o.window`.

- Bind the GUI and a clipboard action in `~/.config/hypr/bindings.lua`:

  ```lua
  o.bind("SUPER + P", "pm", "pm")
  o.bind("SUPER + SHIFT + P", "pm: copy password", "pm copy ENTRY_ID --field password")
  ```

  Replace `ENTRY_ID` with the ID printed by `pm list`. Passing IDs by hand is awkward; the picker below is the planned replacement.

- Install `wl-clipboard` for Wayland-native clipboard tooling and other scripts:

  ```sh
  sudo pacman -S wl-clipboard
  ```

  `pm` itself uses `arboard`, which needs a working Wayland or X11 clipboard owner. Its 30-second auto-clear only clears the value if the clipboard still contains the copied secret. Clipboard-history managers may retain a copy regardless; do not rely on auto-clear as a security boundary.

## Today: `pm status` in the Quickshell bar

`pm status` reads only public vault metadata and never asks for the master password. It prints one compact line by default:

```text
pm  locked · v2 · mode 0600 · /home/me/.local/share/pm/vault.pm
```

`--format json` prints a Quickshell/Waybar-style module object:

```json
{
  "text": "pm  locked",
  "tooltip": "/home/me/.local/share/pm/vault.pm · vault v2 · mode 0600 · 636 bytes",
  "class": "locked",
  "path": "/home/me/.local/share/pm/vault.pm",
  "exists": true,
  "version": 2,
  "legacy": false,
  "permissions": "0600",
  "restricted": true
}
```

Quickshell's bar accepts inline command modules. Add one to the `bar.layout` section of `~/.config/omarchy/shell.json`:

```json
{
  "version": 1,
  "bar": {
    "layout": {
      "right": [
        {
          "id": "pm",
          "type": "command",
          "exec": "pm status --format json",
          "interval": 30,
          "tooltip": "pm",
          "onClick": "pm"
        }
      ]
    }
  }
}
```

`onClick` opens the GUI. Use `omarchy bar move pm --section right --index 0` if you prefer to place it with the bar commands. Merge the `pm` entry into your existing `bar.layout`; do not replace a customized `shell.json`. Omarchy owns the layout once you customize it, so keep a copy of the file and use `omarchy bar defaults` to reset.

The classes are `locked`, `legacy` (the next save upgrades the vault), `insecure` (group/other permissions are present), `missing`, and `error`. Because the CLI cannot know whether the GUI currently has the vault open, `locked` means "encrypted at rest", not "no process has unlocked it".

The command must only report public metadata (`inspect` already proves this is possible). It must never imply the vault is unlocked when it is not.

## Planned: `pm pick` and the Omarchy launcher

Typing entry IDs is not a good system-wide experience. A `pm pick` command should:

1. Unlock the vault (or ask a running `pm-agent`).
2. Emit `name<TAB>username<TAB>id` lines for the Omarchy launcher or a fallback such as `fuzzel`/`wofi`/`rofi`.
3. Copy the selected password or username.

Sketch for a launcher script (future):

```sh
#!/bin/sh
set -eu
vault=${PM_VAULT:-${XDG_DATA_HOME:-$HOME/.local/share}/pm/vault.pm}
id=$(pm --vault "$vault" pick-list | fuzzel --dmenu --prompt 'pm > ' | cut -f3)
[ -n "${id:-}" ] || exit 0
pm --vault "$vault" copy "$id" --field password
```

On Omarchy 4 the launcher is part of the Quickshell shell; the long-term version should be a Quickshell menu/panel rather than a separate floating app. This should use one unlock prompt per invocation, or a short-lived agent session, not one password prompt per keystroke.

## Planned: `pm-agent` for system-wide use

A long-running user agent is the clean way to support global hotkeys, launchers, the Quickshell bar, and autotype without repeatedly prompting for the master password.

Proposed design:

- **Transport:** Unix domain socket under `$XDG_RUNTIME_DIR/pm/agent.sock`, mode `0600`, directory mode `0700`. No TCP, no HTTP, no network.
- **Peer checks:** verify `SO_PEERCRED`/`getpeereid` where available and reject different users.
- **Protocol:** small length-prefixed JSON requests: `status`, `unlock`, `lock`, `list`, `copy`, `generate`. Never return the full vault in one response.
- **Lock policy:** clear the key on idle timeout, Omarchy/Quickshell lock or suspend events, `pm-agent lock`, and when the last client disconnects (configurable).
- **Clipboard:** clear only values the agent placed, after a configurable timeout. Integrate with `wl-copy --clear` if needed.
- **Rate limiting:** exponential backoff after failed unlock attempts; never log master passwords or entry secrets.
- **Startup:** systemd user unit with socket activation; no root privileges.
- **Failure mode:** if the agent is absent, `pm` falls back to the current per-command password prompt.

Example systemd unit (future):

```ini
# ~/.config/systemd/user/pm-agent.service
[Unit]
Description=pm local vault agent
PartOf=graphical-session.target
After=graphical-session.target

[Service]
ExecStart=%h/.local/bin/pm-agent --vault %h/.local/share/pm/vault.pm
Restart=on-failure
NoNewPrivileges=yes
PrivateTmp=yes
ProtectSystem=strict
ProtectHome=read-only
ReadWritePaths=%h/.local/share/pm
RestrictAddressFamilies=AF_UNIX
MemoryDenyWriteExecute=yes

[Install]
WantedBy=graphical-session.target
```

The `ProtectHome=read-only` + `ReadWritePaths` combination is illustrative; adjust it to the real vault path and desktop integration before relying on it.

## Planned: idle, lock-screen, and suspend hooks

Auto-clear and auto-lock should follow the session, not just an in-app timer:

- Listen for Omarchy/Quickshell lock and suspend events, and call `pm-agent lock`. Use the IPC surface exposed by the Omarchy version you run rather than hard-coding `hyprlock`, which Omarchy 4 no longer uses.
- On lock, clear the clipboard if it still contains a pm-managed value.
- On resume, require the master password again.
- Keep the five-minute GUI inactivity lock as a last line of defense.

## Planned: package and desktop integration

- `PKGBUILD` for Arch/Omarchy with `--locked` Cargo builds.
- Install `pm.desktop`, the shell-and-key icon in the hicolor theme, and a `pm.1` man page.
- Ship completion files for bash, zsh, and fish.
- Optional `omarchy-pkg-install`-friendly package and a Quickshell bar/launcher preset.
- Signed release artifacts would still be required for distribution outside the local machine.

## Security checklist for system-wide work

- Keep the vault local; do not add a network listener.
- Use Unix sockets with `0600`/`0700` permissions and peer credential checks.
- Never pass master passwords or entry passwords as command-line arguments (they appear in process listings and shell history).
- Do not log secrets, decrypted payloads, or clipboard contents.
- Clear the clipboard only when the copied value is unchanged; never overwrite an unrelated clipboard value.
- Clear the in-memory key on lock, idle, suspend, and agent shutdown.
- Treat clipboard managers and screen-sharing tools as able to retain secrets.
- Bound request sizes and entry counts in the agent protocol.
- Test the fallback path when the agent is not running.

## Roadmap

- [x] Add `pm status` and `pm status --format json` (metadata-only).
- [ ] Add a Quickshell bar preset using the `pm status` command module.
- [ ] Add `pm pick`/`pick-list` for the Omarchy launcher, Fuzzel, Wofi, and Rofi.
- [ ] Implement `pm-agent` with Unix-socket peer checks, idle lock, and clipboard clearing.
- [ ] Add Omarchy/Quickshell lock and suspend hooks.
- [ ] Add a Quickshell launcher/menu preset.
- [ ] Add Arch/Omarchy packaging, desktop file, icon install, and completions.
- [ ] Document the threat model and test the agent on Wayland and X11.
