# Development

`bash scripts/check.sh` runs all checks (Rust, Node 24, pnpm):

- every system: format, clippy and tests of the command, and of the app's page Biome, the design check, TypeScript,
  Vitest and the build (the design check is `check-design` of the design library);
- Windows only: also format, clippy and tests of the app's Rust part.

CI runs it on Linux on a push, and on Linux and Windows at a `v*` tag, together with `bash scripts/audit.sh`
(needs `cargo-deny`). `bash scripts/smoke.sh` builds and runs the programs once in a temporary `MMAGNET_HOME`; outside
Windows it checks only the version and usage errors. [Architecture](architecture.md) has the code layout.

## Design library

The app's page is built from `@ngtongsheng/design-system` ([design](design.md)), pinned to one commit in
`app/package.json`; `pnpm install` fetches it from GitHub. To take a newer one, change the commit there, run
`pnpm --dir app install`, then `bash scripts/check.sh`, and look at the pictures.

## Pictures

The pictures in `docs/images/` show invented data. Write them again from the root of the repo (needs Edge or Chrome,
or `CHROME` set to the path of one):

```
pnpm --dir app screenshots docs/images Main MainDark Held HeldDark Files Web Vpn Settings
```

## Benchmarks

`scripts/benchmark.ps1` (Windows) measures download time, memory and CPU time of mmagnet and qBittorrent, over
loopback only, also with peers that pause, stay silent or break off (`difficult`):

```
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/benchmark.ps1 -SevenZip <path to 7z.exe>
```

It fetches the qBittorrent installer with winget, unpacks it with 7-Zip into the temp folder and runs it from there,
never installed. When it ends it removes everything but the CSV with the runs; `-Keep` leaves the unpacked qBittorrent
for the next run. A full run writes about 38 GB. Close builds first: a run starts only with 4 GiB of free memory and
little CPU load. `-Scenarios` and `-Rounds` shorten it. Results are in `docs/findings.md`.

`scripts/benchmark-swarm.ps1` compares the download time of both on real, legal torrents from their public swarms,
in pairs that run one after the other:

```
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/benchmark-swarm.ps1 -SevenZip <path to 7z.exe>
```

It downloads up to 18 GB over your normal connection (`-BudgetBytes`), which shows your IP address to the swarms. It
deletes each download at once and keeps the results in a folder below the temp folder.

## Update and old versions

The build downloads a prebuilt ONNX Runtime for the Magika file-type model.
Run `bash scripts/install.sh` again to update. On Windows it runs `scripts/install.ps1`, then adds the agent skill to
`~/.claude/skills` and `~/.agents/skills` for the agents that are on the machine. A running program is not stopped: it is renamed aside and goes on in
the old version until it ends. An old background worker ends once it has no unfinished job and no client; until then it
can refuse requests from the new programs.

For the command alone, run `cargo install --path .` with mmagnet closed.

The program was called rsmagnet until 2026-12-25. mmagnet does not read its settings, queue or quarantine, so run
`rsmagnet links disable` and `rsmagnet autostart disable` with the old program before enabling them in mmagnet, and
set a VPN lock again.
