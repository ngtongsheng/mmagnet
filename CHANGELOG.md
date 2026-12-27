# Changelog

## 0.2.0 - 2026-12-27

### Added

- Smooth gliding speed chart over the last minute
- Select several downloads, double click opens the folder
- Delete several downloads with one question
- Give each adapter its interface type and description
- VPN lock as one switch that finds the VPN by itself
- A second copy lands beside the first under a numbered name
- Warn before adding a torrent that is already listed
- Take several torrents in one go on the Rust side
- Review several torrents in one list and add them at once

## 0.1.0 - 2026-12-26

### Added

- Scaffold crate, CI and verified download spike
- Reject unsafe torrent paths and select allowlisted files
- Gate files by scan, content type and Mark of the Web
- Background worker with queue, IPC and no seeding
- CLI commands with JSON output and exit codes
- Terminal interface with file picker and confirmed release
- Sweep handoff jobs and optional autostart at logon
- Show upload speed while downloading
- Delete a job from the worker, optionally recycling its files
- Add the delete command and its agent skill rules
- Change the file choice of a queued or downloading job
- Add the TUI theme, widgets, modal and click regions
- Restyle the queue, job view and add dialog
- Delete jobs from the TUI and restyle the release question
- Pick files as a folder tree and change them while downloading
- Caret editing in the add field, strip pasted quotes
- List Downloads .torrent files in the add dialog
- Record the .torrent path and recycle it on delete
- Record the .torrent path and add delete --torrent
- Offer to recycle the original .torrent on delete
- Save upload limit and max active into config.toml
- Apply new upload limit and max active while running
- Config show and set, with the agent skill rules
- Settings modal for upload limit and max active
- Keep sockets on one adapter on Windows
- Take a ready bind device in a session
- Look names up through the caller where set
- Names and HTTP through the chosen adapter
- Worker keeps to the chosen adapter and waits while it is away
- Leak check on request in the worker
- Vpn command and agent skill rules for the VPN lock
- VPN lock dialog and status in the terminal interface
- Pause and resume downloads in the worker
- Say why a download does not move
- Windows notifications from the worker
- Pause and resume commands
- Pause, resume and stall reasons in the TUI
- Open a magnet link or torrent file on the file picker
- Register magnet links and torrent files
- Web seeds from rqbit pull request 739
- Ask the URL filter before web seed requests
- Keep web seeds in files made from magnets
- Hold web seeds to the address, lock and pause rules
- Read web seed bodies ahead of hashing
- Hash pieces with aws-lc-rs
- Report peers, wait cause, paused progress and running check
- Magnet window showing the live queue, with checks and CI
- Design tokens, parts, gallery and design check
- Header, filter cards, live list and preview boards
- Details panel in every state with pause, resume and open folder
- Dialog part, and recovery from an old, stopped or replaced worker
- Add downloads and choose files
- Delete downloads and release held files
- Install command and app from one build
- VPN lock and settings dialogs
- One running window, and clicked links open the file picker
- Tray panel and clickable notifications
- Delete one held file from app, CLI and TUI
- Paste or drop to add a download
- Leave likely junk unticked and say why
- Download limit and keep the PC awake while downloading
- Add from https .torrent links and copy the SHA-256 of a held file
- Download one https file through quarantine and gate from the CLI
- Web download dialog for a pasted https link in the app
- Resume a web download after a pause, a break or a restart
- Skill sections, install script and smoke test
- Library tokens and AppShell
- Library controls and dialogs
- Own parts on Stack and library cards
- Use the Arrow icon, also on notifications
- Raise the smallest window to 1080 x 700
- Move to design system v0.6.0, show the icon, drop own copies
- Grey bar for a job that stands still, keep dialogs open on a click outside

### Fixed

- Check given values before looking up folders
- Exit once an update replaces the program
- Refuse a piece length of 0 and overflowing counts
- Limit the file indices of a magnet so=
- Limit the size of an HTTP tracker reply
- Time out trackers and limit their number
- Cap peer exchange
- Refuse early or empty metadata pieces
- Apply the blocklist to metadata peers
- Bound the memory of metadata lookups
- Limit files and require a hash per piece
- Fail a torrent whose task panics
- Limit the remembered peers
- Bound hostile torrent input and contain engine panics
- Check outbound addresses against a policy
- Refuse non-public peers, trackers, redirects and DHT nodes
- Make web seed URLs per request
- Give a failing web seed's slot to a waiting one
- Ask again for blocks after a choke
- Keep silent peers and retry lost ones sooner
- Leave queued torrents out of add suggestions
- Match the approved look; docs name the design library
- Move to the new library parts and close open UI faults
- Correct the faults the design review found

### Changed

- **Breaking:** Rename rsmagnet to mmagnet in code, tests and scripts
- Mmagnet name in patches
- **Breaking:** Rename rsmagnet to mmagnet in docs and agent skill
- Standard part names, props and token names
- Use the library Heading and Figure
- Use the library Stepper in Settings

