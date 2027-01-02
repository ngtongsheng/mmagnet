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

Special docs: [usage](docs/usage.md), [configuration](docs/configuration.md), [VPN lock](docs/vpn-lock.md),
[threat model](docs/threat-model.md), [development](docs/development.md), [spike results and benchmarks](docs/findings.md),
[handoff format](docs/handoff.md) for downloads that another install left behind.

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
- Rust is pinned by `rust-toolchain.toml` only, never in `mise.toml`.
- CI runs on Linux on a push and on Linux and Windows at a `v*` tag. Windows-only code stays inside `cfg(windows)`
  modules.
- Every change under `vendor/` gets a `vendor/PATCHES.md` row and its own commit. Never format or lint that code.
- `scripts/check.sh` holds the lint rules; an `allow` says why. A folder delete or a started program needs one.
- Public repo: no machine-specific paths, user names or drive ids in code, tests or docs. Dependencies
  stay permissive.
- Version-sensitive crates: read the resolved version's docs before use.
