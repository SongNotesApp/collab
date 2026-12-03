# Handoff

Running notes, newest first.

## 2026-12-02: repo created; C2 started (collab-core)

- What changed: the workspace (layout like the drum machine), CI, release configuration (everything opted out, no releases planned), AGENTS.md. `collab-core`: `Identity` (a key file with mode 0600, load or create) and `Library` (projects you host, with their full weirdnet-collab state, and projects you joined; create with a readable id and a random suffix; rename; remove; share links with a role, expiry, use limit and approval; direct invites for a contact; handling a join on the host side; pending, approve, deny; `explain` with the reason chain; opening join and panel links; JSON save and load).
- C1 lives in the published crates: weirdnet-collab 0.1.0 and weirdnet-songnotes 0.1.2.
- Checks: fmt, clippy `-D warnings`, `cargo test --workspace` (6 tests: identity file and permissions, project ids and order, a link with host approval then a join, direct invites and denials, opening links from others, save and load with a pending request), release validate.
- Not tested: joining across two machines (no network side yet); no window yet.
- Next: the rest of C2: the join request over weirdnet-service between two nodes (the host answers with the project title and your role), QR for a link, and a minimal GPUI window (project list, create, share link, pending requests), run only in a private virtual display.
