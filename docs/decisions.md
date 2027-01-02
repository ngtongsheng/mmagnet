# Decisions

Behaviour decisions made during loops. Plan-level decisions live with the loop plans, outside this repo.

## 2026-12-22 · task 01 · keep Magika, although it cannot name avi or ass
Magika 1.1.0 builds and runs on Windows and names mp4, mkv, srt and executables correctly, so the `infer` fallback
is not taken (`infer` has no subtitle detection at all). Its model has no `avi` or `ass` label: real AVI files come out
as `wav` and ASS files as `csv`. Both are on the default allowlist, so the gate needs an extra check for those two
extensions. Proposed for the gate task: require the container header (`RIFF....AVI ` for avi, `[Script Info]` for
ass) on top of the Magika label.

Why: Magika works on Windows and names the main types correctly, and `infer` cannot detect subtitles.

## 2026-12-22 · task 01 · ort without `copy-dylibs`
`ort` 2.0.0-rc.12 (pinned by magika 1.1.0) has a build script that assumes cargo's old build directory layout and
panics on cargo 1.100 when copying DLLs. ONNX Runtime is linked statically, so the feature is not needed.

Why: the build script of this `ort` version panics on cargo 1.100, and static linking needs no copied DLLs.

## 2026-12-22 · task 03 · what counts as a clean Defender scan
MpCmdRun exits 0 for a clean file, but also for a file it could not open (`... was skipped.`), and exits 2 both for a
threat and for a failed scan (`CmdTool: Failed with hr = ...`). Clean therefore needs exit code 0 and a last line
`Scanning <path> found no threats.` A threat is `found <n> threats.` or the `LIST OF DETECTED THREATS` block; those
formats were read from the templates inside MpCmdRun.exe, because no malware sample is ever written to disk.
Exit 2 counts as a failed scan only if a line starts with `CmdTool: Failed with hr = `. Any other exit 2 is a threat, so
a detection in a changed or localised format can never be released as `unscanned`.

Why: the exit code alone does not tell a clean file, a threat and a failed scan apart.

## 2026-12-22 · task 03 · gate order and extra held reason
- The scan runs first and always, so a file held for its extension or type is known to be scanned before the user
  releases it. A threat outranks every other reason.
- `not-moved` was added to the held reasons: the file passed, but could not be marked or moved (destination exists,
  no Mark of the Web, link in the path). It can be released, which tries the move again.
- Links and junctions are refused below the quarantine job folder (included) and below the output folder. The
  output folder itself may be a junction, because users relocate Downloads that way.
- Moving uses a hard link plus delete, which never replaces an existing file. Across volumes it copies.
- Extensions other than avi and ass must be listed by Magika for the detected type, so an extension Magika does not
  know is always held as `type-mismatch`.

Why: a file that the user may release must be known to be scanned, and a threat must never be releasable.
Replaced by: 2026-12-27 · loop 20 · a second copy gets a number (only "destination exists")

## 2026-12-22 · task 04 · how the worker is started and reached
- Rust's `Command::spawn` lets a child inherit every inheritable handle, so a program that captures `mmagnet`'s output
  would hang until the worker exits (measured: 6 s for a 6 s child). `CommandExt::inherit_handles` is unstable and
  `unsafe` is forbidden, so the worker is started with PowerShell's `Start-Process`, which costs about 0.3 s.
- The pipe admits its owner and SYSTEM only. A worker started from an elevated terminal is therefore out of reach for
  normal ones until it exits.
- A lock file in the state folder decides which worker is the only one. A new worker waits 5 s for it, in case the old one
  is just exiting.
- The queue, DHT table and lock live in `%LOCALAPPDATA%\mmagnet\state` (`Config::state_dir`, not a config key).

Why: all clients share one worker, and starting it must neither hang a capturing program nor need `unsafe`.

## 2026-12-22 · task 04 · how jobs behave
- A job downloads into `<quarantine>/<job id>/files/`. The id is random and never reuses an existing folder.
- No listening port: outgoing connections only, so there is no firewall prompt and nothing to forward.
- After a restart, files on disk are checked while the torrent is still paused. A complete one never goes online.
- A job being checked cannot be cancelled, because files are already leaving quarantine one by one.
- Unsafe torrents and torrents without an allowlisted file end `rejected`. A file position that does not exist, missing disk
  space and a magnet link without an answer within 5 minutes end `failed`.
- `clean` removes the ended jobs from the list too, held ones included. Folders the queue does not know are left alone.
- `upload_limit_kbps` must be at least 16: librqbit drops a peer whose 16 KiB request does not fit into one second.

Why: no firewall prompt, no needless time online, and files stay safe in quarantine within librqbit's limits.
Replaced by: 2026-12-23 · loop 9 · pause and resume (in part: a disk that fills up during a download pauses the job)

## 2026-12-22 · task 05 · command line
- File numbers are the torrent's file positions, counted from 0, the same in `ls`, `status`, `--json` and
  `--files`. Numbering people from 1 would make an agent that reads `--json` pick the wrong file.
- The worker takes any file position, for the TUI's sake, so the CLI enforces the allowlist: `add --files` previews
  first, which for a magnet link means waiting up to 60 s for the file list. `add` without `--files` returns at once.
