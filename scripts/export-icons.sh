#!/bin/sh
# Regenerate the checked-in desktop artwork on macOS with Inkscape.
set -eu
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
# Rebuild the 3D foreground with --render, or if the generated SVG is missing.
if [ "${1:-}" = "--render" ] || [ ! -f assets/net.svg ]; then
    blender -b --python-exit-code 1 -P scripts/model-icon.py -- 1024
    python3 - <<'PYTHON'
from pathlib import Path
import base64
image = base64.b64encode(Path("target/net-render.png").read_bytes()).decode()
source = Path("scripts/net.svg.in").read_text()
Path("assets/net.svg").write_text(source.replace("net-render.png", "data:image/png;base64," + image))
PYTHON
fi
mkdir "$work/net.iconset"
sed -e '/<rect/d' -e 's/#faf9f6/black/g' assets/net-small.svg > "$work/template.svg"
mkdir -p assets/hicolor assets/tray
for n in 22 44; do
    inkscape "$work/template.svg" -w "$n" -o "$PWD/assets/tray/template-$n.png"
done
for n in 16 20 22 24 32 40 48 64; do
    inkscape assets/net-small.svg -w "$n" -o "$PWD/assets/tray/$n.png"
done
for n in 16 20 22 24 32 40 48 64 96 128 256 512; do
    inkscape assets/net.svg -w "$n" -o "$work/$n.png"
done
for n in 16 22 24 32 48 64 128 256 512; do
    cp "$work/$n.png" "assets/hicolor/$n.png"
done
# Mac application artwork sits inside a padded square, separate from the status item.
sed 's/viewBox="0 0 100 100"/viewBox="-10 -10 120 120"/' assets/net.svg > "$work/app.svg"
for n in 16 32 64 128 256 512 1024; do
    inkscape "$work/app.svg" -w "$n" -o "$work/mac-$n.png"
done
for n in 16 32 128 256 512; do
    cp "$work/mac-$n.png" "$work/net.iconset/icon_${n}x$n.png"
    cp "$work/mac-$((2*n)).png" "$work/net.iconset/icon_${n}x$n@2x.png"
done
iconutil -c icns -o assets/net.icns "$work/net.iconset"
# ICO directory followed by the original PNG streams, one for each DPI.
perl -e '
    binmode STDOUT;
    $offset = 6 + 16 * @ARGV;
    print pack("v3", 0, 1, scalar @ARGV);
    for $file (@ARGV) {
        open my $fh, "<:raw", $file or die $!;
        local $/;
        $png = <$fh>;
        $size = unpack("N", substr($png,16,4)) % 256;
        print pack("C4v2V2", $size,$size,0,0,1,32,length($png),$offset);
        $offset += length($png);
        $data .= $png;
    }
    print $data;
' "$work/16.png" "$work/20.png" "$work/24.png" "$work/32.png" "$work/40.png" "$work/48.png" "$work/64.png" "$work/96.png" "$work/128.png" "$work/256.png" > assets/net.ico
