# Command-line rules
Owned by `project-template`: change it there. They hold for every command of this repo, for people and for agents.

A tool that published something else before these rules keeps it: never change an exit code, a JSON field or a flag that is
already out. Add what is missing, and write the difference in the skill (`skills/<command>/SKILL.md`).

## Output
- `--json` works on every command and in every position: before the subcommand, after it, or last. After `--` it is an argument.
- With `--json`, stdout is exactly one JSON document, for success and for failure. Progress and notes go to stderr.
- Without `--json`, results go to stdout as text, and errors to stderr as `error: <message>`.
- With `--json`, or when stdin is not a terminal, the command never asks. A missing value is a usage error that names the flag.
- Names and paths in JSON are not shortened, coloured or translated.

## Exit codes

| Code | Means |
|---|---|
| 0 | Success. Also `--help` and `--version` |
| 1 | The command was right, but it failed |
| 2 | Wrong usage: unknown command or flag, missing or bad value. The same call fails again |
| 3 and up | Only when a caller must react differently. Listed in the skill |

## Errors
With `--json`, a failure is this document. Nothing else is on stdout:

```json
{"error": {"code": "usage", "message": "unknown flag --colour"}}
```

- `code`: a stable word in lower case with hyphens. `failed` belongs to exit 1, `usage` to exit 2; every other exit code has
  its own word.
- `message`: one sentence for a person, with the name or path it is about and, if known, what to do. Callers never parse it.
- An error found while reading the flags has the same form.

## Files

| | Windows | macOS | Linux |
|---|---|---|---|
| Settings | `%APPDATA%\<command>\config.toml` | `~/Library/Application Support/<command>/config.toml` | `~/.config/<command>/config.toml` |
| State | `%LOCALAPPDATA%\<command>\state\` | `~/Library/Application Support/<command>/state/` | `~/.local/share/<command>/state/` |
| Logs | `%LOCALAPPDATA%\<command>\logs\` | `~/Library/Logs/<command>/` | `~/.local/share/<command>/logs/` |

- `<COMMAND>_HOME` (upper case, `-` becomes `_`) moves all three into one folder: `config.toml`, `state/` and `logs/`. Tests and
  `scripts/smoke.sh` set it, so they never touch real data.
- No settings file means default settings. A broken one is an error that names the file; the command never repairs or replaces it.
- Results for the user go where the user says, not into these folders.

## How to build it
- Rust with clap: `#[arg(long, global = true)] json: bool` accepts every position. Use `try_parse`, not `parse`: on a parse error
  look for `--json` in the raw arguments before `--`, and print the error document. `dirs::config_dir()` and
  `dirs::data_local_dir()` give the folders above; only the macOS log folder needs its own line.
- Python with click: take `--json` out of the arguments before `--`, then call the group with `standalone_mode=False` and turn
  `click.UsageError` into exit 2 and any other `click.ClickException` into exit 1.