- `add` of an unsafe .torrent file still returns a job id (exit 0); the job ends `rejected`. `ls` exits 4.
- `--json` documents: `ls` the preview, `add` `{"id"}`, `status` `{"jobs":[]}`, `cancel` `{"cancelled"}`,
  `clean` `{"cleaned":[]}`, `--help` and `--version` `{"help"}` and `{"version"}`. `error.code` is one of `failed`,
  `usage`, `no-such-job`, `refused`, `worker-unavailable`. Names are raw in JSON and stripped in human output.

Why: agents use the command and its `--json`, so numbers and documents must mean the same everywhere.

## 2026-12-22 · task 06 · terminal interface
- A question opens with the safe button focused. Yes is a click, `y`, or `Tab` then `Enter`; `Esc` or `Enter` on the
  safe button is a no, and other keys leave the question open. `Space` toggles the tick box from any focus. Input that
  is already waiting when a question opens is thrown away, so pasted text cannot release or delete anything.
- Long names are cut in the middle and runs of spaces are shown as one, so the extension stays visible.
- The TUI deletes one job at a time and has no cancel and no clean: a cancelled job cannot continue, so Delete covers
  it. `cancel` and `clean` stay in the CLI.

Why: a stray key or pasted text must never release or delete anything.

## 2026-12-22 · task 07 · handoff sweep
- Format and rules: `docs/handoff.md`. Paths are lists of components, so no separator has to be interpreted.
- Name and files of an imported job are kept in the queue. The manifest is read once and never trusted again.
- The `sweep` request answers as soon as the jobs are in the queue; the CLI then polls until they have ended. It also
  waits for jobs that were already being checked. Jobs of one sweep are checked one after another.
- A sweep rescans every file held as `unscanned`, also those of downloads made on Windows. Threats stay held.
- Failed scans are repeated for 2 minutes per job, not per file, and for all downloads, not only for handoffs.
- `sweep` exits 0 also if jobs end held or rejected, or folders were skipped. `--json` prints
  `{"jobs":[],"problems":[]}`, with jobs as in `status`.

Why: files downloaded by another install, such as on Linux, must pass the Windows checks before release.

## 2026-12-22 · task 07 · autostart
- The entry holds the path of the program that ran `autostart enable`. After moving the program, enable it again.
- `autostart status` tells whether the entry exists. Windows can keep it switched off in Task Manager; that is not shown.
- `--json` prints `{"enabled":true}` for all three actions. The command exists on Windows only.
- Windows allows 260 characters for the entry, so a program with a longer path is refused.

Why: the sweep can run at logon without anyone starting it, but only for a user who turns that on.

## 2026-12-22 · loop 3 · deleting a job
- Delete stops the job, then removes its quarantine folder, saved .torrent and queue entry for good. It is refused
  while the job is being checked, because files are then leaving quarantine one by one.
- Moving delivered files to the Recycle Bin is off by default. Only paths recorded in the queue are touched, only
  inside the output folder, never through a link, and only if the size still matches. A file that another job also
  delivered is left alone and reported.
- The CLI offers the same (`delete <id> [--downloads]`); agents use it only when the user asks for that job.
- `trash` is a Windows-only dependency. It never deletes permanently.

Why: jobs could not be removed after adding, and files the user may have changed must stay recoverable.

## 2026-12-22 · loop 3 · changing the files of a job
- Only queued and downloading jobs, not those handed over by another install, and at least one file stays picked.
- The disk check covers all still missing data of the new choice. For a queued job only added files count.
- A change waits 3 s for a download that is just starting, then fails and changes nothing. If the queue cannot be
  saved, the download gets its old choice back.
- The TUI offers Files for handed-over jobs too; the worker's refusal shows when the change is applied.
- There is no CLI command for it.

Why: librqbit can change the picked files of a running download.

## 2026-12-22 · loop 3 · terminal interface screens
- Dark theme with a teal accent. A state is always also a word, never only a colour.
- Every action has a key and can also be clicked. The widgets are our own on top of ratatui, without a widget kit.
- The queue shows the number of picked files without the torrent's total, and drops the upload speed below 76 columns.
- A window below 60x20 only asks to be enlarged and accepts only `Esc`, `q` and `Ctrl+C`.
- The add dialog keeps what was typed ahead of it, so a pasted link is not lost.

Why: a widget kit is far too large for a few buttons, and colour alone does not tell a state.

## 2026-12-23 · loop 4 · picking a .torrent file
- The add dialog lists the `.torrent` files directly in the OS Downloads folder, newest first, by file name only. It
  looks each time the dialog is built. There is no folder browser, native file dialog or folder setting.
- What is typed does not filter the list. The field is for magnet links and other paths.
- Up, Down and the wheel select, also while a button has the focus. A click opens the file, whatever is in the field.
  Enter opens the typed text if there is any, else the selected file, with the newest selected when the dialog opens.
  Listing files is all that opening does, so nothing downloads by a stray key.
- The selection is dimmed to its mark while Enter would not open it.
- With `MMAGNET_HOME` set, the list reads `<home>/Downloads`, so tests never list the user's own files.

Why: a file is easier to find than to type, and opening one only fetches its file list.
Replaced by: 2026-12-25 · loop 12 · add suggestions (in part: a file whose torrent is in the queue is no longer listed)

