#!/bin/bash
# Sign a staged native app. Keep the signing identity on the release Mac.
set -euo pipefail
app="${1:?Pass the path to a staged Catcher.app}"
identity="${CATCHER_SIGNING_IDENTITY:?A Developer ID Application identity is required}"
flags=(--force --timestamp --options runtime --sign "$identity")
if [[ -n "${CATCHER_KEYCHAIN:-}" ]]; then
    flags+=(--keychain "$CATCHER_KEYCHAIN")
fi
plutil -replace LSMinimumSystemVersion -string 14.4 "$app/Contents/Info.plist"
codesign "${flags[@]}" --identifier input-router-keys "$app/Contents/MacOS/catcher-keys"
codesign "${flags[@]}" --entitlements "$(dirname "$0")/../release/Catcher.entitlements" "$app"
codesign --verify --deep --strict "$app"
