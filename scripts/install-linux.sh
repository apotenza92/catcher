#!/bin/sh
set -eu
cd "$(dirname "$0")"
[ "$(uname -s)" = Linux ] || { echo 'Linux only' >&2; exit 1; }
if [ -x ./catcher ]; then
    binary=./catcher
else
cd ..
case "${1:-release}" in
    release) profile=release; cargo build --locked --release ;;
    debug) profile=debug; cargo build --locked ;;
    *) echo "Usage: $0 [debug|release]" >&2; exit 2 ;;
esac
binary="${CARGO_TARGET_DIR:-target}/$profile/catcher"
fi
bin="$HOME/.local/bin/catcher"
data="${XDG_DATA_HOME:-$HOME/.local/share}"
install -Dm755 "$binary" "$bin"
install -Dm644 assets/net.svg "$data/icons/hicolor/scalable/apps/com.apotenza.InputRouter.svg"
for size in 16 22 24 32 48 64 128 256 512; do
    install -Dm644 "assets/hicolor/$size.png" "$data/icons/hicolor/${size}x${size}/apps/com.apotenza.InputRouter.png"
done
install -Dm644 THIRD-PARTY.md "$data/Catcher/THIRD-PARTY.md"
mkdir -p "$data/applications"
cat > "$data/applications/com.apotenza.InputRouter.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Catcher
Exec="$bin"
Icon=com.apotenza.InputRouter
Terminal=false
Categories=Utility;Accessibility;
DESKTOP
echo "Installed $bin"
