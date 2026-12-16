#!/bin/sh
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
PREFIX=${PREFIX:-"$HOME/.local"}
HOME_DIR=${HOME:?HOME is not set}

INSTALL_SERVICE=1
INSTALL_BAR=1
INSTALL_MENU=1
INSTALL_BIND=0
INSTALL_COMPLETIONS=1

usage() {
    cat <<EOF
usage: $0 [--prefix DIR] [--no-service] [--no-bar] [--no-menu] [--bind]
          [--no-completions]

Build pm and install its Omarchy integration.

Options:
  --prefix DIR       Install under DIR (default: ~/.local)
  --no-service       Do not install or enable the pm-agent systemd user units
  --no-bar           Do not copy the Quickshell bar plugin or put it on the bar
  --no-menu          Do not add the Passwords entry to the Omarchy menu
  --bind             Add a SUPER + ALT + P binding to `pm pick`
  --no-completions   Do not install bash, zsh, and fish completions
  -h, --help         Show this help
EOF
}

while [ $# -gt 0 ]; do
    case "$1" in
        --prefix)
            if [ $# -lt 2 ]; then
                echo "missing value for --prefix" >&2
                usage >&2
                exit 2
            fi
            PREFIX=$2
            shift 2
            ;;
        --prefix=*)
            PREFIX=${1#*=}
            shift
            ;;
        --no-service)
            INSTALL_SERVICE=0
            shift
            ;;
        --no-bar)
            INSTALL_BAR=0
            shift
            ;;
        --no-menu)
            INSTALL_MENU=0
            shift
            ;;
        --bind)
            INSTALL_BIND=1
            shift
            ;;
        --no-completions)
            INSTALL_COMPLETIONS=0
            shift
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            echo "unknown argument: $1" >&2
            usage >&2
            exit 2
            ;;
    esac
done

if ! command -v cargo >/dev/null 2>&1; then
    echo "cargo was not found; install Rust from https://rustup.rs first" >&2
    exit 1
fi

BIN="$PREFIX/bin"
DATA="$PREFIX/share"
UNITS="$HOME_DIR/.config/systemd/user"
PLUGIN="$HOME_DIR/.config/omarchy/plugins/sdm.pm"
MENU="$HOME_DIR/.config/omarchy/extensions/omarchy-menu.jsonc"
BINDINGS="$HOME_DIR/.config/hypr/bindings.lua"

cd "$ROOT"
echo "Building pm and pm-agent…"
cargo build --release --locked

install -d "$BIN"
install -m 0755 target/release/pm "$BIN/pm"
install -m 0755 target/release/pm-agent "$BIN/pm-agent"

install -d "$DATA/applications" "$DATA/icons/hicolor/scalable/apps" "$DATA/man/man1"
install -m 0644 integrations/omarchy/pm.desktop "$DATA/applications/pm.desktop"
install -m 0644 assets/pm-icon.svg "$DATA/icons/hicolor/scalable/apps/pm.svg"
install -m 0644 docs/pm.1 "$DATA/man/man1/pm.1"

if command -v rsvg-convert >/dev/null 2>&1; then
    for size in 16 24 32 48 64 128 256; do
        directory="$DATA/icons/hicolor/${size}x${size}/apps"
        install -d "$directory"
        rsvg-convert -w "$size" -h "$size" assets/pm-icon.svg -o "$directory/pm.png"
    done
else
    install -d "$DATA/icons/hicolor/256x256/apps"
    install -m 0644 assets/pm-icon.png "$DATA/icons/hicolor/256x256/apps/pm.png"
fi
command -v gtk-update-icon-cache >/dev/null 2>&1 &&
    gtk-update-icon-cache -f -t "$DATA/icons/hicolor" >/dev/null 2>&1 || true
command -v update-desktop-database >/dev/null 2>&1 &&
    update-desktop-database "$DATA/applications" >/dev/null 2>&1 || true

if [ "$INSTALL_COMPLETIONS" -eq 1 ]; then
    install -d "$DATA/bash-completion/completions" \
        "$DATA/zsh/site-functions" \
        "$DATA/fish/vendor_completions.d"
    "$BIN/pm" completions bash >"$DATA/bash-completion/completions/pm"
    "$BIN/pm" completions zsh >"$DATA/zsh/site-functions/_pm"
    "$BIN/pm" completions fish >"$DATA/fish/vendor_completions.d/pm.fish"
fi

