#!/usr/bin/env bash
# One marketing screenshot: a headline in the SongNotes theme over a clean ink background, the raw capture inset below it with
# rounded corners and a thin jade edge. The output has the same pixel size as the input (what the stores want) and no alpha.
#   caption.sh RAW.png OUT.png "Headline\nsecond line"
# Theme: ink #0A0D14, jade #00C8A0, cobalt #0A5FD0 (docs/theme.md). Font: Noto Sans Bold (falls back to ImageMagick's default).
set -euo pipefail
in=$1 out=$2 text=$3
INK=${INK:-#0A0D14} JADE=${JADE:-#00C8A0} COBALT=${COBALT:-#0A5FD0}
FONT=${FONT:-$(fc-match -f '%{file}' "Noto Sans:bold" 2>/dev/null)}
[ -f "$FONT" ] || FONT=
read -r W H < <(magick identify -format '%w %h\n' "$in")
sw=$((W * 78 / 100)); sh=$((sw * H / W)); r=$((sw * 45 / 1000))
margin=$((H * 5 / 100)); area=$((H - sh - margin))      # the headline gets the space above the screen
pt=$((W * 72 / 1000)); bar_w=$((W * 12 / 100)); bar_h=$((W * 7 / 1000 + 2))
text=${text//\\n/$'\n'}
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
magick "$in" -alpha off -resize "${sw}x${sh}!" -alpha set \( +clone -alpha transparent -fill white \
  -draw "roundrectangle 0,0,$((sw - 1)),$((sh - 1)),$r,$r" \) -compose DstIn -composite "$tmp/screen.png"
magick -size "$((sw + 8))x$((sh + 8))" xc:none -fill none -stroke "$JADE" -strokewidth 4 \
  -draw "roundrectangle 2,2,$((sw + 5)),$((sh + 5)),$((r + 3)),$((r + 3))" "$tmp/edge.png"
magick -size "$((W * 88 / 100))x$((area - bar_h * 4))" -background none -fill white ${FONT:+-font "$FONT"} -pointsize "$pt" \
  -gravity center -interline-spacing "-$((pt / 10))" caption:"$text" "$tmp/text.png"
magick -size "${bar_w}x${bar_h}" gradient:"$JADE-$COBALT" -rotate 90 -rotate -90 \( +clone -alpha transparent -fill white \
  -draw "roundrectangle 0,0,$((bar_w - 1)),$((bar_h - 1)),$((bar_h / 2)),$((bar_h / 2))" \) -compose CopyOpacity -composite "$tmp/bar.png"
magick -size "${W}x${H}" "xc:$INK" \
  "$tmp/edge.png" -gravity south -geometry "+0+$((margin - 4))" -composite \
  "$tmp/screen.png" -gravity south -geometry "+0+${margin}" -composite \
  "$tmp/text.png" -gravity north -geometry "+0+$((margin * 6 / 10))" -composite \
  "$tmp/bar.png" -gravity north -geometry "+0+$((area - bar_h * 3))" -composite \
  -alpha off -strip "PNG24:$out"
