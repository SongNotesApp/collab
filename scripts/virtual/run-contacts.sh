#!/bin/bash
# The C4b contacts check in a virtual X server only, never on the live desktop: env -i, a private XDG_RUNTIME_DIR, no inherited DISPLAY or
# WAYLAND_DISPLAY, openbox as the window manager (scripts/virtual/openbox-rc.xml, no window frames). Ana and Bob add each other by contact link, write, see presence and who is online
# in a loopback presence directory; Ana invites Bob to a project from the conversation and he joins from the card.
# Usage: scripts/virtual/run-contacts.sh OUT_DIR
#   (CARGO_TARGET_DIR must hold the debug build: cargo build -p collab-desktop && cargo build -p collab-core --example presence_directory)
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
out=$(realpath -m "${1:?usage: run-contacts.sh OUT_DIR}")
rm -rf "$out"; mkdir -p "$out"
bin=${CARGO_TARGET_DIR:?set CARGO_TARGET_DIR}/${PROFILE:-debug}/collab
dir=${CARGO_TARGET_DIR}/${PROFILE:-debug}/examples/presence_directory
for b in "$bin" "$dir"; do [ -x "$b" ] || { echo "no binary at $b" >&2; exit 2; }; done
rt=$(mktemp -d /tmp/collab-rt.XXXXXX); chmod 700 "$rt"; mkdir -p "$rt/home"
trap 'rm -rf "$rt"' EXIT
env -i PATH=/usr/bin:/bin HOME="$rt/home" XDG_RUNTIME_DIR="$rt" LANG=C.UTF-8 \
  xvfb-run -a -s "-screen 0 1280x900x24 -nolisten tcp" dbus-run-session -- "$here/drive-contacts.sh" "$out" "$bin" "$dir"
