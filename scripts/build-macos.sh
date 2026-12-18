#!/bin/sh
# Build a local, ad-hoc signed menu bar app. No installation or login item.
set -eu
cd "$(dirname "$0")/.."
case "${1:-debug}" in
    debug) profile=debug; cargo build --locked ;;
    release) profile=release; cargo build --locked --release ;;
    *) echo "Usage: $0 [debug|release]" >&2; exit 2 ;;
esac
dir="${CARGO_TARGET_DIR:-target}/$profile"
app="$dir/Input Router.app"
mkdir -p "$app/Contents/MacOS"
cp "$dir/input-router" "$app/Contents/MacOS/input-router.new"
mv "$app/Contents/MacOS/input-router.new" "$app/Contents/MacOS/input-router"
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
    <key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
codesign --force --sign - "$app"
codesign --verify --strict "$app"
echo "$app"
