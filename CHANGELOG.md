# Changelog

All notable changes to this project are recorded here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

### Added

- Stage apps on this machine (the drum machine, the monitor, the controller) can rely on the collab app for their collaboration controls (C5). The app lists itself in the local registry (`SONGNOTES_REGISTRY`, default `$XDG_RUNTIME_DIR/songnotes/instances`) and serves `/songnotes/local` to the apps listed there. For a stage app it fetches the fresh project view and the host's certificate, and reports the stage app's presence to the host. It also opens a panel when asked (People, Chat and Settings go to their tabs) and comes to the front, and shows a stage app's status line under People. A host now signs stage certificates (`Req::Cert`).

### Changed

- Needs weirdnet-songnotes 0.8 and weirdnet-collab 0.3.
