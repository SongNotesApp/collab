# Android app (C7)

The collab app on a phone: contacts first, then projects, links, approvals, consent, chat and talkback. Dart draws and forwards taps; every rule is in Rust.

```
app/ (Flutter, Dart)  --flutter_rust_bridge 2.13-->  crates/collab-bridge  -->  collab_core::driver::Driver  -->  collab-core (Net, Shared, talk)
```

## Pieces

- `collab_core::driver` (new in C7): the whole app without a UI. `Driver::start` opens the library and the node; `run` is the loop the desktop runs in its window (every 250 ms: save, scan for notices; every second: chats, contacts, the talk tick; every 2 s: send what waits; every 3 s: join requests; contacts every 10 s and the directory every 20 s). `screen()` is everything a screen draws, `take_notices()` what deserves a system notification (join requests, consent questions, mentions, messages, message requests, invite cards, your own standing), and one method per action. Its test is `crates/collab-core/tests/driver.rs` (two drivers on loopback). The desktop still has its own loop; moving it onto the driver is a follow-up.
- `crates/collab-bridge` (package `collab_bridge`, underscore on purpose: cargokit looks for `lib<package>.so`): mirror structs of the screen and thin calls into the driver. `src/api/mod.rs` is the only module flutter_rust_bridge scans. `screen_if_changed()` returns nothing when the screen did not change, so the app redraws only on a change and stays idle in between.
- `app/lib`: `backend.dart` (a `CollabBackend` interface, the real one, a fake for the widget tests), `platform.dart` (the Android channel: permissions, notifications, the talk service, share, deep links), `app.dart` (four tabs: Contacts, Projects, Project, Chat; the mic button at the bottom right in the thumb zone, a hold button with Push to talk; polls every 250 ms), `ui/` (one file per tab, `qr.dart` draws the Rust QR matrix); the top bar ends with the build's version (`version_label`, long-press for `version_about`, stamped by the bridge crate's `build.rs`).
- `app/android`: `MainActivity.kt` loads `collab_bridge`, hands it the Context (cpal's AAudio needs it), asks for the mic and notification permissions, posts notifications on channel `events`, holds a Wi-Fi multicast lock for local discovery, shares links with the system share sheet and passes `weirdnet-songnotes://` and `weirdnet-contact://` links to the app. `TalkService.kt` is a microphone foreground service that runs while a project with talkback is open, so the mic keeps working with the screen off.
- Data lives in the app's files directory, like the desktop's `COLLAB_HOME`.

Build-time settings (`--dart-define`): `COLLAB_MIC` (`default`, `off`, `tone`, `echo`: plays back what it hears, for measuring the round trip), `COLLAB_LISTEN` (comma-separated multiaddrs), `COLLAB_LINK_ADDRS` (`self` or addresses to put in links), `COLLAB_DISCOVERY` (`true` by default), `COLLAB_PRESENCE`, `COLLAB_NAME`, `COLLAB_SEMANTICS` (`true` turns on the accessibility tree so `uiautomator` can read the widgets).

## Build

Needs Flutter (3.50 here), the Android SDK with NDK 28.2 (`ANDROID_HOME`) and rustup; cargokit adds the Rust Android targets.

```sh
export ANDROID_HOME=$HOME/Android/Sdk ANDROID_SDK_ROOT=$HOME/Android/Sdk
cd app
flutter pub get
flutter test                                                   # widget tests, no device
flutter build apk --release --target-platform android-arm64    # a phone
flutter build apk --debug --target-platform android-x64        # the emulator
```

After changing `crates/collab-bridge/src/api`, run `flutter_rust_bridge_codegen generate` in `app/` (config `app/flutter_rust_bridge.yaml`), then `cargo fmt` (the generated Rust is not formatted the way CI checks), and commit `frb_generated.rs` and `app/lib/src/rust`.

## The end-to-end check

`scripts/android/run-phone.sh` runs the C7 acceptance against `cargo run -p collab-core --example peer`, a scripted desktop peer on the same driver:

1. the phone makes a project and an Editor link;
2. the peer joins, the phone gets a "Join request" notification and lets it in;
3. the peer asks to record the phone's audio, the phone gets the consent notification and answers Always, and the peer's next ask is Allowed;
4. the phone opens the peer's contact link as a deep link and the contact shows;
5. a direct message goes each way (the peer accepts the phone's message request; the reply raises a notification);
6. both unmute; the phone runs with `COLLAB_MIC=echo`, so it plays back what it hears into its mic, and the peer times its clicks coming back.

It boots a headless emulator if none is running (no window, no audio, read-only, under `env -i`), installs a fresh debug build, and drives the UI through `uiautomator` and `adb input` (`scripts/android/ui.sh`). Both directions go over adb (`adb forward` to the phone, `adb reverse` to the peer), so a real phone over USB works the same: `PHONE=1 scripts/android/run-phone.sh`. Screenshots, `peer.log`, `logcat.txt`, `rtt.txt` and `summary.txt` go to `$OUT` (default `./phone-run`, ignored by git).

## Measured

Emulator (API 37 image, x86_64 debug build) against the peer on the same machine, 3 Dec 2026:

| run | clicks | round trip |
|---|---|---|
| by hand | 37 | 119 ms every time |
| script | 21 | 139 ms every time |
| script | 22 | 109 ms every time |
| script, over adb reverse | 22 | 139 ms every time |
| script, over adb reverse | 22 | 109 ms every time |
| script, with the multicast lock | 22 | 119 ms every time |

The desktop-to-desktop loopback baseline for the same peer is 119 ms. Within a run the figure does not move; between runs it sits at 109, 119 or 139 ms, probably set by how the 10 ms blocks, the send ticks and the jitter buffers line up when the voices start (not investigated). The round trip is the whole voice path twice (capture blocks, send tick, network, jitter buffer), so one way is about 55–70 ms, in line with C6's 60–71 ms pipeline figure. It does not include device buffers: the emulator has no audio, and the echo mic skips the speaker and the microphone.

## Not verified (on a real phone)

- Sound: capture and playback through AAudio on real hardware, the device latency on top of the figures above, echo with the speaker on (use headphones), and Bluetooth.
- Discovery on phone Wi-Fi (the multicast lock is held, but no phone has tried it), and NAT between a phone and a desktop on different networks.
- The talk service with the screen off for a long session, and battery use.
- Push to talk with a real thumb.
- Store packaging and signing (`release.toml` keeps Android opted out; the release APK is signed with the debug key).
