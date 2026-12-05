# Handoff

Running notes, newest first.

## 2026-12-05: store screenshots

- `scripts/store-shots/` (see its README): Play phone set from the headless emulator and App Store 6.9-inch iPhone and 13-inch iPad sets from the iOS Simulator, over demo data (`app/integration_test/demo_backend.dart`, so no network or peer), captioned versions, feature graphic and icon, in fastlane's layout. Raw captures are in `store-shots/raw/`. No Play tablet sets: the app has no tablet layout.
- `main.dart` loads the Rust library from the process on iOS (`ExternalLibrary.process`): frb's default loader looks for a framework that does not exist because the library is linked into the app. The simulator build itself needed no fix here (collab has no signalsmith-stretch).

## 2026-12-04: the iOS app

- `app/ios` (Flutter 3.50), bundle id com.weirdbrains.songnotes.collab (app.songnotes.* is held by a free personal team), team VN3DD67MWN with automatic signing. `app/rust_builder/ios` builds the bridge crate with cargokit as a static library (frameworks AudioToolbox, AVFoundation, CoreAudio, Security, SystemConfiguration and libc++).
- `scripts/dist-ios.sh [export|upload]`: unsigned archive, then an App Store export that signs it (no registered device needed). Upload needs the App Store Connect app record. The simulator build fails in signalsmith-stretch's bindgen (the `ios-sim` triple), device builds work.

## 2026-12-04: the version shows in the app

- Ask: "There should also be a version that shows on the app, to help us know what version is installed." The desktop title bar has `v1.0.1 · 1a2b3c4` small after "SongNotes collab", with an About tooltip (`About: SongNotes collab 1.0.1 · build 1a2b3c4`); the phone's top bar ends with it (long-press for About). `--version` prints `collab 1.0.1 (1a2b3c4)`.
- `build.rs` in collab-desktop and collab-bridge stamps it (`src/version.rs`, the same file as the drum machine's): the short hash only when the crate is tracked by the git checkout around it, `-dirty` for uncommitted tracked changes, `dev` for a debug build; a source tarball shows the plain version, `SONGNOTES_GIT_HASH` overrides. The bridge has `version_label` and `version_about`. See docs/packaging.md.
- Checked: 6 tests per crate, a widget test, `scripts/virtual/run-version.sh` on a virtual display (`--version`, the label, the tooltip).

## 2026-12-04: Windows and macOS builds

- What changed: the desktop window now builds and draws without a system title bar on Windows (x86_64) and macOS (Apple Silicon), with its own window controls (upper right on Windows, upper left on macOS; the system traffic lights are moved off the window). PipeWire stays Linux only. New `scripts/dist-windows.ps1`, `scripts/dist-macos.sh` and the Release workflow (`windows-2022` and `macos-15` runners) make the zip, exe, dmg and tar.gz; `release.toml` lists them. Release is 1.0.1 because 1.0.0 was tagged before this work.
- Checked: macOS aarch64 `cargo check` on a real Mac build host, Windows `cargo check` for the gnu target on Linux, fmt, clippy `-D warnings`. Not tested: the window on real Windows or macOS (title bar drag, controls, hidden traffic lights); only the release workflow's `--version` smoke runs there.
- Not done: no Authenticode or Developer ID signing and no notarization (no credentials; docs/packaging.md lists what is needed), no WiX installer, no Windows arm64.

## 2026-12-04: release packaging for 1.0.0

- Linux packaging: `scripts/dist-linux.sh`, `dist-linux-container.sh`, `package-smoke.sh`, `sign-dist.sh` and `post-release.sh`, nfpm configs and the desktop entry in `packaging/`, the Arch recipe in `packaging/arch`. Android: release signing in `app/android` (key from `SONGNOTES_ANDROID_*`, never in git) and `scripts/dist-android.sh`.
- `release.toml` has the platform matrix, GitHub files and TAUR package; the homepage is https://songnotes.weirdbrains.com everywhere; README and `docs/packaging.md` rewritten for users; host names, scratch paths and personal names removed from docs.
- Checked: fmt, clippy `-D warnings`, workspace tests, `run validate`.

## 2026-12-04: weirdnet-streaming

- `collab-core` (talkback) depends on weirdnet-streaming 0.1.0 instead of weirdnet-audio-stream 0.1; the API it uses is unchanged. Also finished: the chromeless X11 work that was left uncommitted (a missing trait import and an unused one fixed; commits 6c7411b and 0105c72), and the virtual drives' click positions, which had been calibrated with the openbox title bar and are now 20 px higher (the join, chat, contacts and permissions checks all failed until then).
- Checked: fmt, clippy `-D warnings`, workspace tests; virtual display (debug windows): `run-talk.sh` 17 (with the drum machine in collab mode), `run-chat.sh` 12, `run-contacts.sh` 17, `run-join.sh` 18, `run-permissions.sh` 17, all pass. Phone emulator: see the end of this entry.

## 2026-12-04: per-app launcher icon

- `branding/icon.svg` is this app's icon (ink rounded square, logo F's smooth ring, three linked nodes in yellow and magenta). `logo-white.svg` / `logo-black.svg` are the shared note-in-the-ring mark. Android adaptive icons: ink background, `icon-foreground.svg` scaled into the safe zone, `ic_launcher_round` in the manifest. The title bar embeds `icon.svg`.

