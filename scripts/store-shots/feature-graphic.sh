#!/usr/bin/env bash
# The 1024x500 Google Play feature graphic: the app icon, the name and a tagline on ink, a raw capture cropped in at the right
# and a jade-to-cobalt edge. Reads BRAND, PRODUCT and TAGLINE from app.conf.   feature-graphic.sh ICON.png RAW_SHOT.png OUT.png
set -euo pipefail
cd "$(dirname "$0")"
. ./app.conf
icon=$1 shot=$2 out=$3
INK=#0A0D14 JADE=#00C8A0 COBALT=#0A5FD0 MAGENTA=#FF1070 YELLOW=#FFE600
FONT=$(fc-match -f '%{file}' "Noto Sans:bold" 2>/dev/null)
[ -f "$FONT" ] || FONT=
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
rounded() { # IN OUT W H R: scale, crop to W x H from the top, round the corners
  magick "$1" -alpha off -resize "${3}x" -gravity north -crop "${3}x${4}+0+0" +repage -alpha set \( +clone -alpha transparent -fill white \
    -draw "roundrectangle 0,0,$(($3 - 1)),$(($4 - 1)),$5,$5" \) -compose DstIn -composite "$2"
}
rounded "$icon" "$tmp/icon.png" 220 220 48
rounded "$shot" "$tmp/shot.png" 230 400 28
magick -size 1024x10 gradient:"$JADE-$COBALT" -rotate 90 -rotate -90 "$tmp/edge.png"
magick -size 400x40 xc:none ${FONT:+-font "$FONT"} -pointsize 26 -fill "$JADE" -kerning 6 -annotate +0+30 "$BRAND" "$tmp/brand.png"
magick -size 440x200 -background none -fill white ${FONT:+-font "$FONT"} -pointsize 68 -gravity west -interline-spacing -8 caption:"$PRODUCT" "$tmp/product.png"
magick -size 440x90 -background none -fill "#C8D2E0" ${FONT:+-font "$FONT"} -pointsize 26 -gravity northwest caption:"$TAGLINE" "$tmp/tag.png"
magick -size 1024x500 "xc:$INK" \
  "$tmp/icon.png" -gravity northwest -geometry +56+60 -composite \
  "$tmp/brand.png" -gravity northwest -geometry +300+70 -composite \
  "$tmp/product.png" -gravity northwest -geometry +300+110 -composite \
  "$tmp/tag.png" -gravity northwest -geometry +300+330 -composite \
  "$tmp/shot.png" -gravity northeast -geometry +60+100 -composite \
  "$tmp/edge.png" -gravity south -composite \
  -alpha off -strip "PNG24:$out"
