# Handoff

Running notes, newest first.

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
