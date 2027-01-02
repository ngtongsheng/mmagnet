#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

# No --all and --no-deps: both would reach into vendor/, which stays as published plus its patches.
cargo fmt --check
cargo clippy --all-targets --locked --no-deps -- -D warnings -D clippy::allow_attributes_without_reason
# Without the tests: a folder delete or a started program has to say why it is right.
CLIPPY_CONF_DIR="$PWD/scripts" cargo clippy --locked --no-deps -- -D warnings
cargo test --locked

bash scripts/check-app.sh
