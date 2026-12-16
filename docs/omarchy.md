# Omarchy, Hyprland, Quickshell, and system-wide integration

This document targets **Omarchy 4 (Quattro) and later**, where the bar,
launcher, menus, notifications, on-screen displays, lock screen, and polkit
agent run inside the Quickshell-based Omarchy shell. Omarchy 3.x used Waybar and
separate components; those recipes are not used here.

The integration lives in [`integrations/omarchy/`](../integrations/omarchy/).
Install it with:

```sh
./scripts/install-omarchy.sh
```

The script builds and installs `pm` and `pm-agent` under `~/.local`, adds the
desktop entry, the **Keyhole Vault** icon, the `pm(1)` man page, completions,
the socket-activated agent, and the Quickshell bar widget, and adds a
`Passwords` entry to the Omarchy menu. It does not replace your existing
`shell.json` or `omarchy-menu.jsonc`: the bar is changed with `omarchy bar put`
and the menu entry is merged after a timestamped backup.

## What is installed

| Piece | Location | Purpose |
| --- | --- | --- |
| `pm`, `pm-agent` | `~/.local/bin` | CLI, GUI, and local agent |
| `pm.desktop`, `pm.svg` | `~/.local/share/applications`, `~/.local/share/icons/hicolor` | Launcher and dock entry |
| `pm.1`, completions | `~/.local/share/man`, `~/.local/share/{bash-completion,zsh,fish}` | Manual and shell completion |
| `sdm.pm` plugin | `~/.config/omarchy/plugins/sdm.pm` | Bar state and session-lock hook |
| `pm-agent.socket`, `pm-agent.service` | `~/.config/systemd/user` | Start the agent on first use |
| `personal.passwords` | `~/.config/omarchy/extensions/omarchy-menu.jsonc` | Omarchy menu entry |

Use `--no-service`, `--no-bar`, `--no-menu`, `--no-completions`, or `--prefix
DIR` to leave a piece out. `--bind` adds `SUPER + ALT + P` to `pm pick`.

## Vault location

The default Linux vault is under `~/.local/share/pm/`. Set `PM_VAULT` once
instead of repeating `--vault`:

```sh
export PM_VAULT="${XDG_DATA_HOME:-$HOME/.local/share}/pm/vault.pm"
pm init
pm list
```

The systemd user service runs with the default path and does not inherit shell
exports. If you use a custom `PM_VAULT`, add it to
`~/.config/systemd/user/pm-agent.service`:

```ini
[Service]
Environment=PM_VAULT=%h/personal/vault.pm
```

## GUI window rule

The GUI works under Wayland or X11 through `eframe`. On Omarchy 4, Hyprland
rules are Lua. Add this to `~/.config/hypr/windows.lua` and make sure
`hyprland.lua` loads it with `require("hypr.windows")`:

```lua
-- ~/.config/hypr/windows.lua
o.window({ class = "^pm$" }, {
  float = true,
  center = true,
  size = { 1060, 740 },
})
```

Run `hyprctl clients` while `pm` is open if the class differs on your build.
Older Hyprland/Omarchy releases use the earlier `windowrulev2` or `windowrule`
syntax instead of `o.window`.

The desktop window follows the active Omarchy theme. It reads
`~/.local/state/omarchy/current/theme/colors.toml` and uses the theme's
background, accent, text, and semantic colors. Set `PM_THEME=builtin` to keep
the charcoal-and-amber palette, or point `PM_THEME` at another Omarchy-style
`colors.toml`. Restart `pm` after changing themes.

## `pm status` and the Quickshell bar

`pm status` reads only public vault metadata and never asks for the master
password. It prints one compact line by default:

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

The classes are `locked`, `legacy` (the next save upgrades the vault),
`insecure` (group/other permissions are present), `missing`, and `error`.
Because the CLI cannot know whether the GUI currently has the vault open,
`locked` means "encrypted at rest", not "no process has unlocked it". Use
`pm-agent status` for the agent's state.

The installed `sdm.pm` widget is the native Omarchy form of this module. It
runs `pm status --format json` every 30 seconds, shows the key glyph, lights in
the urgent color for `legacy` or `insecure`, and opens the GUI on left click.
Middle click runs `pm pick`; right click runs `pm lock`. The QML is at
`integrations/omarchy/plugin/sdm.pm/`.

If you prefer an inline command module in `~/.config/omarchy/shell.json`, an
Omarchy 4 bar entry may also be written as:

```json
{
  "id": "pm",
  "type": "command",
  "exec": "pm status --format json",
  "interval": 30,
  "tooltip": "pm",
  "onClick": "pm"
}
```

Merge it into the existing `bar.layout`; do not replace a customized
`shell.json`. The plugin is preferable because it also handles the session-lock
hook and does not put a command string in the bar config.

## `pm pick` and the Omarchy launcher

Typing entry IDs is a poor system-wide experience. `pm pick` unlocks once,
shows the entries in a menu, and copies the chosen field:

```sh
pm pick
pm pick --field username
pm pick --launcher fzf
```

It prefers `omarchy-menu-select`, then fuzzel, wofi, rofi, and fzf. Only
metadata is sent to the picker:

```sh
pm pick-list        # name TAB username TAB id
pm pick-list --format json
```

