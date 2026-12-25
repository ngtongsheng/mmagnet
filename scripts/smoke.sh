#!/usr/bin/env bash
# Builds mmagnet as users get it and runs it once, in a temporary home. A release needs exit 0.
# Outside Windows the worker does not run, so only the version and usage checks do. This file belongs to the repo.
set -euo pipefail
cd "$(dirname "$0")/.."

windows=""
case "$(uname -s)" in MINGW* | MSYS*) windows=1 ;; esac
target="${CARGO_TARGET_DIR:-./target}"

work="$(mktemp -d)"
mkdir "$work/home"
# A Windows program does not understand the paths of git-bash.
if [ -n "$windows" ]; then work="$(cygpath -m "$work")"; fi
export MMAGNET_HOME="$work/home"

# How many processes run from the folder of this build.
running() {
  SMOKE_RELEASE="$(cygpath -w -a "$target/release")\\" powershell -NoProfile -Command \
    '@(Get-CimInstance Win32_Process | Where-Object { "$($_.ExecutablePath)".StartsWith($env:SMOKE_RELEASE, "OrdinalIgnoreCase") }).Count' |
    tr -d '\r'
}

# The worker ends by itself 60 s after its last client. Until then it locks its program file and uses the home.
finish() {
  local status=$?
  if [ -n "$windows" ] && [ -d "$target/release" ]; then
    local deadline=$((SECONDS + 120))
    until [ "$(running)" = 0 ]; do
      if [ "$SECONDS" -ge "$deadline" ]; then
        echo "FAIL  a process still runs from $target/release after 120 s; kept $work" >&2
        exit 1
      fi
      sleep 5
    done
  fi
  rm -rf "$work"
  exit "$status"
}
trap finish EXIT

# The app is built into the command's target folder, and only on Windows.
if [ -n "$windows" ]; then
  pnpm --dir app install --frozen-lockfile
  pnpm --dir app tauri build
fi
cargo build --release --locked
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

if [ -z "$windows" ]; then
  echo "skip  status, ls and the app's window: the worker only runs on Windows"
  exit 0
fi

expect 0 status --json
has '"jobs": *\[\]' "status: empty list"

# One invented file of 5 bytes. Listing it starts a worker in the temporary home and needs no network.
printf '%s' 'd4:infod6:lengthi5e4:name15:smoke-movie.mkv12:piece lengthi16384e6:pieces20:aaaaaaaaaaaaaaaaaaaaee' >"$work/smoke.torrent"
expect 0 ls "$work/smoke.torrent" --json
has '"path": *\["smoke-movie\.mkv"\]' "ls: the file of a torrent"

# This text shows only after the app has read the queue from its worker.
node app/scripts/smoke-window.mjs "$target/release/mmagnet-app.exe" "Paste a link or drop a file"
