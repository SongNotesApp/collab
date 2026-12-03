#!/usr/bin/env bash
# The C7 check, end to end on a headless emulator: the phone app against the scripted desktop
# peer (`cargo run -p collab-core --example peer`). The phone creates a project and an Editor
# link, the peer joins and the phone lets it in from the notification-backed request, the peer
# asks to record and the phone answers Always, the phone adds the peer by a contact deep link,
# a direct message goes each way, and both unmute: the phone plays back what it hears (mic
# `echo`), so the peer measures the voice round trip and prints `peer: rtt N ms`.
#
#   scripts/android/run-phone.sh            build, boot an emulator if none, run, write $OUT
#   NO_BUILD=1 scripts/android/run-phone.sh reuse the last APK and peer build
#   PHONE=1 scripts/android/run-phone.sh    the same on a real phone over USB (an arm64 build;
#                                           the first USB device unless SERIAL is set)
#
# Both sides reach each other over adb: `adb forward` takes the peer to the phone's listener and
# `adb reverse` takes the phone to the peer's, so no Wi-Fi or firewall is involved.
#
# Environment: ANDROID_HOME (default ~/Android/Sdk), AVD (Medium_Phone_API_37.0), SERIAL
# (emulator-5600), OUT (./phone-run), TALK_SECS (30), KEEP_EMULATOR=1 to leave it running.
# The emulator runs with no window and no audio, under `env -i`, so it never touches a desktop
# session. Screenshots, the peer log and logcat go to $OUT.
set -euo pipefail
cd "$(dirname "$0")/../.."
ROOT=$PWD
: "${ANDROID_HOME:=$HOME/Android/Sdk}"
: "${AVD:=Medium_Phone_API_37.0}"
if [ -n "${PHONE:-}" ]; then
  : "${SERIAL:=$("${ANDROID_HOME:-$HOME/Android/Sdk}/platform-tools/adb" devices | awk 'NR > 1 && $2 == "device" && $1 !~ /^emulator-/ { print $1; exit }')}"
  [ -n "$SERIAL" ] || { echo "PHONE=1: no phone in adb devices (USB debugging on, allowed?)" >&2; exit 1; }
  ABI=android-arm64
else
  : "${SERIAL:=emulator-5600}"
  ABI=android-x64
fi
: "${OUT:=$ROOT/phone-run}"
: "${TALK_SECS:=30}"
ADB=$ANDROID_HOME/platform-tools/adb
PEER_PORT=4111
mkdir -p "$OUT"
SHOTS=$OUT
. "$ROOT/scripts/android/ui.sh"
say() { printf '== %s\n' "$*"; }
fail() { printf 'FAIL: %s\n' "$*" >&2; exit 1; }

TARGET=${CARGO_TARGET_DIR:-$ROOT/target}
APK=$ROOT/app/build/app/outputs/flutter-apk/app-debug.apk
if [ -z "${NO_BUILD:-}" ]; then
  say "building the peer and the test APK"
  cargo build -q -p collab-core --example peer
  (cd app && flutter build apk --debug --target-platform "$ABI" \
    --dart-define=COLLAB_MIC=echo --dart-define=COLLAB_LISTEN=/ip4/0.0.0.0/tcp/4011 \
    --dart-define=COLLAB_LINK_ADDRS=/ip4/127.0.0.1/tcp/14011 --dart-define=COLLAB_SEMANTICS=true \
    --dart-define=COLLAB_DISCOVERY=false --dart-define=COLLAB_NAME=Phone) > "$OUT/build.log" 2>&1 \
    || fail "APK build (see $OUT/build.log)"
fi
PEER=$TARGET/debug/examples/peer
[ -x "$PEER" ] || fail "no peer at $PEER"

EMU_PID=
if [ -z "${PHONE:-}" ] && ! "$ADB" devices | grep -q "^$SERIAL\s*device"; then
  say "starting the emulator headless ($AVD on $SERIAL)"
  env -i HOME="$HOME" ANDROID_HOME="$ANDROID_HOME" ANDROID_SDK_ROOT="$ANDROID_HOME" \
    PATH="$ANDROID_HOME/platform-tools:$ANDROID_HOME/emulator:/usr/bin:/bin" \
    emulator -avd "$AVD" -port "${SERIAL#emulator-}" -no-window -no-audio -read-only -no-snapshot \
    -no-boot-anim -gpu swiftshader_indirect > "$OUT/emulator.log" 2>&1 &
  EMU_PID=$!
fi
PEER_DIR=$(mktemp -d)
cleanup() {
  [ -n "${PEER_PID:-}" ] && kill "$PEER_PID" 2>/dev/null || true
  ad logcat -d > "$OUT/logcat.txt" 2>/dev/null || true
  if [ -n "$EMU_PID" ] && [ -z "${KEEP_EMULATOR:-}" ]; then ad emu kill >/dev/null 2>&1 || kill "$EMU_PID" 2>/dev/null || true; fi
  ad reverse --remove tcp:$PEER_PORT > /dev/null 2>&1 || true
  ad forward --remove tcp:14011 > /dev/null 2>&1 || true
  rm -rf "$PEER_DIR"
}
trap cleanup EXIT
ad wait-for-device
until [ "$(ad shell getprop sys.boot_completed | tr -d '\r')" = 1 ]; do sleep 2; done
ad shell svc power stayon true
ad shell input keyevent KEYCODE_WAKEUP

