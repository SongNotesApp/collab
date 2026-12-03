# SongNotes collab

The control app for SongNotes collaboration: projects, sessions, share links, people, roles and permissions, consent, contacts and messages, and talkback. Part of [SongNotes](https://github.com/SongNotesApp), by [Weird Brains](https://weirdbrains.com).

## Layout

- `crates/collab-core`: all behaviour; no UI and no platform code.
- `crates/collab-desktop`: the GPUI window (binary `collab`), a thin layer over collab-core.
- `scripts/virtual`: GUI checks that run only in a virtual X server.
- `vendor/libp2p-swarm`: see [vendor/README.md](vendor/README.md).

## Try it

`cargo run -p collab-desktop` opens the window. Make a project (Ctrl+N), make a link (Ctrl+L) and send it; on the other machine, `cargo run -p collab-desktop -- 'LINK'` (or paste the link into the join field) asks you to let them in. On one network the guest finds the host by discovery; to put the host's addresses in the link instead, start the host with `COLLAB_LINK_ADDRS=1`.

Status: C1 (the permission model, in [weirdnet-collab](https://crates.io/crates/weirdnet-collab) and [weirdnet-songnotes](https://crates.io/crates/weirdnet-songnotes)) and C2 (projects, share links with QR codes, joining over the network with host approval, expiry and revocation, the first window) are done. No releases yet.
