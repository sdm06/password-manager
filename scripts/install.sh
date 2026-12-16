#!/bin/sh
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
PREFIX=${PREFIX:-"$HOME/.local/bin"}
CLI_ONLY=0

usage() {
    cat <<EOF
usage: $0 [--prefix DIR] [--system] [--cli-only]

Build pm in release mode and install the command.

Options:
  --prefix DIR   Install to DIR (default: ~/.local/bin)
  --system       Install to /usr/local/bin
  --cli-only     Build without the GUI (no windowing or graphics dependencies)
  -h, --help     Show this help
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
        --system)
            PREFIX=/usr/local/bin
            shift
            ;;
        --cli-only)
            CLI_ONLY=1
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

if [ -z "$PREFIX" ]; then
    echo "install prefix must not be empty" >&2
    exit 2
fi

if ! command -v cargo >/dev/null 2>&1; then
    echo "cargo was not found; install Rust from https://rustup.rs first" >&2
    exit 1
fi

cd "$ROOT"
if [ "$CLI_ONLY" -eq 1 ]; then
    cargo build --release --locked --no-default-features
else
    cargo build --release --locked
fi
if ! mkdir -p "$PREFIX"; then
    echo "cannot create $PREFIX" >&2
    echo "try a writable prefix, or install manually with:" >&2
    echo "  sudo install -m 0755 target/release/pm $PREFIX/pm" >&2
    exit 1
fi
if ! install -m 0755 target/release/pm "$PREFIX/pm"; then
    echo "cannot write $PREFIX/pm" >&2
    echo "try a writable prefix, or install manually with:" >&2
    echo "  sudo install -m 0755 target/release/pm $PREFIX/pm" >&2
    exit 1
fi
if [ -f target/release/pm-agent ]; then
    if ! install -m 0755 target/release/pm-agent "$PREFIX/pm-agent"; then
        echo "cannot write $PREFIX/pm-agent" >&2
        exit 1
    fi
fi

echo "Installed $PREFIX/pm"
if [ -f "$PREFIX/pm-agent" ]; then
    echo "Installed $PREFIX/pm-agent"
fi
case ":$PATH:" in
    *":$PREFIX:"*) ;;
    *)
        echo "Add this directory to PATH before running pm:" >&2
        echo "  export PATH=\"$PREFIX:\$PATH\"" >&2
        ;;
esac

"$PREFIX/pm" --version
