# rsmagnet

rsmagnet is a torrent client for Windows, with a command line and a terminal interface. Every download lands in
a quarantine folder first. A file leaves quarantine only when it is on the extension allowlist, has a file type
that matches its extension, passes a Microsoft Defender scan, and can be marked with the Mark of the Web. Files
that fail stay in quarantine and are shown as held.

rsmagnet is Windows-first. The background worker does not start on Linux yet.

## Install

Needs Rust (the toolchain is pinned by `rust-toolchain.toml`) and a clone of this repository:

```
cargo install --path .
```

The build downloads a prebuilt ONNX Runtime for the Magika file-type model.

To update, run the same command with rsmagnet closed. Windows does not replace a program that is running, and the
background worker stays for a minute after its last download and client. If you rename the running program out of the
way instead, the old worker exits as soon as no job is active, and the new one takes over. Until then it can refuse
requests from the new program.

## Use

Replace the placeholders with a magnet link or a .torrent path.

```
rsmagnet ls <source>                 # list the files, numbered from 0; no download
rsmagnet add <source> --files 0,2    # queue files by number; without --files, every allowlisted file
rsmagnet status                      # all jobs
rsmagnet status <job id>             # one job and its files
rsmagnet cancel <job id>             # stop a job; its data stays in quarantine until clean
rsmagnet delete <job id>             # remove one job and its quarantine data, for good
rsmagnet delete <job id> --downloads # also move its delivered files to the Recycle Bin
rsmagnet delete <job id> --torrent   # also move the .torrent file it was added from to the Recycle Bin
rsmagnet clean                       # delete ended jobs, held files included
rsmagnet sweep                       # check downloads another install left in quarantine
rsmagnet config                      # show the upload limit and the number of downloads at once
rsmagnet config set <key> <value>    # change upload_limit_kbps or max_active
rsmagnet autostart status            # enable, disable or show the logon sweep
rsmagnet tui                         # terminal interface
```

Add `--json` after any command for one JSON document on stdout, errors included. The background worker starts
on demand and keeps the queue; it does not seed. Only the terminal interface can release a held file, add a
file that is not on the allowlist, or change the files of a job.

`cancel` only stops a job: it stays listed, and its data stays in quarantine until `clean`. `delete` stops the job
if it is active and removes it at once, held files included, with no way back. Files already in the output folder
stay. With `--downloads` they go to the Recycle Bin; a file that changed size or is no longer safe to touch is left
alone and reported. With `--torrent` the .torrent file the job was added from goes there too. It is left alone and
reported if its content changed, another job was added from it, or it is a link. There is nothing to move for a magnet
link, a job added by an older version, or a file that is already gone. A job that is being checked cannot be cancelled
or deleted; try again shortly.

Exit codes: 0 success, 1 failed, 2 usage, 3 no such job, 4 refused, 5 no background worker, or it did not take a
saved setting.

### Terminal interface

`rsmagnet tui` shows the queue. Closing it stops no download. It needs a window of at least 60x20.