say "installing the app fresh"
ad install -r "$APK" > /dev/null
ad shell pm clear app.songnotes.collab > /dev/null
ad shell pm grant app.songnotes.collab android.permission.RECORD_AUDIO
ad shell pm grant app.songnotes.collab android.permission.POST_NOTIFICATIONS
ad forward tcp:14011 tcp:4011 > /dev/null
ad reverse tcp:$PEER_PORT tcp:$PEER_PORT > /dev/null
ad logcat -c
ad shell am start -n app.songnotes.collab/.MainActivity > /dev/null
ui_wait '^Contacts / Tab' 60 > /dev/null || fail "the app did not start"

say "starting the peer"
mkfifo "$PEER_DIR/in"
"$PEER" "$PEER_DIR/home" "$PEER_PORT" "/ip4/127.0.0.1/tcp/$PEER_PORT" < "$PEER_DIR/in" > "$OUT/peer.log" 2>&1 &
exec 3> "$PEER_DIR/in"
PEER_PID=$!
peer() { echo "$*" >&3; }
peer_wait() { # REGEX [SECONDS]
  local i=0; while [ "$i" -lt "${2:-30}" ]; do grep -qE -- "$1" "$OUT/peer.log" && return 0; sleep 1; i=$((i + 1)); done
  fail "peer never printed /$1/ (see $OUT/peer.log)"
}
log_wait() { # REGEX [SECONDS]: a flutter logcat line
  local i=0; while [ "$i" -lt "${2:-30}" ]; do ad logcat -d -s flutter | grep -qE -- "$1" && return 0; sleep 1; i=$((i + 1)); done
  fail "the app never logged /$1/"
}
peer_wait '^peer: ready'

say "1. the phone creates a project and an Editor link"
ui_tap '^Projects / Tab'
ui_field 1; ui_type "Phone song"; ui_tap '^Create$'; ui_hide_keyboard
ui_tap '^Editor link$'
LINK=$(ui_wait '^weirdnet-songnotes://join/' 20 | sed 's/|[0-9]*|[0-9]*$//')
ui_shot 01-link

say "2. the peer joins; the phone is notified and lets it in"
peer join "$LINK"
log_wait 'CB notice: join:'
ad shell dumpsys notification --noredact | grep -q "android.title=String (Join request)" || fail "no join notification"
ui_shot 02-join-request
ui_tap '^Let in$'
peer_wait 'You are in Phone song: as Editor'

say "3. consent: the peer asks to record, the phone answers Always"
peer ask stream.record vocals
peer_wait 'can stream.record vocals: NeedsConsent'
log_wait 'CB notice: consent:'
ui_shot 03-consent
ui_tap '^Always$'
ui_wait 'may record your audio \(vocals\) · always' 20 > /dev/null
peer ask stream.record vocals
peer_wait 'can stream.record vocals: Allowed'

say "4. contacts: the phone opens the peer's contact link (a deep link)"
peer contact
peer_wait '^peer: contact '
CONTACT=$(grep -m1 -oE 'weirdnet-contact://[^ ]+' "$OUT/peer.log")
ad shell am start -a android.intent.action.VIEW -d "\"$CONTACT\"" app.songnotes.collab > /dev/null
ui_wait '^contact: added Desk' 20 > /dev/null

say "5. a direct message each way"
ui_field 1; ui_type "hello from the phone"; ui_tap '^Send$'; ui_hide_keyboard
peer_wait 'Message request from .*: hello from the phone'
peer accept
peer_wait '^peer: accept '
peer dm hello back from the desk
peer_wait '^peer: dm Ok'
ui_wait '^hello back from the desk' 30 > /dev/null
ad shell dumpsys notification --noredact | grep -q "android.text=String (hello back from the desk)" || fail "no message notification"
ui_shot 04-dm

say "6. talkback: both unmute; the phone plays back what it hears"
ui_tap '^Project / Tab'
ui_tap '^Unmute mic$'
peer unmute
ui_wait '^Mic: open' 20 > /dev/null
sleep "$TALK_SECS"
ui_shot 05-talk
peer quit
sleep 1
grep -oE 'peer: rtt [0-9]+' "$OUT/peer.log" | awk '{print $3}' | sort -n > "$OUT/rtt.txt" || true
[ -s "$OUT/rtt.txt" ] || fail "no voice came back (see $OUT/peer.log)"
awk '{a[NR]=$1} END {printf "rtt: n=%d min=%d median=%d max=%d ms\n", NR, a[1], a[int((NR+1)/2)], a[NR]}' "$OUT/rtt.txt" | tee "$OUT/summary.txt"
say "PASS (screenshots and logs in $OUT)"
