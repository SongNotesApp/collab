#!/usr/bin/env bash
# Run from a clean checkout of the tag in a neutral directory (the Dart snapshot embeds the checkout path).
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
root=$(pwd)
# Build paths are remapped so no build-machine path ends up in the native library (cargokit reads this variable, with
# the flags separated by 0x1f).
sep=$(printf "\037")
export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$root=/build/collab${sep}--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo${sep}--remap-path-prefix=${RUSTUP_HOME:-$HOME/.rustup}=/rustup${sep}--remap-path-prefix=$HOME=/home/user"
ver=$(sed -n 's/^version: *\([0-9][^+ ]*\).*/\1/p' app/pubspec.yaml)
props=$root/app/android/key.properties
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
  rm -rf build/rust_lib_*/jniLibs build/app/intermediates/merged_native_libs build/app/intermediates/stripped_native_libs build/app/outputs # one ABI per apk, native library rebuilt
  flutter build apk --release --target-platform "$platform"
  cp build/app/outputs/flutter-apk/app-release.apk "../dist/collab-$ver-android-$name$suffix.apk"
done
if [ -z "$suffix" ]; then
  flutter build appbundle --release --target-platform android-arm64,android-x64
  cp build/app/outputs/bundle/release/app-release.aab "../dist/collab-$ver-android.aab"
fi
chmod 644 ../dist/*
ls -l ../dist/
