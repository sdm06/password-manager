#!/bin/sh
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
PREFIX=${PREFIX:-"$HOME/.local/bin"}

usage() {
    cat <<EOF
usage: $0 [--prefix DIR] [--system]

Build pm in release mode and install the command.

Options:
  --prefix DIR   Install to DIR (default: ~/.local/bin)
  --system       Install to /usr/local/bin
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
cargo build --release --locked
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

echo "Installed $PREFIX/pm"
case ":$PATH:" in
    *":$PREFIX:"*) ;;
    *)
        echo "Add this directory to PATH before running pm:" >&2
        echo "  export PATH=\"$PREFIX:\$PATH\"" >&2
        ;;
esac

"$PREFIX/pm" --version
