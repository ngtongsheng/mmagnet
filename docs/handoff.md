# Handoff format

How a second rsmagnet install on the same PC (Linux, in a dual boot) hands finished downloads to Windows. Both use
the same quarantine folder, never at the same time. Each keeps its own queue on its own disk. Code: `src/handoff.rs`.

## Layout
```
<quarantine>/<job-id>/files/...       the download, laid out as in the torrent
<quarantine>/<job-id>/handoff.json    the manifest
```

```json
{
  "version": 1,
  "job_id": "0a1b2c3d",
  "torrent_name": "Some Show",
  "info_hash": "0123456789abcdef0123456789abcdef01234567",
  "files": [{ "path": ["Season 1", "e01.mkv"], "size": 734003200 }]
}
```

- `job_id`: eight lowercase hex digits, random, so ids of two installs do not collide. Same as the folder name.
- `info_hash`: 40 lowercase hex digits.
- `files`: the files the user picked, at least one. `path` lists the components below `files/`; `size` is in bytes.
- The manifest is at most 1 MiB.
- Unknown keys are ignored. Any change that a version 1 reader would get wrong needs a new `version`.

## Writer
1. Finish and stop the download. Close all files.
2. Write the manifest last: temporary file `handoff.tmp`, fsync, rename to `handoff.json`.
3. From then on never write to the folder or delete it.

A folder without `handoff.json` still belongs to its writer. The reader leaves it alone, also in `clean`.

## Reader (`rsmagnet sweep`)
Nothing in the folder is trusted, and results of checks made by the writer are not part of the format. A job is
rejected as a whole, with nothing moved, if:
- the version is unknown, or the manifest is damaged or too large;
- `job_id` is not the folder name;
- the torrent name or any path fails the path checks every torrent goes through;
- a listed file is missing, is not a regular file or has another size;
- the job folder, the manifest or anything on the way to a listed file is a link or another reparse point.

An accepted job enters the queue as `checking` and goes through the normal gate: allowlist, file type, Defender,
Mark of the Web. Files that are on disk but not in the manifest never leave quarantine; they are deleted with the
folder once the last listed file has left, or by `clean`.

A job is imported once: it stays in the queue as long as its folder exists. A rejected job stays too, and `clean`
deletes it with its files. A folder that has a manifest but no valid job id as its name, or that cannot be read, is
reported and left alone.
