# SongNotes collab

The control app for [SongNotes](https://songnotes.weirdbrains.com) collaboration, by [Weird Brains](https://weirdbrains.com): projects, sessions, share links, people, roles and permissions, consent, contacts and messages, and talkback. A GPUI desktop app for Linux and a Flutter phone app for Android.

![SongNotes collab](docs/screenshots/03-host-sees-answer.png)

More screenshots (taken in a virtual display with demo data) are in [docs/screenshots](docs/screenshots).

Homepage: <https://songnotes.weirdbrains.com>

## Install

Download from the [latest release](https://github.com/SongNotesApp/collab/releases/latest). Each release has a `SHA256SUMS` file and a gpg signature (`.sig`) next to each package, made with the Weird Brains package key `E05FF9A93D096A3B2EC58E59EBB13A175E6D2B42`: `gpg --verify FILE.sig FILE`.

- **Debian, Ubuntu:** `sudo apt install ./songnotes-collab_VERSION-1_amd64.deb`
- **Fedora, Red Hat:** `sudo dnf install ./songnotes-collab-VERSION-1.x86_64.rpm`
- **Arch:** `songnotes-collab-bin` from [TAUR](https://pkg.taur.weirdbrains.com): `yay --aururl https://pkg.taur.weirdbrains.com --aurrpcurl 'https://pkg.taur.weirdbrains.com/rpc?' -S songnotes-collab-bin`, or `sudo pacman -U songnotes-collab-VERSION-1-x86_64.pkg.tar.zst`
- **Nix:** `nix run github:SongNotesApp/collab`
- **Any Linux, no root:** unpack `collab-VERSION-x86_64-unknown-linux-gnu.tar.gz` and run `./install.sh` (installs under `~/.local`; `./install.sh --uninstall` removes it).
- **Windows (x86_64):** unzip `collab-VERSION-x86_64-pc-windows-msvc.zip` and run `songnotes-collab.exe`, or download the standalone `.exe`. The exe is not code-signed, so SmartScreen asks the first time (More info, Run anyway).
- **macOS (Apple Silicon):** open `collab-VERSION-aarch64-apple-darwin.dmg` and drag the app to Applications (the zip and tar.gz hold the same app). The app is signed with a Developer ID and notarized by Apple, so it opens normally.

Each Linux package comes in two forms: `songnotes-collab` (with the desktop entry and icons) and `songnotes-collab-standalone` (the binary only). The binary is `songnotes-collab`.

**Android:** download `collab-VERSION-android-arm64-v8a.apk` (phones) or `-x86_64.apk` (emulators) from the release and install it (allow installs from your browser or file manager). The apk is signed with the SongNotes release key; each release's `SHA256SUMS` lists its checksum.

## Layout

- `crates/collab-core`: all behaviour; no UI and no platform code.
- `crates/collab-desktop`: the GPUI window (binary `collab`), a thin layer over collab-core.
- `crates/collab-bridge` and `app/`: the Android app (Flutter over flutter_rust_bridge). See [docs/android.md](docs/android.md).
- `scripts/android`: the phone check on a headless emulator or a phone over USB.
- `scripts/virtual`: GUI checks that run only in a virtual display.
- `vendor/libp2p-swarm`: see [vendor/README.md](vendor/README.md).

## Run from source

```sh
cargo run -p collab-desktop
```

## Build

```sh
cargo build --workspace
cargo test --workspace
```

Packaging and releases: [docs/packaging.md](docs/packaging.md).

Licensed under BSD-3-Clause, copyright Weird Brains LLC. See `LICENSE`.