## 2026-12-03: the SongNotes theme

- `vendor/songnotes-theme` is a copy of the drum machine's `crates/songnotes-theme`, and `app/lib/theme/{tokens,theme}.dart` come from it too (do not edit them here: change the crate there and run its `scripts/theme/sync.sh ../collab`). The crate is a workspace member; its test fails if `app/lib/theme/tokens.dart` is stale.
- Desktop (`collab-desktop/src/app.rs`): the named colours point at tokens; buttons take `theme::text_on(fill)`; the title bar draws `branding/icon.svg` (GPUI `img`, 18 px). Phone: `app.dart` keeps its names (`bg`, `panel`, `accent`, `ok`, `no`, `dim`) as aliases of tokens and uses `songNotesTheme()`; the remaining literal colours are tokens. The QR code keeps black on white for scanning.
- Logo slot: `branding/icon.svg` (README there); `scripts/branding/apply-icon.sh` rendered the Android launcher icons. No Linux packages here yet.
- Checked: fmt, clippy, workspace tests, 14 widget tests; virtual display: `run-join.sh` 18, `run-chat.sh` 12, `run-permissions.sh` 17, `run-contacts.sh` 17 checks, all pass; screenshots in `~/logs/theme/collab-*`. `scripts/android/run-phone.sh` (headless emulator) also passes, including talkback (rtt 108 ms).

## 2026-12-03: B every shown value editable

- What changed:
  - collab-core: `text::{ASSIGNABLE_ROLES, assignable_roles, MAX_VOLUME, volume_percent, typed_volume}` and `Driver::type_volume` ("{name} at 80%", or "limited to 200% (allowed 0 to 200%)").
  - collab-bridge: `type_volume`, `RoleChoice`, `assignable_roles()`; frb regenerated.
  - Phone (`app/lib/ui/project.dart`): a `VolumeField` beside each volume slider; a role dropdown replaces the Make Viewer/Editor buttons.
  - Desktop: `Focus::Volume` / `Action::Volume` in `ui.rs`; the percentage on People is a typed field, with a 9-stop slider (0 to 200%) beside − and +; the "→ role" buttons became one `Role: X ▾` list (`role_menu`, closed by a click elsewhere).
  - `scripts/virtual/drive-join.sh` opens the role list, then picks Editor (and Remove moved to its new place). `drive-talk.sh` types 50 (50%), then 300 (held to 200%, the status says so), clicks the slider back to 100%, and its host-mute click follows the new layout.
- Audit: the rest is read-only by design (presence, link state, activity, record of consent answers, the talkback level meter). Project titles have no rename API.
- Checks: fmt, clippy, the workspace tests, `flutter analyze`, `flutter test` (a typed volume, a role from the list), and the join and talk drives on a virtual display (all pass).

## 2026-12-03: CA the session transport and who may listen

