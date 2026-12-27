# Architecture

## Overview
mmagnet is a Windows-first torrent client in Rust. Downloads land in quarantine, and only allowlisted files that pass
path, file-type and Defender checks reach the user's Downloads folder.

One background worker owns the queue and does the downloading. Its clients are the command line, the terminal interface
and the desktop app Magnet (Tauri 2, React); they talk to it over local IPC and share one queue. A finished download goes
through the gate before any file leaves quarantine.

The Cargo workspace has two members: the root crate (library and binary `mmagnet`) and `app/src-tauri`, the window
Magnet. The window's Rust part is built on Windows only; its page is checked on every system. The BitTorrent engine is
a patched copy of rqbit crates in `vendor/`.

Spike results for librqbit and Magika: [findings](findings.md). Behaviour decisions: [decisions](decisions.md).
Shortcuts: [debt](debt.md). Format of downloads handed over by another install: [handoff](handoff.md).

## Parts
### Program
| Path | Holds |
|---|---|
| `src/lib.rs` | library modules |
| `src/main.rs` | the `mmagnet` binary; `mmagnet worker` runs the background worker |
| `src/worker/` | background worker: queue, downloads, delete (`delete.rs`), file choice (`selection.rs`), HTTP client for trackers and web seeds (`http.rs`), VPN lock (`vpn.rs`, its route and names in `route.rs` and `names.rs`, leak check in `leak_check.rs`), pause and resume (`pause.rs`), why a job does not move (`stall.rs`), keeping the PC awake (`awake.rs`), fetching a linked .torrent file (`torrent_link.rs`), a web download (`web_download.rs`), SHA-256 of a held file (`held_hash.rs`), Windows notifications (`notify.rs`), panic containment (`panic.rs`), and the IPC types and client that CLI and TUI use |
| `src/gate/` | the four checks (file type, Defender scan, Mark of the Web, with the allowlist from `safety/`) and the only way out of quarantine (`release.rs`) |
| `src/safety/` | checks on data from strangers: file paths, allowlist, which addresses may be contacted (`addresses.rs`) |
| `src/cli/` | command line: arguments and output, `mmagnet vpn` in `vpn.rs` |
| `src/tui/` | terminal interface: state (`app.rs`, add dialog in `app/adding.rs`, settings in `app/settings.rs`, VPN lock in `app/vpn.rs`), keys and clicks (`input.rs`, paste told from typing in `input/burst.rs`), text field (`field.rs`), widgets, modal and theme |
| `src/tui/view/` | what each screen draws |
| `src/config.rs` | `config.toml`, the default folders and `MMAGNET_HOME` |
| `src/adapter_kind.rs` | whether an adapter seems to be a VPN, Tailscale, Wi-Fi or something else |
| `src/settings.rs` | saves the limits, max active downloads, keep-awake and the VPN lock into `config.toml` and tells a running worker |
| `src/pasted.rs` | what pasted or typed text is taken as: magnet link, info hash, .torrent link or path, any other https link; the form of a typed SHA-256 |
| `src/junk.rs` | rules for which files of a torrent are likely junk |
| `src/suggestions.rs` | the `.torrent` files an add dialog offers: those in a folder that are not in the queue |
| `src/handoff.rs` | manifest of a download that another install left in the quarantine |
| `src/autostart.rs` | the logon entry (Windows) |
| `src/links.rs` | registration for magnet links and .torrent files (Windows) |
| `src/open.rs` | which clicked link or file `open` accepts, for the command and the app |
| `src/desktop_app.rs` | where the desktop app is installed (Windows) |
| `src/registry.rs` | per-user registry changes and hidden PowerShell, for `autostart`, `links` and notifications |
| `src/disk.rs`, `src/text.rs` | free room on the disks; text from strangers and programs made safe to show |
| `vendor/` | patched copy of five rqbit crates; origin, patches and update steps in `vendor/PATCHES.md` |
| `tests/difficult_peers.rs` | the worker against peers that pause, stay silent or reset; the peers are in `tests/speed/difficult.rs` |

