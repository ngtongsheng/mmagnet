# mmagnet
A torrent client for Windows that keeps every download in quarantine until it has passed four checks.

<!-- template:start -->
## Shared rules
This block comes from `project-template`. Change it there; edits here are overwritten or block updates.

- Checks: `bash scripts/check.sh` before every commit. CI runs the same script.
- Dependencies: `bash scripts/audit.sh` looks for known security problems. It needs the network; run it before a release.
- Scripts start as `bash scripts/<name>.sh`; the executable bit is not reliable on Windows.
- Command line: a repo with `docs/cli-rules.md` follows it for output, exit codes, errors and folders.
- App: a repo with `docs/app-standard.md` follows it for parts, props, tokens, gallery and pictures; its own look is in `docs/design.md`.
- Branches: work lands on the GitHub default branch. Where that is `dev`, `main` moves only at a release.
- Release: steps and the manual list are in `docs/release.md`.
- Structure: read `docs/architecture.md` before a change that touches more than one part; update it in the same change.
- Decisions: `docs/decisions.md`, newest last. `## YYYY-MM-DD · Title`, then what was decided, then `Why:`. Optional lines:
  `Rejected:` and `Replaced by:`. Never delete an old entry; add `Replaced by:`.
- Shortcuts: one row in the table of `docs/debt.md`.
- Secrets: never commit them. The hook in `.githooks` scans staged files; turn it on once per clone with
  `git config core.hooksPath .githooks`.
<!-- template:end -->

Windows-first Rust torrent client. Downloads land in quarantine and only allowlisted files that pass path,
file-type and Defender checks reach the user's Downloads folder. Root crate: lib + bin `mmagnet`. Second workspace
member: `app/src-tauri`, the desktop window Magnet (Tauri 2, React), built on Windows only.
Spike results for librqbit and Magika: `docs/findings.md`. Behaviour decisions: `docs/decisions.md`. Shortcuts:
`docs/debt.md`. Format of downloads handed over by another install: `docs/handoff.md`.

