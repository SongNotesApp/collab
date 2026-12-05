#!/usr/bin/env bash
# Starts or stops the headless Android emulator used for the store screenshots (no window, no audio, read only, under `env -i`,
# a private XDG_RUNTIME_DIR: it never touches a desktop session).  usage: emulator.sh start|stop
set -euo pipefail
: "${ANDROID_HOME:=$HOME/Android/Sdk}"
: "${AVD:=Medium_Phone_API_37.0}"
: "${SERIAL:=emulator-5600}"
ADB=$ANDROID_HOME/platform-tools/adb
case "${1:-}" in
  start)
    if "$ADB" devices | grep -q "^$SERIAL\s*device"; then echo "already up"; exit 0; fi
    run=$(mktemp -d)
    env -i HOME="$HOME" ANDROID_HOME="$ANDROID_HOME" ANDROID_SDK_ROOT="$ANDROID_HOME" XDG_RUNTIME_DIR="$run" \
      PATH="$ANDROID_HOME/platform-tools:$ANDROID_HOME/emulator:/usr/bin:/bin" \
      nohup emulator -avd "$AVD" -port "${SERIAL#emulator-}" -no-window -no-audio -read-only -no-snapshot \
      -no-boot-anim -gpu swiftshader_indirect > "${LOG:-/tmp/store-shots-emulator.log}" 2>&1 &
    "$ADB" -s "$SERIAL" wait-for-device
    until [ "$("$ADB" -s "$SERIAL" shell getprop sys.boot_completed | tr -d '\r')" = 1 ]; do sleep 2; done
    "$ADB" -s "$SERIAL" shell svc power stayon true
    "$ADB" -s "$SERIAL" shell input keyevent KEYCODE_WAKEUP
    "$ADB" -s "$SERIAL" shell wm dismiss-keyguard >/dev/null 2>&1 || true
    echo "up: $SERIAL" ;;
  stop)
    q="-avd $AVD -port ${SERIAL#emulator-} -no-window"
    "$ADB" -s "$SERIAL" emu kill >/dev/null 2>&1 || true
    for _ in $(seq 20); do pgrep -f -- "$q" >/dev/null || break; sleep 1; done
    pkill -f -- "$q" 2>/dev/null || true ;;
  *) echo "usage: $0 start|stop" >&2; exit 2 ;;
esac
