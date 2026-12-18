#!/bin/sh
# Build a local, ad-hoc signed menu bar app. No installation or login item.
set -eu
cd "$(dirname "$0")/.."
manifest=$(mktemp)
trap 'rm -f "$manifest"' EXIT
case "${1:-debug}" in
    debug) profile=debug; cargo build --locked --message-format=json-render-diagnostics > "$manifest" ;;
    release) profile=release; cargo build --locked --message-format=json-render-diagnostics --release > "$manifest" ;;
    *) echo "Usage: $0 [debug|release]" >&2; exit 2 ;;
esac
dir="${CARGO_TARGET_DIR:-target}/$profile"
app="$dir/Input Router.app"
mkdir -p "$app/Contents/MacOS"
cp "$dir/input-router" "$app/Contents/MacOS/input-router.new"
mv "$app/Contents/MacOS/input-router.new" "$app/Contents/MacOS/input-router"
helper=$(python3 - "$manifest" <<'PYTHON'
import json,sys
for line in open(sys.argv[1]):
    record = json.loads(line)
    for key, value in record.get("env", []):
        if key == "IR_HELPER":
            print(value)
            sys.exit()
sys.exit("Missing macOS keyboard helper")
PYTHON
)
cp "$helper" "$app/Contents/MacOS/input-router-keys.new"
mv "$app/Contents/MacOS/input-router-keys.new" "$app/Contents/MacOS/input-router-keys"
codesign --force --sign - "$app/Contents/MacOS/input-router-keys"
mkdir -p "$app/Contents/Resources"
cp THIRD-PARTY.md "$app/Contents/Resources/"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml)
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
    <key>CFBundleIdentifier</key><string>com.apotenza.InputRouter</string>
    <key>CFBundleName</key><string>Input Router</string>
    <key>CFBundleExecutable</key><string>input-router</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>CFBundleVersion</key><string>$version</string>
    <key>LSUIElement</key><true/>
    <key>NSAppleEventsUsageDescription</key><string>Pause and resume playing media during dictation when enabled.</string>
    <key>NSMicrophoneUsageDescription</key><string>Transcribe your voice locally when you start dictation.</string>
    <key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
codesign --force --sign - "$app"
codesign --verify --strict "$app"
echo "$app"
