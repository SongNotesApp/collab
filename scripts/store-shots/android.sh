#!/usr/bin/env bash
# Takes the Google Play screenshots of the collab app on the headless emulator, through integration_test (the real app, the
# real engine, demo data only). Phone: the AVD's own 1080x2400. Tablets: `wm size` and `wm density` give 7 inch (1200x1920)
# and 10 inch (1600x2560) screens, then they are put back. Output: $OUT/{phone,seven,ten}/NAME.png.
set -euo pipefail
cd "$(dirname "$0")/../.."
ROOT=$PWD
: "${ANDROID_HOME:=$HOME/Android/Sdk}"; export ANDROID_HOME ANDROID_SDK_ROOT=$ANDROID_HOME
: "${SERIAL:=emulator-5600}"
: "${OUT:=$ROOT/store-shots-out/android}"
ADB="$ANDROID_HOME/platform-tools/adb -s $SERIAL"
"$ROOT/scripts/store-shots/emulator.sh" start
trap '$ADB shell wm size reset; $ADB shell wm density reset' EXIT
run() { # NAME [SIZE DENSITY]
  if [ -n "${2:-}" ]; then $ADB shell wm size "$2"; $ADB shell wm density "$3"; else $ADB shell wm size reset; $ADB shell wm density reset; fi
  sleep 3
  $ADB shell pm clear app.songnotes.collab >/dev/null 2>&1 || true
  rm -rf "$OUT/$1"
  (cd app && SHOTS_OUT="$OUT/$1" flutter drive --profile --driver=test_driver/integration_test.dart \
    --target=integration_test/store_shots_test.dart -d "$SERIAL") > "$OUT.$1.log" 2>&1 || { tail -40 "$OUT.$1.log"; exit 1; }
}
mkdir -p "$(dirname "$OUT")"
for set in ${SETS:-phone seven ten}; do
  case $set in
    phone) run phone ;;
    seven) run seven 1200x1920 240 ;;
    ten) run ten 1600x2560 320 ;;
  esac
done
