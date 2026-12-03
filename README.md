# SongNotes collab

The control app for SongNotes collaboration: projects, sessions, share links, people, roles and permissions, consent, contacts and messages, and talkback. Part of [SongNotes](https://github.com/SongNotesApp), by [Weird Brains](https://weirdbrains.com).

## Layout

- `crates/collab-core`: all behaviour; no UI and no platform code.

Status: C1 (the permission model, in [weirdnet-collab](https://crates.io/crates/weirdnet-collab) and [weirdnet-songnotes](https://crates.io/crates/weirdnet-songnotes)) is done. C2 has started in `collab-core`: your identity (a key in a private file), the project list (create, rename, remove, save and load), share links and direct invites, join requests with host approval, and opening `weirdnet-songnotes://` links. The GPUI window and the network side of joining come next.
