# Omarchy integration

These files connect `pm` to Omarchy 4 and later:

- a desktop entry and the **Keyhole Vault** icon in the hicolor theme;
- a socket-activated `pm-agent` user service;
- a Quickshell bar widget that shows vault health and locks the agent when the
  session locks (Omarchy locks before suspend, so this also covers suspend);
- an Omarchy menu entry for `pm pick`;
- optional bash, zsh, and fish completions plus a `pm(1)` man page.

Install everything into `~/.local` with:

```sh
./scripts/install-omarchy.sh
```

Useful switches: `--no-service`, `--no-bar`, `--no-menu`, `--no-completions`,
`--bind` (adds `SUPER + ALT + P` to `pm pick`), and `--prefix DIR`.

The script builds with Cargo, installs `pm` and `pm-agent`, copies the bar
plugin to `~/.config/omarchy/plugins/sdm.pm`, adds it to the bar with
`omarchy bar put sdm.pm --section right`, and merges the menu entry without
replacing the rest of `omarchy-menu.jsonc`. Re-running it is safe; the menu
step skips an entry that is already present.

## Icon

`assets/pm-icon.svg` is the default icon. It is a charcoal vault door: an amber
dial and keyhole for "locked by default", a thin terminal-blue rim, and a small
`>_` prompt for the CLI. `assets/pm-icon.png` is the 256 px raster used by the
desktop window and by themes that want a bitmap. The desktop entry uses
`Icon=pm`, so the icon follows whatever hicolor theme Omarchy applies.

The desktop window decodes the same PNG at startup, so the launcher, the dock,
and the window titlebar agree.

## Agent

`pm-agent` binds `$XDG_RUNTIME_DIR/pm/agent.sock` with mode `0600` in a `0700`
directory, or receives the socket from systemd socket activation. Requests are
length-prefixed JSON. The agent checks peer credentials, refuses a second
agent on the same socket, backs off after failed unlocks, and forgets the key
after five idle minutes by default (`--idle SECONDS`).

Commands that can use it:

```sh
pm pick            # menu picker; no repeated master-password prompts
pm pick-list       # launcher-ready name, username, id rows
pm lock            # lock the agent now
```

If the agent is not running, `pm pick` falls back to a local unlock prompt.
Other CLI commands still unlock the vault per invocation.

## Bar widget and lock hook

The widget runs `pm status --format json` every 30 seconds. That command reads
public envelope metadata only, so the bar never asks for the master password.
The classes are `locked`, `legacy`, `insecure`, `missing`, and `error`; legacy
or insecure vaults light the widget in the urgent color. Left click opens the
GUI, middle click opens `pm pick`, right click locks the agent.

`BarWidget.qml` also watches `bar.sessionLocked`. When the Omarchy session
locks, it runs `pm lock`. Omarchy's `omarchy-system-sleep-lock` locks before
suspend, so the same signal covers suspend. The GUI keeps its own five-minute
inactivity lock as a last line of defense.

## Launcher

`pm pick` prefers the Omarchy menu (`omarchy-menu-select`), then fuzzel, wofi,
rofi, and fzf. It passes only entry metadata to the picker and copies the chosen
field itself, so passwords never appear in process arguments. The menu entry
opens a floating terminal so a first unlock can prompt for the master password
when the agent is not running.

## Security notes

- The agent is a same-user service. Any process running as you can ask it to
  copy a field; the socket is not a privilege boundary against your own
  processes.
- No TCP or HTTP listener is added. The systemd units restrict the service to
  `AF_UNIX`.
- Clipboard auto-clear is best-effort. Clipboard managers may keep a copy.
- `pm status` reports "locked" because it cannot know whether the agent is
  unlocked. Use `pm-agent status` for agent state.
- The GUI follows the current Omarchy theme by reading
  `~/.local/state/omarchy/current/theme/colors.toml`. Set `PM_THEME=builtin` to
  keep the project palette, or point `PM_THEME` at another `colors.toml`.

## Package

`packaging/PKGBUILD` builds both binaries and installs the desktop file, icon,
man page, completions, and systemd user units. The bar plugin and menu entry
stay user-owned under `~/.config`, so the installer or the commands above add
them.
