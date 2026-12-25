rsmagnet was the name until 2026-12-25.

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

# Loop 10-speed task 04: rsmagnet against qBittorrent

Run 2026-12-23 on Windows 11 (20-thread desktop CPU, 32 GB) with `scripts/benchmark.ps1`. Release build of rsmagnet
with rustc 1.100.1 and the patched librqbit 9.1.0; qBittorrent 5.3.1, unpacked from its installer and never installed.

## Settings

- rsmagnet: the defaults. The worker runs inside `tests/speed.rs` with the test network, real Magika and Defender.
- qBittorrent: a new profile per run. Bound to 127.0.0.1 without incoming port from outside: no UPnP, DHT, LSD or PeX.
  TCP only, encryption off, refresh every 100 ms, started hidden. Also off, so that a run asks and fetches nothing:
  update check, notifications, peer country lookup (on by default, and it downloads a database). Else defaults.
- Per scenario 5 rounds, one run of each program per round, the order swapped every round. Every run has a new program,
  folder and profile. The source data is in the file cache. A run starts with at least 4 GiB free and CPU load below
  20 %; it had 7.6 to 12.4 GiB free and 2 to 18 % load. No run was thrown away.

## Scenarios

| Name | Source | Data |
|---|---|---|
| `fast` | 4 seeders on loopback, no limit | 2 GiB |
| `distant` | 10 seeders, 2 MiB/s each, 80 ms round trip | 512 MiB |
| `web` | one local web server as web seed, no peer | 1 GiB |

## Results

Median of 5 runs, lowest and highest in brackets. Time is from adding the torrent until all data is verified, without
rsmagnet's safety checks. Memory is the peak of the downloading process; source CPU is that of the seeders or server.

| Scenario | Program | Time s | Private MiB | Working set MiB | CPU s | Source CPU s |
|---|---|---|---|---|---|---|
| `fast` | rsmagnet | 2.83 (2.83-2.93) | 7.8 (7.3-23.9) | 18.8 (18.2-44.9) | 9.29 (9.11-9.62) | 5.56 (5.14-5.89) |
| `fast` | qBittorrent | 2.21 (2.16-2.25) | 63 (56.3-76.6) | 90.9 (84.2-104.4) | 2.70 (2.66-2.81) | 4.95 (4.59-5.44) |
| `distant` | rsmagnet | 25.39 (25.36-25.40) | 9.5 (9.3-10.2) | 20.6 (20.1-21.1) | 4.53 (3.77-5.31) | 8.44 (5.81-10.12) |
| `distant` | qBittorrent | 27.93 (27.89-28.04) | 28.8 (27.7-29.4) | 56.7 (55.7-57.3) | 2.23 (1.77-2.61) | 6.45 (5.88-7.28) |
| `web` | rsmagnet | 4.85 (4.60-5.16) | 7.8 (6.9-22.1) | 18.3 (17.8-43.3) | 2.36 (2.25-2.97) | 0.48 (0.33-0.62) |
| `web` | qBittorrent | 3.05 (3.03-3.37) | 43.5 (42.8-45.5) | 71.4 (70.7-73.4) | 1.05 (0.80-1.52) | 0.38 (0.28-0.53) |

rsmagnet's safety checks took another 0.56 s (`fast`), 0.20 s (`distant`) and 0.30 s (`web`) at the median. With
them its peak private memory was 22 to 25 MiB.

## Target (at most 10 % more time, no more memory)

| Scenario | Time against qBittorrent | Memory | Met |
|---|---|---|---|
| `fast` | +28 % | less | **no** |
| `distant` | -9 % | less | yes |
| `web` | +59 % | less | **no** |

rsmagnet also used 3.4 times the CPU time of qBittorrent in `fast`, and twice as much in the other two. CPU time is not
part of the target.

## Spread and limits

- All times are within 15 % of their median. Memory and CPU time are not everywhere. In 2 runs of `fast` and 2 of `web`
  rsmagnet's memory peak includes part of the safety checks, which load Magika: the script knows the end of the
  download only to some tens of milliseconds, and the checks start right after it. The medians are not affected.
- Samples are taken every 250 ms, so a short peak can be missed.
- Both programs are asked for progress every 50 ms; qBittorrent's figures are up to 100 ms old. That is up to about
  7 % of its time in `fast`.
