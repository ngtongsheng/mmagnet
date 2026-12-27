# Using mmagnet and Magnet

mmagnet is a torrent client for Windows, with a desktop app called Magnet, a command line and a terminal interface.
Every download lands in a quarantine folder first. A file leaves quarantine only when it is on the extension allowlist,
has a file type that matches its extension, passes a Microsoft Defender scan, and can be marked with the Mark of the
Web. Files that fail stay in quarantine and are shown as held. One file behind a direct https link goes the same way
(see Web downloads).

mmagnet is Windows-first. The background worker does not start on Linux yet.

## Magnet, the desktop app

Magnet does what the command line and the terminal interface do, in a window. All of them share one queue and one
background worker, so a download added in one shows in the others.

- Add: paste or drop (see below), type a magnet link, info hash, https link to a file or a .torrent path, tick one or
  more of the `.torrent` files in your Downloads folder, or Browse. For one torrent, tick its files then. A file marked
  "Will be held" is not on the allowlist, one marked "Likely junk" starts unticked. Nothing is queued before you press
  the download button.
- Several torrents go to one review list (see below).
- A torrent that is already in the list is not added twice by accident: Magnet says so and offers to show it, and for a
  finished one also to download it again. The command line and the terminal interface refuse only a torrent whose job is
  not over.
- A download: pause, resume, change its files, open its folder, delete it. A double click on a finished one opens its
  folder. The delete question offers the same two Recycle Bin choices as the terminal interface.
- Several downloads: `Ctrl`+click, `Shift`+click or `Ctrl+A` selects them, `Esc` goes back to one. The `Delete` key or
  the button asks once for all. Finished downloads to the Recycle Bin starts unticked, .torrent files ticked. A job that
  is being checked stays.
- The speed chart shows the last minute. It does not glide when Windows is set to show less motion.
- A held file: `Release anyway`, after a question that names the risk (not offered for a threat or a missing file),
  `Delete file`, which removes only that file from quarantine, or `Copy SHA-256` to compare it with a published hash.
- The shield button holds the [VPN lock](vpn-lock.md), one switch that finds your VPN by itself. Settings has the download and upload limits, the number of downloads at once,
  whether downloads keep the PC awake, and whether a click on a magnet link or .torrent file opens Magnet.
- Closing the window keeps Magnet in the tray. A click on the tray icon shows what downloads now, with Open, Pause all
  and Quit. Quit ends the app only: the background worker goes on until its downloads end.
- A click on a notification about a download opens Magnet on it (see Pause, stalls and notifications).

![The VPN lock dialog: the switch Lock to VPN, on, with the adapter it locks to](images/Vpn.png)

![The Settings dialog: download and upload limits, downloads at once, keep the PC awake, and open magnet links and .torrent files](images/Settings.png)

The data in these pictures is invented.

## Paste, drop and likely junk

Press `Ctrl+V` outside a text field to add what you copied: a magnet link, an info hash (40 hex or 32 base32
characters), an https link to a .torrent file, the full path of a .torrent file, or in Magnet a copied .torrent file or
an https link to another file (see Web downloads).
In the terminal interface, paste on the queue or a job; it takes the text forms. In Magnet you can also drop .torrent
files from Explorer on the window; links dragged from a browser are not taken. Each opens the file list and never
starts a download. A paste of anything else is refused, and so is a pasted path on another computer.

Magnet takes up to 50 torrents in one go: a drop or a paste of several files, several pasted lines, several files in
Browse or several ticked suggestions. They open as one review list. What is no torrent is left out and counted, web
links too: those go one at a time. A torrent that is already listed, or twice in the review, is marked and unticked. A
click on a name chooses its files.

A file that is likely junk starts unticked and says why: a video sample, a file named only after a website, a web link
(`.url`, `.webloc`, `.lnk`), an `.nfo`, a read-me, or a video under 100 MiB that is less than a twentieth of the
largest one. Subtitles stay ticked. The rules read names and sizes only, so tick a file you do want. If they would mark
every allowlisted file, none of those is marked. `ls --json` gives the same as `junk`; `add` without `--files` still
takes these files.

A link to a .torrent file must be https and its path must end in `.torrent`. The background worker fetches it when the
file list is asked for, at public addresses only and through the VPN lock. That server sees your IP address.

## Web downloads

A direct https link to one file downloads like a torrent with that one file: the same queue, quarantine, gate, VPN lock
and download limit. Paste or type it in Magnet, or use `mmagnet ls` and `mmagnet add`. You see the name and size first,
and nothing is queued before you confirm.

It is not a browser: no logins, cookies, video or other web pages, and one connection for each file. Only public
addresses, never from https to http. A server that does not give the file's size is refused, and a file whose size on
the server changes fails. A link to a .torrent file is taken as a torrent. A magnet link or .torrent file is still the
only thing a click in a website can hand to mmagnet.

