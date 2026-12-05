#!/bin/bash
# Runs the collab window in a virtual X server only, never on the live desktop (env -i, a private XDG_RUNTIME_DIR, openbox without
# frames, no talkback audio, loopback only), to check and screenshot the version by the title and its About tooltip.
# Usage: scripts/virtual/run-version.sh OUT_DIR   (CARGO_TARGET_DIR must hold the debug build: cargo build -p collab-desktop;
#   PROFILE=release picks release; VERSION_AT is where the label sits, client pixels)
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
out=$(realpath -m "${1:?usage: run-version.sh OUT_DIR}")
rm -rf "$out"; mkdir -p "$out"
bin=${CARGO_TARGET_DIR:?set CARGO_TARGET_DIR}/${PROFILE:-debug}/collab
[ -x "$bin" ] || { echo "no binary at $bin" >&2; exit 2; }
rt=$(mktemp -d /tmp/collab-rt.XXXXXX); chmod 700 "$rt"; mkdir -p "$rt/home"
trap 'rm -rf "$rt"' EXIT
env -i PATH=/usr/bin:/bin HOME="$rt/home" XDG_RUNTIME_DIR="$rt" LANG=C.UTF-8 VERSION_AT="${VERSION_AT:-}" \
  COLLAB_HOME="$out/home" COLLAB_LISTEN=/ip4/127.0.0.1/tcp/0 COLLAB_DISCOVERY=off COLLAB_AUDIO=off COLLAB_LOG=1 COLLAB_EXIT_AFTER_MS=30000 \
  xvfb-run -a -s "-screen 0 1280x900x24 -nolisten tcp" dbus-run-session -- "$here/drive-version.sh" "$out" "$bin"
