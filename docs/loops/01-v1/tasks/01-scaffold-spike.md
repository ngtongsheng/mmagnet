---
tier: standard
why: new crates on Windows, known shape but unverified APIs
depends: []
---
# 01 Scaffold + spike: librqbit and Magika on Windows (go/no-go)
## Goal
A compiling crate, and evidence that the two risky dependencies work on this machine. Verdict go or no-go in `docs/findings.md`.
## Context
- Conventions: copy the shape of `C:/Users/PC/projects/rsvault` (`mise.toml`, `scripts/check.sh`, `[lints.rust] unsafe_code = "forbid"`, edition 2024). Cargo runs through `mise exec --`.
- Versions checked 2026-12-16: librqbit 9.1.0, magika 1.1.0, ratatui 0.30.2. Read the resolved crates' docs before use.
- Magika likely downloads a prebuilt ONNX Runtime at build time. Allowed (D9). Record source and version in findings.
- librqbit's README does not list BEP-19 (webseeds), and archive.org torrents often depend on webseeds. Verify peers actually deliver data.
## Files to touch
Cargo.toml, mise.toml, scripts/check.sh, src/main.rs, src/lib.rs, AGENTS.md, CLAUDE.md (`@AGENTS.md`), .gitignore, docs/findings.md
## Steps
1. Scaffold single crate, lib + bin `rsmagnet`.
2. Throwaway example: download one public-domain video (<= 200 MB) from an archive.org torrent into a temp dir, upload capped at 100 KB/s, stop at 100%. No peers in 10 min: try up to 2 other archive.org items.
3. Confirm: `list_only` returns file paths and sizes before anything is written; `only_files` works; a finished torrent can be stopped without deleting data; note what unselected files leave on disk.
4. Run Magika on the video, an .srt, an .ass and a copy of a Windows .exe renamed to .mkv. Record the exact labels.
5. Record build time, binary size, extra DLLs needed at runtime. Remove the throwaway example.
## Acceptance
- `mise exec -- bash scripts/check.sh` passes.
- `docs/findings.md` answers every point in steps 2-5 and ends with `Verdict: go` or `Verdict: no-go: <reason>`.
- No-go on librqbit: mark later tasks blocked and stop. No-go on Magika only: use the `infer` crate, log a decision, continue.
## Out of scope
Queue, gate, CLI, TUI.