## 2026-12-23 · loop 4 · the text field
- Left, Right, Home, End, Delete and Backspace work at the caret. While a button has the focus, Left and Right move
  between the buttons, and Home, End and Delete do nothing.
- Windows sends a paste as single keys, so there is no paste event. The quotes are removed as soon as the whole field
  is `"..."`.
- Text longer than the field shows only the part around the caret, without an ellipsis.

Why: paths and links must be editable in place, and Windows gives a paste as single keys.

## 2026-12-23 · loop 5 · deleting the .torrent file
- The TUI delete question has a second tick box, "Also move the .torrent file to the Recycle Bin", ticked by default,
  because delete was expected to remove that file.
- The CLI needs `delete <id> --torrent`. It is off by default, so scripts and agents never remove a user file by
  surprise.
- The path of the .torrent file is saved at add, from the TUI and the CLI. There is no box for a magnet link, a job
  added by an older version, or a file that is already gone. mmagnet does not search for a matching file.
- Only the recorded file goes, only if its bytes still equal the job's saved copy, never a link, never a permanent
  delete, and not if another job records the same file. Otherwise it is left alone and reported.
- If the Recycle Bin refuses the file, the job is kept, as for delivered files. Nothing is checked in advance.
- With two tick boxes, Space and Enter toggle the focused one. With one box, Space toggles it from any focus.
- A worker of an older version that is still running refuses `add` and `delete` from the new program ("unknown field",
  exit 2), also without `--torrent`; `status`, `ls` and `cancel` work. It exits 60 s after its last client if no job is
  active. No compatibility layer: the refusal changes nothing, and it ends with the old worker.

Why: delete is expected to take that file, but never by surprise from a script or after the user changed it.

## 2026-12-23 · an update ends the old worker
- An open TUI asks for the queue all the time, so the 60 s never passed and the old worker refused every `add`. A
  worker now watches its own executable. Once that is replaced, it exits as soon as no job is unfinished and no client
  is connected, and the next request starts the new one.
- Unfinished jobs still keep the old worker, so an update never interrupts a download or a check.

Why: an open TUI kept the old worker alive, and it refused every `add` of the new program.

## 2026-12-23 · loop 6 · changing settings
- Only `upload_limit_kbps` and `max_active` can be changed from mmagnet: plain numbers that are safe to change while
  downloads run. Download limit, folders and allowlist stay hand edits.
- Both the TUI (Settings, `s`) and the CLI (`config`, `config set`) change them. Keys are named as in `config.toml`.
- A change applies at once, also to running downloads. Raising `max_active` starts queued jobs; lowering it stops
  nothing and only delays the next job.
- The upload limit is a whole number of KiB/s, at least 16. There is no unlimited and no off.
- `toml_edit` changes only the edited value, so comments and layout stay; CRLF line ends and a byte order mark are kept.
- The client writes the file, then sends the new values to a running worker. The worker handles hostile torrents, so it
  never writes or rereads `config.toml`.
- A `config.toml` that does not parse or validate is never written to. A value that was saved but not taken by a running
  worker is reported as that (CLI exit 5), never as active. A worker of an older version takes it after it restarts.
- Only a worker that already runs is told; none running is success. A worker that starts in the same instant can miss
  the change.
- The agent skill lets an assistant read the settings freely and change one only when the user asks for it.
- In the Settings modal, Up and Down choose the field and a second Enter during a save is ignored. At 60 columns the
  queue buttons drop their key hints, because five buttons do not fit with them.

Why: plain numbers are safe to change while downloads run, and the worker that reads hostile data writes no files.
Replaced by: 2026-12-23 · loop 8 · one adapter or nothing (in part: `vpn_adapter` can be changed too)
Replaced by: 2026-12-23 · loop 8 · the worker and the lock (in part: for the lock, no accepted race, and the worker rereads it)
Replaced by: 2026-12-25 · loop 15 · download limit and keep awake (in part: the download limit is no longer a hand edit)

## 2026-12-23 · loop 7 · our own copy of the engine
- `vendor/` holds `librqbit`, `librqbit-core`, `librqbit-tracker-comms` and `librqbit-dht` 9.1.0, used through
  `[patch.crates-io]`, because the upstream fixes are open with no date. The crates went in unchanged, then one commit
  per patch, so an update can apply them one by one. `vendor/PATCHES.md` lists each patch, its reason, its upstream
  state and the pull request it comes from. Nothing is sent upstream.

Why: the upstream fixes are open with no date.

## 2026-12-23 · loop 7 · limits for hostile input
- .torrent file 16 MiB (first planned as 10 MiB, but 10 MiB of metadata is normal), 100,000 files, a piece hash for
  every piece, a piece length above 0.
- Metadata from peers: 16 MiB per peer, 64 MiB per lookup, asked for 16 pieces at a time.
- HTTP tracker: reply 2 MiB, request 20 s, at least 5 s between requests. 200 trackers and 50,000 peers per torrent.
- Peer exchange: 50 added and 50 dropped peers per message, 1,000 per connection. Magnet `so=`: 1,048,576 indices.
- A refused torrent or link names the problem: `refused` (exit 4) from `ls` and `add --files`, job state `rejected`
  after `add`, as for unsafe paths.
