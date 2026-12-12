#!/bin/sh
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
APP_NAME="pm.app"
APP="$ROOT/dist/$APP_NAME"
CONTENTS="$APP/Contents"
RESOURCES="$CONTENTS/Resources"
TMP_ROOT=$(mktemp -d)
TMP_ICONSET="$TMP_ROOT/pm.iconset"
mkdir -p "$TMP_ICONSET"

cleanup() {
    rm -rf "$TMP_ROOT"
}
trap cleanup EXIT HUP INT TERM

if [ "$(uname -s)" != "Darwin" ]; then
    echo "This packaging script must run on macOS." >&2
    exit 1
fi
case "${1:-}" in
    ""|--replace) ;;
    *) echo "usage: $0 [--replace]" >&2; exit 2 ;;
esac
if [ -e "$APP" ]; then
    if [ "${1:-}" != "--replace" ]; then
        echo "Bundle already exists; use --replace to rebuild it: $APP" >&2
        exit 1
    fi
    rm -rf "$APP"
fi

cd "$ROOT"
MACOSX_DEPLOYMENT_TARGET=12.0 cargo build --release --locked
mkdir -p "$RESOURCES" "$CONTENTS/MacOS"
cp target/release/pm "$CONTENTS/MacOS/pm"

ICON_1024="$TMP_ICONSET/icon_512x512@2x.png"
swift scripts/make-macos-icon.swift "$ICON_1024"
for spec in \
    "16 16x16" "32 16x16@2x" "32 32x32" "64 32x32@2x" \
    "128 128x128" "256 128x128@2x" "256 256x256" \
    "512 256x256@2x" "512 512x512" "1024 512x512@2x"
do
    set -- $spec
    sips -s format png -z "$1" "$1" "$ICON_1024" --out "$TMP_ICONSET/icon_$2.png" >/dev/null
 done
iconutil -c icns "$TMP_ICONSET" -o "$RESOURCES/AppIcon.icns"

cat > "$CONTENTS/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key>
    <string>en</string>
    <key>CFBundleDisplayName</key>
    <string>pm</string>
    <key>CFBundleExecutable</key>
    <string>pm</string>
    <key>CFBundleIconFile</key>
    <string>AppIcon</string>
    <key>CFBundleIdentifier</key>
    <string>org.local.pm</string>
    <key>CFBundleInfoDictionaryVersion</key>
    <string>6.0</string>
    <key>CFBundleName</key>
    <string>pm</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>0.1.0</string>
    <key>CFBundleVersion</key>
    <string>1</string>
    <key>LSApplicationCategoryType</key>
    <string>public.app-category.utilities</string>
    <key>LSMinimumSystemVersion</key>
    <string>12.0</string>
    <key>NSHighResolutionCapable</key>
    <true/>
    <key>NSPrincipalClass</key>
    <string>NSApplication</string>
</dict>
</plist>
PLIST
printf 'APPL????' > "$CONTENTS/PkgInfo"

# Ad-hoc signing gives the local bundle a code signature, but not a trusted
# Developer ID signature or notarization.
codesign --force --deep --sign - --timestamp=none "$APP"
echo "Created: $APP"
echo "Signature: ad hoc (not Developer ID signed or notarized)"
