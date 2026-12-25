<div align="center">

<img src="app/src-tauri/icons/icon.svg" width="96" alt="Magnet icon">

# mmagnet

**A torrent client for Windows that keeps every download in quarantine until it has passed four checks.**

Licence: [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE)

</div>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/MainDark.png">
  <img src="docs/images/Main.png" alt="The Magnet window: a list of nine downloads with their progress, cards that count those downloading, being checked, held and in Downloads, and a panel with the speed and the four checks of the selected one">
</picture>

The desktop app is called Magnet, the command is `mmagnet`. The downloads in these pictures are invented.

## Why a quarantine

A torrent comes from strangers. It can hold malware, a `movie.mp4.exe`, or a file that is not what its name says. So every
download lands in quarantine first, and a file moves to your Downloads folder only after these checks, in this order:

1. **Allowed type.** The extension is on your allowlist: mkv, mp4, avi, srt and ass, unless you change it.
2. **Content matches name.** The content is of the type that the extension promises.
3. **Defender scan.** Microsoft Defender scans the file and finds no threat. A file it cannot scan does not pass.
4. **Marked as from the web.** The file gets the Mark of the Web before it leaves quarantine.

A file that fails is **held**: it stays in quarantine and Magnet shows which check stopped it. Only a person releases it, in
Magnet or the terminal interface, not on the command line. A file with a threat that Defender found is never released.

<p align="center">
  <img src="docs/images/Held.png" width="49%" alt="A held download, light theme: bbb-codec-setup.exe failed the check for an allowed type, with buttons to delete it, release it anyway or copy its SHA-256">
  <img src="docs/images/HeldDark.png" width="49%" alt="The same held download in the dark theme">
</p>

## What it does

- One queue, three ways to use it: the Magnet window, the command line and a terminal interface.
- You choose the files before anything is queued. Files that will be held are marked, and likely junk starts unticked.
- A direct https link to one file gets the same quarantine and checks, in Magnet and on the command line.
- A VPN lock sends all mmagnet traffic through the network adapter you pick, or not at all. It is off by default.
- Pause and resume. A download that does not move says why, for example that no peer has a complete copy.
- Limits for download, upload and the number of downloads at once.
- Closing the window keeps Magnet in the tray. Windows notifications say when a download is done, held or failed.
- `--json` after any command, for scripts and agents. [The agent skill](skills/mmagnet/SKILL.md) says how to use it.

<p align="center">
  <img src="docs/images/Files.png" width="49%" alt="Choosing the files of a torrent: a video and its subtitles are ticked, a picture and a program are not and are marked Will be held">
  <img src="docs/images/Web.png" width="49%" alt="The Web download dialog: a link, the name and size of its file, and a field for a SHA-256">
</p>

## What it does not protect against

- Peers, trackers and web servers see your IP address, unless you lock mmagnet to a working VPN.
- A file that passes every check can still be a valid video that exploits a bug in your player.
- Defender misses things. A clean scan means that no known threat was found, not that a file is safe.
- The background worker runs with your full rights. A bug there that lets a peer run code could reach your files.
- This is the short version. The [threat model](docs/threat-model.md) has the full list.

## Install

There is no download yet: you build it yourself, on Windows only. You need Rust (the toolchain is pinned by
`rust-toolchain.toml`), Node 24 and pnpm.

```
git clone https://github.com/ngtongsheng/mmagnet.git
cd mmagnet
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/install.ps1
```

It builds and installs the command `mmagnet` into cargo's `bin` folder and the desktop app Magnet into
`%LOCALAPPDATA%\Programs\Magnet`, with a Start menu entry. [How to update](docs/development.md#update-and-old-versions).

## Quick start

In the app:

1. Open Magnet from the Start menu and press `Ctrl+V` with a magnet link copied, or press Add.
2. Tick the files you want and press the download button.
3. Files that pass land in `mmagnet` in your Downloads folder. Select a held download to see why it was stopped.

On the command line, with a magnet link in quotes or the path of a .torrent file:

```
mmagnet ls "<source>"               # list the files, numbered from 0; no download
mmagnet add "<source>" --files 0,2  # queue files by number
mmagnet status                      # all jobs
```

## Documentation

- [Usage](docs/usage.md): the app, every command, the terminal interface, web downloads, notifications
- [Configuration](docs/configuration.md): folders, allowlist, limits
- [VPN lock](docs/vpn-lock.md): how it works, what it does not do, how to check it
- [Threat model](docs/threat-model.md): what is checked and what is not covered
- [Development](docs/development.md): checks, benchmarks, updating

## Development

`bash scripts/check.sh` runs all checks. More: [development](docs/development.md), [design](docs/design.md), [findings](docs/findings.md).

## Legal use

Only download what you have the right to download. mmagnet does not check what a torrent contains.

## Licence

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT licence](LICENSE-MIT) at your option.