- qBittorrent gets its peers through its web interface after the torrent is added; rsmagnet has them from the start.
  The round trip is part of qBittorrent's time.
- The seeders run rsmagnet's engine. Loopback only: no real network, and both programs write through the file cache.
  Defender's real-time protection scans what both programs write.
- One PC, which also ran other programs (an idle local AI server among them).

# Loop 10-speed task 05: causes of the gap

Run 2026-12-23 on the same PC. Each cause was tried alone against the unchanged engine, the variants alternating:
3 rounds in the first table, 4 (`web`) and 5 (`fast`) in the second. rsmagnet only, median seconds, lowest and highest
in brackets. A cause counts when the median moves by more than the spread.

| Change, for the test only | `web` | `fast` | Cause? |
|---|---|---|---|
| none | 4.76 (4.10-5.76) | 3.03 (2.98-3.34) | |
| no hash check | 2.72 (2.09-2.94) | 2.24 (2.23-2.74) | **yes, both** |
| no hash check and no writing | 0.93 (0.82-1.03) | 1.63 (1.63-1.63) | **yes, both** |
| 500 requests in flight per peer, not 128 | - | 3.04 (2.88-3.99) | no |
| `acquire_piece` without the list of all queued pieces | 4.55 (4.30-5.72) | 3.04 (2.89-3.04) | no |
| 20 blocking threads, not 8 | 4.66 (4.25-4.91) | 2.98 (2.93-3.08) | no |
| 8 MiB per web seed request, not 2 | 8.79 (8.54-8.79) | - | no, slower |

| Possible fix | `web` | `fast` |
|---|---|---|
| none | 4.63 (4.15-5.05) | 2.94 (2.88-3.03) |
| 1. the body of a web seed's answer is read ahead by its own task | **2.65 (2.59-2.69)** | not affected |
| 2. pieces are hashed in a task of their own, up to 4 per source | 3.90 (3.75-4.70) | 2.73 (2.69-3.29) |
| 1 and 2 | 1.23 (1.17-1.28) | - |

- One task per connection receives, writes and hashes in turn. In a `web` run of 3.8 s it waited 1.8 s for data, checked
  for 1.3 s and wrote for 0.4 s. Without writing and hashing the same data arrived with 0.3 s of waiting, so most of
  the waiting comes from the pauses: a connection that is not read for a while stands still.
- Order by size: this standstill of web seeds (about 2.0 s of 4.6 s in `web`), then the hash check in line with
  receiving (0.7 s in `web`, at most 0.8 s of 3.0 s in `fast`), then writing in 16 KiB blocks in the same task (the
  other 0.6 s in `fast` that go away without writing).
- Fix 2 gives `fast` 0.2 s of those 0.8 s, which is within the spread and not enough for the target.
- Round trips per web seed request are not a cause here: all 513 answers together took 0.13 s to begin. Loopback has
  no distance, so this says nothing about a far web server.
- Memory was not a cause: rsmagnet was below qBittorrent everywhere.

## Fix

Fix 1, in `vendor/librqbit/src/webseed/body.rs`. At most 8 MiB are read ahead for all web seeds of a session together (the
test above allowed 16). Every piece still passes the same hash check, and requests, redirects and addresses are as before.

## Before and after

`scripts/benchmark.ps1`, 5 rounds, settings of task 04. "Before" is the table of task 04.

| Scenario | Program | Time s before | Time s after | Private MiB after | CPU s after |
|---|---|---|---|---|---|
| `fast` | rsmagnet | 2.83 (2.83-2.93) | 2.83 (2.83-2.98) | 7.8 (7.3-23.4) | 9.41 (9.03-9.70) |
| `fast` | qBittorrent | 2.21 (2.16-2.25) | 2.29 (2.24-2.34) | 60.4 (36.6-81.4) | 2.81 (2.70-2.86) |
| `distant` | rsmagnet | 25.39 (25.36-25.40) | 25.40 (25.39-25.40) | 9.6 (9.2-10.2) | 4.10 (2.90-5.14) |
| `distant` | qBittorrent | 27.93 (27.89-28.04) | 28.00 (27.93-28.05) | 29.1 (28.7-29.4) | 1.97 (1.78-2.23) |
| `web` | rsmagnet | 4.85 (4.60-5.16) | **2.78 (2.53-2.79)** | 8.6 (8.5-9.4) | 2.69 (2.55-3.01) |
| `web` | qBittorrent | 3.05 (3.03-3.37) | 3.60 (3.26-3.92) | 43.7 (42.4-44.1) | 1.31 (0.98-1.80) |

