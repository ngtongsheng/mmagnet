# Task 01 spike: librqbit and Magika on Windows

Run 2026-12-22 on Windows 11, Rust stable 1.100.1 (msvc). librqbit 9.1.0, magika 1.1.0, ort 2.0.0-rc.12.

## Download (archive.org, upload capped at 100 KiB/s, stop at 100%)

| Item | Selected | Result |
|---|---|---|
| `DuckandC1951` | `_512kb.mp4` (39,240,901 bytes) and `.asr.srt` (10,810) | finished in 20 s, both MD5s match archive.org metadata |
| `DuckandC1951` | `.avi` (31,075,542) | finished in 20 s |
| `Popeye_forPresident` | `_512kb.mp4` | **0 bytes in 600 s**: 8 peers seen, none live |

- Peers deliver data for one item: 29 peers seen, exactly 1 live seeder.
- librqbit 9.1.0 has **no webseed (BEP-19) support** (no `url-list` handling in its source). Both torrents carry
  webseeds, and their comment says retrieval usually needs them. An item with no live seeder stalls for ever.
- The upload cap was set (`ratelimits.upload_bps`), but 0 bytes were uploaded in these runs, so it was never
  exercised.
- Default `SessionOptions` persists DHT state in the user's config directory. The spike turned persistence off;
  the worker has to choose a location on purpose.

## list_only, only_files, stop

- `list_only` returns every file path and size, and the output folder did not exist afterwards: nothing is written.
  With a `.torrent` no peers are contacted. A magnet link has to fetch metadata from peers first.
- `only_files` works: `finished` turns true once the selected files are complete. Progress totals count whole
  pieces, so they are larger than the sum of the selected files.
- A finished torrent stops without losing data: `pause`, then `delete(id, false)`, then `Session::stop`. All files
  stayed on disk.
- **Unselected files still appear on disk.** All 23 files of the item were created. Most were empty, but files
  sharing a piece with a selected one held real data: `asr.js` and `asr.vtt` were complete, `.avi` held a 413,409
  byte fragment, and `256kb.rm` held a fragment at its end, so it showed its full 96,825,071 byte length (NTFS
  sparse flag set). The gate must move only the files the user selected, never whatever is in the folder.

## Magika labels

| Input | Label | Score |
|---|---|---|
| archive.org mp4 | `mp4` | 1.0000 |
| mkv made with ffmpeg | `mkv` | 1.0000 |
| archive.org `.asr.srt` | `srt` | 1.0000 |
| short srt, and srt with BOM and CRLF | `srt` | 0.9999, 1.0000 |
| Windows `notepad.exe` renamed to `.mkv` | `pebin` | 1.0000 |
| Windows `where.exe` renamed to `.mkv` | `pebin` | 1.0000 |
| short ass (3 lines) | `csv` | 0.6611 |
| ass, 400 lines; same with BOM and CRLF | `csv` | 0.6205, 0.8835 |
| archive.org avi | `wav` | 0.7844 |
| two avi files made with ffmpeg (without, with audio) | `wav` | 0.8352, 0.8616 |

The model has no `avi` or `ass` label, so it cannot confirm two of the five default allowlist types. The gate needs
its own header check for those (see `docs/decisions.md`).

## Build and runtime

- Clean `cargo build --release` with the spike: 47 s, with crates and ONNX Runtime already downloaded. Clean
  `bash scripts/check.sh` without the spike: 61 s.
- Release spike binary (librqbit and Magika, no strip or LTO): 34,143,744 bytes.
- ONNX Runtime: pyke's prebuilt static build of Microsoft ONNX Runtime 1.24.2 (MIT), fetched by `ort-sys` from
  `cdn.pyke.io` at build time and checked against a SHA-256 built into the crate
  (`ms@1.24.2`, Windows `b685bfc8...`, Linux `acc1cba7...`). The Magika model is embedded in the crate.
- Linux needs glibc 2.38 or newer: the prebuilt ONNX Runtime does not link against an older one, such as Debian
  bookworm's 2.36.
- `ort` with default features fails to build on cargo 1.100 (`copy-dylibs` assumes the old build directory
  layout). Turned off.