- A panic in the engine fails the torrent or the request, not the worker.
- Left as it is: a crafted torrent of 330 KB that claims 64 TiB can still make one job allocate about 512 MiB (an
  estimate, not measured).

Why: torrents, peers and trackers are hostile input, so what they can make the worker hold is bounded.

## 2026-12-23 · loop 7 · only public addresses
- Trackers, redirects, peers and DHT nodes at other than public addresses are always refused. There is no setting, so a
  torrent can never reach a service on this PC or the router; only tests exempt their own network.
- One check in the engine covers peers, UDP trackers and the DHT, from upstream pull request #733. The smaller hook of
  #776 was not taken.
- IPv4 refuses the special-purpose ranges, multicast and reserved space. IPv6 allows only `2000::/3` without its special
  ranges; Teredo and `192.88.99.0/24` are refused. An IPv4 address inside an IPv6 one is judged by itself.
- HTTP trackers use our own client: no proxy, DNS answers are filtered, at most 5 redirects, none from https to http.
- Not covered: the router's public address, home devices with public IPv6, and tracker names, which the system DNS
  resolver still looks up.

Why: a torrent must never reach a service on this PC or the router.

## 2026-12-23 · loop 7 · dependency audit
- CI runs `cargo deny check` (advisories, licences, bans, sources), and `audit.yml` checks advisories every day.
- RUSTSEC-2026-0293 (`ringbuf`) is ignored: `librqbit-utp` only stores `u8` in it, so the faulty drop cannot panic.
  Remove the entry when `librqbit-utp` moves to a fixed release.
- The vendored crates are path dependencies, which the audit may not match. Their advisories are checked by hand at each
  update.

Why: dependencies must stay permissively licensed and free of known advisories.

## 2026-12-23 · loop 7 · no worker with fewer rights yet
- A split into a normal worker and an AppContainer engine worked in a spike (`docs/findings.md`), but needed 872 added
  lines against a limit of about 500. Not built; the risk is in `docs/debt.md`.

Why: it needed 872 added lines against a limit of about 500.

## 2026-12-23 · loop 8 · one adapter or nothing
- Off by default. The config key is `vpn_adapter`, the adapter name as Windows shows it: readable, and it survives a
  reconnect, but a VPN that names its adapter per server needs a new choice.
- While on, all traffic leaves through that adapter or not at all. An adapter that is missing or without an address holds
  everything, also at start. There is no fallback to another connection, and no built-in VPN or proxy.
- Both the TUI and the CLI change it. The agent skill lets an assistant change it only when the user asks in that chat.
- Every socket gets `IP_UNICAST_IF` / `IPV6_UNICAST_IF`, and TCP is also bound to the adapter's address: each alone kept
  the traffic on the adapter in a spike, and two locks are better than one. Both limit sending only (`docs/debt.md`).
- The Windows calls are in the vendored `librqbit-dualstack-sockets`, because `unsafe` stays forbidden here and its
  `BindDevice` always failed on Windows.
- An adapter with weak host send is not accepted: Windows could then send HTTP through another adapter.
- Linux compiles, but a lock set there holds everything as not supported.

Why: with the lock on, nothing may ever leave through the normal connection.

## 2026-12-23 · loop 8 · HTTP and names on the route
- The HTTP client uses one IP family, IPv4 if the adapter has it, else IPv6, and addresses of the other family are dropped
  before connecting. reqwest pins one local address, and hyper-util 0.1.22 connects the other family unpinned, which
  would leak.
- The routed HTTPS client trusts only the built-in Mozilla roots: the Windows certificate checks could ask through any
  adapter.
- Names are asked with `hickory-resolver` at the DNS servers Windows lists for the adapter. None listed: names do not
  resolve and the status says so. No public resolver is put in, because no third party is contacted unasked.
- `localhost` is refused on a route: the resolver would answer it with 127.0.0.1 itself.

Why: HTTP, certificate checks and DNS could otherwise leave by another adapter or contact a third party.

## 2026-12-23 · loop 8 · the worker and the lock
- The worker looks at the adapters every second. A changed index, address or DNS server, or a first address of the other
  IP family, closes the session and opens a new one. Sockets are pinned, so nothing leaks between two looks.
- A waiting job goes back to `queued` and says why, then continues from the data on disk after a recheck, as after a
  restart. There is no new job state.
- Turning the lock on answers only after the unlocked session is closed, and a starting worker reads `vpn_adapter` again
  after it listens: a missed lock is a leak, not a delay. This replaces the race that loop 6 accepts for limits.
- A `vpn_adapter` that cannot be read holds everything and is read again each second.
- The locked session has its own DHT file: a shared DHT id and port would link the VPN address to the normal one.
- Plain `status` prints why a job waits. Against a worker from before the lock, `unlock` exits 0, because it already uses
  the normal connection, and `lock` exits 5.
- While the lock is on, the bottom warning says that peers see your IP if the adapter is no VPN: the lock cannot tell.

Why: a missed lock is a leak, not a delay.

## 2026-12-23 · loop 8 · leak check
- Only on request, from a TUI button and `vpn check`. The worker asks `https://api.ipify.org` (`api6.ipify.org` for an
  adapter with IPv6 only) with the session's own kind of HTTP client, so it tests the path that is used.
