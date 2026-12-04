# Changelog

All notable changes to this project are recorded here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

- Streaming comes from the published [weirdnet-streaming](https://crates.io/crates/weirdnet-streaming) 0.1 (the successor of weirdnet-audio-stream, which collab used at 0.1).

### Added

- This app's launcher icon: `branding/icon.svg` is a near-black ink rounded square, logo F's smooth jade-to-cobalt loop ring with a magenta stripe, and three linked nodes in a triangle (yellow and magenta) in the centre. The title bar draws it. `scripts/branding/apply-icon.sh` renders the Android legacy plates and the adaptive-icon foreground (`icon-foreground.svg`) plus an ink background at every density. The shared brand mark stays in `logo-white.svg` and `logo-black.svg`.

- The SongNotes theme, on the desktop and the phone. Colours come from the shared tokens (`vendor/songnotes-theme`, an identical copy of the drum machine's `songnotes-theme` crate with its contrast tests; the phone reads the generated `app/lib/theme/tokens.dart` and `theme.dart`, all written by the drum machine's `scripts/theme/sync.sh`): near-black ink, cobalt for what is on, a dark jade for yes (Let in, Always) and a dark magenta for no, jade for mentions and talking, magenta for a failed delivery. The QR code stays black on white. Nothing moved and nothing behaves differently. A logo slot, `branding/icon.svg` (a working loop-ring-and-note logo until m3talsmith picks one), is drawn in the desktop title bar and rendered into the Android launcher icons by `scripts/branding/apply-icon.sh`.

- Every shown value you can change is editable (B). A person's talkback volume is typed as a percentage beside its slider, on the desktop (next to −, + and a new 0 to 200% slider) and on the phone; a typed value outside 0 to 200% is held to the edge and the status line says so. A person's role is picked from a list instead of one button per role, on both. `collab_core::text::{typed_volume, volume_percent, assignable_roles, MAX_VOLUME}` and `Driver::type_volume` hold the rules; the bridge exposes `type_volume` and `assignable_roles`.

- The session transport and who may listen (CA, weirdnet-songnotes 0.11).
  - The collab app serves `/songnotes/transport` (`Net::transport`). Only you, members of a project you host, and their apps get in. A stage app on your machine opening a project you host makes it the session. You start, stop and retime it, and so does any member (or a member's app) whom that project allows `transport.control`.
  - Stage apps report their network peer through their own collab app, which vouches for it to the host. Asking `Peers` on the local channel returns each member app's `route.connect` decision for your audio. The host answers without queueing a consent question, and the stage app keeps the answer in a `PeerGate` for its stream authoriser.
  - The local view carries the host's addresses, so a stage app can follow the host's transport.

- The Android app (C7), in `app/` over `crates/collab-bridge`. Contacts come first: your contact link and QR, adding by link or deep link, message requests, conversations and invite cards. Then projects with join and share links, letting people in, roles, consent answers and revocation, chat, and talkback with the mic button in the thumb zone and push to talk. Join requests, consent questions, mentions, messages and invites raise system notifications. A microphone foreground service keeps talkback going with the screen off, and a Wi-Fi multicast lock lets local discovery work. Dart holds no rules: everything runs in `collab_core::driver::Driver`, the app's loop without a UI, which the desktop can share.
- `scripts/android/run-phone.sh`: the C7 check end to end on a headless emulator, or on a phone over USB, against the scripted peer `cargo run -p collab-core --example peer`. It measures the talkback round trip (109–139 ms on the emulator).

- Talkback (C6). The app captures your mic and plays everyone else's on a bus of its own. Your mic starts muted on every start and every project change, with optional push to talk. Each person you hear has a volume and a mute for you, and Mute talkback silences all of it. A host (`mic.manage`) can mute one person or everyone, and a kick takes the person's voice out. Viewers and listeners hear but do not talk. A voice is a 48 kHz mono raw PCM stream marked as talkback, served only to members. Stage apps ask `Talking` on the local channel to duck their music. Devices come from `COLLAB_AUDIO` (`pipewire`, `none`, `off`, default) and `COLLAB_MIC` (`off`, `tone`, `file:PATH`, default).
- Stage apps on this machine (the drum machine, the monitor, the controller) can rely on the collab app for their collaboration controls (C5). The app lists itself in the local registry (`SONGNOTES_REGISTRY`, default `$XDG_RUNTIME_DIR/songnotes/instances`) and serves `/songnotes/local` to the apps listed there. For a stage app it fetches the fresh project view and the host's certificate, and reports the stage app's presence to the host. It also opens a panel when asked (People, Chat and Settings go to their tabs) and comes to the front, and shows a stage app's status line under People. A host now signs stage certificates (`Req::Cert`).

### Changed

- A contact link carries the addresses set with `link_addrs`, as join links do.
- Needs weirdnet-songnotes 0.9, weirdnet-collab 0.3, weirdnet-audio-engine 0.4 and weirdnet-audio-stream 0.1. CI installs the ALSA and PipeWire development packages.
