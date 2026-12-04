#!/bin/bash
# Runs inside the virtual X server (called by run-permissions.sh). Drives two collab windows and a stand-in stage app.
set -uo pipefail
out=$1 bin=$2 stagebin=$3
[ -z "${WAYLAND_DISPLAY:-}" ] || { echo "refusing: WAYLAND_DISPLAY is set" >&2; exit 3; }
case "${DISPLAY:-}" in :0|:1|"") echo "refusing: DISPLAY=${DISPLAY:-unset} is not a virtual server" >&2; exit 3;; esac
report=$out/report.txt; : >"$report"
fail=0
say() { echo "## $*" | tee -a "$report"; }
check() { local d=$1; shift; if "$@"; then say "PASS $d"; else say "FAIL $d"; fail=1; fi; }
waitfor() { # waitfor LOG PATTERN [TENTHS]
  for _ in $(seq "${3:-100}"); do grep -q -- "$2" "$1" && return 0; sleep 0.1; done; return 1
}
count() { grep -c -- "$2" "$1" 2>/dev/null || true; }
waitcount() { # waitcount LOG PATTERN N [TENTHS]
  for _ in $(seq "${4:-100}"); do [ "$(count "$1" "$2")" -ge "$3" ] && return 0; sleep 0.1; done; return 1
}
shot() { import -window root "$out/$1.png" 2>/dev/null && echo "## screenshot $1.png (virtual display)" >>"$report"; }
openbox --config-file "$(dirname "$0")/openbox-rc.xml" >"$out/wm.log" 2>&1 & wm=$!
sleep 1
run() {
  local name=$1; shift
  COLLAB_HOME="$out/$name" COLLAB_LISTEN=/ip4/127.0.0.1/tcp/0 COLLAB_DISCOVERY=off COLLAB_LINK_ADDRS=1 COLLAB_LOG=1 COLLAB_EXIT_AFTER_MS=150000 \
    "$bin" "$@" >"$out/$name.log" 2>&1 &
  echo $!
}
window_of() { xdotool search --pid "$1" 2>/dev/null | tail -1; }
focus() { xdotool windowactivate --sync "$1" 2>/dev/null || xdotool windowfocus "$1"; sleep 0.3; }
click() { xdotool mousemove "$1" "$2"; sleep 0.3; echo "## pointer: $(xdotool getmouselocation 2>/dev/null) host=$hw guest=${gw:-}" >>"$report"; xdotool click 1; sleep 0.5; }

host=$(run host)
trap 'kill $host ${guest:-} ${st:-} $wm 2>/dev/null' EXIT
check "the host window opens" waitfor "$out/host.log" "window opened"
tr '\0' '\n' </proc/$host/environ | grep -E '^(DISPLAY|WAYLAND_DISPLAY|XDG_RUNTIME_DIR)=' | tee -a "$report"
hw=$(window_of $host); xdotool windowmove "$hw" 0 0; focus "$hw"
xdotool key ctrl+n; xdotool type --delay 30 "Jam"; xdotool key Return
check "a project is created" waitfor "$out/host.log" "Created Jam"
xdotool key ctrl+shift+l
check "an open viewer link" waitfor "$out/host.log" "collab: link: weirdnet-songnotes://join/"
link=$(grep -o 'weirdnet-songnotes://join/[^ ]*' "$out/host.log" | tail -1)

guest=$(run guest "$link")
check "the guest window opens" waitfor "$out/guest.log" "window opened"
gw=$(window_of $guest); xdotool windowmove "$gw" 280 200; focus "$gw"
waitfor "$out/guest.log" "A join link" >/dev/null
xdotool key Return
check "the guest is in, as a viewer" waitfor "$out/guest.log" "in as Viewer" 150
gid=$(grep -o 'you are [^ ]*' "$out/guest.log" | head -1 | cut -d' ' -f3)

"$stagebin" "$link" "$gid" guitar 120 >"$out/stage.log" 2>&1 & st=$!
check "the stage app joins with the SDK alone" waitfor "$out/stage.log" "stage: joined as Member" 100
check "a viewer may not record by default, and the reason says so" waitfor "$out/stage.log" "stage: denied | the viewer role does not have it by default" 50

say "== the host sets an override for the stage app =="
focus "$hw"; xdotool key ctrl+4; sleep 0.8
shot 01-host-permissions
click 562 296   # the second person button: the stage app (people are listed in join order)
check "a click picks the stage app" waitfor "$out/host.log" "permissions: overrides for" 20
shot 02-host-stage-picked
click 606 591   # the stream.record chip
check "a click on stream.record sets allow for the stage app" waitfor "$out/host.log" "override: stream.record for .* is now allow" 30
check "the stage app now needs the owner's consent" waitfor "$out/stage.log" "stage: needs owner's consent | a rule for this person allows it" 50
shot 03-host-override-allow

say "== the owner answers in the guest window =="
focus "$gw"; xdotool key ctrl+4
q_seen() { sleep 7; true; }
q_seen
shot 04-guest-question
xdotool key ctrl+a
check "ctrl+a says yes, always" waitfor "$out/guest.log" "consent: .* may, always" 50
check "the stage app may record, and says why" waitfor "$out/stage.log" "stage: allowed" 50
sleep 6
shot 05-guest-granted
xdotool key ctrl+r
check "ctrl+r takes the always grant back" waitfor "$out/guest.log" "consent: revoked" 50
check "the stage app needs consent again" waitcount "$out/stage.log" "stage: needs owner's consent" 2 50
sleep 6
shot 06-guest-revoked

say "== the host asks why, then flips the override to deny =="
focus "$hw"
click 509 591   # its "?"
check "? names the rule that decided" waitfor "$out/host.log" "why: a rule for this person allows it (rule [^,]*, set by you)" 30
shot 07-host-why
click 606 591   # the stream.record chip
check "a second click sets deny" waitfor "$out/host.log" "override: stream.record for .* is now deny" 30
check "the stage app is denied by the rule" waitfor "$out/stage.log" "stage: denied | a rule for this person denies it" 50
shot 08-host-deny
focus "$gw"; sleep 6; shot 09-guest-rights

say "result: $([ $fail = 0 ] && echo PASS || echo FAIL)"
exit $fail