| Scenario | Time against qBittorrent | Memory | Target met |
|---|---|---|---|
| `fast` | +24 % | less | **no** |
| `distant` | -9 % | less | yes |
| `web` | -23 % (-9 % against its faster time before) | less | yes |

The three scenarios ran one after the other in separate calls of the script, because another program's build disturbed the
first call after `fast`. Three runs of qBittorrent in `distant` were thrown away for it and the scenario was run again.

# Loop 10-speed task 06: the hash check

Run 2026-12-23 on the same PC. The largest cause left in `fast` was the hash check. Where its time goes: SHA-1 alone, over
64 KiB blocks in memory, reached 0.8 GiB/s for each thread with the system's CryptoAPI, which the engine used on Windows,
and 3.2 GiB/s with `aws-lc-rs` (2.6 with 4 threads), which uses the processor's SHA instructions. The rest is reading the
piece back.

Variants alternating, 5 rounds, `fast`, rsmagnet only, median seconds, lowest and highest in brackets:

| Change | Series 1 | Series 2 |
|---|---|---|
| none | 2.78 (2.78-2.83) | - |
| 1. pieces hashed with `aws-lc-rs` | **2.53 (2.48-2.68)** | 2.53 (2.53-2.59) |
| 1, and pieces hashed in a task of their own (fix 2 of task 05) | 2.53 (2.53-2.55) | - |
| 1, reading back 256 KiB at a time, not 64 | - | **2.43 (2.38-2.48)** |
| 1, reading back 16 KiB at a time | - | 3.03 (3.03-3.04) |

- A task of its own for hashing gains nothing once hashing is fast, so it was not built.
- 1 MiB at a time was tried in a third series that other programs disturbed (single runs up to 3.4 s). It showed no clear
  gain over 256 KiB, and it takes four times the memory.

## Fix

`vendor/librqbit/src/piece_hash.rs`: pieces on disk are hashed with `aws-lc-rs`, and a completed piece is read back 256 KiB at a
time. `aws-lc-rs` was already in the program, for HTTPS. Every piece is still read back from disk and checked before it
counts. The read buffers take at most 2 MiB together: 8 blocking threads with 256 KiB each.

## Final table

`scripts/benchmark.ps1`, 5 rounds, settings of task 04, one call for each scenario. No run was thrown away. "Before" is the
table of task 05.

| Scenario | Program | Time s before | Time s after | Private MiB after | CPU s after |
|---|---|---|---|---|---|
| `fast` | rsmagnet | 2.83 (2.83-2.98) | **2.43 (2.38-2.48)** | 7.6 (7.3-7.8) | 7.60 (7.40-8.22) |
| `fast` | qBittorrent | 2.29 (2.24-2.34) | 2.44 (2.38-2.51) | 45.5 (31.5-79.4) | 2.89 (2.73-3.19) |
| `distant` | rsmagnet | 25.40 (25.39-25.40) | 25.36 (25.35-25.39) | 9.7 (9.1-11.6) | 3.58 (2.31-4.12) |
| `distant` | qBittorrent | 28.00 (27.93-28.05) | 27.93 (27.91-27.95) | 28.9 (27.4-29.2) | 1.91 (1.45-2.12) |
| `web` | rsmagnet | 2.78 (2.53-2.79) | **1.88 (1.73-1.93)** | 8.3 (7.0-8.6) | 1.86 (1.76-2.13) |
| `web` | qBittorrent | 3.60 (3.26-3.92) | 3.17 (3.15-3.28) | 45.7 (43.1-48.3) | 1.08 (0.86-1.41) |

- `fast`: target met. rsmagnet took as long as qBittorrent (0 %) and used 38 MiB less memory. qBittorrent was slower than
  in the earlier calls; against its fastest median, 2.21 s in task 04, rsmagnet is 10 % slower, just at the limit.
