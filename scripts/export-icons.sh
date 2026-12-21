#!/bin/sh
# Regenerate the checked-in desktop artwork on macOS with Inkscape.
set -eu
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/net.iconset"
sed -e '/<rect/d' -e 's/#faf9f6/black/g' assets/net-small.svg > "$work/template.svg"
inkscape "$work/template.svg" -w 44 -o "$PWD/assets/template.png"
for n in 16 22 24 32 48 64 128 256 512 1024; do
    source_svg=assets/net.svg
    if [ "$n" -le 64 ]; then source_svg=assets/net-small.svg; fi
    inkscape "$source_svg" -w "$n" -o "$work/$n.png"
done
cp "$work/64.png" assets/tray.png
mkdir -p assets/hicolor
for n in 16 22 24 32 48 64; do cp "$work/$n.png" "assets/hicolor/$n.png"; done
for n in 16 32 128 256 512; do
    cp "$work/$n.png" "$work/net.iconset/icon_${n}x$n.png"
    cp "$work/$((2*n)).png" "$work/net.iconset/icon_${n}x$n@2x.png"
done
iconutil -c icns -o assets/net.icns "$work/net.iconset"
cp "$work/256.png" assets/net.png
inkscape assets/net-small.svg -w 128 -o "$work/128.png"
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
' "$work/16.png" "$work/24.png" "$work/32.png" "$work/48.png" "$work/64.png" "$work/128.png" "$work/256.png" > assets/net.ico