- Add a torrent, then tick files and folders in a tree. Files marked "will be held" are not on the allowlist. The add
  dialog lists the `.torrent` files of your Downloads folder (top level only), newest first, so a downloaded one needs
  no typing. The text field takes a magnet link or any other .torrent path. Quotes around a whole pasted path ("Copy as
  path") are removed.
- Change which files a queued or downloading job gets. At least one file stays picked.
- Delete any job except one that is being checked. The question can also move its delivered files to the Recycle Bin
  (not ticked), and the .torrent file it was added from (ticked; clear it to keep the file). The second box only shows
  for a job with such a file.
- Open a job to see each file and its verdict, and release a held one.
- Change the upload limit and the number of downloads at once in Settings, from the queue.

Every button can be clicked, and every button has a key:

| Where | Keys |
|---|---|
| Everywhere | `↑` `↓` move, `Esc` back, `Ctrl+C` quit |
| Queue | `a` add, `Enter` open, `f` files, `d` delete, `s` settings, `q` quit |
| Add | `↑` `↓` choose a file, `Enter` open the typed text, or else the chosen file, `Tab` focus |
| Add, text field | `←` `→` `Home` `End` move, `Backspace` `Delete` erase |
| Settings | `↑` `↓` choose a field, type digits, `Backspace` erase, `Tab` focus, `Enter` save |
| Job | `r` release the selected held file, `f` files, `d` delete |
| File tree | `Space` tick, `←` `→` fold, `a` all, `n` none, `Enter` download or apply |
| Question | `Tab` `←` `→` focus, `Enter` press the focused button, `y` yes, `Space` tick box; with two boxes, `Space` and `Enter` tick the focused one |

A click selects a job and a second click opens it. A click on a row of the file tree ticks it, a click on `▸` or `▾`
folds. A click on a file in the add dialog opens it. The wheel moves the selection. A question opens with the safe button focused, and input that was waiting when
it opened is thrown away. To select text, hold `Shift` while dragging.

## Configuration

The config file is `%APPDATA%\rsmagnet\config.toml`. Every key is optional. An unknown key or a bad value is an error.

| Key | Default | Notes |
|---|---|---|
| `quarantine_dir` | `%LOCALAPPDATA%\rsmagnet\quarantine` | Absolute. Each job downloads into its own folder here. |
| `output_dir` | `<Downloads>\rsmagnet` | Absolute. Passed files land in `<output_dir>\<torrent name>\`. Must not contain, or be inside, the quarantine. |
| `allowlist` | `["mkv", "mp4", "avi", "srt", "ass"]` | Extensions without the dot. |
| `upload_limit_kbps` | `100` | At least 16. |
| `max_active` | `2` | Jobs downloading at once. At least 1. |

`upload_limit_kbps` (KiB/s; there is no unlimited) and `max_active` can be changed from rsmagnet, in two ways:

- the terminal interface: `s` or the Settings button in the queue, then Save;
- the command line: `rsmagnet config set upload_limit_kbps 200` or `rsmagnet config set max_active 3`.

Either way only that value changes in `config.toml`, comments and layout stay, and a running worker takes it at once,
also for running downloads. A higher `max_active` starts queued jobs; a lower one stops none and only delays the next.
A file that is invalid is not written to. If the file was saved but the running worker did not take the values, for
example because it is from an older version, rsmagnet says so (exit code 5 on the command line).

Edits by hand, to any key, apply when the background worker next starts. It exits 60 s after its last client if no job
is unfinished; an open terminal interface is a client. Saving either of the two settings from rsmagnet also sends the
running worker what the file holds for the other one.

The worker's queue, DHT table and lock live in `%LOCALAPPDATA%\rsmagnet\state`. This is not a config key.

## Legal use

Only download what you have the right to download. rsmagnet does not check what a torrent contains.

## Threat model

What the gate checks, for every selected file of every job:
- Torrent and file paths: no names that escape the job folder, no links or reparse points on the way.
- Extension: only the allowlist. A name such as `movie.mp4.exe` is held as not allowlisted.
- File type: Magika must name a type that matches the extension. avi and ass have no Magika label, so their
  container header is checked instead.
- Microsoft Defender scan (MpCmdRun). A file that Defender cannot scan is held as unscanned. A threat is never released.
- Mark of the Web is written before a file leaves quarantine, and the move never replaces an existing file.

What a hostile torrent, peer, tracker or DHT node can do is limited:
- A torrent with a piece length of 0, more than 100,000 files or fewer piece hashes than pieces is refused with that
  reason, and so is an unsafe path. A .torrent file above 16 MiB is not read.
- Metadata for a magnet link stops at 16 MiB per peer and 64 MiB per lookup. A tracker reply stops at 2 MiB and 20 s. A
  torrent asks at most 200 trackers and remembers at most 50,000 peers.
- Trackers, redirects, peers and DHT nodes at addresses that are not public are never contacted: this PC, your local
  network and other special ranges. There is no setting for it.
- No port is opened, so nothing can connect to rsmagnet from outside.
- A crash inside the BitTorrent code fails that torrent or request, not the background worker.

What it does not protect against:
- Your IP address is visible to the peers and trackers you connect to. There is no VPN binding and no anonymity.
- Your router's public address, and home devices with public IPv6 addresses, count as public. Tracker names are looked
  up by your system's DNS resolver.
- The background worker runs with your full rights, the BitTorrent code included. A bug there that lets a peer run code
  could read and change your files (`docs/debt.md`).
- A file that passes every check can still be a valid video or subtitle that exploits a bug in the player that opens it.
- Antivirus misses things. A clean scan means no known threat was found, not that a file is safe.
- A local process or agent with shell access can move files out of quarantine. The TUI-only release is a rule of the
  program, not a security boundary against code running as you.
- Upload is capped by `upload_limit_kbps`, but you still upload while a job downloads.

## Development

`bash scripts/check.sh` runs format, clippy and tests. CI runs it on Windows and Linux.
See `AGENTS.md` for the code layout.

## Licence

Licensed under either of

- Apache License, Version 2.0 (`LICENSE-APACHE`)
- MIT licence (`LICENSE-MIT`)

at your option.