- DLLs imported besides core Windows ones: `DirectML.dll`, `d3d12.dll`, `dxgi.dll` (all shipped with Windows) and
  the Visual C++ runtime (`MSVCP140.dll`, `MSVCP140_1.dll`, `VCRUNTIME140.dll`, `VCRUNTIME140_1.dll`), which a clean
  machine may need installed. No `onnxruntime.dll`. Not tried on a clean machine.
- Licences (`cargo tree --target all --format "{p} {l}"`): all permissive except `option-ext` (MPL-2.0, file-level
  copyleft, pulled in by `librqbit-core` through `directories`). `webpki-root-certs` is CDLA-Permissive-2.0.
  `r-efi` lists LGPL only as one choice beside MIT and Apache-2.0.

Verdict: go

# Task 07: autostart without a window

Run 2026-12-22 on Windows 11 with Windows Terminal as the default terminal. The registered command was started with its
own new console, as at logon, and new visible top-level windows were counted every 10 ms for 8 s.

| Command | New visible windows | Sweep worked |
|---|---|---|
| `"%SystemRoot%\System32\conhost.exe" --headless "<path with a space>\rsmagnet.exe" sweep` | none | yes |
| `rsmagnet.exe sweep` | a Windows Terminal window | yes |

The background worker and Defender, both started by the sweep, opened no window either. Not tried: a real logon.

# Task 08: end-to-end

Run 2026-12-22 on Windows 11 with Rust 1.100.1. `<tmp>` is an empty temp folder, a new one per run, given as
`RSMAGNET_HOME`. `rsmagnet` in steps 3 and 4 is `target/release/rsmagnet.exe`.

## Local swarm (`cargo test --test e2e`, part of `bash scripts/check.sh`)

The worker runs as its own process with one peer on 127.0.0.1, real Magika, Defender and Mark of the Web. 2 tests
pass in about 3 s, 8 runs in a row.

- `tests/fixtures/video.mkv` (118,753 bytes, made with ffmpeg from its test pattern) arrives in the output folder
  with `ZoneId=3`. A copy of `where.exe` named `fake.mkv` is held as `type-mismatch` and stays in quarantine.
- The worker is killed while the job is `downloading` with part of the bytes done. A new worker finishes the same
  job, and the video arrives.

## Real download (archive.org `DuckandC1951`, public domain)

Commands: `rsmagnet add <source> --files 1,3,14 --json`, then `rsmagnet status <id> --json` every second.
Selected: `.asr.srt` (10,810 bytes), `.avi` (31,075,542), `_512kb.mp4` (39,240,901), together 70 MB. All
allowlisted files of the item are about 353 MB, above the 200 MB limit of this test.

| Source | `add` returned after | Result |
|---|---|---|
| `.torrent` file | 0.1 s | `done` after 26 s |
| `magnet:?xt=urn:btih:14680b9d2dc2332852c45d4cbc5ea34c2f1c8797` (no trackers, so DHT) | 5 s | `done` after 36 s |

Both runs: the three files are in `<tmp>/output/DuckandC1951/`, their MD5s match the archive.org metadata, each has
`ZoneId=3`, and the quarantine is empty. These were the only two attempts. No worker process was left a minute after
the last command.

## Handoff sweep

`<tmp>/quarantine/0a1b2c3d/` held the downloaded `_512kb.mp4` below `files/` and a hand-written `handoff.json`.
`rsmagnet sweep --json` exited 0 with the job `done` and no problems. The file is in `<tmp>/output/Handoff Test/` with
`ZoneId=3`, and the job folder is gone.

## Install and autostart

`cargo install --path . --locked` installed `~/.cargo/bin/rsmagnet.exe` (36,249,088 bytes). From that exe
`rsmagnet autostart enable` succeeded and `rsmagnet autostart status` prints `autostart is enabled`. The `rsmagnet`
value under `HKCU\...\Run` is `conhost.exe --headless "<home>\.cargo\bin\rsmagnet.exe" sweep`. Left enabled.

## Not covered

A real logon, the default folders (`<Downloads>/rsmagnet`; every run used `RSMAGNET_HOME`), the upload cap against
public peers, and a download or magnet preview started in the TUI. CI has not run these tests.
