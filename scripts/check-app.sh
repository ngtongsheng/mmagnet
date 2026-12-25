#!/usr/bin/env bash
# Checks for the desktop app in app/. It is built on Windows only, so check.sh calls this there. Needs Node and pnpm.
set -euo pipefail
cd "$(dirname "$0")/.."

pnpm --dir app install --frozen-lockfile
pnpm --dir app check
pnpm --dir app check:design
pnpm --dir app typecheck
pnpm --dir app test
# Before the Rust checks: `tauri::generate_context!` embeds app/dist.
pnpm --dir app build
cargo fmt -p rsmagnet-app --check
cargo clippy -p rsmagnet-app --all-targets --locked --no-deps -- -D warnings
cargo test -p rsmagnet-app --locked
