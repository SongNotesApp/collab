#!/usr/bin/env bash
# Builds the store listing images from the raw captures android.sh and ios.sh write, and lays them out the way fastlane expects:
#   store-shots/raw/{android/{phone,seven,ten},ios/{iphone,ipad}}/NAME.png                   the raw captures
#   fastlane/metadata/android/en-US/images/{phoneScreenshots,sevenInchScreenshots,tenInchScreenshots}/NAME.png   captioned, for Play
#   fastlane/metadata/android/en-US/images/{featureGraphic.png,icon.png}                      1024x500 and 512x512
#   fastlane/screenshots/en-US/iPhone-6.9-NAME.png, iPad-13-NAME.png                          captioned, for the App Store
# Nothing is uploaded. Needs ImageMagick 7 (magick) and fontconfig; no Python.
#   IN_ANDROID=... IN_IOS=... scripts/store-shots/assemble.sh
set -euo pipefail
cd "$(dirname "$0")/../.."
ROOT=$PWD
T=scripts/store-shots
: "${IN_ANDROID:=$ROOT/store-shots-out/android}" "${IN_IOS:=$ROOT/store-shots-out/ios}"
RAW=store-shots/raw
PLAY=fastlane/metadata/android/en-US/images
IOS=fastlane/screenshots/en-US
ICON=$(ls app/ios/Runner/Assets.xcassets/AppIcon.appiconset/Icon-App-1024x1024@1x.png)
headline() { grep -v '^#' "$T/captions.txt" | grep "^$1|" | head -1 | cut -d'|' -f2-; }

one() { # SRC_DIR NAME_IN_RAW OUT_DIR OUT_PREFIX
  local src=$1 rawdir=$2 out=$3 prefix=$4 f n h
  [ -d "$src" ] || { echo "missing $src" >&2; return 0; }
  rm -rf "$RAW/$rawdir" "$out"; mkdir -p "$RAW/$rawdir" "$out"
  for f in "$src"/*.png; do
    n=$(basename "$f" .png); h=$(headline "$n")
    [ -n "$h" ] || { echo "no headline for $n in captions.txt" >&2; exit 1; }
    magick "$f" -alpha off -strip "PNG24:$RAW/$rawdir/$n.png"
    "$T/caption.sh" "$f" "$out/$prefix$n.png" "$h"
  done
  echo "$rawdir: $(ls "$out" | wc -l) images -> $out"
}
mkdir -p "$PLAY"
# the iOS sets replace the previous ones; Play's folders keep fastlane's names. Order on the store is the file name order.
rm -rf "$IOS"
one "$IN_ANDROID/phone" android/phone "$PLAY/phoneScreenshots" ""
one "$IN_ANDROID/seven" android/seven "$PLAY/sevenInchScreenshots" ""
one "$IN_ANDROID/ten" android/ten "$PLAY/tenInchScreenshots" ""
one "$IN_IOS/iphone" ios/iphone "$IOS-iphone.tmp" "iPhone-6.9-"
one "$IN_IOS/ipad" ios/ipad "$IOS-ipad.tmp" "iPad-13-"
mkdir -p "$IOS"; mv "$IOS-iphone.tmp"/* "$IOS-ipad.tmp"/* "$IOS/"; rmdir "$IOS-iphone.tmp" "$IOS-ipad.tmp"

# Play's hi-res icon: the square launcher art (Google rounds it), 512x512, 32-bit PNG
magick "$ICON" -resize 512x512 -strip "PNG32:$PLAY/icon.png"
first=$(ls "$RAW"/android/phone/*.png | head -1)
"$T/feature-graphic.sh" "$ROOT/$ICON" "$ROOT/$first" "$ROOT/$PLAY/featureGraphic.png"

# contact sheet: the captioned set per store at a glance (not committed; $OUT_SHEET)
: "${OUT_SHEET:=$ROOT/store-shots-out/contact-sheet.png}"
mkdir -p "$(dirname "$OUT_SHEET")"
rows=()
sheet() { # GLOB GEOMETRY NAME: one row of a set, if the set exists
  compgen -G "$1" >/dev/null || return 0
  magick montage $1 -tile x1 -geometry "$2+6+6" -background "#0A0D14" "$OUT_SHEET.$3.png"; rows+=("$OUT_SHEET.$3.png")
}
sheet "$PLAY/phoneScreenshots/*.png" 270x600 play
sheet "$PLAY/sevenInchScreenshots/*.png" 375x600 seven
sheet "$PLAY/tenInchScreenshots/*.png" 375x600 ten
sheet "$IOS/iPhone-*.png" 270x587 iphone
sheet "$IOS/iPad-*.png" 450x600 ipad
magick "$PLAY/featureGraphic.png" -resize x600 "$OUT_SHEET.fg.png"; rows+=("$OUT_SHEET.fg.png")
magick "${rows[@]}" -background "#0A0D14" -gravity west -append +repage -resize "3200x>" -depth 8 "$OUT_SHEET"
rm -f "$OUT_SHEET".{play,seven,ten,iphone,ipad,fg}.png
echo "contact sheet: $OUT_SHEET"
