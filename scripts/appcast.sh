#!/bin/bash
# Sign the final, stapled archive and its architecture-specific stable feed.
set -euo pipefail
[[ $# -gt 0 ]] || { echo "Pass the final macOS release archives" >&2; exit 2; }
root=$(cd "$(dirname "$0")/.." && pwd)
tools="$("$root/scripts/sparkle.sh")/bin"
account=com.apotenza.InputRouter
test "$("$tools/generate_keys" --account "$account" -p)" = "$(cat "$root/release/sparkle.pub")"
for file in "$@"; do
    name=$(basename "$file")
    [[ "$name" =~ ^Catcher-v([0-9]+\.[0-9]+\.[0-9]+)-macos-(arm64|x64)\.zip$ ]] || exit 2
    version=${BASH_REMATCH[1]}
    arch=${BASH_REMATCH[2]}
    feed="$(dirname "$file")/appcast-$arch.xml"
    signature=$("$tools/sign_update" --account "$account" -p "$file")
    "$tools/sign_update" --account "$account" --verify "$file" "$signature"
    cat > "$feed" <<XML
<?xml version="1.0" encoding="utf-8"?>
<rss version="2.0" xmlns:sparkle="http://www.andymatuschak.org/xml-namespaces/sparkle">
<channel>
<title>Catcher</title>
<item>
<title>Catcher $version</title>
<sparkle:version>$version</sparkle:version>
<sparkle:shortVersionString>$version</sparkle:shortVersionString>
<sparkle:minimumSystemVersion>14.4</sparkle:minimumSystemVersion>
<enclosure url="https://github.com/apotenza92/catcher/releases/download/v$version/$name" length="$(stat -f %z "$file")" type="application/octet-stream" sparkle:edSignature="$signature"/>
</item>
</channel>
</rss>
XML
    "$tools/sign_update" --account "$account" "$feed"
    "$tools/sign_update" --account "$account" --verify "$feed"
done
