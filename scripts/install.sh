#!/usr/bin/env bash
# Builds mmagnet from this checkout, installs it for this user, and gives its skill to the agents on this machine.
# On Windows that is the command and the app, by scripts/install.ps1, which gets the arguments (-SkipBuild, ...).
# Run it again to update. This file belongs to the repo.
set -euo pipefail
cd "$(dirname "$0")/.."

name="mmagnet"
skill="skills/$name"
marker=".installed-by-$name"

need() {
  command -v "$1" >/dev/null 2>&1 && return
  echo "$1 is missing. Install it: $2" >&2
  exit 1
}

if [ ! -f "$skill/SKILL.md" ]; then
  echo "$skill/SKILL.md is missing. Write it first." >&2
  exit 1
fi

if grep -rq "Fill in:" "$skill"; then
  echo "$skill still has a line with \"Fill in:\". Write it first." >&2
  exit 1
fi

# An agent that is not on this machine has no folder. All targets are checked before anything changes.
targets=()
for agent in "$HOME/.claude" "$HOME/.agents"; do
  [ -d "$agent" ] || continue
  target="$agent/skills/$name"
  if [ -L "$target" ] || { [ -e "$target" ] && [ ! -f "$target/$marker" ]; }; then
    echo "$target was not made by this script. Move it away, then run this again." >&2
    exit 1
  fi
  targets+=("$target")
done

need cargo "https://rustup.rs"
case "$(uname -s)" in
  MINGW* | MSYS*)
    # Command and app. Unlike cargo install, it can replace a program that is running.
    powershell -NoProfile -ExecutionPolicy Bypass -File scripts/install.ps1 "$@"
    ;;
  *)
    cargo install --path . --locked
    "${CARGO_INSTALL_ROOT:-${CARGO_HOME:-$HOME/.cargo}}/bin/$name" --version
    ;;
esac

if [ -z "${targets[*]:-}" ]; then
  echo "No agent folder (~/.claude or ~/.agents): skill not installed."
  exit 0
fi
for target in "${targets[@]}"; do
  mkdir -p "$(dirname "$target")"
  # Only a folder with our marker gets here.
  rm -rf "$target"
  cp -R "$skill" "$target"
  : >"$target/$marker"
  echo "skill: $target"
done
