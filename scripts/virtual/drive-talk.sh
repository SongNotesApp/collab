#!/bin/bash
# Runs inside the virtual X server (called by run-talk.sh).
set -uo pipefail
out=$1 bin=$2 dmbin=${3:-}
[ -z "${WAYLAND_DISPLAY:-}" ] || { echo "refusing: WAYLAND_DISPLAY is set" >&2; exit 3; }
case "${DISPLAY:-}" in :0|:1|"") echo "refusing: DISPLAY=${DISPLAY:-unset} is not a virtual server" >&2; exit 3;; esac
report=$out/report.txt; : >"$report"
fail=0
say() { echo "## $*" | tee -a "$report"; }
check() { local d=$1; shift; if "$@"; then say "PASS $d"; else say "FAIL $d"; fail=1; fi; }
waitfor() { for _ in $(seq "${3:-100}"); do grep -q -- "$2" "$1" && return 0; sleep 0.1; done; return 1; }
shot() { import -window root "$out/$1.png" 2>/dev/null && echo "## screenshot $1.png (virtual display)" >>"$report"; }
window_of() { xdotool search --pid "$1" 2>/dev/null | tail -1; }
focus() { xdotool windowactivate --sync "$1" 2>/dev/null || xdotool windowfocus "$1"; sleep 0.3; }
click_in() { xdotool mousemove --window "$1" "$2" "$3"; sleep 0.3; xdotool click 1; sleep 0.5; }
stop_at() { [ "${STOP_AT:-}" = "$1" ] && { say "stopped at $1"; exit 0; }; }
# the latest "talk:" line of a log after a mark (line number)
talk_after() { tail -n +"$2" "$1" | grep "^talk: " | tail -1; }
# hears LOG MARK: a speaker was played after MARK with a level above 0.1
hears() { for _ in $(seq "${3:-80}"); do tail -n +"$2" "$1" | grep "^talk: " | grep -Eq "level 0\.([1-9]|0[0-9]*[1-9]{2})"; [ $? = 0 ] && return 0; sleep 0.1; done; return 1; }
silent_since() { ! tail -n +"$2" "$1" | grep "^talk: " | tail -2 | grep -Eq "level 0\.[1-9]"; }
mark() { wc -l <"$1"; }
openbox --config-file "$(dirname "$0")/openbox-rc.xml" >"$out/wm.log" 2>&1 & wm=$!
sleep 1
run() {
  local name=$1; shift
  SONGNOTES_REGISTRY="$out/reg-$name" COLLAB_HOME="$out/$name" COLLAB_LISTEN=/ip4/127.0.0.1/tcp/0 COLLAB_DISCOVERY=off COLLAB_LINK_ADDRS=1 \
    COLLAB_AUDIO=pipewire COLLAB_MIC=tone COLLAB_LOG=1 COLLAB_EXIT_AFTER_MS=180000 "$bin" "$@" >>"$out/$name.log" 2>&1 &
  echo $!
}

host=$(run host)
trap 'kill $host ${guest:-} ${dm:-} ${rec:-} $wm 2>/dev/null' EXIT
check "the host's window opens with talkback" waitfor "$out/host.log" "talkback: mic loop, output"
waitfor "$out/host.log" "window opened" >/dev/null
tr '\0' '\n' </proc/$host/environ | grep -E '^(DISPLAY|WAYLAND_DISPLAY|XDG_RUNTIME_DIR|PIPEWIRE_RUNTIME_DIR)=' | tee -a "$report"
hw=$(window_of $host); xdotool windowmove "$hw" 0 0; focus "$hw"
xdotool key ctrl+n; xdotool type --delay 30 "Jam"; xdotool key Return
check "the host creates a project" waitfor "$out/host.log" "Created Jam"
pid=$(grep -o 'Created Jam ([^)]*)' "$out/host.log" | head -1 | sed 's/.*(\(.*\))/\1/')
xdotool key ctrl+e
check "an editor link" waitfor "$out/host.log" "collab: link: weirdnet-songnotes://join/"
link=$(grep -o 'weirdnet-songnotes://join/[^ ]*' "$out/host.log" | tail -1)

guest=$(run guest "$link")
check "the editor's window opens" waitfor "$out/guest.log" "window opened"
gw=$(window_of $guest); xdotool windowmove "$gw" 1024 0; focus "$gw"
waitfor "$out/guest.log" "A join link" >/dev/null
xdotool key Return
waitfor "$out/guest.log" "waiting for the host" 100 >/dev/null
focus "$hw"; sleep 1; xdotool key ctrl+a
check "the guest is in, as an editor" waitfor "$out/guest.log" "in, as Editor" 200
focus "$hw"; xdotool key ctrl+2
focus "$gw"; xdotool key ctrl+2
sleep 3
check "both mics start muted and send nothing" sh -c "talk() { grep '^talk: ' \"\$1\" | tail -1; }; talk '$out/host.log' | grep -q 'mic muted can_talk true sent 0' && talk '$out/guest.log' | grep -q 'mic muted can_talk true sent 0'"
shot 01-muted
stop_at people

