#!/usr/bin/env bash
# Run on an isolated X11 desktop with GTK 3/4, AT-SPI, xdotool and xfwm4.
set -eu
unset WAYLAND_DISPLAY
script=$(realpath "$0")
cd "$(dirname "$script")/../.."
if [[ ${1:-} != --fixture ]]; then
    for target in 0 1 2 3; do
        for count in 0 1 2; do
            xvfb-run -a dbus-run-session -- bash "$script" --fixture "$target" "$count"
        done
    done
    exit
fi
sandbox=$(mktemp -d)
export PATH="$sandbox:$PATH" NO_AT_BRIDGE=0
ln -s /usr/bin/true "$sandbox/gtk-launch"
xfwm4 >/dev/null 2>&1 &
# Wait for the window manager before mapping the composer so it receives focus.
for _ in {1..100}; do
    if xprop -root _NET_SUPPORTING_WM_CHECK | grep -q 'window id'; then break; fi
    sleep 0.05
done
apps=("T3 Code" "ChatGPT" "Claude" "Hermes Agent")
cp tests/capture/linux_fixture.py "$sandbox/${apps[$2]}"
/usr/bin/python3 "$sandbox/${apps[$2]}" "$2" >"$sandbox/events" &
app=$!
trap 'kill "$app" 2>/dev/null || true; rm -rf "$sandbox"' EXIT
sleep 1.5
export CATCHER_HERMES_ZONE="Test agent"
files=''
if [[ $3 == 1 ]]; then files='"assets/hicolor/128.png"'; fi
if [[ $3 == 2 ]]; then files="\"$PWD/assets/hicolor/128.png\",\"$PWD/assets/hicolor/64.png\""; fi
echo "{\"target\":$2,\"draft\":\"Catcher test\",\"files\":[$files]}" | timeout 35 /usr/bin/python3 -I native/linux/capture.py
test "$(cat "$sandbox/events")" = "SUBMIT Catcher test $3"
echo "Passed ${apps[$2]} with $3 attachment(s)"
