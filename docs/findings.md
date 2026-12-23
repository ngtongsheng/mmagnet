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

# Loop 7 task 05: worker with fewer rights

Run 2026-12-23 on Windows 11 (build 26300) with Rust 1.100.1, not elevated. The spike split the worker on a throwaway
copy and is not merged.

## Comparison

| Way | Reading the user's files | Writing the user's files | Result for rsmagnet |
|---|---|---|---|
| Low integrity level | **allowed** (tried) | blocked (tried) | Fails: SSH keys and browser data stay readable |
| Restricted token | blocked only with restricting SIDs; not with `WRITE_RESTRICTED` (from the API's rules, not tried) | blocked | Not tried: it leaves the network open, and AppContainer covers both |
| AppContainer, whole worker | blocked | blocked | Cannot work: the same process has to write to Downloads and answer on the owner's pipe |
| AppContainer for BitTorrent, normal process for the rest | blocked (tried) | blocked (tried) | Works, see below |

The split: `rsmagnet worker` keeps the queue, pipe, Magika, Defender, moving files and the Recycle Bin. It starts
`rsmagnet engine` in an AppContainer with the one capability `internetClient`, in a job that allows one process and
ends with the worker. They talk in JSON lines over stdin and stdout. The engine may write to the quarantine and to
`state/engine` (DHT table) only.

Crate: `win-custody` 0.1.7 (MIT OR Apache-2.0, last release 2026-12-20, 8 releases since October 2026, only needs
`windows-sys`). One author and few users, so a risk. Its interface is safe Rust; `cargo deny check` passes with it.
Not taken: `rappct` (no release since October 2025), `mxc-sdk` (Microsoft; its README says that required telemetry
cannot be turned off).

## Measured from inside the engine

All files were made for the test, in a temp folder under the user profile.

| Attempt | Result |
|---|---|
| Read a file, list its folder, write next to it | access denied |
| List or write in the output folder, list the folder of the queue file | access denied |
| Open the worker's pipe | access denied |
| Start `cmd.exe` | refused by the job (error 1816). Without the job's limit it starts, equally confined |
| Write in the quarantine | works |
| HTTPS with the tracker client, DNS | works |
| Connect to 127.0.0.1 outside the container | no answer until the timeout |

A separate probe in a container of the same kind was also denied overwriting, deleting and hard-linking the file, making
a junction to its folder, writing to the Startup folder and adding a `Run` entry.

## Download and checks

- A local peer delivered `video.mkv` through the confined engine: Magika, Defender, Mark of the Web and the move to the
  output folder worked, and `where.exe` named `fake.mkv` was held as `type-mismatch`.
- Changing the files half way, killing the worker and killing the engine were tried too. A killed engine fails its
  job with a message, and the next job gets a new engine.
- `rsmagnet ls <magnet>` listed `DuckandC1951` through the DHT in 5 s. Only its file list was fetched.
- `bash scripts/check.sh` passed with the split in place. Not run on CI or Linux.

## What a build would have to know

- The local test peer has to run in the same container: Windows blocks all other loopback connections.
- A moved file keeps the engine's access rule. The spike resets the rules after the move. A low integrity label stays.
- A hijacked engine could still change quarantined files during or after their check, held ones included, or keep one
  open across the move. Stopping the engine before the checks would close this, but other downloads share it.
- The worker still parses the `.torrent` data itself.
- Not tried: devices on the local network, Windows 10, a real logon.

## Conditions

| Condition | Result |
|---|---|
| No admin rights | met |
| No `unsafe` in rsmagnet | met |
| New crate maintained and permissive | met, with one author |
| Reading blocked, not only writing | met |
| Download and checks still working | met |
| Fits one task, about 500 changed lines | **not met**: 872 lines added and 56 removed, of them 120 and 35 in `tests/e2e.rs` |

The size is that of the working spike without its probes. Dropping the switch between a confined and an in-process
engine (108 lines) would still leave it well above 500.

Verdict: no-go, because the work does not fit one task (872 added lines against about 500). All other conditions are met.