- `distant`: target met. rsmagnet took 9 % less time and used 19 MiB less memory.
- `web`: target met. rsmagnet took 41 % less time and used 37 MiB less memory.

What is left is in `docs/debt.md`: writing in 16 KiB blocks. rsmagnet still uses 2.6 times the CPU time of qBittorrent in
`fast`.

# Loop 11-swarm-speed task 02: real torrents, baseline

Run 2026-12-24 23:33 to 2026-12-25 03:40 (UTC+8) on the same PC, over Wi-Fi, no VPN. Script:
`scripts/benchmark-swarm.ps1`. Engine: commit f66e21f plus one debug line every 100 ms (`vendor/PATCHES.md`).

Median over 12 pairs: rsmagnet took **0.62** of qBittorrent's time (0.25-1.01). The program's goal of at most 1.10 is met
in this baseline.

## Settings

- Both: the same .torrent file without `url-list` and `httpseeds` (same info hash, same trackers), 100 KiB/s upload cap,
  no forwarded port, a new profile or home for each run, deleted right after the download.
- qBittorrent 5.3.1, unpacked and not installed: DHT, PeX, uTP and encryption on, UPnP off, otherwise defaults.
- rsmagnet: its worker on the public network (DHT and trackers), run by the `swarm` part of `tests/speed.rs` to read the
  engine's log, with `iso` and `xz` on the allowlist. The virus scan after the download is left out: it is not measured.
- Time starts when the torrent is added and ends when every piece has passed its hash check.
- Pairs in rounds 61 minutes apart, order swapped every round. A run stops after 30 minutes; none did.
- A pair is thrown away only if a program did not start, the PC was not quiet (under 4 GiB free, 50 % CPU load or more,
  a build, or a download of the own rsmagnet) or the network was down.

## Torrents

| Name | File, from its publisher | Bytes | Info hash | Licence | Seeders at the start |
|---|---|---|---|---|---|
| debian | `debian-13.8.0-amd64-netinst.iso`, cdimage.debian.org | 794,820,608 | `e75a1a6b922815d64cfa9b8904208d3a85143495` | DFSG free software | very many (tracker did not answer; up to 99 connected) |
| raspios | `2026-12-20-raspios-bookworm-arm64-lite.img.xz`, downloads.raspberrypi.com | 445,184,968 | `2bcc6717f765f79abe86ff3d81963068856c5a1d` | free software and redistributable firmware | 23 at the tracker |
| raspios-old | `2026-12-01-raspios-bookworm-arm64-lite.img.xz`, same site | 449,040,384 | `fa4bba3e1be61ead9981b009b05ee3eec38e2a9a` | as above | 6 at the tracker |

## Time against qBittorrent

| Torrent | Pairs | rsmagnet / qBittorrent: median (lowest-highest) | Each pair |
|---|---|---|---|
| debian | 3 | 0.49 (0.33-0.69) | 0.49, 0.33, 0.69 |
| raspios | 5 | 0.62 (0.58-0.81) | 0.58, 0.62, 0.81, 0.62, 0.80 |
| raspios-old | 4 | 0.62 (0.25-1.01) | 0.39, 0.84, 1.01, 0.25 |
| all | 12 | 0.62 (0.25-1.01) | |

Debian has 3 pairs, not 5: one was thrown away (network down) and the last did not fit into the 18 GB. The old image has 4:
the fifth did not fit either.

## Times, median (lowest-highest), seconds

