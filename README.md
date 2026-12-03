# SongNotes collab

The control app for SongNotes collaboration: projects, sessions, share links, people, roles and permissions, consent, contacts and messages, and talkback. Part of [SongNotes](https://github.com/SongNotesApp), by [Weird Brains](https://weirdbrains.com).

## Layout

- `crates/collab-core`: all behaviour; no UI and no platform code.
- `crates/collab-desktop`: the GPUI window (binary `collab`), a thin layer over collab-core.
- `crates/collab-bridge` and `app/`: the Android app (Flutter over flutter_rust_bridge, driven by `collab_core::driver`); see [docs/android.md](docs/android.md).
- `scripts/android`: the phone check on a headless emulator or a phone over USB.
- `scripts/virtual`: GUI checks that run only in a virtual X server.
- `vendor/libp2p-swarm`: see [vendor/README.md](vendor/README.md).

## Try it

`cargo run -p collab-desktop` opens the window. Make a project (Ctrl+N), make a link (Ctrl+L) and send it; on the other machine, `cargo run -p collab-desktop -- 'LINK'` (or paste the link into the join field) asks you to let them in. On one network the guest finds the host by discovery; to put the host's addresses in the link instead, start the host with `COLLAB_LINK_ADDRS=1`.

Permissions (Ctrl+4): the host clicks a person, then a permission to cycle allow, deny or the role default; "?" says why. Whoever owns the audio answers consent questions there (Ctrl+A always, Ctrl+O once, Ctrl+D no) and can revoke. To try consent without a stage app, `cargo run -p collab-core --example stage -- 'LINK' OWNER_ID guitar` asks to record OWNER_ID's guitar every half second. The virtual checks are `scripts/virtual/run-join.sh OUT` and `scripts/virtual/run-permissions.sh OUT`.

Status: C1 (the permission model, in [weirdnet-collab](https://crates.io/crates/weirdnet-collab) and [weirdnet-songnotes](https://crates.io/crates/weirdnet-songnotes)), C2 (projects, share links with QR codes, joining with host approval), C3 (people, roles, presence across apps, the audit view) C4 (the Permissions tab: overrides, consent once or always, revoke, and "?" for why), C4b (chat and contacts), C5 (stage apps rely on this app), C6 (talkback) and C7 (the Android app) are done. No releases yet.

Phone: build and install with the steps in [docs/android.md](docs/android.md). `scripts/android/run-phone.sh` runs the whole C7 check on a headless emulator (or `PHONE=1` on a phone over USB) against the scripted peer `cargo run -p collab-core --example peer`, and prints the measured talkback round trip.

Chat (Ctrl+5, or Ctrl+T to write): Enter sends; `@` and four characters from the start or end of someone's id mentions them, and the window tells them once. Everyone with chat rights can react; the author or the host can delete (the message keeps its place). The virtual check is `scripts/virtual/run-chat.sh OUT`.

Talkback (People, Ctrl+2): your mic starts muted in every project; Unmute mic opens it, or turn on Push to talk and hold "Hold to talk". Mute talkback silences everything you hear (the music is not touched); each person has Mute for me and a volume: − and +, a slider (0 to 200% in steps of 25), and the percentage itself, which you click and type (Enter applies, held to 0 to 200%; Escape leaves it). On People the host picks a person's role from a list (Role: Viewer ▾). A host (anyone with `mic.manage`) can mute one person's mic or everyone's. Viewers and listeners hear talkback but cannot talk. `COLLAB_AUDIO` picks the output (`pipewire`, `none`, `off` for no talkback, or the default device) and `COLLAB_MIC` the mic (`off`, `tone` for a test voice, `file:PATH` for a WAV in a loop, or the default capture device). Stage apps in collab mode ask whether someone talks and duck their music (the drum machine by 6 dB, `DRUMMACHINE_DUCK_DB`). The virtual check, on a private PipeWire, is `scripts/virtual/run-talk.sh OUT [DRUMMACHINE_BIN]`.

Contacts (Ctrl+K): copy your contact link (or show its QR code) and send it; paste someone's link into the add field to trust them. Someone who writes to you first shows up as a message request with Accept and Block. Trusted contacts see your status detail; anyone else sees only online or offline, and blocked identities see nothing and cannot write. Messages show queued, sent, delivered and read, and queued ones go out when the other side can be reached. In a conversation, "Invite as Editor to:" sends an invite card for a project you host; it works only for that contact, who joins with its Join button. Banning someone from a project also blocks them here. Name yourself with `COLLAB_NAME`. To see who is online, run a presence directory with `cargo run -p collab-core --example presence_directory` and start each app with the `COLLAB_PRESENCE=...` line it prints. The virtual check is `scripts/virtual/run-contacts.sh OUT` (after `cargo build -p collab-desktop && cargo build -p collab-core --example presence_directory`).
