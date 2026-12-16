---
tier: frontier
why: security-critical; fail-closed logic across several checks
depends: [02]
---
# 03 Gate: Magika, Defender, Mark of the Web, move out
## Goal
`gate`: given a finished job's quarantine dir and selected files, move passing files to the output dir and hold the rest with a reason.
## Context
- Read docs/findings.md for the Magika labels actually observed.
- Quarantine: `%LOCALAPPDATA%\rsmagnet\quarantine\<job-id>\`. Output: `~/Downloads/rsmagnet/<torrent name>/`, configurable. `RSMAGNET_HOME` env var overrides both roots for tests.
- Defender: `C:\Program Files\Windows Defender\MpCmdRun.exe -Scan -ScanType 3 -File <absolute path> -DisableRemediation`. Exit 2 can mean a threat or a failure: verify how to tell them apart on this machine. Anything not positively clean is not clean.
- Never write EICAR or any malware sample to disk. Put the scanner behind a function boundary that tests can fake.
## Files to touch
src/gate/mod.rs, src/gate/file_type.rs, src/gate/defender.rs, src/gate/release.rs, src/lib.rs
## Steps
1. Per file, verdict: `Clean`, or `Held` with one of `not-allowlisted`, `type-mismatch`, `unscanned`, `threat`, `missing` (real-time AV may remove it first).
2. Any error, timeout or unknown output in a check yields Held. Never Clean.
3. Clean: set Mark of the Web (`<path>:Zone.Identifier` = `[ZoneTransfer]\r\nZoneId=3\r\n`), then move. If MotW cannot be set, hold. Never overwrite an existing destination file. Refuse reparse points in source or destination path.
4. Release function: allowed for not-allowlisted, type-mismatch, unscanned. Refused for threat and missing. Released files also get MotW.
## Acceptance
- Unit tests with a fake scanner: each verdict, scanner error, existing destination, release refused for threat.
- One test runs real Defender on a harmless text file and gets clean.
- `mise exec -- bash scripts/check.sh` passes.
## Out of scope
Queue, IPC, UI.
