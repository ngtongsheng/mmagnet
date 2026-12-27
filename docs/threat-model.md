# Threat model

What the gate checks, for every selected file of every job:
- Torrent and file paths: no names that escape the job folder, no links or reparse points on the way.
- Extension: only the allowlist. A name such as `movie.mp4.exe` is held as not allowlisted.
- File type: Magika must name a type that matches the extension. avi and ass have no Magika label, so their
  container header is checked instead.
- Microsoft Defender scan (MpCmdRun). A file that Defender cannot scan is held as unscanned. A threat is never released.
- Mark of the Web is written before a file leaves quarantine, and the move never replaces an existing file: a taken name gets a number.

What a hostile torrent, peer, tracker or DHT node can do is limited:
- A torrent with a piece length of 0, more than 100,000 files or fewer piece hashes than pieces is refused with that
  reason, and so is an unsafe path. A .torrent file above 16 MiB is not read.
- Metadata for a magnet link stops at 16 MiB per peer and 64 MiB per lookup. A tracker reply stops at 2 MiB and 20 s. A
  torrent asks at most 200 trackers and remembers at most 50,000 peers.
- Trackers, web seeds, redirects, peers and DHT nodes at addresses that are not public are never contacted: this PC,
  your local network and other special ranges. There is no setting for it. Under the VPN lock the DNS servers of its adapter are
  asked, private ones too: Windows names them, not a torrent.
- No port is opened, so nothing can connect to mmagnet from outside.
- A crash inside the BitTorrent code fails that torrent or request, not the background worker.

A link to a .torrent file that you paste or type: https only, no user name in it, public addresses only, redirects
included, at most 16 MiB and 30 s. The file then goes the same way as one from disk.

A web download has the same link rules. No Referer and no cookies are sent. The server, and any server it redirects to,
sees your IP address, or with the VPN lock the address of the locked adapter's connection. A link can hold a private key:
it stays in the worker's queue file, and `status` and error messages do not repeat it.

Links from websites (after `links enable`): a website chooses the text that Windows passes to mmagnet. Windows starts
Magnet or mmagnet directly, with no shell in between. Only one magnet link without quotes or control characters, or the
full path of a .torrent file, is taken; anything else only shows an error. Nothing is queued without your confirmation.

What it does not protect against:
- Your IP address is visible to the peers, trackers, web seeds and web download servers you connect to, unless you lock mmagnet to a working
  VPN. The
  lock is not a VPN itself and gives no anonymity (see [VPN lock](vpn-lock.md) for its limits).
- Your router's public address, and home devices with public IPv6 addresses, count as public. Without the VPN lock,
  tracker and web seed names are looked up by your system's DNS resolver.
- A torrent can make mmagnet ask any public web server for a path it chooses, as a web seed or a tracker.
- The background worker runs with your full rights, the BitTorrent code included. A bug there that lets a peer run code
  could read and change your files (`docs/debt.md`).
- A link you let your browser open makes mmagnet contact peers and the trackers it names before you confirm anything.
- A file that passes every check can still be a valid video or subtitle that exploits a bug in the player that opens it.
- Antivirus misses things. A clean scan means no known threat was found, not that a file is safe.
- A local process or agent with shell access can move files out of quarantine. That only Magnet and the terminal
  interface release a held file is a rule of the program, not a security boundary against code running as you.
- Upload is capped by `upload_limit_kbps`, but you still upload while a job downloads.