if [ "$INSTALL_SERVICE" -eq 1 ]; then
    install -d "$UNITS"
    install -m 0644 integrations/omarchy/systemd/pm-agent.service "$UNITS/pm-agent.service"
    install -m 0644 integrations/omarchy/systemd/pm-agent.socket "$UNITS/pm-agent.socket"
    if [ "$BIN" != "$HOME_DIR/.local/bin" ]; then
        sed -i "s|^ExecStart=.*|ExecStart=$BIN/pm-agent|" "$UNITS/pm-agent.service"
    fi
    if command -v systemctl >/dev/null 2>&1; then
        systemctl --user daemon-reload
        systemctl --user enable --now pm-agent.socket
        systemctl --user try-restart pm-agent.service >/dev/null 2>&1 || true
        echo "Enabled pm-agent.socket (the agent starts on first use)."
    else
        echo "systemctl was not found; start $BIN/pm-agent when needed." >&2
    fi
fi

if [ "$INSTALL_BAR" -eq 1 ]; then
    install -d "$HOME_DIR/.config/omarchy/plugins"
    rm -rf "$PLUGIN"
    cp -R integrations/omarchy/plugin/sdm.pm "$PLUGIN"
    if command -v omarchy >/dev/null 2>&1; then
        if ! omarchy plugin validate "$PLUGIN" >/dev/null 2>&1; then
            echo "warning: the sdm.pm manifest did not validate; check the plugin files." >&2
        fi
        added=0
        # The shell can need a moment to discover a newly copied plugin.
        for _ in 1 2 3 4 5 6 7 8 9 10; do
            if omarchy bar put sdm.pm --section right --index 0 >/dev/null 2>&1; then
                added=1
                break
            fi
            sleep 0.5
        done
        if [ "$added" -eq 1 ]; then
            echo "Added the pm vault widget to the bar."
        else
            echo "Could not add the bar widget automatically; run:" >&2
            echo "  omarchy bar put sdm.pm --section right" >&2
        fi
    fi
fi

if [ "$INSTALL_MENU" -eq 1 ]; then
    install -d "$(dirname "$MENU")"
    if command -v python3 >/dev/null 2>&1; then
        python3 - "$MENU" <<'PY'
import re
import shutil
import sys
import time
from pathlib import Path

path = Path(sys.argv[1])
text = path.read_text() if path.exists() else "{\n}\n"
if re.search(r'["\']personal\.passwords["\']\s*:', text):
    print("Passwords menu entry already present.")
    raise SystemExit(0)

index = text.rfind("}")
if index < 0:
    text = "{\n}\n"
    index = text.rfind("}")
inside = text[text.find("{") + 1 : index]
clean = re.sub(r"/\*.*?\*/", "", inside, flags=re.S)
clean = re.sub(r"//[^\n]*", "", clean).strip()
separator = "" if clean == "" or clean.endswith(",") else ","
entry = (
    separator
    + '\n  "personal.passwords": {\n'
    + '    "icon": "\uf084",\n'
    + '    "label": "Passwords",\n'
    + '    "description": "Copy a password from the local pm vault",\n'
    + '    "action": "omarchy-launch-floating-terminal-with-presentation pm pick"\n'
    + "  }\n"
)
shutil.copy2(path, f"{path}.bak.{int(time.time())}") if path.exists() else None
path.write_text(text[:index] + entry + text[index:])
print(f"Added the Passwords entry to {path}.")
PY
    else
        echo "python3 was not found; add this entry to $MENU by hand:" >&2
        sed -n '1,20p' "$ROOT/integrations/omarchy/menu/omarchy-menu.jsonc.snippet" >&2
    fi
    if command -v omarchy >/dev/null 2>&1; then
        omarchy menu refresh >/dev/null 2>&1 || true
    fi
fi

if [ "$INSTALL_BIND" -eq 1 ]; then
    install -d "$(dirname "$BINDINGS")"
    if ! grep -q 'pm: copy password' "$BINDINGS" 2>/dev/null; then
        printf '\n-- pm vault\n' >>"$BINDINGS"
        printf 'o.bind("SUPER + ALT + P", "pm: copy password", "pm pick")\n' >>"$BINDINGS"
        echo "Bound SUPER + ALT + P to pm pick."
    fi
    if command -v hyprctl >/dev/null 2>&1; then
        hyprctl reload >/dev/null 2>&1 || true
    fi
fi

echo
echo "Installed pm to $BIN/pm"
case ":$PATH:" in
    *":$BIN:"*) ;;
    *)
        echo "Add this directory to PATH before running pm:" >&2
        echo "  export PATH=\"$BIN:\$PATH\"" >&2
        ;;
esac

"$BIN/pm" --version
echo
echo "Next: pm init"
echo "Try:  pm pick        (needs the agent or a terminal for the master password)"
echo "      pm status      (metadata only)"
