#!/bin/bash
# The C4b chat check in a virtual X server only, never on the live desktop: env -i, a private XDG_RUNTIME_DIR, no inherited DISPLAY or
# WAYLAND_DISPLAY, openbox as the window manager (scripts/virtual/openbox-rc.xml, no window frames). A host and a guest window on loopback chat: a mention notifies the guest, the guest
# answers, the host reacts and deletes.
# Usage: scripts/virtual/run-chat.sh OUT_DIR
#   (CARGO_TARGET_DIR must hold the debug build: cargo build -p collab-desktop)
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
out=$(realpath -m "${1:?usage: run-chat.sh OUT_DIR}")
rm -rf "$out"; mkdir -p "$out"
bin=${CARGO_TARGET_DIR:?set CARGO_TARGET_DIR}/${PROFILE:-debug}/collab
for b in "$bin"; do [ -x "$b" ] || { echo "no binary at $b" >&2; exit 2; }; done
rt=$(mktemp -d /tmp/collab-rt.XXXXXX); chmod 700 "$rt"; mkdir -p "$rt/home"
trap 'rm -rf "$rt"' EXIT
env -i PATH=/usr/bin:/bin HOME="$rt/home" XDG_RUNTIME_DIR="$rt" LANG=C.UTF-8 \
  xvfb-run -a -s "-screen 0 1280x900x24 -nolisten tcp" dbus-run-session -- "$here/drive-chat.sh" "$out" "$bin"