- It compares with the normal connection: the connected adapter with a gateway and the lowest metric, other than the
  locked one. The default route would show the VPN address twice behind a full-tunnel VPN. Adapters without the locked
  IP family or with weak host send are skipped. A network change during a check gives `no-connection`.
- This one question is all that ever leaves past the lock.

Why: the check has to test the path that downloads really use, and asks a third party only on request.

## 2026-12-23 · loop 9 · pause and resume
- A paused job stays `queued` and has a saved field `paused`, `user` or `disk-full`. There is no new job state.
- It survives a restart, frees its `max_active` slot and does not keep the worker running. Only the user resumes it:
  the VPN's return, a restart or a higher `max_active` never start it.
- A disk that fills up during a download pauses the job, so its data is not lost. Too little space at the start still
  fails it. If the full disk also blocks saving the queue, the job shows `failed` until the worker restarts.
- A job that is being checked or has ended cannot be paused or resumed. A pause that meets a download as it completes
  answers with a failure.
- A worker of an older version cannot pause: the CLI exits 5 and says so.
- Where the queue's six buttons do not fit, the Pause button and the key hints are left out; `p` still works.

Why: pausing is a basic feature, only the user should end it, and a full disk must not lose the data.

## 2026-12-23 · loop 9 · why a download does not move
- One text, the `waiting` field, for the TUI, CLI and agents. The first that holds is told: paused, VPN lock, no free
  slot, then what the transfer does.
- A download is stalled after 30 s without a received byte. The text follows from the peer counts librqbit already
  gives: none seen, none connected, none with the whole torrent, or connected and silent. No vendor patch.
- The DHT can name peers for a torrent that nobody has, so such a job can say that they do not answer instead of that
  none were found.

Why: a user or an agent must see in plain words why nothing happens, from one field.

## 2026-12-23 · loop 9 · notifications
- Sent by the worker: done, held, failed, rejected, paused for a full disk, and the VPN lock stopping downloads. One per
  job and event; none for a cancelled job, for releasing the last held file, or if one cannot be shown.
- A held job that is checked again is remembered by a marker file in its quarantine folder, so the queue format does
  not change. A second VPN loss within 5 minutes is not told.
- `tauri-winrt-notification`, with an app id of our own written to `HKCU`, so Windows names mmagnet and can turn its
  notifications off. No setting of our own.
- None with `MMAGNET_HOME` set, and none on Linux.
- A notification only informs: a click would need a COM server.

Why: the user should hear of a result without watching, under a name that Windows can turn off.
Replaced by: 2026-12-25 · loop 14 · clicks, tray and notifications (only "A notification only informs")

## 2026-12-23 · loop 9 · opening a clicked link or file
- The registered command is `"<program>" open -- "%1"`, started by Windows directly, without `cmd`, PowerShell or
  `wt`. mmagnet is a console program, so Windows opens the terminal window.
- `open` takes exactly one argument: a `magnet:` link without quotes or control characters, or the absolute path of a
  .torrent file. More than one argument means the link broke out of its quotes.
- A refused argument opens the window with the reason; the queue is still read for the screen behind it.
- A .torrent file on a network share is accepted, because only a file can have such a path, not a magnet link.
- Nothing is queued before the user confirms on the file picker, and input is ignored until it has been up for 1 s.
- `mmagnet links enable|disable|status`, per user. It never replaces another program's registration, and a default
  app chosen in Settings wins.

Why: a website must not be able to start a download or run anything through the link.
Replaced by: 2026-12-25 · loop 14 · clicks, tray and notifications (in part: a click opens the app when installed, else the terminal)

## 2026-12-23 · loop 10 · web seeds
- Torrents download from their web seeds (BEP 19) alongside peers. No setting: it is the main fix for a torrent that
  nobody seeds.
- The code is rqbit pull request 739 in our engine copy, not an implementation of our own. Its test servers and interop
  tests are left out.
- The pull request had no address check. Every request now asks the session's URL filter first, the one trackers use:
  an IP address in a web seed's URL would otherwise reach local services, or go around the VPN lock. Redirects follow
  the tracker rules.
- A file's URL is made per request, so a hostile torrent cannot claim memory with many files and long names.
- A web seed that fails or has nothing to do gives its slot, one of 4 per torrent, to the one that waited longest.
- Idle HTTP connections close after 2.5 s. The client looks once per timeout, so a paused job is disconnected within 5 s.
- The .torrent file made from a magnet link keeps the link's `ws=` addresses, so they survive a restart.
- A stalled download says that no web seed delivers. A server's own error text is not shown: a stranger writes it.

Why: they are the main fix for a torrent that nobody seeds.

## 2026-12-23 · loop 10 · speed against qBittorrent
- Target, on a loopback test: at most 10 % more time than qBittorrent and no more memory. Met in all three scenarios
  (`docs/findings.md`). Public swarms differ from run to run, so nothing is compared on them.
- qBittorrent is fetched by winget, unpacked and run with its own profile, never installed: an install needs admin
  rights and changes the registry and the firewall.
- The benchmark's worker runs inside a test program with the test network. The shipped program has no switch for that.
- Two causes were fixed: the body of a web seed's answer is read ahead of writing and checking, at most 8 MiB per
  session, and pieces are hashed with `aws-lc-rs`, already there for HTTPS. Every piece is still read back from disk and
  checked before it counts.
