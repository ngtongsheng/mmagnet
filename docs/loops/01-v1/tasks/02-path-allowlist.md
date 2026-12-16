---
tier: frontier
why: security-critical parsing of attacker-controlled names
depends: [01]
---
# 02 Path checks + extension allowlist
## Goal
Pure functions that accept or reject a torrent's file list before librqbit writes anything.
## Context
- File names and paths come from strangers. Validate from `list_only` metadata, before the torrent is added for download.
- Default allowlist (D2): mkv mp4 avi srt ass, case-insensitive.
## Files to touch
src/safety/paths.rs, src/safety/allowlist.rs, src/safety/mod.rs, src/lib.rs
## Steps
1. Path validation, on the torrent name and every path component: reject `..`, `.`, empty, absolute, drive letters, UNC, `/` or `\` inside a component, `:` (alternate data streams), Windows-invalid characters, control characters, bidi controls (U+202A-U+202E, U+2066-U+2069, U+200E, U+200F, U+061C), trailing dot or space, reserved device names with or without extension (CON, PRN, AUX, NUL, COM1-9, LPT1-9, superscript-digit variants), case-insensitive duplicate paths, file/directory prefix collisions, symlink entries.
2. One unsafe path rejects the whole torrent, with a reason.
3. Classify safe paths as allowlisted or not by final extension. Flag double extensions whose final part is not allowlisted (`movie.mp4.exe`); `movie.2024.1080p.mkv` stays allowed.
4. Default selection = allowlisted files only.
## Acceptance
- Table-driven tests with at least one case per rule above, plus valid unicode names (CJK) passing.
- `mise exec -- bash scripts/check.sh` passes.
## Out of scope
File contents, networking, moving files.
