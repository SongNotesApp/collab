#!/usr/bin/env bash
# Renders the Android launcher icons from the logo slot, branding/icon.svg. Needs rsvg-convert.
# The desktop title bar and the Linux packages read branding/icon.svg directly, so they need nothing here.
set -euo pipefail
cd "$(dirname "$0")/../.."
command -v rsvg-convert >/dev/null || { echo "rsvg-convert not found" >&2; exit 1; }
for d in mdpi:48 hdpi:72 xhdpi:96 xxhdpi:144 xxxhdpi:192; do
  out="app/android/app/src/main/res/mipmap-${d%%:*}/ic_launcher.png"
  rsvg-convert -w "${d##*:}" -h "${d##*:}" branding/icon.svg -o "$out"
  echo "wrote $out"
done
