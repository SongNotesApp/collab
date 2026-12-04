#!/bin/bash
# Runs inside the virtual X server (called by run-contacts.sh). Drives two collab windows and a presence directory.
set -uo pipefail
out=$1 bin=$2 dirbin=$3
[ -z "${WAYLAND_DISPLAY:-}" ] || { echo "refusing: WAYLAND_DISPLAY is set" >&2; exit 3; }
case "${DISPLAY:-}" in :0|:1|"") echo "refusing: DISPLAY=${DISPLAY:-unset} is not a virtual server" >&2; exit 3;; esac
report=$out/report.txt; : >"$report"
fail=0
say() { echo "## $*" | tee -a "$report"; }
check() { local d=$1; shift; if "$@"; then say "PASS $d"; else say "FAIL $d"; fail=1; fi; }
waitfor() { for _ in $(seq "${3:-100}"); do grep -q -- "$2" "$1" && return 0; sleep 0.1; done; return 1; }
shot() { import -window root "$out/$1.png" 2>/dev/null && echo "## screenshot $1.png (virtual display)" >>"$report"; }
openbox --config-file "$(dirname "$0")/openbox-rc.xml" >"$out/wm.log" 2>&1 & wm=$!
"$dirbin" >"$out/directory.log" 2>&1 & dir=$!
sleep 1
waitfor "$out/directory.log" "COLLAB_PRESENCE=" 50 || { say "FAIL the presence directory starts"; exit 1; }
presence=$(grep -o 'COLLAB_PRESENCE=[^ ]*' "$out/directory.log" | cut -d= -f2-)
run() {
  local name=$1; shift
  COLLAB_HOME="$out/$name" COLLAB_NAME=$name COLLAB_PRESENCE="$presence" COLLAB_LISTEN=/ip4/127.0.0.1/tcp/0 COLLAB_DISCOVERY=off \
    COLLAB_LINK_ADDRS=1 COLLAB_LOG=1 COLLAB_EXIT_AFTER_MS=150000 "$bin" "$@" >"$out/$name.log" 2>&1 &
  echo $!
}
window_of() { xdotool search --pid "$1" 2>/dev/null | tail -1; }
focus() { xdotool windowactivate --sync "$1" 2>/dev/null || xdotool windowfocus "$1"; sleep 0.3; }
click() { xdotool mousemove "$1" "$2"; sleep 0.3; xdotool click 1; sleep 0.5; }

ana=$(run Ana)
trap 'kill $ana ${bob:-} $dir $wm 2>/dev/null' EXIT
check "Ana's window opens" waitfor "$out/Ana.log" "window opened"
tr '\0' '\n' </proc/$ana/environ | grep -E '^(DISPLAY|WAYLAND_DISPLAY|XDG_RUNTIME_DIR)=' | tee -a "$report"
aw=$(window_of $ana); xdotool windowmove "$aw" 0 0; focus "$aw"
xdotool key ctrl+n; xdotool type --delay 30 "Jam"; xdotool key Return
check "Ana creates Jam" waitfor "$out/Ana.log" "Created Jam"
xdotool key ctrl+k
check "Ana's contact link" waitfor "$out/Ana.log" "contact link: weirdnet-contact://"
alink=$(grep -o 'weirdnet-contact://[^ ]*' "$out/Ana.log" | tail -1)

bob=$(run Bob)
check "Bob's window opens" waitfor "$out/Bob.log" "window opened"
bw=$(window_of $bob); xdotool windowmove "$bw" 280 200; focus "$bw"
say "== Bob adds Ana by her link and writes; on Ana's side it is a request =="
xdotool key ctrl+k; sleep 0.3
check "Bob's contact link" waitfor "$out/Bob.log" "contact link: weirdnet-contact://"
blink=$(grep -o 'weirdnet-contact://[^ ]*' "$out/Bob.log" | tail -1)
xdotool type --delay 5 "$alink"; xdotool key Return
check "Bob adds Ana" waitfor "$out/Bob.log" "contact: added Ana" 30
xdotool type --delay 20 "hi Ana, it's Bob"; xdotool key Return
check "Bob's message is sent" waitfor "$out/Bob.log" "dm: sent" 50
check "Ana sees a message request" waitfor "$out/Ana.log" "request: .*: hi Ana, it's Bob" 50
check "Bob sees Ana online" waitfor "$out/Bob.log" "presence: Ana online" 150
focus "$aw"; sleep 1.2; shot 01-ana-request

say "== Ana accepts by adding Bob back, and answers =="
xdotool type --delay 5 "$blink"; xdotool key Return
check "Ana adds Bob" waitfor "$out/Ana.log" "contact: added Bob" 30
xdotool type --delay 20 "hey Bob"; xdotool key Return
check "Ana's answer is sent" waitfor "$out/Ana.log" "dm: sent" 50
check "Bob gets it" waitfor "$out/Bob.log" "dm: Ana: hey Bob" 50
readd() { for _ in $(seq 80); do grep -q '"Read"' "$out/Ana/contacts.json" 2>/dev/null && return 0; sleep 0.1; done; return 1; }
check "both are listed online in the directory" waitfor "$out/Ana.log" "online: .*Bob" 250
sleep 1.5; shot 02-ana-conversation

say "== Ana invites Bob to Jam from the conversation; he joins from the card =="
click 421 641   # "Jam" under "Invite as Editor to:"
check "a click on Jam sends the invite" waitfor "$out/Ana.log" "invite: sent for" 50
check "Bob is told about the invite" waitfor "$out/Bob.log" "invite: Ana invited you to Jam as Editor" 50
focus "$bw"; sleep 1.5; shot 03-bob-card
sleep 0.5; shot 03b-bob-card-title
click 595 829   # Join, first on the card
check "a click on Join gets him in" waitfor "$out/Bob.log" "join: in as Editor" 80
sleep 1.5; shot 04-bob-in
check "Ana's message to Bob shows read" readd

say "result: $([ $fail = 0 ] && echo PASS || echo FAIL)"
exit $fail
