#!/usr/bin/env bash
# Release build of the Android app into dist/: one apk per ABI (arm64-v8a, x86_64) for sideloading and F-Droid-style
# installs, and the aab for Google Play.
#
# Signing: with SONGNOTES_ANDROID_KEYSTORE (a keystore file), SONGNOTES_ANDROID_KEYSTORE_PASSWORD, SONGNOTES_ANDROID_KEY_ALIAS and
# SONGNOTES_ANDROID_KEY_PASSWORD set, the release key signs and the files are collab-VER-android-ABI.apk and
# collab-VER-android.aab. Without them Flutter signs with the debug key: the apks are named
# collab-VER-android-ABI-debug-signed.apk (sideload only, they will not update an install signed by another key) and no aab
# is made (Play refuses debug-signed bundles).
set -euo pipefail
cd "$(dirname "$0")/.."
ver=$(sed -n 's/^version: *\([0-9][^+ ]*\).*/\1/p' app/pubspec.yaml)
props=app/android/key.properties
cleanup() { if [ -n "${made_props:-}" ]; then rm -f "$props"; fi; }
trap cleanup EXIT
if [ -n "${SONGNOTES_ANDROID_KEYSTORE:-}" ]; then
  [ -f "$props" ] && { echo "$props exists; not overwriting it" >&2; exit 1; }
  made_props=1
  umask 077
  {
    echo "storeFile=$SONGNOTES_ANDROID_KEYSTORE"
    echo "storePassword=$SONGNOTES_ANDROID_KEYSTORE_PASSWORD"
    echo "keyAlias=${SONGNOTES_ANDROID_KEY_ALIAS:-upload}"
    echo "keyPassword=${SONGNOTES_ANDROID_KEY_PASSWORD:-$SONGNOTES_ANDROID_KEYSTORE_PASSWORD}"
  } > "$props"
  suffix=""
  echo "signing: release key"
else
  suffix="-debug-signed"
  echo "signing: DEBUG key (sideload only; no aab)"
fi
cd app
mkdir -p ../dist
for abi in arm64-v8a:android-arm64 x86_64:android-x64; do
  name=${abi%%:*} platform=${abi##*:}
  flutter build apk --release --target-platform "$platform"
  cp build/app/outputs/flutter-apk/app-release.apk "../dist/collab-$ver-android-$name$suffix.apk"
done
if [ -z "$suffix" ]; then
  flutter build appbundle --release --target-platform android-arm64,android-x64
  cp build/app/outputs/bundle/release/app-release.aab "../dist/collab-$ver-android.aab"
fi
ls -l ../dist/
