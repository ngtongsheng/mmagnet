# Loop 01: rsmagnet v1
Orchestrator: standard

## Goal
A Windows Rust torrent client (CLI + TUI) where every download lands in quarantine and only allowlisted files that
pass path, file-type and Defender checks reach `~/Downloads/rsmagnet`. An AI agent can drive it through `--json`.
Done: an archive.org video downloads end to end, and a .exe renamed to .mkv is held.

## Decisions
| ID | Decision | Why | Rejected |
|---|---|---|---|
| D1 | Windows first, Rust, librqbit 9.1, private repo, personal use | Owner's machine; open source maybe later | Linux first, own protocol implementation |
| D2 | Default allowlist: mkv mp4 avi srt ass | Smallest attack surface | audio, pdf, epub |
| D3 | Gate: path checks, Magika, Defender, Mark of the Web. Failures are held; owner can release in TUI, never a threat hit | Owner decides false positives | Auto delete, hard hold |
| D4 | CLI + TUI with a queue owned by an auto-started background worker | Agent, CLI and TUI share one queue | TUI-owned queue, blocking get |
| D5 | Agents use CLI `--json` + SKILL.md. Release and allowlist override are TUI-only | Works in any coding agent | MCP server, agent may release |
| D6 | Agent is an assistant: executes what the owner tells it. No size cap or extra approval; free-disk check only | Owner: "i tell what i want, agent execute" | 20 GB cap, approve every add |
| D7 | Upload capped at 100 KB/s, torrent stopped at 100% | No VPN | No cap, near-zero upload |
| D8 | Output `~/Downloads/rsmagnet/<torrent>/`, configurable. No notifications, no search, no VPN binding, no sandboxed play in v1 | Owner scope | Per-torrent path, toasts, Windows Sandbox |
| D9 | Dependencies: librqbit, magika (fallback infer), ratatui, crossterm, tokio, clap, serde, serde_json, toml, interprocess, anyhow, fs4, dirs, tempfile (dev). Build may download ONNX Runtime | Preflight: agent may build it | Owner runs first build, drop Magika |
| D10 | Agent may run the real archive.org test download from the owner's IP | Preflight: legal content, hands-off | Owner runs it, local swarm only |

## Tasks
| # | Task | Status | Depends | Tier |
|---|---|---|---|---|
| 01 | Scaffold + spike: librqbit and Magika on Windows (go/no-go) | todo | - | standard |
| 02 | Path checks + extension allowlist | todo | 01 | frontier |
| 03 | Gate: Magika, Defender, Mark of the Web, move out | todo | 02 | frontier |
| 04 | Background worker: queue, IPC, no seeding | todo | 03 | frontier |
| 05 | CLI commands, --json, exit codes | todo | 04 | standard |
| 06 | TUI: queue, file picker, held files, release | todo | 05 | standard |
| 07 | End-to-end verification | todo | 06 | standard |
| 08 | Agent SKILL.md + README threat model | todo | 07 | economy |
<!-- status: todo | in-progress | done | blocked: <reason> -->

## Owner actions
None planned. If auto mode blocks the first build (ONNX Runtime download, D9), task 01 parks with the exact command.

## Log
<!-- one line per event: YYYY-MM-DD · #NN · result · next -->
