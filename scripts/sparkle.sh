#!/bin/bash
set -euo pipefail
version=2.11.0
sha=34940e60a4f8a0b1c3bcbb8a6ecc15a0708b55d0b667e9a3bfc732df354bb89e
dir="$HOME/Library/Caches/catcher-sparkle/$version"
if [[ ! -f "$dir/.ready" ]]; then
    mkdir -p "$dir"
    archive=$(mktemp)
    trap 'rm -f "$archive"' EXIT
    curl --fail --silent --show-error --location --retry 3 "https://github.com/sparkle-project/Sparkle/releases/download/$version/Sparkle-$version.tar.xz" -o "$archive"
    echo "$sha  $archive" | shasum -a 256 -c - >&2
    tar xf "$archive" -C "$dir"
    touch "$dir/.ready"
fi
echo "$dir"
