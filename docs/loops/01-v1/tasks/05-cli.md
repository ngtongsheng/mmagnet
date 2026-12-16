---
tier: standard
why: normal feature work over an existing IPC
depends: [04]
---
# 05 CLI commands, --json, exit codes
## Goal
CLI usable by the owner and by an agent.
## Context
- D5: no CLI command or flag releases a held file or widens the allowlist.
## Files to touch
src/cli/mod.rs, src/cli/output.rs, src/main.rs
## Steps
1. clap derive commands: `ls <source>` (preview, numbered files, downloads nothing), `add <source> [--files 1,3]`, `status [id]`, `cancel <id>`, `clean`, `tui`.
2. `--files` may only select allowlisted files; otherwise exit 4 and point to the TUI.
3. Global `--json`: exactly one JSON document on stdout, including errors (`{"error":{"code","message"}}`); logs go to stderr. No prompts in any command except `tui`.
4. Exit codes: 0 ok, 1 other failure, 2 usage, 3 job not found, 4 refused by safety rule, 5 worker unavailable.
5. `add` returns the job id immediately. `clean` removes quarantine data of finished, held, rejected, failed and cancelled jobs only.
6. Torrent names and file names are untrusted: strip control and escape characters in human output.
## Acceptance
- Integration tests for each exit code and for `--json` parseability.
- `mise exec -- bash scripts/check.sh` passes.
## Out of scope
TUI screens.
