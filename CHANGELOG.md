# Changelog

All notable changes to this project are recorded here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

### Fixed

- Text fields (title, link, chat, direct messages, contact link, volume) have a real caret: Left and Right move it (Ctrl by word), Home, End, Delete and Backspace edit at it, a click places it, Shift selects, Ctrl+A selects all inside a field (it still approves outside one), and copy, cut and paste work.

### Added

- An iOS build of the phone app (com.weirdbrains.songnotes.collab), built on a Mac with `scripts/dist-ios.sh` and shipped through App Store Connect and TestFlight rather than as a GitHub download.

## [1.1.0] - 2026-12-04

### Added

- The version shows in the app: small after the title on the desktop (with an About tooltip) and at the right of the top bar on the phone, with the short commit hash and marks for uncommitted changes and dev builds. `--version` prints the same.

## [1.0.1] - 2026-12-04

### Added

- Windows (x86_64) and macOS (Apple Silicon) desktop builds, with the window drawn without a system title bar and its own window controls (upper right on Windows and Linux, upper left on macOS).

## [1.0.0] - 2026-12-04

### Added

- Projects, sessions and share links, with people, roles, permissions, consent and revocation.
- Contacts and messages, with a contact link and QR code.
- Talkback with push to talk and a typed volume per person.
- Serves the session transport and lets stage apps use collab for their collaboration controls.
- Android phone app for contacts, projects, chat and talkback.
- The SongNotes theme and launcher icon.
- Linux packages (deb, rpm, Arch, tar.gz, zip) and signed Android apks.