- The next cause, one write call for each 16 KiB block, stays (`docs/debt.md`). CPU time is not part of the target.

Why: a set target gives the tuning a clear stop.
Replaced by: 2026-12-25 · loop 11 · peers that are not friendly (only that nothing is compared on public swarms)

## 2026-12-25 · loop 11 · peers that are not friendly
- A peer that chokes us loses its open requests, and its unfinished pieces go back to the queue with the blocks that
  arrived.
- After the handshake a peer may be silent for 150 s. One that leaves requests unanswered for 30 s is still dropped,
  and with all 128 slots taken, one that gave nothing for 30 s gives way to an untried peer.
- A lost peer is tried again after 2 to 4 s, with a growing wait after that.
- Real torrents are compared in pairs with `scripts/benchmark-swarm.ps1`: a few legal images from their publishers,
  web seeds removed. The goal is a median of at most 1.10 of qBittorrent's time.
- The second round on real torrents was not run: the first gave 0.62, so the speed is good enough. The fixes are
  measured in the simulation only (`docs/debt.md`).

Why: choking and silent peers cost speed, and downloads should stay close to qBittorrent's time.

## 2026-12-25 · loop 12 · add suggestions
- The add dialog leaves out a `.torrent` file whose info hash is in the queue, in any job state, so a renamed copy
  is left out too. A file that cannot be read or parsed stays listed, and opening it says why. Nothing says that
  files were left out.

Why: matching by info hash, not by path, also catches a renamed copy.

## 2026-12-25 · loop 12 · desktop app
- One Cargo workspace. `app/src-tauri` is a member, but the default member is the root crate alone, so `check.sh` and the
  Linux CI job mean what they meant. A workspace of its own would need a second lock file and the engine's patches again.
- cargo-deny checks the root crate only unless it gets `--workspace`, so CI and the audit pass that.
- The app's program is also a worker: `mmagnet-app.exe worker` does what `mmagnet worker` does. `worker::connect` starts
  the running program with that argument, so the app needs no installed command. Whoever starts first runs the worker, and
  the other connects to it.
- The page gets no paths of delivered files, only that a file is there.

Why: one workspace keeps one lock file and one set of engine patches, and the app needs no installed command.

## 2026-12-25 · loop 12 · details panel
- A check says Passed only when that is known. A done job with a file that the user released shows no checkpoint: that
  file did not pass, and the queue does not say which check it failed.
- A download that does not move shows the worker's own sentence under the short text, so it is shorter than on the
  board: the worker says nothing about the missing bytes or what happens next. A job that the user paused shows the
  board's sentence.
- "Open folder" takes the path from the worker's queue, opens a folder only and never a file, and is called from Rust.
  The opener plugin is not registered, so the page has none of its commands.
- Pause, resume and open folder use a connection of their own: a pause answers only once the transfer has ended, and the
  kept connection carries the queue.
- A held threat offers no "Release anyway", and a file that is gone offers no action at all.

Why: the panel must never show a check as passed unless that is known.
Replaced by: 2026-12-25 · loop 14 · the app and the worker (only the kept connection)

## 2026-12-25 · loop 19 · renamed from rsmagnet to mmagnet
- Everything typed is `mmagnet`: the command, the repository, the crates (`mmagnet`, `mmagnet-app`), the config, data
  and output folders, and the `MMAGNET_*` variables.
- No code for the old names and no migration of settings or queue. The old folders stay where they are.
- The app stays Magnet, with the identifier `io.github.ngtongsheng.magnet`. The engine crates in `vendor/` keep their
  names.

Why: not recorded

## 2026-12-25 · loop 14 · install script
- `scripts/install.ps1` copies a release build into per-user folders: no installer. It never stops a program. It renames
  the old file aside, also a running one, and puts the new one in its place.
- An old copy counts as running when it cannot be opened for writing. The path of its process still names the old place.
- Unused `Magnet-old-<n>.exe` files are deleted. In cargo's `bin` folder nothing is deleted.
- The new file of one program is in place before the other is touched. If the second fails, run the script again.

Why: an update must work while the programs run, without stopping a download, and needs no installer.

## 2026-12-25 · loop 14 · the app and the worker
- The app keeps no connection: each read of the queue and each command has its own. A worker whose program was replaced
  exits only at a moment without clients, so a kept connection would keep it for ever. This replaces the kept connection
  of loop 12.
- The app starts a missing worker itself. "The background worker stopped" appears only when that start fails, because an
  idle or replaced worker ends normally.
- App and command can be of different versions. No old request got a new field, because a worker refuses unknown ones;
  `delete-held` is the one new request. The app builds its requests itself, so "invalid" from the worker means that it is
  older, and the app says so.

Why: a kept connection would keep a replaced worker for ever, and app and command can differ in version.

## 2026-12-25 · loop 14 · dialogs of the app
- The page sends what was typed, the name of a suggestion, or "browse". Rust reads the file and keeps its source. The
  page gets no path, and names from strangers are plain text.
- Release and delete questions open with the safe button focused. The app has its own list of extensions that can run,
  for the warning. A file path in a message of the worker is cut to the file name.