- A type that is not on the allowlist can be added in Magnet, marked "Will be held": it stays in quarantine until you
  release it. Only allowlisted types that pass the gate leave quarantine by themselves. The command line refuses the
  others.
- If the site gives a SHA-256, enter it in Magnet or with `--sha256`. A file with another hash fails before the gate,
  cannot be released and stays in quarantine until the job is deleted.
- After a pause, a broken connection or a restart the download goes on at the last 16 MiB boundary on disk, if the
  server supports that and the file is still the same. Else, and below 16 MiB, it starts again.
- The file arrives in `<output_dir>\<name>\<name>`.

A download never overwrites a file, torrent or web. If the name is taken, the new file lands beside it as
`name (2).ext`, up to `(99)`; after that it is held as `not-moved`.

## Use

Replace the placeholders with a magnet link, an info hash, an https link to a .torrent file or a .torrent path. `ls` and
`add` also take an https link to any other file (see Web downloads).

```
mmagnet ls <source>                 # list the files, numbered from 0; no download
mmagnet add <source> --files 0,2    # queue files by number; without --files, every allowlisted file
mmagnet add <link> --sha256 <hash>  # a web download that must have this SHA-256
mmagnet status                      # all jobs
mmagnet status <job id>             # one job and its files
mmagnet hash <job id> --file <n>    # SHA-256 of one held file
mmagnet pause <job id>              # stop a download for now; it keeps its data
mmagnet resume <job id>             # go on where it stopped
mmagnet cancel <job id>             # stop a job; its data stays in quarantine until clean
mmagnet delete <job id>             # remove one job and its quarantine data, for good
mmagnet delete <job id> --downloads # also move its delivered files to the Recycle Bin
mmagnet delete <job id> --torrent   # also move the .torrent file it was added from to the Recycle Bin
mmagnet delete <job id> --file <n>  # delete one held file from quarantine, for good
mmagnet clean                       # delete ended jobs, held files included
mmagnet sweep                       # check downloads another install left in quarantine
mmagnet config                      # show the limits, the number of downloads at once and keep-awake
mmagnet config set <key> <value>    # change one of them (see Configuration)
mmagnet autostart status            # enable, disable or show the logon sweep
mmagnet links enable                # open clicked magnet links and .torrent files; also disable, status
mmagnet vpn                         # show the VPN lock
mmagnet vpn list                    # network adapters it can name
mmagnet vpn lock "<name>"           # all traffic through that adapter, or none
mmagnet vpn unlock                  # use the normal connection again
mmagnet vpn check                   # ask a public service which address it sees
mmagnet tui                         # terminal interface
```

Add `--json` after any command for one JSON document on stdout, errors included. The background worker starts
on demand and keeps the queue; it does not seed. The command line cannot release a held file, add a file that is
not on the allowlist, or change the files of a job: use Magnet or the terminal interface for that.

`cancel` only stops a job: it stays listed, and its data stays in quarantine until `clean`. `delete` stops the job
if it is active and removes it at once, held files included, with no way back. Files already in the output folder
stay. With `--downloads` they go to the Recycle Bin; a file that changed size or is no longer safe to touch is left
alone and reported. With `--torrent` the .torrent file the job was added from goes there too. It is left alone and
reported if its content changed, another job was added from it, or it is a link. There is nothing to move for a magnet
link, a job added by an older version, or a file that is already gone. A job that is being checked cannot be cancelled
or deleted; try again shortly.

With `--file <n>`, `delete` removes only that held file of a `held` job, for good; `<n>` is its number in
`status <job id>`. The job stays while it has other held files. After the last one it is `done` if it delivered files,
else it leaves the list. It does not go with `--downloads` or `--torrent`.

Exit codes: 0 success, 1 failed, 2 usage, 3 no such job, 4 refused, 5 no background worker, it did not take a saved
setting, or it is an older version that does not know the command (`pause`, `resume`, `delete --file`, `hash`, a link to
a .torrent file or to another file, `vpn lock`). `vpn
check` exits 1 for every verdict other than `hidden`.

### Terminal interface

`mmagnet tui` shows the queue. Closing it stops no download. It needs a window of at least 60x20.

