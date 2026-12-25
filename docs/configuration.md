# Configuration

The config file is `%APPDATA%\mmagnet\config.toml`. Every key is optional. An unknown key or a bad value is an error.

| Key | Default | Notes |
|---|---|---|
| `quarantine_dir` | `%LOCALAPPDATA%\mmagnet\quarantine` | Absolute. Each job downloads into its own folder here. |
| `output_dir` | `<Downloads>\mmagnet` | Absolute. Passed files land in `<output_dir>\<torrent name>\`. Must not contain, or be inside, the quarantine. |
| `allowlist` | `["mkv", "mp4", "avi", "srt", "ass"]` | Extensions without the dot. |
| `upload_limit_kbps` | `100` | At least 16. |
| `download_limit_kbps` | absent: no limit | At least 16. For all downloads together. |
| `max_active` | `2` | Jobs downloading at once. At least 1. |
| `keep_awake` | `true` | Keeps the PC from sleeping while a download moves. |
| `vpn_adapter` | absent: no lock | The adapter's name exactly as Windows shows it. See [VPN lock](vpn-lock.md). |

`upload_limit_kbps` (KiB/s; there is no unlimited), `download_limit_kbps` (KiB/s, or `none`), `max_active` and
`keep_awake` can be changed from mmagnet, in three ways:

- Magnet: the Settings button, then Done;
- the terminal interface: `s` or the Settings button in the queue, then Save;
- the command line, for example `mmagnet config set download_limit_kbps 2000` (`none` ends it) or
  `mmagnet config set keep_awake off`.

The PC is kept awake only while a job fetches its file list, downloads or is checked, is not paused and is not waiting
for something (see [Pause, stalls and notifications](usage.md#pause-stalls-and-notifications)), so a download without peers does not keep it on. The screen may
still turn off.

Either way only that value changes in `config.toml`, comments and layout stay, and a running worker takes it at once,
also for running downloads. A higher `max_active` starts queued jobs; a lower one stops none and only delays the next. A
file that is invalid is not written to. If the file was saved but the running worker did not take the values, for
example because it is from an older version, mmagnet says so (exit code 5 on the command line).

Edits by hand, to any key, apply when the background worker next starts. It exits 60 s after its last client if no job
is unfinished; an open terminal interface and a running Magnet, also in the tray, are clients. Saving any of these
settings from mmagnet also sends the running worker the upload limit and number of downloads that the file holds.

The worker's queue, DHT table and lock live in `%LOCALAPPDATA%\mmagnet\state`. This is not a config key.
