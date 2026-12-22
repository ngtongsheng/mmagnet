# rsmagnet

Windows-first Rust torrent client. Downloads land in quarantine and only allowlisted files that pass path,
file-type and Defender checks reach the user's Downloads folder. Single crate: lib + bin `rsmagnet`. Private repo.

Spike results for librqbit and Magika: `docs/findings.md`. Behaviour decisions: `docs/decisions.md`. Shortcuts:
`docs/debt.md`.

## Layout
| Path | Holds |
|---|---|
| `src/lib.rs` | library modules |
| `src/main.rs` | the `rsmagnet` binary |
| `scripts/check.sh` | fmt, clippy, test: run before every commit, same script CI runs |

## Rules
- `bash scripts/check.sh` before every commit. Rust is pinned by `rust-toolchain.toml` only, never in `mise.toml`.
- CI runs on Windows and Linux. Windows-only code stays inside `cfg(windows)` modules.
- `unsafe` is forbidden crate-wide. Fix lint causes; never silence lints to pass.
- May be open sourced: no machine-specific paths, user names or drive ids in code, tests or docs. Dependencies
  stay permissive.
- Version-sensitive crates: read the resolved version's docs before use.
