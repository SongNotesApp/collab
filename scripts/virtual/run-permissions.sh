#!/bin/bash
# The C4 check in a virtual X server only, never on the live desktop: env -i, a private XDG_RUNTIME_DIR, no inherited DISPLAY or
# WAYLAND_DISPLAY, openbox as the window manager (scripts/virtual/openbox-rc.xml, no window frames). A host window, a guest window (the audio's owner) and a stand-in stage app
# (examples/stage.rs, SDK client only) on loopback: the host sets a project-level override for the stage app, the guest answers
# its consent question and takes the grant back, and the host's "?" names the rule that decided.
# Usage: scripts/virtual/run-permissions.sh OUT_DIR
#   (CARGO_TARGET_DIR must hold the debug builds: cargo build -p collab-desktop && cargo build -p collab-core --example stage)
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
out=$(realpath -m "${1:?usage: run-permissions.sh OUT_DIR}")
rm -rf "$out"; mkdir -p "$out"
bin=${CARGO_TARGET_DIR:?set CARGO_TARGET_DIR}/${PROFILE:-debug}/collab
stage=$CARGO_TARGET_DIR/${PROFILE:-debug}/examples/stage
for b in "$bin" "$stage"; do [ -x "$b" ] || { echo "no binary at $b" >&2; exit 2; }; done
rt=$(mktemp -d /tmp/collab-rt.XXXXXX); chmod 700 "$rt"; mkdir -p "$rt/home"
trap 'rm -rf "$rt"' EXIT
env -i PATH=/usr/bin:/bin HOME="$rt/home" XDG_RUNTIME_DIR="$rt" LANG=C.UTF-8 \
  xvfb-run -a -s "-screen 0 1280x900x24 -nolisten tcp" dbus-run-session -- "$here/drive-permissions.sh" "$out" "$bin" "$stage"
