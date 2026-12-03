#!/bin/bash
# The C6 talkback check with real windows and real audio streams, in a virtual X server and a private PipeWire only (never the live
# desktop or the user's audio): env -i, a private XDG_RUNTIME_DIR, no inherited DISPLAY or WAYLAND_DISPLAY, one null sink. Two collab
# windows (a host and an editor, each with its own home and registry, as two people on two machines) talk with a test voice as the mic
# (COLLAB_MIC=tone: a known signal, not a real microphone); optionally the editor's drum machine in collab mode ducks under talkback.
# Usage: scripts/virtual/run-talk.sh OUT_DIR [DRUMMACHINE_BIN]   (CARGO_TARGET_DIR must hold the build: cargo build -p collab-desktop)
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
out=$(realpath -m "${1:?usage: run-talk.sh OUT_DIR [DRUMMACHINE_BIN]}")
dm=${2:+$(realpath "$2")}
rm -rf "$out"; mkdir -p "$out"
bin=${CARGO_TARGET_DIR:?set CARGO_TARGET_DIR}/${PROFILE:-debug}/collab
[ -x "$bin" ] || { echo "no binary at $bin (cargo build -p collab-desktop)" >&2; exit 2; }
pw=$("$here/private-pipewire.sh")
cleanup() { kill "$(cat "$pw/pid")" "$(cat "$pw/wp.pid")" 2>/dev/null || true; rm -rf "$pw"; }
trap cleanup EXIT
mkdir -p "$pw/home"
env -i PATH=/usr/bin:/bin HOME="$pw/home" XDG_RUNTIME_DIR="$pw" PIPEWIRE_RUNTIME_DIR="$pw" PIPEWIRE_REMOTE=pipewire-dm LANG=C.UTF-8 \
  STOP_AT="${STOP_AT:-}" xvfb-run -a -s "-screen 0 2048x1000x24 -nolisten tcp" dbus-run-session -- "$here/drive-talk.sh" "$out" "$bin" "$dm"
