# Debt

| What | Why | When to fix |
|---|---|---|
| No webseed (BEP-19) support: a torrent with no live seeder downloads nothing, common for archive.org items | librqbit 9.1.0 does not implement it | When librqbit adds it, or if stalled downloads show up in real use |
| `ort` is pinned to 2.0.0-rc.12, a release candidate, with `copy-dylibs` off | magika 1.1.0 requires exactly that version | When a stable magika moves to a newer `ort` |
| The worker is started through PowerShell. If the exe carries the Mark of the Web, `Start-Process` may ask for confirmation in a hidden window | `CommandExt::inherit_handles` is unstable (rust-lang/rust#146407) | When it is stable, or before offering the binary as a download |
| `trash` 5.4.2 is the last release: its authors no longer maintain it, security fixes included | It reaches the Recycle Bin without `unsafe` code here, and it never deletes permanently | When a maintained crate offers the same, or if it breaks on a new Windows |
| A crash between moving a file out and saving that shows the file as held, `missing`, although it is in the output folder | The move and the queue file cannot change in one step | If it is ever seen in real use |
| The BitTorrent code runs with the user's full rights. A split with an AppContainer engine worked in a spike but was not built: 872 added lines against about 500 (`docs/findings.md`, loop 7 task 05) | A hijacked engine could read the user's files | When it can have its own loop, or when a std or a mature crate shrinks the Windows part; loop 2-linux plans the same with Landlock |
| The VPN lock limits sending only: incoming UDP is not limited to the adapter | It would need a firewall allow rule and a directly reachable PC to matter, and a dual-stack socket cannot be bound to one address per family | When the socket crate keeps one socket per family, or if rsmagnet ever opens a port |
| A peer's data is written in 16 KiB blocks by the task that receives it, one write call for each block. That cost about 0.6 s of 3.0 s in the `fast` benchmark (`docs/findings.md`, loop 10-speed task 05) | The speed target is met without it, and collecting blocks needs memory with a limit for all peers together | If a real download is limited by the CPU or the disk instead of the network, or if a benchmark misses the target again |
