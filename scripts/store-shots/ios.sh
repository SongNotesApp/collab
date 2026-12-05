#!/usr/bin/env bash
# Takes the App Store screenshots on the iOS Simulator (macOS only), through integration_test: the real app over demo data, drawn
# at the device's own pixel size. 6.9 inch iPhone (iPhone 17 Pro Max, 1320x2868) and 13 inch iPad (iPad Pro 13-inch M5, 2064x2752).
# Output: $OUT/{iphone,ipad}/NAME.png. Uses a Simulator only: no signing, no team, nothing of the Xcode settings changes.
#   FLUTTER=~/flutter-3.50/bin/flutter  OUT=...  SETS="iphone ipad"  scripts/store-shots/ios.sh
set -euo pipefail
cd "$(dirname "$0")/../.."
ROOT=$PWD
: "${FLUTTER:=flutter}"
: "${OUT:=$ROOT/store-shots-out/ios}"
BUNDLE=${BUNDLE:-$(sed -n 's/.*PRODUCT_BUNDLE_IDENTIFIER = \(.*\);/\1/p' app/ios/Runner.xcodeproj/project.pbxproj | grep -v RunnerTests | head -1)}
udid() { xcrun simctl list devices available | grep -F "    $1 (" | grep -oE '[0-9A-F]{8}(-[0-9A-F]{4}){3}-[0-9A-F]{12}' | head -1; }
run() { # NAME DEVICE
  local id; id=$(udid "$2"); [ -n "$id" ] || { echo "no simulator named $2" >&2; exit 1; }
  xcrun simctl boot "$id" 2>/dev/null || true
  xcrun simctl bootstatus "$id" -b >/dev/null
  xcrun simctl uninstall "$id" "$BUNDLE" 2>/dev/null || true
  rm -rf "$OUT/$1"
  (cd app && SHOTS_OUT="$OUT/$1" "$FLUTTER" drive --driver=test_driver/integration_test.dart \
    --target=integration_test/store_shots_test.dart -d "$id") > "$OUT.$1.log" 2>&1 || { tail -40 "$OUT.$1.log"; exit 1; }
}
mkdir -p "$(dirname "$OUT")"
for set in ${SETS:-iphone ipad}; do
  case $set in
    iphone) run iphone "iPhone 17 Pro Max" ;;
    ipad) run ipad "iPad Pro 13-inch (M5)" ;;
  esac
done
