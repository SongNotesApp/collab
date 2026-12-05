#!/usr/bin/env bash
# iOS release build of the Flutter app (macOS with Xcode only), for App Store Connect and TestFlight.
# Usage: scripts/dist-ios.sh [export|upload]   (default export: dist/collab-VER-ios.ipa; upload: send the build to App Store Connect)
#
# Signing is Xcode's automatic signing with the team in app/ios/Runner.xcodeproj (DEVELOPMENT_TEAM) and the Apple ID signed in
# under Xcode > Settings > Accounts. The archive is built unsigned and the export signs it for the App Store (a cloud-managed
# Apple Distribution certificate and an App Store profile, made on demand), so no device has to be registered. Upload needs the
# app record in App Store Connect (bundle id com.weirdbrains.songnotes.collab). FLUTTER selects the Flutter SDK (default: flutter).
set -euo pipefail
cd "$(dirname "$0")/.."
root=$(pwd)
mode=${1:-export}
flutter=${FLUTTER:-flutter}
team=$(sed -n 's/.*DEVELOPMENT_TEAM = \([A-Z0-9]*\);.*/\1/p' app/ios/Runner.xcodeproj/project.pbxproj | head -1)
ver=$(sed -n 's/^version: *\([0-9][^+ ]*\).*/\1/p' app/pubspec.yaml)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cat > "$work/options.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>method</key><string>app-store-connect</string>
<key>teamID</key><string>$team</string>
<key>signingStyle</key><string>automatic</string>
<key>destination</key><string>$mode</string>
<key>uploadSymbols</key><true/>
</dict></plist>
PLIST
cd app
"$flutter" build ios --release --no-codesign
(cd ios && pod install)
xcodebuild -workspace ios/Runner.xcworkspace -scheme Runner -configuration Release -sdk iphoneos -destination 'generic/platform=iOS' \
  -archivePath "$work/Runner.xcarchive" archive CODE_SIGNING_ALLOWED=NO
xcodebuild -exportArchive -archivePath "$work/Runner.xcarchive" -exportOptionsPlist "$work/options.plist" -exportPath "$work/out" \
  -allowProvisioningUpdates
if [ "$mode" = export ]; then
  mkdir -p "$root/dist"
  cp "$work"/out/*.ipa "$root/dist/collab-$ver-ios.ipa"
  ls -l "$root/dist/collab-$ver-ios.ipa"
fi
