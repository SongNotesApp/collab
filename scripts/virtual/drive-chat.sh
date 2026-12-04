#!/bin/bash
# Runs inside the virtual X server (called by run-chat.sh). Drives two collab windows.
set -uo pipefail
out=$1 bin=$2
[ -z "${WAYLAND_DISPLAY:-}" ] || { echo "refusing: WAYLAND_DISPLAY is set" >&2; exit 3; }
case "${DISPLAY:-}" in :0|:1|"") echo "refusing: DISPLAY=${DISPLAY:-unset} is not a virtual server" >&2; exit 3;; esac
report=$out/report.txt; : >"$report"
fail=0
say() { echo "## $*" | tee -a "$report"; }
check() { local d=$1; shift; if "$@"; then say "PASS $d"; else say "FAIL $d"; fail=1; fi; }
waitfor() { for _ in $(seq "${3:-100}"); do grep -q -- "$2" "$1" && return 0; sleep 0.1; done; return 1; }
shot() { import -window root "$out/$1.png" 2>/dev/null && echo "## screenshot $1.png (virtual display)" >>"$report"; }
openbox --config-file "$(dirname "$0")/openbox-rc.xml" >"$out/wm.log" 2>&1 & wm=$!
sleep 1
run() {
  local name=$1; shift
  COLLAB_HOME="$out/$name" COLLAB_LISTEN=/ip4/127.0.0.1/tcp/0 COLLAB_DISCOVERY=off COLLAB_LINK_ADDRS=1 COLLAB_LOG=1 COLLAB_EXIT_AFTER_MS=120000 \
    "$bin" "$@" >"$out/$name.log" 2>&1 &
  echo $!
}
window_of() { xdotool search --pid "$1" 2>/dev/null | tail -1; }
focus() { xdotool windowactivate --sync "$1" 2>/dev/null || xdotool windowfocus "$1"; sleep 0.3; }
click() { xdotool mousemove "$1" "$2"; sleep 0.3; xdotool click 1; sleep 0.5; }

host=$(run host)
trap 'kill $host ${guest:-} $wm 2>/dev/null' EXIT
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
check "the guest is in" waitfor "$out/guest.log" "in as Viewer" 150
gid=$(grep -o 'you are [^ ]*' "$out/guest.log" | head -1 | cut -d' ' -f3)
tail4=${gid: -4}

say "== the host mentions the guest =="
focus "$hw"; xdotool key ctrl+5; sleep 0.3
xdotool type --delay 20 "rolling in 5, ready @$tail4?"; xdotool key Return
check "the host's message is sent" waitfor "$out/host.log" "chat: sent" 30
check "the guest is told it was mentioned" waitfor "$out/guest.log" "mention: .* in Jam: rolling in 5, ready @$tail4?" 60
shot 01-host-chat

say "== the guest answers =="
focus "$gw"; xdotool key ctrl+5; sleep 0.3
xdotool type --delay 20 "ready"; xdotool key Return
check "the guest's message is sent" waitfor "$out/guest.log" "chat: sent" 30
saved() { for _ in $(seq 60); do grep -q '"text": "ready"' "$out/host/library.json" 2>/dev/null && return 0; sleep 0.1; done; return 1; }
check "the host keeps it in the project's history" saved
sleep 1.5
shot 02-guest-chat

say "== the host reacts to the answer and deletes it =="
focus "$hw"; sleep 1
shot 03-host-sees-answer
click 536 281   # 👍 on the guest's message (the second)
check "a click on 👍 reacts" waitfor "$out/host.log" "chat: reacted 👍" 30
click 482 281   # its Delete (before the reactions, so it does not move)
check "a click on Delete deletes it" waitfor "$out/host.log" "chat: deleted" 30
gone() { for _ in $(seq 60); do grep -q '"deleted": \[' "$out/host/library.json" 2>/dev/null && return 0; sleep 0.1; done; return 1; }
check "the deletion is saved, the message keeps its place" gone
focus "$gw"; sleep 2; shot 04-guest-sees-deletion

say "result: $([ $fail = 0 ] && echo PASS || echo FAIL)"
exit $fail