say "== the host unmutes =="
m=$(mark "$out/guest.log")
focus "$hw"; click_in "$hw" ${MIC_X:-341} ${MIC_Y:-210}
check "the host's mic is open" waitfor "$out/host.log" "collab: Mic unmuted" 30
check "the editor hears the host" hears "$out/guest.log" "$m" 100
shot 02-host-talks

say "== the editor unmutes: both ways =="
m=$(mark "$out/host.log")
focus "$gw"; click_in "$gw" ${MIC_X:-341} ${MIC_Y:-210}
check "the editor's mic is open" waitfor "$out/guest.log" "collab: Mic unmuted" 30
check "the host hears the editor" hears "$out/host.log" "$m" 100
rec_file="$out/sink.wav"
pw-record --target dm-null-sink -P stream.capture.sink=true --rate 48000 --channels 2 "$rec_file" 2>"$out/capture.log" & rec=$!
sleep 3; kill $rec 2>/dev/null; wait $rec 2>/dev/null; rec=
peak=$(ffmpeg -hide_banner -nostats -i "$rec_file" -af volumedetect -f null - 2>&1 | grep -o 'max_volume: [-0-9.]* dB' | head -1)
say "the null sink while both talk: $peak"
check "the voices reach the audio device (the private null sink)" sh -c "echo '$peak' | grep -Eq 'max_volume: -([0-9]|[1-3][0-9])\.[0-9]* dB'"
shot 03-both-talk

if [ -n "$dmbin" ]; then
  say "== the editor's drum machine ducks under talkback =="
  SONGNOTES_REGISTRY="$out/reg-guest" DRUMMACHINE_AUDIO=pipewire DRUMMACHINE_STAGE_STORE="$out/dm/stage.json" DRUMMACHINE_LOG=1 \
    DRUMMACHINE_CONFIG="$out/dm/settings.json" DRUMMACHINE_EXIT_AFTER_MS=60000 "$dmbin" --collab "$pid" >>"$out/dm.log" 2>&1 & dm=$!
  check "the drum machine opens in collab mode" waitfor "$out/dm.log" "window opened" 200
  check "it ducks while the host talks" waitfor "$out/dm.log" "duck gain 0\.[0-9]* talking true" 200
fi

say "== the host types the editor's volume (B) =="
focus "$hw"; click_in "$hw" ${VOL_X:-400} ${VOL_Y:-351}; sleep 0.3
xdotool key BackSpace BackSpace BackSpace BackSpace BackSpace; xdotool type --delay 40 "50"; xdotool key Return
check "a typed 50 sets the volume to 50%" waitfor "$out/host.log" "collab: .* at 50%" 30
sleep 1; shot 03b-volume-typed   # a repaint can lag the status line on the virtual display
click_in "$hw" ${VOL_X:-400} ${VOL_Y:-351}; sleep 0.3
xdotool key BackSpace BackSpace BackSpace BackSpace BackSpace; xdotool type --delay 40 "300"; xdotool key Return
check "a typed 300 is held to 200% and the status says so" waitfor "$out/host.log" "limited to 200% (allowed 0 to 200%)" 30
click_in "$hw" ${VOLSLIDER_X:-329} ${VOL_Y:-351}; sleep 0.5
shot 03c-volume-slider-100   # the slider's middle stop: the field shows 100% again (see the screenshot)

say "== the host mutes the editor for everyone =="
m=$(mark "$out/guest.log")
focus "$hw"; click_in "$hw" ${HOSTMUTE_X:-475} ${HOSTMUTE_Y:-351}
check "the editor's mic is forced off" sh -c "for i in \$(seq 60); do tail -n +$m '$out/guest.log' | grep -q '^talk: mic forced' && exit 0; sleep 0.1; done; exit 1"
shot 04-host-muted

say "== the editor mutes talkback for themself =="
focus "$gw"; click_in "$gw" ${LISTEN_X:-775} ${LISTEN_Y:-210}
sleep 3
m=$(mark "$out/guest.log"); sleep 3
check "the editor hears nothing" silent_since "$out/guest.log" "$m"
shot 05-listen-muted
say "result: $([ $fail = 0 ] && echo all passed || echo FAILURES)"
exit $fail
