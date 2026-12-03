# Changelog

All notable changes to this project are recorded here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

### Added

- Talkback (C6). The app captures your mic and plays everyone else's on a bus of its own. Your mic starts muted on every start and every project change, with optional push to talk. Each person you hear has a volume and a mute for you, and Mute talkback silences all of it. A host (`mic.manage`) can mute one person or everyone, and a kick takes the person's voice out. Viewers and listeners hear but do not talk. A voice is a 48 kHz mono raw PCM stream marked as talkback, served only to members. Stage apps ask `Talking` on the local channel to duck their music. Devices come from `COLLAB_AUDIO` (`pipewire`, `none`, `off`, default) and `COLLAB_MIC` (`off`, `tone`, `file:PATH`, default).
- Stage apps on this machine (the drum machine, the monitor, the controller) can rely on the collab app for their collaboration controls (C5). The app lists itself in the local registry (`SONGNOTES_REGISTRY`, default `$XDG_RUNTIME_DIR/songnotes/instances`) and serves `/songnotes/local` to the apps listed there. For a stage app it fetches the fresh project view and the host's certificate, and reports the stage app's presence to the host. It also opens a panel when asked (People, Chat and Settings go to their tabs) and comes to the front, and shows a stage app's status line under People. A host now signs stage certificates (`Req::Cert`).

### Changed

- Needs weirdnet-songnotes 0.9, weirdnet-collab 0.3, weirdnet-audio-engine 0.4 and weirdnet-audio-stream 0.1. CI installs the ALSA and PipeWire development packages.