- Turning the VPN lock off asks first. The switch for links and .torrent files applies with Done, like the numbers.

Why: names come from strangers and the page is not trusted with paths; a stray key must not delete.

## 2026-12-25 · loop 14 · clicks, tray and notifications
- A clicked magnet link or .torrent file opens the app when it is installed, else the terminal. Nothing is queued before
  the user confirms. `open.rs` checks the argument for both.
- One app for each `MMAGNET_HOME`, with its own web view folder, so a test never talks to the real one.
  `tauri-plugin-single-instance` is at least 2.5.5: older ones split arguments at `|`.
- Closing the window keeps the app in the tray. Quit ends the app only, so no download is interrupted.
- A click on a notification about a job starts the app with `show <job id>`, which chooses the job and opens no file.
  This replaces "a notification only informs" of loop 9. It works while the worker that sent the notification runs;
  later clicks would need a COM server.
- The installed app is `%LOCALAPPDATA%\Programs\Magnet\Magnet.exe`, one fixed place, so command and worker find it
  without a registry entry.

Why: a click must never start a download by itself, and quitting the app must never interrupt one.

## 2026-12-25 · loop 14 · deleting one held file
- `delete <job id> --file <n>`, `x` on the TUI's job screen and "Delete file" in the app remove one held file for good.
  A file that is not held is refused.
- A handed over job keeps the numbers of its other files (`docs/debt.md` has the downgrade limit).

Why: removing one held file must not cost the rest of the job.

## 2026-12-25 · loop 15 · paste and drop
- `Ctrl+V` outside a text field takes a magnet link, info hash, .torrent link, path or copied .torrent file (the TUI
  the text forms). It opens the file picker and never starts a download. The clipboard is not watched.
- A pasted path on another computer is refused: opening it would sign in there, outside the VPN lock.
- A drop takes one .torrent file and goes the way of a clicked link, so the page gets no path. It has no one-second
  delay, being deliberate, and does nothing while a question is open. Links from a browser cannot be dropped: Tauri's
  file drop turns the page's own drop off on Windows.
- A copied file arrives as bytes, so its job has no origin and deleting it offers no .torrent file.

Why: a paste or drop must never start a download, give the page a path or get around the VPN lock.
Replaced by: 2026-12-27 · loop 20 (a drop takes several .torrent files).

## 2026-12-25 · loop 15 · likely junk
- Junk starts unticked and stays visible with its reason. Subtitles stay ticked. `add` without `--files` keeps its
  meaning, and the gate does not know about junk.
- The rules read names and sizes of the file list only, so they also work with an older worker. A name counts as a
  website only with a few endings: "Follow.Me.mkv" is no site.

Why: rules over the file list need no protocol change, so they also work with an older worker.

## 2026-12-25 · loop 15 · download limit and keep awake
- Only a job that moves keeps the PC awake: fetching its list, downloading or checked, not paused and not waiting. A
  download without peers must not keep the PC on for days. The screen may still turn off.
- A PC that cannot be held awake still downloads; the refusal is not reported.
- New worker requests only, no new field in an old one. "Invalid" as the answer to a new request means an older worker.

Why: a download without peers must not keep the PC on for days.

## 2026-12-25 · loop 15 · .torrent links and SHA-256
- The worker fetches a .torrent link, so the address rule and VPN lock hold; no client opens a connection.
- Only a held file has a SHA-256. A file that is not held is "refused", not "invalid". Hashing changes nothing, so it
  does not block deleting or releasing.

Why: only the worker may open connections, so the address rule and the VPN lock cannot be passed by.

## 2026-12-25 · loop 16 · web downloads
- One direct https link is one file and a job in the same queue, so quarantine, gate, VPN lock, limits, pause and delete
  are the code torrents use. No logins, cookies, video sites or split connections.
- Name and size are fixed at confirmation. A server that says another size later ends the job, and one that gives no
  size is refused: without it a cut answer looks complete.
- Magnet may add a type that is not allowlisted, marked "Will be held". The command line refuses it, as `add --files`
  does.
- A wrong SHA-256 fails the job before the gate, and the file cannot be released: the user named the one content they
  want.
- A resume starts at the last 16 MiB boundary and needs a strong `ETag` or `Last-Modified`. Without it the download
  begins again. Every connection error is tried again, after 2, 5, 15 and then every 30 s.
- The link stays in the worker: clients get it empty, and no message quotes it, because it can hold a private key.
- A click on a link in a website stays refused: only magnet links and .torrent files.

Why: one queue and one gate mean one place that checks everything which reaches Downloads.

## 2026-12-25 · moved to the shared template
- The repo is on the template `project-template`: the files that it owns are changed there, not here.
- Work lands on `dev`; `main` moves only at a release.
- A push is checked on Linux. Windows is checked at a `v*` tag and on the developer's PC.
- The app's parts, props and tokens have the template's standard names; the app looks the same.
- Pictures are made by the template's screenshot script.
- `scripts/install.sh` calls `install.ps1` on Windows and adds the agent skill.

Why: shared checks and settings are kept in one place, and a push covers Linux, which the developer's PC does not.
Rejected: Windows on every push; a second screenshot script for the README; rewriting `install.ps1` in Bash.
Replaced by: "Magnet is built from the design library", for the names of shared parts and tokens and the look.

