#!/usr/bin/env bash
# Checks for the desktop app in app/. The page is checked on every system, the Rust part on Windows, where alone it is
# built. Needs Node and pnpm.
set -euo pipefail
cd "$(dirname "$0")/.."

pnpm --dir app install --frozen-lockfile
pnpm --dir app check
pnpm --dir app check:design
pnpm --dir app typecheck
pnpm --dir app test
# Before the Rust checks: `tauri::generate_context!` embeds app/dist.
pnpm --dir app build

case "$(uname -s)" in
MINGW* | MSYS*) ;;
*) exit 0 ;;
esac
cargo fmt -p mmagnet-app --check
cargo clippy -p mmagnet-app --all-targets --locked --no-deps -- -D warnings -D clippy::allow_attributes_without_reason
CLIPPY_CONF_DIR="$PWD/scripts" cargo clippy -p mmagnet-app --locked --no-deps -- -D warnings
cargo test -p mmagnet-app --locked
