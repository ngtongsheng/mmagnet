# Debt

| What | Why | When to fix |
|---|---|---|
| No webseed (BEP-19) support: a torrent with no live seeder downloads nothing, common for archive.org items | librqbit 9.1.0 does not implement it | When librqbit adds it, or if stalled downloads show up in real use |
| `ort` is pinned to 2.0.0-rc.12, a release candidate, with `copy-dylibs` off | magika 1.1.0 requires exactly that version | When a stable magika moves to a newer `ort` |