- Add a torrent, then tick files and folders in a tree. Files marked "will be held" are not on the allowlist. The add
  dialog lists the `.torrent` files of your Downloads folder (top level only), newest first, so a downloaded one needs
  no typing. The text field takes a magnet link or any other .torrent path. Quotes around a whole pasted path ("Copy as
  path") are removed.
- Paste a link or a path on the queue or a job to open its file list. Likely junk starts unticked and is marked.
- Change which files a queued or downloading job gets. At least one file stays picked.
- Pause a download and resume it. A job that does not move says why.
- Delete any job except one that is being checked. The question can also move its delivered files to the Recycle Bin
  (not ticked), and the .torrent file it was added from (ticked; clear it to keep the file). The second box only shows
  for a job with such a file.
- Open a job to see each file and its verdict, and release or delete a held one, or show its SHA-256.
- Change the download and upload limits, the number of downloads at once and keep-awake in Settings, from the queue.
- Choose, remove and check the VPN lock, from the queue or from Settings. The top border names the adapter.

Every button can be clicked, and every button has a key:

| Where | Keys |
|---|---|
| Everywhere | `↑` `↓` move, `Esc` back, `Ctrl+C` quit |
| Queue | `a` add, `Enter` open, `p` pause or resume, `f` files, `d` delete, `s` settings, `v` VPN lock, `q` quit |
| Add | `↑` `↓` choose a file, `Enter` open the typed text, or else the chosen file, `Tab` focus |
| Add, text field | `←` `→` `Home` `End` move, `Backspace` `Delete` erase |
| Settings | `↑` `↓` move, type digits, `Backspace` erase, `Space` tick box, `Tab` focus, `Enter` save, `v` VPN lock |
| VPN lock | `↑` `↓` choose an adapter or Off, `Enter` save, `c` check, `Tab` focus, `Esc` cancel |
| Job | `r` release the selected held file, `x` delete it, `h` its SHA-256, `p` pause or resume, `f` files, `d` delete the job |
| File tree | `Space` tick, `←` `→` fold, `a` all, `n` none, `Enter` download or apply |
| Question | `Tab` `←` `→` focus, `Enter` press the focused button, `y` yes, `Space` tick box; with two boxes, `Space` and `Enter` tick the focused one |

A click selects a job and a second click opens it. A click on a row of the file tree ticks it, a click on `▸` or `▾`
folds. A click on a file in the add dialog opens it. The wheel moves the selection. A question opens with the safe button focused, and input that was waiting when
it opened is thrown away. To select text, hold `Shift` while dragging.

## Magnet links and .torrent files

`mmagnet links enable`, or the switch in Magnet's Settings, makes a click on a magnet link, or a double click on a
.torrent file, open the file picker: in Magnet if it is installed, else in mmagnet in a terminal window. Nothing is
downloaded or queued until you confirm there. So that typing meant for another window confirms nothing, the terminal
ignores keys and clicks for the first second, and Magnet's download button does not work during that second.

To show the files of a magnet link, mmagnet asks peers for the list. This happens at the click, before you confirm,
so peers and the trackers in the link see your address then (see [VPN lock](vpn-lock.md)).

It registers the installed Magnet, else the program that runs the command, for your account only and without admin
rights, under `HKCU\Software`: `Classes\mmagnet.magnet`, `Classes\mmagnet.torrent`, `mmagnet\Capabilities`, one value in
`RegisteredApplications`, and `Classes\magnet` and `Classes\.torrent` if no program has them. Another program's
registration stays; then choose mmagnet under Settings, Apps, Default apps. Windows may ask once which app to use, and a
browser asks whether it may open mmagnet.

`mmagnet links status` shows what is registered and `mmagnet links disable` removes it. After moving the program,
or installing Magnet after enabling, enable again.

## Web seeds

Many torrents name web servers that offer the same files over http or https ("web seeds", BEP 19): `url-list` in a
.torrent file, `ws=` in a magnet link. mmagnet downloads from them alongside peers, also when no peer is there, from
at most 4 of one torrent at a time. There is nothing to set.

- The server sees your IP address and which parts of which files you ask for.
- The torrent decides which server that is. mmagnet asks public addresses only, redirects included, never this PC or
  your local network. A redirect from https to http is not followed.
- Every piece is checked against the torrent's hashes, as with peers. A web seed that sends 2 wrong pieces is not asked
  again while the download runs.
- The VPN lock holds web seeds like all other traffic.
- A web seed cannot send the file list, so a magnet link still needs a peer for that.

## Pause, stalls and notifications

A paused download keeps its data and gives up its `max_active` slot. It stays paused over restarts and returns of
the VPN, until you resume it. A disk that fills up during a download pauses the job instead of failing it: free some
space, then resume.

A job that does not move says why in Magnet, in the terminal interface, in `status` and as `waiting` with `--json`: it is
paused, waits for the VPN adapter or for another download to end, asks peers for the file list, checks the data on
disk, or has received nothing for 30 seconds. Then it says what it knows: no peers found yet, none answers, none has a
complete copy, or the connected ones send nothing, and for a torrent with web seeds that none of them sends anything.

The background worker shows a Windows notification when a job is done, holds files back, fails or is rejected, when a
full disk pauses it, and when the VPN lock stops downloads (at most once in 5 minutes). With Magnet installed, a click
on a notification about a download opens Magnet on that download, never a file. That works while the background worker
that sent it still runs, which it does as long as Magnet is in the tray; a later click in the notification centre does
nothing. To turn notifications off, use Windows Settings, System, Notifications, Magnet. Before each one, the worker
writes that name under `HKCU\Software\Classes\AppUserModelId\mmagnet`, and with Magnet installed also its icon: the
path of `Magnet.png` beside `Magnet.exe`.