## Layout
| Path | Holds |
|---|---|
| `src/lib.rs` | library modules |
| `src/worker/` | background worker: queue, downloads, delete (`delete.rs`), file choice (`selection.rs`), HTTP client for trackers and web seeds (`http.rs`), VPN lock (`vpn.rs`, its route and names in `route.rs` and `names.rs`, leak check in `leak_check.rs`), pause and resume (`pause.rs`), why a job does not move (`stall.rs`), keeping the PC awake (`awake.rs`), fetching a linked .torrent file (`torrent_link.rs`), a web download (`web_download.rs`), SHA-256 of a held file (`held_hash.rs`), Windows notifications (`notify.rs`), panic containment (`panic.rs`), and the IPC types and client that CLI and TUI use |
| `src/safety/` | checks on data from strangers: file paths, allowlist, which addresses may be contacted (`addresses.rs`) |
| `src/cli/` | command line: arguments and output, `mmagnet vpn` in `vpn.rs` |
| `src/tui/` | terminal interface: state (`app.rs`, add dialog in `app/adding.rs`, settings in `app/settings.rs`, VPN lock in `app/vpn.rs`), keys and clicks (`input.rs`, paste told from typing in `input/burst.rs`), text field (`field.rs`), widgets, modal and theme |
| `src/tui/view/` | what each screen draws |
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
| `src/main.rs` | the `mmagnet` binary; `mmagnet worker` runs the background worker |
| `app/src/` | the page of the desktop app: `api.ts` (commands, and a check of every answer), `use-queue.ts` (asks once a second), what a row and the panel say (`job-view.ts`, `details-view.ts`), the marks of the gate's checks (`checkpoint.ts`), the speeds of the last five minutes (`speed-history.ts`), `Ctrl+V` (`use-paste.ts`), which text is a web link (`web-link.ts`) |
| `app/src/components/` | the screen and its dialogs, composed from parts: header, filter cards, list, details panel, add, files, delete, release, VPN lock, settings; CSS there is layout only |
| `app/src/tray/` | the panel beside the tray icon (`app/tray.html`) |
| `app/src/preview/` | the window with a mocked backend, one board for each picture (`app/preview.html`, for `pnpm --dir app screenshots <folder>`) |
| `app/src/design/` | tokens and the parts every screen is made of; rules in `docs/design.md` |
| `app/src/gallery/` | every part in every state, light and dark (`app/gallery.html`, dev only) |
| `app/scripts/check-design.mjs` | fails on colours, fonts, sizes, raw controls and copies of parts outside `design/` |
| `app/src-tauri/` | the window: `queue_snapshot.rs` (what the page gets of the queue), `worker_link.rs` (connections to the worker, none kept), `job_commands.rs` (pause, resume, open folder, delete, release, by job id), `delivered_folder.rs` (which folder that opens), `add_commands.rs` and `file_choice.rs` (add, change files; a web download in `add_commands/web.rs`), `vpn_commands.rs`, `settings_commands.rs`, `clicked.rs` (a clicked link, file or notification), `paste_drop.rs` (a paste or drop on the window), `tray.rs` (tray icon and panel, closing hides the window), `moved_home.rs` (an app of its own per `MMAGNET_HOME`). With the argument `worker` its program runs the background worker |
| `vendor/` | patched copy of five rqbit crates; origin, patches and update steps in `vendor/PATCHES.md` |
| `scripts/check.sh` | fmt, clippy, test: run before every commit, same script CI runs. On Windows it ends with `check-app.sh` |
| `scripts/check-app.sh` | the same for the app, and Biome, the design check, TypeScript, Vitest and the page's build; needs Node 24 and pnpm |
| `scripts/install.ps1` | builds command and app and installs both for this user, with the Start menu entry; running programs are renamed aside, never stopped |
| `scripts/benchmark.ps1` | speed, memory and CPU time against an unpacked, never installed qBittorrent, loopback only; its mmagnet side is `tests/speed.rs` |
| `scripts/benchmark-swarm.ps1` | download time against qBittorrent on real, legal torrents; its mmagnet side is `tests/speed/swarm.rs` |
| `scripts/benchmark-common.ps1` | what both benchmark scripts share: fetching, running and removing qBittorrent |
| `tests/difficult_peers.rs` | the worker against peers that pause, stay silent or reset; the peers are in `tests/speed/difficult.rs` |
| `deny.toml` | allowed licences and sources, ignored advisories; CI runs `cargo deny --workspace check`, `.github/workflows/audit.yml` looks for advisories daily |
| `skills/mmagnet/SKILL.md` | agent skill: how an assistant drives the CLI with `--json` and what it must never do |
| `README.md` | for people: what Magnet is, why a quarantine, pictures, install, quick start, licence |
| `docs/usage.md` | the app, every command, the terminal interface, web downloads, links, web seeds, notifications |
| `docs/configuration.md`, `docs/vpn-lock.md`, `docs/threat-model.md` | `config.toml` and its keys; the VPN lock and its limits; what the gate checks and what it does not cover |
| `docs/development.md` | checks, benchmarks, updating and old versions |
| `docs/images/` | the README's pictures, written by `pnpm --dir app screenshots:readme` |
| `LICENSE-MIT`, `LICENSE-APACHE` | licence texts: MIT OR Apache-2.0 |

## App
- Read `docs/design.md` before any change in `app/`. A new look goes into `app/src/design/` and the gallery first.
- `pnpm --dir app gallery` shows the parts; `pnpm --dir app check:design` checks that screens use them.
- `pnpm --dir app tauri dev` opens the window, `pnpm --dir app tauri build` makes `target/release/mmagnet-app.exe`.
- Both use the real queue. Set `MMAGNET_HOME` to a temporary folder to get a queue and a worker of its own.
- Plain `cargo` commands mean the root crate; add `-p mmagnet-app` for the window. It embeds `app/dist`, so build the page first.
- A worker started from `target/` locks that program until about a minute after the last client closed.
- Names and messages go through `mmagnet::text::printable` before the page gets them. After a change of
  `queue_snapshot.rs` update `api.ts` and `queue-sample.json`; tests on both sides read the sample.

## Rules
- `bash scripts/check.sh` before every commit. Rust is pinned by `rust-toolchain.toml` only, never in `mise.toml`.
- CI runs on Windows and Linux. Windows-only code stays inside `cfg(windows)` modules.
- Every change under `vendor/` gets a `vendor/PATCHES.md` row and its own commit. Never format or lint that code.
- `unsafe` is forbidden crate-wide. Fix lint causes; never silence lints to pass.
- Public repo: no machine-specific paths, user names or drive ids in code, tests or docs. Dependencies
  stay permissive.
- Version-sensitive crates: read the resolved version's docs before use.