- What changed:
  - weirdnet-songnotes 0.11.0 (released):
    - `Here::peer` and `Req::Here { peer }`.
    - `Req::Peers` / `Resp::Peers(Vec<PeerRight>)`, for `PEER_PERMISSIONS` (`route.connect`).
    - `local::Req::Peers` with `local::peers_from`.
    - `LocalView::host_addrs`.
    - `stage::PeerGate`, which fails closed.
    - The new fields are skipped when empty, so the 0.10 encoding (and the golden test) is unchanged.
  - collab-core:
    - `Library::decide`: a decision without side effects.
    - `Shared::{note_here_as, user_of_peer, acting_for, peer_rights, session_project, set_session_project, may_control_transport, may_follow_transport}`.
    - `HostService` takes `Here { peer }` and answers `Peers` (members only, `not-asked-for` otherwise).
    - `Net::start_with` serves `TransportService` with `transport_authorizer`. `Net::transport()` returns it.
    - The Answerer passes the stage app's peer to `Here`, fills `host_addrs` and answers local `Peers`.
- Checks:
  - `tests/session.rs`:
    - Peers are vouched for.
    - The guest's controller needs consent, then is allowed after the host's grant, with nothing queued.
    - A wrong permission is refused.
    - An engineer gets `transport.control` refused; as an editor the start rolls the host's transport.
    - The host's drum machine stops it.
    - A stranger is refused `not-member`.
  - The whole workspace passes fmt, clippy and tests.