Passwords are never command-line arguments. With the agent running, `pm pick`
does not prompt for the master password at all. Without it, the caller needs a
terminal for the first unlock, which is why the menu entry opens a floating
terminal:

```sh
omarchy-launch-floating-terminal-with-presentation pm pick
```

The menu extension is added by the installer as `personal.passwords`. The
snippet alone is in
[`integrations/omarchy/menu/omarchy-menu.jsonc.snippet`](../integrations/omarchy/menu/omarchy-menu.jsonc.snippet).

For a direct hotkey, run the installer with `--bind` or add:

```lua
-- ~/.config/hypr/bindings.lua
o.bind("SUPER + ALT + P", "pm: copy password", "pm pick")
```

`SUPER + SHIFT + P` is already Google Photos on a stock Omarchy install, and
`SUPER + SHIFT + SLASH` is the stock 1Password binding.

## `pm-agent`

`pm-agent` is the long-running local vault agent behind launchers, the bar, and
global hotkeys. It is a Unix-socket service, not a network service.

- **Transport:** `$XDG_RUNTIME_DIR/pm/agent.sock`, mode `0600`, parent
  directory mode `0700`. `PM_AGENT_SOCKET` overrides the path. No TCP, no HTTP.
- **Peer checks:** `SO_PEERCRED` on Linux and `getpeereid` on macOS/BSD;
  requests from another user are refused even if socket permissions are lost.
- **Protocol:** a 4-byte big-endian length followed by JSON. Requests are
  `status`, `unlock`, `lock`, `list`, `copy`, and `generate`. The full vault is
  never returned in one response.
- **Lock policy:** the key is cleared on `pm lock`, on the idle timeout
  (default 300 seconds), and on process exit. `pm-agent lock` and the bar
  widget's session-lock hook both call it.
- **Rate limiting:** failed unlocks back off exponentially, up to 16 seconds
  between attempts.
- **Clipboard:** only values the agent placed are cleared, and only if the
  clipboard still contains that value, after a configurable timeout. On
  Wayland, `arboard` uses the data-control protocol, so native apps and
  `wl-clipboard` see the same selection instead of a separate XWayland one.
- **Startup:** systemd user socket activation. No root privileges.
- **Failure mode:** if the agent is absent, `pm` falls back to a per-command
  password prompt.

```sh
pm-agent status
pm-agent lock
systemctl --user status pm-agent.socket
journalctl --user -u pm-agent.service
```

The units are in `integrations/omarchy/systemd/`. The service runs with
`ProtectHome=read-only`, `ProtectSystem=strict`, `NoNewPrivileges=yes`,
`RestrictAddressFamilies=AF_UNIX`, and `MemoryDenyWriteExecute=yes`.

## Idle, lock screen, and suspend

Auto-clear and auto-lock follow the session, not only an in-app timer:

- The bar widget watches `bar.sessionLocked` and runs `pm lock`. This is the
  Quickshell surface Omarchy 4 exposes; it does not hard-code `hyprlock`.
- Omarchy's `omarchy-system-sleep-lock` locks the session before suspend, so
  the same hook clears the agent before the machine sleeps.
- On resume the agent is locked and the next `pm pick` asks for the master
  password again.
- The GUI keeps its five-minute inactivity lock as a last line of defense.

If you do not run the bar widget, call `pm lock` from whatever lock/suspend
hook your session uses. The command is harmless when no agent is running.

## Package and desktop integration

`packaging/PKGBUILD` builds both binaries with `--locked` Cargo and installs the
desktop file, the Keyhole Vault icon, `pm(1)`, bash/zsh/fish completions, and
the systemd user units. The bar plugin and menu entry stay user-owned under
`~/.config`; the installer or the commands above add them.

Signed release artifacts are still required for distribution outside the local
machine.

## Security checklist for system-wide work

- Keep the vault local; do not add a network listener.
- Use Unix sockets with `0600`/`0700` permissions and peer credential checks.
- Never pass master passwords or entry passwords as command-line arguments
  (they appear in process listings and shell history).
- Do not log secrets, decrypted payloads, or clipboard contents.
- Clear the clipboard only when the copied value is unchanged; never overwrite
  an unrelated clipboard value.
- Clear the in-memory key on lock, idle, suspend, and agent shutdown.
- Treat clipboard managers and screen-sharing tools as able to retain secrets.
- Bound request sizes and entry counts in the agent protocol.
- Test the fallback path when the agent is not running.
- Treat the agent as a same-user convenience, not a boundary against other
  processes running as that user.

## Roadmap

- [x] Add `pm status` and `pm status --format json` (metadata-only).
- [x] Add a Quickshell bar preset using the `pm status` command module.
- [x] Add `pm pick`/`pick-list` for the Omarchy launcher, Fuzzel, Wofi, and Rofi.
- [x] Implement `pm-agent` with Unix-socket peer checks, idle lock, and clipboard clearing.
- [x] Add Omarchy/Quickshell lock and suspend hooks.
- [x] Add a Quickshell launcher/menu preset.
- [x] Add Arch/Omarchy packaging, desktop file, icon install, and completions.
- [x] Document the threat model; the agent test suite covers the socket path.
- [ ] Verify the full desktop flow on a second Wayland and an X11 session before
  calling the integration release-ready.