## 2026-12-25 · Magnet is built from the design library
- The window's frame, the shared parts and the tokens come from `@ngtongsheng/design-system`, pinned to a commit.
  Magnet keeps its colour map, its dark values and the parts that only it has.
- A library part is used as it is. A fault in it is fixed in the library; what only Magnet needs is a part of its own.
- The dark theme stays in Magnet: the library is light only.
- The design check is the library's `check-design`.

Why: one set of parts gives my apps one look, and a fix in a part reaches all of them.

## 2026-12-26 · shared heading, figure, stepper and scrollbar
- Magnet takes the shared heading, figure, stepper and scrollbar of the design library's `v0.4.0`, and its own heading,
  figure and stepper are gone.
- A bad number in Settings is dropped when the field is left.

Why: one part for one job, and the same typing rules as in my other apps.

## 2026-12-26 · the icon follows the shared logo system
- Magnet's icon is the drawing "Arrow". `app/src-tauri/icons/icon.svg` is the source; `icon.ico` and `icon.png` beside
  it come from `tauri icon`.
- Notifications get it from a file: the install puts `icon.png` as `Magnet.png` beside `Magnet.exe`, and the worker
  names that path as `IconUri` in the registry.

Why: my apps' icons follow one logo system, and Windows takes a notification's icon from a picture file, not from the
program.

## 2026-12-26 · current design library, window size and releases
- Magnet takes the design library's `v0.6.0`. Its own empty area, paragraph and setting row are gone, and the
  library's are used.
- The bar shows the app's icon.
- The main window is never smaller than 1080 x 700.
- The bar of a paused or waiting job is grey.
- A click outside closes a question and "Downloads are on hold". A dialog that holds a choice, typed text or a running
  wait stays open.
- A release is a tag and a GitHub release with notes, and no program files.

Why: one part for one job and the same look as my other apps; the list and the panel need that room; a job that stands
still has no colour; a stray click must not lose a link or a file choice; the program is built and installed on this
computer, and `debt.md` has an open point before it is offered as a download.

## 2026-12-27 · loop 20 · a second copy gets a number
- A file whose name is taken in the output folder lands beside the other one as `name (2).ext`, up to `(99)`. The same
  holds for a file that the user releases. After that, or when the numbered name is too long, it is held as `not-moved`.
- Each name is tried with the hard link, or with a new file across volumes. Both fail on a taken name, so nothing is
  ever overwritten and nobody looks first and moves after.
- Only the file gets a number. A folder on the way that is a file or a link is still refused.
- The queue keeps the path that was used, so opening the folder and deleting reach the right copy.
- After a crash in the middle of a move the file is checked and moved again, and can then be there twice.

Why: downloading something again must not end with a held file after gigabytes of traffic.
Rejected: replacing the old file; comparing contents.

## 2026-12-27 · loop 20 · several torrents in one go
- A drop, a paste, the file dialog and the suggestions take up to 50 torrents. The page gets one token for all of them
  and a number and a name for each. It asks for each file list on its own, at most four at a time.
- What is no torrent is left out and counted, web links too. One torrent with something left out also opens as a list,
  because only a list can say so.
- Of two entries with the same info hash the later one is marked. A linked .torrent file has no hash before it is
  fetched, so there the one that arrives later is marked.
- The torrents are added one after the other, and a failure stops none of the rest.

Why: a magnet link can take a minute, and one slow link must not hold back the others.
Rejected: one answer for the whole list.

## 2026-12-27 · loop 20 · several at once, repeats, VPN lock, chart
- Several jobs are selected as in Explorer (`Ctrl`, `Shift`, `Ctrl+A`, `Esc`); the delete key asks once for all, with the
  same ticks as for one job. There are no tick boxes on rows and no select mode.
- Several torrents go to one review list. Web links stay one at a time.
- A repeat of a finished job warns with Show it and Download again, of an unfinished one it only shows the job. Desktop
  app only; command line and terminal interface are unchanged.
- The VPN lock is one switch that finds the VPN and acts at once. The other adapters are behind "My VPN is not listed",
  with a warning, not a refusal, for one that is probably no VPN.
- The speed chart shows the last minute as a gliding line, without the glide when Windows asks for less motion.
- A double click opens the folder of a job with delivered files. Quarantine is never opened.
- `v0.2.0` does not wait for the manual list, the check with a real VPN included (this PC has none). Its notes name
  what was not checked by hand.

Why: the owner's choices on the approved mockup; a list of adapters still confused.
Rejected: tick boxes on rows; adding several without a look; a list of adapters with Off as a row; a chart of five
minutes; opening the file itself on a double click.

## 2027-01-02 · Deletes and started programs need a reason
- `check.sh` refuses a whole folder delete and a started program in code that is not a test, unless the function around it
  carries an `allow` with a reason. A lint silenced without a reason is refused everywhere.
- The list is in `scripts/clippy.toml`, which only the second clippy run reads.

Why: a delete that reaches another folder and a console window that flashes up are the two faults that a test rarely
shows. The reason has to be thought about once, where the call is.
Rejected: the list in the root, because every test that starts a program would need an `allow` too; a rule against
ignored errors, because nearly all of them here are right.