- Not yet: stage apps use it (the drum machine's `--collab` mode following the session transport, and gating links with `PeerGate`). That is the next commit, in drummachine.

## 2026-12-03: C7 the Android app

- What changed:
  - `collab_core::driver::Driver`: the app's loop and state without a UI (the same rounds as the desktop), with `screen()`, `take_notices()` for system notifications, and one method per action. `text` and `paths` moved from the desktop into collab-core. `talk::echo_pair()` plays back what it hears, for measuring. Contact links now carry `link_addrs`, as join links do.
  - `crates/collab-bridge` (flutter_rust_bridge 2.13, package `collab_bridge`): mirror structs and calls. `screen_if_changed()` lets the app redraw only on a change, which keeps it idle. Without it, `uiautomator` could never dump the tree, and nothing redrew for no reason.
  - `app/`: Flutter, with tabs for Contacts, Projects, Project and Chat; the mic button in the thumb zone and push to talk; notifications; a microphone foreground service; a Wi-Fi multicast lock; share; `weirdnet-songnotes://` and `weirdnet-contact://` deep links. Details are in [docs/android.md](docs/android.md).
  - `crates/collab-core/examples/peer.rs`: a scripted peer on the driver (stdin commands), whose clicks time the voice round trip. `scripts/android/run-phone.sh` and `ui.sh`: the C7 check on a headless emulator or (`PHONE=1`) a phone over USB, all over adb forward and reverse.
- Checks:
  - `tests/driver.rs` covers two drivers on loopback (link and approve, consent Always, message request then trust, a DM, a mention, an invite card, muted start, unmute heard, host mute), plus contact links carrying link addresses. `collab-bridge/tests/api.rs` passes. Dart: 12 widget tests, and `flutter analyze` is clean.
  - Emulator (headless, `env -i`), five passing runs of the whole acceptance: link made and approved from the join notification; consent answered Always and then Allowed; contact added by deep link; a DM each way with a notification; talk. The round trip was 109, 119 or 139 ms, the same for every click within a run (21–37 clicks per run). The loopback baseline is 119 ms.
  - Builds: the arm64 release APK (34.4 MB) and `cargo build --release -p collab-desktop`. Nothing released.
- Known limits:
  - No real phone yet. Device audio latency, echo on the speaker, discovery on phone Wi-Fi and NAT are all unverified. The emulator has no audio.
  - The desktop still runs its own loop; moving it onto the driver is next for it. Every change to `src/api` needs `flutter_rust_bridge_codegen generate` and then `cargo fmt`. 10473fb went out without the second step and failed CI; fixed in 19faa46.

## 2026-12-03: C6 talkback

- What changed:
  - Crates: [weirdnet-audio-engine 0.4.0](https://crates.io/crates/weirdnet-audio-engine/0.4.0) (input sources, `talkback`: mic switch, gate, speaker bus, ducker) and 0.4.1 (gain ramp); [weirdnet-songnotes 0.9.0](https://crates.io/crates/weirdnet-songnotes/0.9.0) (`talk`, `Req::{Talk, Mic, MuteMic}`, local `Talking`); [weirdnet-audio-record 0.2.0](https://crates.io/crates/weirdnet-audio-record/0.2.0) (`SourceKind::Talkback`).
  - `collab-core`:
    - `Shared` keeps a `TalkRoom` per hosted project. `talk_state` drops anyone who is no longer a member and keeps them muted.
    - `HostService` answers `Talk` (`mic.listen` or `mic.talk`), `Mic` (`mic.talk`; the stream id must be the caller's own) and `MuteMic` (`mic.manage`).
    - `talk::Talkback` runs the devices and `talk::TalkLink` does the work: capture through the gate into a 48 kHz mono stream (with the `kind=talkback` parameter) served to members only; subscriptions to the voices you may hear; `tick` (announce, read the room, follow the voices, apply a forced mute); `follow` (a project change mutes); `mute_mic`; per-person volume kept across reconnects. `LoopSource` is the honest test mic. The local `Talking` request is answered from the bus.
  - Desktop: a Talkback block above People, with the mic first, push to talk with Hold to talk, Mute talkback, and Mute everyone for `mic.manage`. Each person gets a talking light, Mute for me, volume and a host mic mute. `COLLAB_AUDIO`, `COLLAB_MIC`, and `talk:` log lines under `COLLAB_LOG`.
  - CI: ALSA and PipeWire dev packages, freed runner disk, line-table debug info. Two runs had died with a linker bus error from a full disk, and one because the PipeWire headers were missing.
- Checks:
  - `tests/talk.rs` (three people on loopback): mics start muted and send nothing; once unmuted, host and editor hear each other; the viewer hears both and cannot talk; per-person mute; Talking for stage apps; host mute, mute-all sparing the host, an editor refused `mic.manage`; a kick removes and mutes; a project change mutes. Measured pipeline latency (capture block → send tick → loopback → 60 ms jitter buffer → output): 60–71 ms over five runs.
  - `scripts/virtual/run-talk.sh` (real windows, private PipeWire null sink, `COLLAB_MIC=tone`), all passed. Covers: muted at start; host unmutes and the editor hears; the editor unmutes and the host hears; the null sink peaks at −6.3 dB while both talk; the editor's drum machine ducks (gain 0.507 at 6 dB); the host's per-person mute forces the editor's mic off; the editor's Mute talkback leaves them hearing nothing.
  - Re-run after the layout change: `run-join.sh` passes again (role and Remove clicks moved; it runs with `COLLAB_AUDIO=off`); `run-permissions.sh`, `run-chat.sh` and `run-contacts.sh` pass; the drum machine's `run-collab.sh` is 25/25 again.
- Known limits: talkback is raw PCM (no codec yet), so expect about 0.77 Mbit/s per voice. A new joiner is heard by others once their views refresh (up to 5 s). Device latency comes on top of the 60–71 ms pipeline.

## 2026-12-03: C5 the collab app answers for stage apps

- What changed:
  - [weirdnet-songnotes 0.8.0](https://crates.io/crates/weirdnet-songnotes) (`stage`, `local`, `Req::Cert`) and weirdnet-collab 0.3.
  - `collab-core`:
    - The host signs stage certificates (`Req::Cert`, from `view_for`).
    - `local::Answerer` serves `/songnotes/local` to the apps listed in the owner-only registry. `View` returns the fresh view and the host's certificate (made here for a hosted project; fetched from the host for a joined one and cached until the rights change), and reports the stage app's presence to the host. `Open` and `Status` wait in `Net::local_events`.
    - `Net::start_with(…, Some(registry))`.
    - The user's key never leaves this app.
  - Desktop:
    - Lists itself in the registry (`SONGNOTES_REGISTRY`, default `$XDG_RUNTIME_DIR/songnotes/instances`).
    - A stage app's Open selects the project, goes to the panel's tab (People, Chat; Settings and Stage go to Permissions) and comes to the front.
    - Status lines show under People.
- Checks:
  - `tests/local.rs`: hosted and joined projects, the host's certificate for the guest, presence at the host, the stored certificate after the collab app is gone, Open and Status, a stranger refused.
  - End to end with real windows: the drum machine's `scripts/virtual/run-collab.sh` (25/25).

## 2026-12-03: C4b done: project chat, contacts and direct messages, inviting a contact

- What changed:
  - [weirdnet-collab 0.2.0](https://crates.io/crates/weirdnet-collab) adds the `chat` module (signed messages, mentions, reactions, deletion that keeps the place) and closes the C4 audit gap. A grant or revocation signed on the owner's node now carries an audit entry the owner signs too, and the host checks it matches before logging it. [weirdnet-songnotes 0.5.0](https://crates.io/crates/weirdnet-songnotes) carries those entries and adds `Say`, `React`, `Unsay` and `Chat`.
  - `collab-core`:
    - Chat: `Library::{say, react, unsay, chat_since}` on the host, `Net::{say, react, unsay, pull_chat}` on a guest. The chat is saved with the library. A guest who is out drops it.
    - Contacts (`social`): `Shared` holds a [weirdnet-contacts](https://crates.io/crates/weirdnet-contacts) book, and `Net` serves its protocol next to the collab one. New: `Net::{contact_link, add_contact, send_text, exchange, mark_read, presence_of, invite_contact, accept_invite}`.
    - Presence: `publish_presence` and `refresh_online` use a [weirdnet-presence](https://crates.io/crates/weirdnet-presence) directory and leave out blocked identities. `Shared::ban` also bans in the contact book.
    - The book is saved to `contacts.json` next to the library. `examples/presence_directory.rs` runs a directory for trying it.
  - `collab-desktop`:
    - A Chat tab (Ctrl+5, Ctrl+T writes). Mentions are announced once.
    - A Contacts pane (Ctrl+K): your link with Copy and QR, an add field, who is online, message requests (Accept, Open, Block), contacts with presence, unread counts and Message, Block, Unblock, Remove.
    - A conversation with delivery states, invite cards with Join, and "Invite as Editor to:" for projects you host.
    - Every second it saves the book; every 2 s it sends what waits; every 10 s it asks trusted contacts for presence and catches up; every 20 s it publishes to the directory (`COLLAB_PRESENCE`).
- Checks:
  - fmt, clippy `-D warnings` and tests. `tests/chat.rs` covers mentions, reactions, deletion and a mute through an override. `tests/consent.rs` now checks that a guest-signed grant and its revocation are in the audit, signed by the owner. `tests/contacts.rs` runs on loopback:
    - Reaching someone by contact link. An unknown sender is a request until trusted. Read receipts.
    - Base presence for a stranger, detail for a trusted contact. Delivery queued while the peer is down, then sent.
    - An invite card that only its contact can use. Blocking. A project ban refusing messages. A directory listing without the invisible, the blocked or yourself.
  - Virtual checks (Xvfb, `env -i`, private XDG_RUNTIME_DIR): `run-chat.sh` 14/14, `run-contacts.sh` 19/19 (two windows and a directory: add by link, request, answer, read, online, invite card, Join), `run-join.sh` 19/19 and `run-permissions.sh` 17/17 re-run with the new tabs.
- Known gaps:
  - Names in requests are short ids until you trust the sender. A contact link carries a suggested name, a message does not.
  - Presence for trusted contacts is asked node to node every 10 s; there is no push yet.

## 2026-12-02: C4 done: permissions, overrides, consent and "why"

- What changed:
  - [weirdnet-songnotes 0.4.0](https://crates.io/crates/weirdnet-songnotes) adds `Can`, `Grant`, `Revoke` and `Decline` to the protocol. The project view now carries the caller's consent questions, their grants and their rights with reasons. `sign_grant` and `why_lines` are new.
  - `collab-core`:
    - Overrides: `set_override` replaces any earlier override for the same person and permission. `clear_override` and `override_for` go with it.
    - Consent: a saved consent queue (at most 32 open questions per person per project). `can` uses up a once-only consent when `act` is set.
    - Grants and revocations come only from the audio's owner. The host checks that the transport-proven caller is the owner; it cannot sign for anyone else.
    - New: `grants_of`, `rights_of`, `who_records_whom`, and `Net::{can, grant, revoke, decline}`.
  - `collab-desktop` has a Permissions tab (Ctrl+4):
    - Consent questions, answered with Allow once, Always, "Always, all my streams" or Decline. In that tab, Ctrl+A answers Always, Ctrl+O Allow once and Ctrl+D Decline.
    - The consent you gave, each with Revoke (Ctrl+R takes back the first).
    - A guest sees their rights in the project, with a "?" that says why.
    - The host sees per-person override chips (click to cycle allow, deny, role default), with "?" for each.
    - The host also sees who may record whom and the role-defaults matrix.
  - `examples/stage.rs` is a stand-in stage app for scripts. It uses the SDK client only and asks `Can` every 0.5 s.
- Checks:
  - fmt, clippy `-D warnings` and tests. `tests/consent.rs` runs on loopback with an SDK-only stage app:
    - Recording needs the owner's consent and asking queues the question. The host cannot answer for her.
    - Always for one stream allows only that stream. Someone replaying her grant is refused with `not-owner`.
    - Once is used up by the take. Decline empties the queue. Revoking the always grant makes the next decision say no.
    - A member override shows the same way to the stage app's `Can` and in the view any app reads. The first reason names the rule and who set it. Replacing and clearing an override both work.
  - `scripts/virtual/run-permissions.sh OUT` drives a host, a guest and the stage example in a private Xvfb (env -i, private XDG_RUNTIME_DIR). All 17 checks pass:
    - A click on stream.record for the stage app sets allow, and the stage app sees "needs owner's consent".
    - In the guest window, Ctrl+A says Always; the stage app sees "allowed". Ctrl+R revokes, and the stage app needs consent again.
    - The host's "?" logs "a rule for this person allows it (rule …, set by you)". A second click sets deny, and the stage app sees "denied | a rule for this person denies it".
- Known gaps:
  - Grants signed on a guest's node and accepted by the host are not in the audit. weirdnet-collab 0.1 logs only grants made on the host. Adding owner-signed audit entries for them is a weirdnet-collab change for later.
  - Chips are asked with no audio named, so a gated permission the person otherwise has reads "with the owner's consent".

## 2026-12-02: C3 done: people, roles, presence across apps, the audit view

- What changed:
  - The protocol moved into [weirdnet-songnotes 0.3.0](https://crates.io/crates/weirdnet-songnotes) (`service`) so stage apps speak it with the SDK alone. Two requests were added. `Sync` returns a `ProjectView`: people with roles, the apps each is in, and the signed audit entries the caller may see. `Here` says "I am in this app". A live app re-reads every 5 s (`RE_AUTH_MS`); presence is refreshed every 20 s and lasts 60 s.
  - `collab-core`:
    - The host serves `Sync` and `Here` to members only; `Here` checks the app name.
    - `Shared` keeps presence (on the host) and the last view of each joined project (on a guest).
    - `Library` gains `view_for`, `apply_view`, `left`, `set_role`, `kick`, `ban` and remembered host addresses.
    - `Net` gains `sync` and `here`. A guest that is out or banned drops the project.
  - `collab-desktop`:
    - Project tabs: Share (host only), People and Activity (Ctrl+1, Ctrl+2, Ctrl+3).
    - People: role, the apps each person is in, and, for the host, role buttons, Remove and Ban.
    - Activity: the audit, newest first, with a note on whether the signatures hold.
    - The window syncs joined projects every 5 s, reports presence every 20 s, and reports at once after a create or join. It tells you when your role changes or you are removed.
- Checks:
  - fmt, clippy `-D warnings` and tests:
    - collab-core: `tests/people.rs` runs on loopback with an SDK-only "stage app".
      - Presence shows collab and drummachine for the right people, on the host and on a member's view.
      - A role change is seen by the live stage app within one 5 s interval.
      - The collab app's list follows a role change.
      - After a kick, the project leaves the list and `Here` is refused.
      - A ban refuses sync and join, and status says banned.
      - Members see only their part of the audit; signatures verify; the host's audit lines read right.
    - collab-desktop: tab keys and time words.
  - `scripts/virtual/run-join.sh` (Xvfb, `env -i`): 19 checks, all PASS, including the C3 steps below.
    - A click on → Editor reached the guest window in about 1.2 s.
    - A click on Remove reached the guest, and the project left its saved list.
    - Screenshots of People and Activity on both sides.
- Not tested: two machines; Wayland; Android; a real stage app (the drum machine wires this in C5).
- Next: C4, the Permissions tab: the matrix, member overrides, Why, the consent queue, and who can record whom.

## 2026-12-02: C2 done: joining over the network, QR, the first window

- What changed:
  - `collab-core`:
    - `net`: the `/songnotes/collab` v1 service over weirdnet-service. A guest sends `Join { link }`, then later `Status { project }`; the host answers with where they stand (member with a role, pending, out, banned). The title goes only to members and people waiting. The caller is always the transport-proven peer. Refusals carry codes: `expired`, `revoked`, `used-up`, `not-for-you`, `banned`, `unknown-invite`, `unknown-project`, `bad-link`.
    - `Net` runs the node, the server and a client, with `join` and `refresh`.
    - `Shared` holds the library behind a lock with a revision counter, so the window redraws and saves on change.
    - `Qr` turns a link into modules and text.
    - `Library` gains join requests (saved), the link list, `link_for`, `revoke_link` and `status_of`. Links name the host, and project ids get 24 random bits from the OS.
    - The identity file is created mode 0600 rather than chmod-ed after writing.
  - `collab-desktop` (binary `collab`): the GPUI window, chromeless like the drum machine.
    - Left side: your id, the project list, a new-project field, the requests waiting for a host, and a join field.
    - Right side: the selected project, with three link kinds, the link text with a QR code and Copy, people waiting with Let in and Turn away, members, and links with Show and Revoke.
    - `collab LINK` opens with a join link ready. Keys: Ctrl+N, Ctrl+J, Ctrl+V, Ctrl+L, Ctrl+Shift+L, Ctrl+E, Ctrl+C, Ctrl+A, Ctrl+D, Up and Down, Ctrl+Q.
    - Environment: `COLLAB_HOME`, `COLLAB_LISTEN`, `COLLAB_DISCOVERY=off`, `COLLAB_LINK_ADDRS=1`, `COLLAB_LOG`, `COLLAB_EXIT_AFTER_MS`.
  - `vendor/libp2p-swarm`: a copy of 0.48.0 with its wasm-only `wasm-bindgen-futures` pin relaxed from `=0.4.58`. It is applied with `[patch.crates-io]`; see [vendor/README.md](vendor/README.md). Without it, weirdnet-net and GPUI cannot share one lock file (`js-sys` 0.3.85 against ^0.3.104). The drum machine will need the same once it links weirdnet-net.
  - Crates released for this: weirdnet-collab 0.1.1 (128-bit random invite ids), weirdnet-songnotes 0.1.3 (`Session::resume`) and 0.2.0 (links name the host and carry dial hints).
- Checks:
  - fmt, clippy `-D warnings`, `cargo test --workspace`.
    - collab-core 9 tests, including `tests/net.rs`: two real nodes on loopback. A join by link waits, the host approves, the guest is in. A third person is turned away. A short link expires, a revoked link is refused, a made-up project is unknown, and your own link is not a join.
    - collab-desktop 9 tests: fields and keys, words, paths, window rules.
  - `scripts/virtual/run-join.sh OUT` in Xvfb with `env -i` and a private runtime dir. Two windows on loopback, 13 checks, all PASS. Among them: the QR code in the screenshot decodes (zbarimg) to the link, and a mouse click on a link button works. The rest are keyboard-driven.
- Not tested:
  - Two separate machines, and joining without dial hints (discovery or relays).
  - Wayland (only X11 under openbox).
  - Android.
- Decisions: a link names the host; addresses go in only when the app is set to share them (`COLLAB_LINK_ADDRS`), because they reveal where the host is.
- Next: C3, the People tab: presence across apps, role change, kick, the audit view, and the presence SDK client in weirdnet-songnotes.

## 2026-12-02: repo created; C2 started (collab-core)

- What changed: the workspace (layout like the drum machine), CI, release configuration (everything opted out, no releases planned), AGENTS.md. `collab-core`: `Identity` (a key file with mode 0600, load or create) and `Library` (projects you host, with their full weirdnet-collab state, and projects you joined; create with a readable id and a random suffix; rename; remove; share links with a role, expiry, use limit and approval; direct invites for a contact; handling a join on the host side; pending, approve, deny; `explain` with the reason chain; opening join and panel links; JSON save and load).
- C1 lives in the published crates: weirdnet-collab 0.1.0 and weirdnet-songnotes 0.1.2.
- Checks: fmt, clippy `-D warnings`, `cargo test --workspace` (6 tests: identity file and permissions, project ids and order, a link with host approval then a join, direct invites and denials, opening links from others, save and load with a pending request), release validate.
- Not tested: joining across two machines (no network side yet); no window yet.
- Next: the rest of C2: the join request over weirdnet-service between two nodes (the host answers with the project title and your role), QR for a link, and a minimal GPUI window (project list, create, share link, pending requests), run only in a private virtual display.