### App
| Path | Holds |
|---|---|
| `app/src/` | the page of the desktop app: `api.ts` (commands, and a check of every answer), `use-queue.ts` (asks once a second), what a row and the panel say (`job-view.ts`, `details-view.ts`), the marks of the gate's checks (`checkpoint.ts`), which jobs are selected (`selection.ts`, its keys in `use-selection-keys.ts`), the speeds of the last minute (`speed-history.ts`), `Ctrl+V` (`use-paste.ts`, several copied files in `copied-files.ts`), the file lists of several torrents, four at a time (`list-several.ts`) and what their review ticks and says (`review.ts`), which text is a web link (`web-link.ts`) |
| `app/src/components/` | the screen and its dialogs, composed from parts: header, filter cards, list, details panel (also for several jobs), add, repeat question, review of several torrents, files, delete (also several), release, VPN lock, settings; CSS there is layout only |
| `app/src/tray/` | the panel beside the tray icon (`app/tray.html`) |
| `app/src/preview/` | the window with a mocked backend, one board for each picture (`app/preview.html`) |
| `app/src/design/` | Magnet's own values over the tokens of `@ngtongsheng/design-system`, and the parts only Magnet has; the window's frame and the other parts come from that library. Look and list of parts in [design.md](design.md), rules in [app-standard.md](app-standard.md) |
| `app/src/gallery/` | every part in every state, light and dark (`app/gallery.html`, dev only) |
| `app/scripts/screenshots.mjs`, `app/screens.json` | pictures of the screens that `screens.json` lists, or with `--gallery` of the parts; `browser.mjs` drives the Edge or Chrome that draws them |
| `app/scripts/smoke-window.mjs` | opens the built app once and reads its window, for `scripts/smoke.sh` |
| `app/src-tauri/` | the window: `queue_snapshot.rs` (what the page gets of the queue), `worker_link.rs` (connections to the worker, none kept), `job_commands.rs` (pause, resume, open folder, delete, release, by job id), `delivered_folder.rs` (which folder that opens), `add_commands.rs` and `file_choice.rs` (add, change files; a repeat of a job in `add_commands/repeat.rs`, several torrents at once in `add_commands/several.rs`, a web download in `add_commands/web.rs`), `vpn_commands.rs`, `settings_commands.rs`, `clicked.rs` (a clicked link, file or notification), `paste_drop.rs` (a paste or drop on the window), `tray.rs` (tray icon and panel, closing hides the window), `moved_home.rs` (an app of its own per `MMAGNET_HOME`). With the argument `worker` its program runs the background worker |

### Scripts, settings and documents
| Path | Holds |
|---|---|
| `scripts/check.sh` | fmt, clippy and tests, then `check-app.sh`: run before every commit, same script CI runs |
| `scripts/check-app.sh` | Biome, the design check, TypeScript, Vitest and the page's build on every system; on Windows also fmt, clippy and tests of the app's Rust part. Needs Node 24 and pnpm |
| `scripts/audit.sh` | `pnpm audit` and `cargo deny check` of the whole workspace; CI runs it |
| `scripts/smoke.sh` | builds as users get it and runs once in a temporary `MMAGNET_HOME`; a release needs it to pass |
| `scripts/install.sh` | installs this checkout for this user and gives the agent skill to the agents on the machine; on Windows through `install.ps1` |
| `scripts/install.ps1` | builds command and app and installs both for this user, with the Start menu entry and `Magnet.png`, the picture of the notifications; running programs are renamed aside, never stopped |
| `scripts/benchmark.ps1` | speed, memory and CPU time against an unpacked, never installed qBittorrent, loopback only; its mmagnet side is `tests/speed.rs` |
| `scripts/benchmark-swarm.ps1` | download time against qBittorrent on real, legal torrents; its mmagnet side is `tests/speed/swarm.rs` |
| `scripts/benchmark-common.ps1` | what both benchmark scripts share: fetching, running and removing qBittorrent |
| `.github/workflows/` | `ci.yml` (from `project-template`): `check.sh` and `audit.sh`, on Linux on a push, on Linux and Windows at a `v*` tag; `audit.yml`: advisories daily |
| `.githooks/` | the scan of staged files for secrets |
| `deny.toml` | allowed licences and sources, ignored advisories |
| `cliff.toml` | how the changelog is built from commit messages |
| `skills/mmagnet/SKILL.md` | agent skill: how an assistant drives the CLI with `--json` and what it must never do |
| [`README.md`](../README.md) | for people: what Magnet is, why a quarantine, pictures, install, quick start, licence |
| [`usage.md`](usage.md) | the app, every command, the terminal interface, web downloads, links, web seeds, notifications |
| [`configuration.md`](configuration.md), [`vpn-lock.md`](vpn-lock.md), [`threat-model.md`](threat-model.md) | `config.toml` and its keys; the VPN lock and its limits; what the gate checks and what it does not cover |
| [`development.md`](development.md) | checks, pictures, benchmarks, updating and old versions |
| `docs/images/` | the README's pictures, written by the screenshot script ([development](development.md#pictures)) |
| `LICENSE-MIT`, `LICENSE-APACHE` | licence texts: MIT OR Apache-2.0 |

## Data and files
The config file is `%APPDATA%\mmagnet\config.toml`. The quarantine and the worker's state (queue, DHT table, lock, log)
are below `%LOCALAPPDATA%\mmagnet`, and files that passed the gate land in `mmagnet` in the Downloads folder.
[Configuration](configuration.md) has the keys and default folders.

`MMAGNET_HOME` moves all of this into one folder: `config.toml`, `quarantine`, `output`, `state`, the `Downloads`
folder whose .torrent files the add dialog offers, and the app's web view files (`window`). Such an install shows no
notifications, and its app is a program of its own. It does not move the registry: `mmagnet links` and
`mmagnet autostart` still change the user's own.

Outside these folders mmagnet writes per-user registry entries for [magnet links and .torrent
files](usage.md#magnet-links-and-torrent-files), the logon entry and the name and icon its notifications show. The
install puts the command in cargo's `bin` folder, the app in `%LOCALAPPDATA%\Programs\Magnet` with `Magnet.png` and a
Start menu entry, and the agent skill in `~/.claude/skills` and `~/.agents/skills` where those agents exist.
