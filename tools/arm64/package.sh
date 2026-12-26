#!/usr/bin/env bash
# Lays out what unslot's pack carries as System/browser around the binary build.sh made, into
# dist/arm64/browser. unslot adds launch.sh and the handheld's SDL.
#
#   tools/arm64/package.sh
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../.." && pwd)
bin=$repo/dist/arm64/unslot-browser.aarch64
out=$repo/dist/arm64/browser
fonts=${UNSLOT_FONTS_DIR:-/usr/share/fonts/truetype/dejavu}

[ -f "$bin" ] || { echo "missing $bin (run build.sh)" >&2; exit 1; }
font_licence=${UNSLOT_FONTS_LICENCE:-/usr/share/doc/fonts-dejavu-core/copyright}

[ -f "$fonts/DejaVuSans.ttf" ] || { echo "no DejaVu fonts in $fonts; set UNSLOT_FONTS_DIR" >&2; exit 1; }

rm -rf "$out"
mkdir -p "$out/fonts" "$out/licenses"
install -m 755 "$bin" "$out/unslot-browser"
"$here/runtime-libs.sh" "$out/libs" "$out/licenses" > /dev/null
cp "$repo/packaging/baseos/fonts.conf" "$out/"
for f in DejaVuSans DejaVuSans-Bold DejaVuSerif DejaVuSerif-Bold DejaVuSansMono DejaVuSansMono-Bold; do
  cp "$fonts/$f.ttf" "$out/fonts/"
done
cp "$repo/LICENSE" "$repo/NOTICE" "$repo/TRADEMARKS.md" "$out/licenses/"
cp "$font_licence" "$out/licenses/dejavu-fonts.txt"
du -sh "$out"
