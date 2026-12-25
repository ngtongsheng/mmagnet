#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

# No --all and --no-deps: both would reach into vendor/, which stays as published plus its patches.
cargo fmt --check
cargo clippy --all-targets --locked --no-deps -- -D warnings
cargo test --locked

case "$(uname -s)" in
MINGW* | MSYS*) bash scripts/check-app.sh ;;
esac
