#!/bin/bash
# Runs inside the virtual X server (called by run-join.sh). Drives two collab windows with xdotool and writes a report.
set -uo pipefail
out=$1 bin=$2
[ -z "${WAYLAND_DISPLAY:-}" ] || { echo "refusing: WAYLAND_DISPLAY is set" >&2; exit 3; }
case "${DISPLAY:-}" in :0|:1|"") echo "refusing: DISPLAY=${DISPLAY:-unset} is not a virtual server" >&2; exit 3;; esac
report=$out/report.txt; : >"$report"
fail=0
say() { echo "## $*" | tee -a "$report"; }
check() { local d=$1; shift; if "$@"; then say "PASS $d"; else say "FAIL $d"; fail=1; fi; }
waitfor() { # waitfor LOG PATTERN [TENTHS]
  for _ in $(seq "${3:-100}"); do grep -q -- "$2" "$1" && return 0; sleep 0.1; done; return 1
}
shot() { import -window root "$out/$1.png" 2>/dev/null && echo "## screenshot $1.png (virtual display)" >>"$report"; }
openbox --config-file "$(dirname "$0")/openbox-rc.xml" >"$out/wm.log" 2>&1 & wm=$!
sleep 1
run() { # run NAME [ARGS...]: starts a collab window with its own home
  local name=$1; shift
  COLLAB_HOME="$out/$name" COLLAB_LISTEN=/ip4/127.0.0.1/tcp/0 COLLAB_DISCOVERY=off COLLAB_LINK_ADDRS=1 COLLAB_AUDIO=off COLLAB_LOG=1 COLLAB_EXIT_AFTER_MS=120000 \
    "$bin" "$@" >"$out/$name.log" 2>&1 &
  echo $!
}
window_of() { xdotool search --pid "$1" 2>/dev/null | tail -1; }
focus() { xdotool windowactivate --sync "$1" 2>/dev/null || xdotool windowfocus "$1"; sleep 0.3; }

host=$(run host)
trap 'kill $host ${guest:-} $wm 2>/dev/null' EXIT
check "the host window opens" waitfor "$out/host.log" "window opened"
say "environment of the host app:"
tr '\0' '\n' </proc/$host/environ | grep -E '^(DISPLAY|WAYLAND_DISPLAY|XDG_RUNTIME_DIR)=' | tee -a "$report"
hw=$(window_of $host)
xdotool windowmove "$hw" 0 0; sleep 0.3
focus "$hw"
shot 01-host-empty

xdotool key ctrl+n; sleep 0.2
xdotool type --delay 30 "Summer Beat"; sleep 0.2
shot 02-typing-title
xdotool key Return
check "ctrl+n, typing and enter create a project" waitfor "$out/host.log" "Created Summer Beat"
xdotool key ctrl+l
check "ctrl+l makes a viewer link" waitfor "$out/host.log" "collab: link: weirdnet-songnotes://join/"
link=$(grep -o 'weirdnet-songnotes://join/[^ ]*' "$out/host.log" | tail -1)
say "link: $link"
sleep 0.5
shot 03-host-link-and-qr
qr_reads() { command -v zbarimg >/dev/null || { say "zbarimg missing: QR not checked"; return 0; }; [ "$(zbarimg -q --raw "$out/03-host-link-and-qr.png" 2>/dev/null | head -1)" = "$link" ]; }
check "the QR code on screen reads back as the link" qr_reads

guest=$(run guest "$link")
check "the guest window opens with the link" waitfor "$out/guest.log" "window opened"
gw=$(window_of $guest)
xdotool windowmove "$gw" 280 200; sleep 0.3
focus "$gw"
check "the link is ready to join" waitfor "$out/guest.log" "A join link"
xdotool key Return
check "enter asks the host and the guest waits" waitfor "$out/guest.log" "join: waiting for the host"
sleep 0.5
shot 04-guest-waiting

focus "$hw"
sleep 0.5
shot 05-host-sees-request
xdotool mousemove 669 226 click 1
two_links() { for _ in $(seq 50); do [ "$(grep -c "collab: link:" "$out/host.log")" = 2 ] && return 0; sleep 0.1; done; return 1; }
check "a mouse click on the open-link button makes a second link" two_links
sleep 0.3
xdotool key ctrl+a
check "ctrl+a lets the guest in" waitfor "$out/host.log" "collab: Let in"
check "the guest sees it is in, as a viewer" waitfor "$out/guest.log" "You are in, as Viewer" 150
focus "$gw"
sleep 0.5
shot 06-guest-in
check "the guest saved the project" grep -q '"title": "Summer Beat"' "$out/guest/library.json"
check "the host saved the guest as a member" grep -q "$(grep -o 'you are [^ ]*' "$out/guest.log" | head -1 | cut -d' ' -f3)" "$out/host/library.json"
check "the identity file is private" test "$(stat -c %a "$out/guest/identity.key")" = 600

focus "$hw"
xdotool key ctrl+2; sleep 2.5
shot 07-host-people
focus "$gw"
xdotool key ctrl+2; sleep 1
shot 08-guest-people

say "== C3: role change, activity, remove =="
focus "$hw"
changed=$(date +%s%N)
xdotool mousemove 742 323 click 1; sleep 0.5
shot 08b-host-role-list
xdotool mousemove ${EDITOR_X:-742} ${EDITOR_Y:-350} click 1
check "picking Editor from the role list makes the guest an editor" waitfor "$out/host.log" "is now Editor" 30
check "the role change reaches the guest app within the re-authorisation interval (5 s) plus a second" waitfor "$out/guest.log" "is now Editor" 60
say "role change seen by the guest after $(( ($(date +%s%N) - changed) / 1000000 )) ms"
xdotool key ctrl+3; sleep 0.5
shot 09-host-activity
focus "$gw"; xdotool key ctrl+3; sleep 0.5
shot 10-guest-activity
focus "$hw"; xdotool key ctrl+2; sleep 0.5
xdotool mousemove 840 323 click 1
check "a click on Remove removes the guest" waitfor "$out/host.log" "collab: Removed" 30
check "the guest app hears it was removed" waitfor "$out/guest.log" "You were removed" 70
sleep 0.5
left() { ! grep -q '"title": "Summer Beat"' "$out/guest/library.json"; }
check "the project left the guest's saved list" left
focus "$gw"; shot 11-guest-removed

say "result: $([ $fail = 0 ] && echo PASS || echo FAIL)"
exit $fail
