#!/bin/sh
set -eu
cd "$(dirname "$0")"
[ "$(uname -s)" = Linux ] || { echo 'Linux only' >&2; exit 1; }
if [ -x ./catcher ]; then
    binary=./catcher
else
cd ..
case "${1:-release}" in
    release) profile=release; cargo build --locked --release --features self-update ;;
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

# keyd is system-wide. Never replace another keyboard configuration.
setup_hyper() {
    [ "${CATCHER_HYPER:-1}" != 0 ] || return 0
    if ! command -v keyd >/dev/null || ! command -v systemctl >/dev/null; then
        echo 'Hyper needs keyd and systemd. Install keyd and rerun this installer.' >&2
        return 0
    fi
    for profile in /etc/keyd/*.conf; do
        if [ -e "$profile" ] || [ -L "$profile" ]; then
            echo "Keeping existing keyd configuration at $profile."
            return 0
        fi
    done
    if [ -t 0 ]; then
        printf 'Enable Caps Lock as Hyper system-wide, even after quitting Catcher? [Y/n] '
        read -r answer || return 0
        case "$answer" in n|N|no|No|NO) return 0 ;; esac
    elif [ "${CATCHER_HYPER:-}" != 1 ]; then
        echo 'For unattended system-wide Hyper setup set CATCHER_HYPER=1.' >&2
        return 0
    fi
    sudo install -d /etc/keyd &&
        sudo cp -n native/linux/catcher.conf /etc/keyd/catcher.conf &&
        sudo systemctl enable --now keyd &&
        sudo keyd reload
}
setup_hyper || echo 'Hyper setup failed. Check keyd and /etc/keyd/catcher.conf.' >&2
