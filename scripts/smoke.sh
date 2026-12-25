#!/usr/bin/env bash
# Builds mmagnet as users get it and runs it once, in a temporary home. A release needs exit 0.
# This file belongs to the repo.
set -euo pipefail
cd "$(dirname "$0")/.."

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
home="$work/home"
mkdir "$home"
# A Windows program does not understand the paths of git-bash.
if command -v cygpath >/dev/null 2>&1; then home="$(cygpath -m "$home")"; fi
export MMAGNET_HOME="$home"

(cd "." && cargo build --release --locked)
target="${CARGO_TARGET_DIR:-./target}"
tool() { "$target/release/mmagnet" "$@"; }

# expect <exit code> <arguments>: runs the tool; its stdout is in $out afterwards.
expect() {
  local want=$1 got=0
  shift
  out="$(tool "$@" 2>"$work/stderr")" || got=$?
  [ "$got" -eq "$want" ] && return
  echo "FAIL  mmagnet $*: exit $got, expected $want" >&2
  printf '%s\n' "$out" >&2
  cat "$work/stderr" >&2
  exit 1
}

# has <pattern> <what>: the last stdout must match.
has() {
  if printf '%s' "$out" | grep -Eq "$1"; then
    echo "pass  $2"
    return
  fi
  echo "FAIL  $2: stdout was: $out" >&2
  exit 1
}

expect 0 --version
has '[0-9]+\.[0-9]+' "version"

usage_error='^\{.*"error": *\{.*"code": *"usage"'
expect 2 --json --no-such-flag
has "$usage_error" "usage error, --json first"
expect 2 --no-such-flag --json
has "$usage_error" "usage error, --json last"

# The main function, once, with small invented input: `expect 0 --json ...`, then `has` for a field of the result.
echo "FAIL  main function: scripts/smoke.sh does not run it yet" >&2
exit 1
