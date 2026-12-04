#!/bin/bash
# The C2 check in a virtual X server only, never on the live desktop: env -i, a private XDG_RUNTIME_DIR, no inherited DISPLAY or
# WAYLAND_DISPLAY, openbox as the window manager (scripts/virtual/openbox-rc.xml, no window frames). Two collab windows on loopback: the host creates a project and a link, the guest
# opens the link and asks to join, the host lets them in, the guest sees the project.
# Usage: scripts/virtual/run-join.sh OUT_DIR    (CARGO_TARGET_DIR must hold the debug build: cargo build -p collab-desktop)
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
out=$(realpath -m "${1:?usage: run-join.sh OUT_DIR}")
rm -rf "$out"; mkdir -p "$out"
bin=${CARGO_TARGET_DIR:?set CARGO_TARGET_DIR}/${PROFILE:-debug}/collab
[ -x "$bin" ] || { echo "no binary at $bin (cargo build -p collab-desktop)" >&2; exit 2; }
rt=$(mktemp -d /tmp/collab-rt.XXXXXX); chmod 700 "$rt"; mkdir -p "$rt/home"
trap 'rm -rf "$rt"' EXIT
env -i PATH=/usr/bin:/bin HOME="$rt/home" XDG_RUNTIME_DIR="$rt" LANG=C.UTF-8 \
  xvfb-run -a -s "-screen 0 1280x900x24 -nolisten tcp" dbus-run-session -- "$here/drive-join.sh" "$out" "$bin"
