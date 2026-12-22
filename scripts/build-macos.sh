#!/bin/sh
# Build a local, ad-hoc signed menu bar app. No installation or login item.
set -eu
cd "$(dirname "$0")/.."
identity=${CATCHER_SIGNING_IDENTITY:-${INPUT_ROUTER_SIGNING_IDENTITY:--}}
manifest=$(mktemp)
trap 'rm -f "$manifest"' EXIT
name="Catcher Dev"
id=com.apotenza.InputRouter.dev
unset CATCHER_SPARKLE
if [ "${1:-debug}" = stable ]; then
    name=Catcher
    id=com.apotenza.InputRouter
    CATCHER_SPARKLE=$(scripts/sparkle.sh)
    export CATCHER_SPARKLE
fi
case "${1:-debug}" in
    debug) profile=debug; cargo build --locked --message-format=json-render-diagnostics > "$manifest" ;;
    stable|release) profile=release; cargo build --locked --message-format=json-render-diagnostics --release > "$manifest" ;;
    *) echo "Usage: $0 [debug|release|stable]" >&2; exit 2 ;;
esac
dir="${CARGO_TARGET_DIR:-target}/$profile"
app="$dir/$name.app"
mkdir -p "$app/Contents/MacOS"
cp "$dir/catcher" "$app/Contents/MacOS/catcher.new"
mv "$app/Contents/MacOS/catcher.new" "$app/Contents/MacOS/catcher"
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
cp "$helper" "$app/Contents/MacOS/catcher-keys.new"
mv "$app/Contents/MacOS/catcher-keys.new" "$app/Contents/MacOS/catcher-keys"
# Preserve the helper’s signing identifier across the rename for Accessibility.
codesign --force --identifier input-router-keys --timestamp=none --sign "$identity" "$app/Contents/MacOS/catcher-keys"
mkdir -p "$app/Contents/Resources"
cp assets/net.icns "$app/Contents/Resources/"
cp THIRD-PARTY.md "$app/Contents/Resources/"
version=$(cargo metadata --locked --format-version 1 --no-deps | python3 -c 'import json, sys; print(next(p["version"] for p in json.load(sys.stdin)["packages"] if p["name"] == "catcher"))')
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
    <key>CFBundleIdentifier</key><string>$id</string>
    <key>CFBundleIconFile</key><string>net.icns</string>
    <key>CFBundleName</key><string>$name</string>
    <key>CFBundleExecutable</key><string>catcher</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>CFBundleVersion</key><string>$version</string>
    <key>LSUIElement</key><true/>
    <key>NSAppleEventsUsageDescription</key><string>Pause and resume playing media during dictation when enabled.</string>
    <key>NSMicrophoneUsageDescription</key><string>Transcribe your voice locally when you start dictation.</string>
    <key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
if [ "$name" = Catcher ]; then
    plist="$app/Contents/Info.plist"
    arch=$(lipo -archs "$dir/catcher")
    case "$arch" in arm64) ;; x86_64) arch=x64 ;; *) exit 1 ;; esac
    plutil -insert SUFeedURL -string "https://github.com/apotenza92/catcher/releases/latest/download/appcast-$arch.xml" "$plist"
    plutil -insert SUPublicEDKey -string "$(cat release/sparkle.pub)" "$plist"
    for key in SUEnableAutomaticChecks SUAutomaticallyUpdate SURequireSignedFeed; do
        plutil -insert "$key" -bool YES "$plist"
    done
    mkdir -p "$app/Contents/Frameworks"
    framework="$app/Contents/Frameworks/Sparkle.framework"
    rm -rf "$framework"
    ditto "$CATCHER_SPARKLE/Sparkle.framework" "$framework"
    cp "$CATCHER_SPARKLE/LICENSE" "$app/Contents/Resources/Sparkle-LICENSE"
fi
codesign --force --timestamp=none --sign "$identity" "$app"
codesign --verify --strict "$app"
echo "$app"