| Torrent | Program | First peer | 10 peers | 10 % | 50 % | 90 % | 100 % |
|---|---|---|---|---|---|---|---|
| debian | rsmagnet | 1.2 (1.1-1.9) | 1.9 (1.2-2.3) | 5 (4.9-5.8) | 13.2 (12.9-14.1) | 20.8 (20.4-21.7) | 28 (23.7-29.3) |
| debian | qBittorrent | 2.1 (1.8-4.4) | 5.4 (4.5-5.6) | 11.4 (9-16.3) | 23.4 (21.4-46.6) | 33 (32.5-77.3) | 48.5 (42.5-85.1) |
| raspios | rsmagnet | 1.2 (1-1.3) | 1.6 (1.5-2) | 4.4 (4.2-4.6) | 10.5 (9.7-11.3) | 16.7 (16.1-19.8) | 20.4 (19-26.8) |
| raspios | qBittorrent | 1.8 (1.6-2.1) | 3.5 (3.4-4.6) | 7.1 (6-8.2) | 14.7 (11.6-15.2) | 22.3 (20.7-23.5) | 32.8 (28.2-33.3) |
| raspios-old | rsmagnet | 1 (1-1.3) | never (0 of 4) | 5.5 (4.6-6.8) | 15.4 (12.7-16) | 24.1 (21.5-25) | 27.7 (26.6-33.5) |
| raspios-old | qBittorrent | 1.8 (1.8-2) | 36.9 (6.3-67.5), 2 of 4 | 8 (6.5-15.1) | 16.7 (12.7-33.3) | 29.5 (17.2-52.4) | 53.8 (28.4-105) |

## Connected peers, median over the runs

| Torrent | Program | At 10 s | At 30 s | Mean over the run | Most |
|---|---|---|---|---|---|
| debian | rsmagnet | 25 | run over | 35.1 | 52 |
| debian | qBittorrent | 24 | 50 | 37.2 | 61 |
| raspios | rsmagnet | 13 | run over | 11.9 | 14 |
| raspios | qBittorrent | 16 | 12.5 | 12.9 | 17 |
| raspios-old | rsmagnet | 7 | 7 (1 run) | 6 | 7.5 |
| raspios-old | qBittorrent | 8.5 | 8 | 7.6 | 9.5 |

## Why rsmagnet dropped peers

Counts over all runs, from the engine's `error managing peer` lines. A peer that is tried again counts again.

| Reason | debian | raspios | raspios-old | all |
|---|---|---|---|---|
| timeout connecting | 483 | 244 | 20 | 747 |
| reset while reading the handshake (10054) | 158 | 21 | 3 | 182 |
| disconnected while reading the handshake | 71 | 62 | 11 | 144 |
| connection refused (10061) | 73 | 44 | 3 | 120 |
| peer disconnected | 12 | 15 | 11 | 38 |
| reset while writing (10054) | 4 | 13 | 17 | 34 |
| disconnect requested | 1 | 17 | 4 | 22 |
| timeout reading | 9 | 1 | 2 | 12 |
| no answer to connect | 1 | 0 | 1 | 2 |
| address refused by the address rule | 1 | 0 | 0 | 1 |

## Bytes

17,545,994,958 of the 18 GB, counted for each run as the larger of what the client received and what came in over Wi-Fi,
so traffic of other programs is in it. Included: the qBittorrent installer twice (50,567,475 each; the second time for a
loopback check of `scripts/benchmark.ps1` afterwards), the trial runs, and two calls
that were stopped because of faults in the script (no DHT for qBittorrent through a reserved UDP port; a JSON error). Of
one stopped run only the client's count (447,232,968) was known; 480,000,000 was counted for it.

## Limits

- qBittorrent got incoming connections, against the settings' "no incoming port": Windows asked about its firewall
  access during the first trial and it was allowed. Most in a run: 34 (debian, round 2, its slowest run at 85.1 s), 2
  (debian, round 1), 1 (raspios, round 1), 0 in the others. rsmagnet opens no port.
- Builds of other programs ran during 7 of the 24 counted runs.
- One evening and night, one connection. The swarms' peers change from run to run.
- qBittorrent runs for 2 s before the torrent is added, so its DHT has a head start; rsmagnet's starts with the torrent.
- qBittorrent is asked every 200 ms, so its times can be that much late; rsmagnet logs every 100 ms.

# Loop 11-swarm-speed task 03: ask again after a choke

Run 2026-12-25 04:06 to 05:40 (UTC+8), `scripts/benchmark.ps1` on the same PC, over loopback. "Before" is task 01 for
`difficult` (engine of commit f66e21f) and loop 10 task 06 for the others. Medians of 5 runs, lowest and highest in brackets.

The fix (`vendor/PATCHES.md`): when a peer chokes us, its open requests are forgotten and its unfinished pieces go back to the
queue with the blocks that arrived. Before, the peer was never asked for them again.

