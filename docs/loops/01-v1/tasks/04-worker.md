---
tier: frontier
why: concurrency, process lifecycle and crash recovery
depends: [03]
---
# 04 Background worker: queue, IPC, no seeding
## Goal
One background worker process owns the queue and the librqbit session. CLI and TUI are clients.
## Context
- IPC: named pipe via the `interprocess` crate (rsvault uses 2.4; see its source for the local pattern). JSON messages, serde types shared with clients.
- `unsafe` is forbidden. Detached spawn: `std::os::windows::process::CommandExt::creation_flags`.
- Upload cap 100 KB/s session-wide (D7). No UPnP port forwarding, no HTTP API, no UPnP media server or mDNS.
- Tests use `RSMAGNET_HOME` and a per-test pipe name, bound every wait and kill any worker they start. Never leave a process running.
## Files to touch
src/worker/mod.rs, src/worker/queue.rs, src/worker/ipc.rs, src/worker/torrent.rs, src/main.rs
## Steps
1. Requests: preview(source), add(source, files), list, cancel(id), release(id, file), clean. Source = magnet link or local .torrent path.
2. Flow: fetch metadata, validate paths (task 02), check free disk space, download into quarantine, stop torrent at 100% before gating, run gate (task 03), delete unselected leftovers.
3. States: queued, fetching, downloading, checking, done, held, rejected, failed, cancelled. Max 2 active downloads.
4. Persist jobs atomically (write temp, rename). A restarted worker resumes unfinished jobs and never resumes seeding a finished one.
5. Client auto-starts the worker if the pipe is absent; single instance; worker exits after 60 s with no active jobs and no clients.
## Acceptance
- Tests: state transitions, persistence round trip, restart with a job in each state, concurrent clients see one queue, a torrent with a `..` path ends rejected with nothing written.
- `mise exec -- bash scripts/check.sh` passes.
## Out of scope
Human-facing output, TUI.
