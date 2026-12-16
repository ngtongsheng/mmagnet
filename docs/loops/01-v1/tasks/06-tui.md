---
tier: standard
why: normal feature work with ratatui
depends: [05]
---
# 06 TUI: queue, file picker, held files, release
## Goal
`rsmagnet tui` (also the default with no arguments): manage the queue, pick files, review held files.
## Context
- ratatui 0.30; read its docs for the resolved version. TUI is an IPC client only; closing it does not stop downloads.
## Files to touch
src/tui/mod.rs, src/tui/app.rs, src/tui/view.rs, src/tui/input.rs
## Steps
1. Queue view: name, state, progress, speed. Status line always shows `no VPN: your IP is visible to peers`.
2. Add: paste magnet or path, see file list with allowlisted files preselected, toggle, confirm. Selecting a non-allowlisted file is allowed here; it lands in held.
3. Job view: per-file verdict and reason. Release needs a second explicit confirm that names the file and reason. No release action for threat or missing.
4. Cancel with confirm. Refuse to start when stdin or stdout is not a terminal (exit 4).
5. Keys shown in a footer. Strip control characters from untrusted names before rendering.
## Acceptance
- Unit tests on app state: selection defaults, release confirm flow, release unavailable for threat.
- Test: non-TTY launch exits 4.
- `mise exec -- bash scripts/check.sh` passes.
## Out of scope
Themes, search, playback, notifications.