| Scenario | Program | Time s before | Time s after | Private MiB after | CPU s after |
|---|---|---|---|---|---|
| `difficult` | rsmagnet | 154.66 (152.00-170.44) | **134.32 (125.98-136.18)** | 7.8 (7.5-22.9) | 4.60 (1.31-26.42) |
| `difficult` | qBittorrent | 91.29 (91.07-93.50) | 93.56 (93.36-93.59) | 22.9 (22.7-23.6) | 1.88 (0.66-8.56) |
| `distant` | rsmagnet | 25.36 (25.35-25.39) | 25.37 (25.35-25.38) | 9.7 (9.0-32.3) | 4.95 (4.11-5.50) |
| `distant` | qBittorrent | 27.93 (27.91-27.95) | 27.88 (27.83-27.91) | 28.4 (27.8-29.2) | 1.97 (1.75-2.31) |
| `fast` | rsmagnet | 2.43 (2.38-2.48) | 2.93 (2.84-3.44) | 9.4 (8.6-23.5) | 9.34 (9.09-10.17) |
| `fast` | qBittorrent | 2.44 (2.38-2.51) | 2.58 (2.31-3.33) | 50.4 (35.8-139.2) | 2.97 (2.70-3.41) |

- `difficult`: 13 % less time than before, still 44 % more than qBittorrent. Silent peers are still dropped after 10 s (task 04).
- `distant`: no change.
- `fast` is outside its earlier spread, but not because of this fix. The engine without it (commit 69fa246) and with it,
  alternating on the same evening, 6 runs each: 2.91 s (2.58-3.30) without, 2.88 s (2.53-3.44) with. What made both slower than
  on 2026-12-23 was not looked into; other programs were busy on the PC.
- Builds of other programs kept starting, so the rounds ran in separate calls of the script, and rsmagnet went first in each.
  16 runs were thrown away for a build, by the script's own rule.

# Loop 11-swarm-speed task 04: silent peers stay, lost ones are tried sooner

Run 2026-12-25 06:11 to 06:55 (UTC+8) on the same PC, over loopback. rsmagnet only: the engine of commit e478d4a ("before") and
with this change ("after"), alternating. Medians, lowest and highest in brackets.

What changed (`vendor/PATCHES.md`): a peer may be silent for 150 s after its handshake instead of 10; one that leaves requests
unanswered for 30 s is still dropped; when all 128 slots are taken, a peer that gave nothing for 30 s gives way to an
untried one; a lost peer is tried again after 2 to 4 s instead of 10 to 20.

| Scenario | Runs each | Time s before | Time s after | Private MiB after | CPU s after |
|---|---|---|---|---|---|
| `difficult` | 3 | 136.07 (132.07-136.16) | **100.17 (98.29-100.20)** | 8.1 (7.9-8.9) | 0.94 (0.50-13.47) |
| `distant` | 5 | 25.37 (25.35-25.43) | 25.37 (25.35-25.37) | 9.2 (8.8-24.6) | 4.59 (4.03-5.17) |
| `fast` | 5 | 2.90 (2.53-4.15) | 3.15 (2.63-5.22) | 15.6 (7.4-28.7) | 9.91 (8.23-19.67) |

- `difficult`: 26 % less time. Against qBittorrent's 93.56 s of task 03 it is still 7 % more; qBittorrent was not run again.
- `distant`: no change.
- `fast`: the median is within the spread of task 03 (2.84-3.44), but single runs of both engines are outside it on both sides.
  Other programs were building, and the run of 5.22 s took twice the CPU time of the others. With this noise a difference of
  a few tenths of a second would not show.
- Two deviations from `scripts/benchmark.ps1`, in a copy of it. The seeders were started anew for every run: a peer of
  `difficult` resets its connection only once in its life, so with the script as it is only the first run of a call meets the
  resets. And in `difficult` a build on the PC did not end a run, because the peers' own limits set its pace; before that
  rule was changed, one run of the engine before (128.18 s, not in the table) had passed and three runs had been thrown away.

# Loop 11-swarm-speed: what was not measured

The fixes of tasks 03 and 04 are measured in the simulation on loopback only, not on real torrents. The real-torrent
numbers (task 02, 0.62 of qBittorrent's time) are from the engine before them. A second round on real torrents was not
run: the speed was judged good enough. What is left is in `docs/debt.md`.
