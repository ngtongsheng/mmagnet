# Vendored rqbit crates

mmagnet builds against this copy through `[patch.crates-io]` in `Cargo.toml`.

| | |
|---|---|
| Origin | crates published on crates.io from `ikatson/rqbit` |
| Version | 9.1.0 |
| Upstream commit | `4309d38769ef93f6ee4f01a1ab147009a197fa8f` |
| Licence | Apache-2.0, `LICENSE` is upstream's notice at that commit; full text in `../LICENSE-APACHE` |
| Crates | `librqbit`, `librqbit-core`, `librqbit-dht`, `librqbit-tracker-comms` |

One more crate has its own repository, `ikatson/librqbit-dualstack-sockets`:

| | |
|---|---|
| Version | 0.7.0 |
| Upstream commit | `e2f221ca745c25c7790abb593ed260ce5a499fa1` |
| Licence | Apache-2.0, notice in `librqbit-dualstack-sockets/LICENSE` |
| Crates | `librqbit-dualstack-sockets` |

Left out of the published crates because the build does not need them: `webui/`, `examples/`, `.github/`,
`Cargo.toml.orig`, `Cargo.lock`, `.cargo-ok`. The `webui` and `http-api` features of `librqbit` therefore do not build.

## Patches

| File | Change | Why | Upstream state |
|---|---|---|---|
| `librqbit/Cargo.toml` | removed the `[[example]]` entries `custom_storage`, `simulate_traffic`, `ubuntu` | `examples/` is left out | not for upstream |
| `librqbit-dht/Cargo.toml` | removed the `[[example]]` entry `dht` | `examples/` is left out | not for upstream |
| `librqbit-core/src/{error,lengths}.rs` | a piece length of 0, and more pieces or chunks than a `u32` counts, are errors | division by zero; wrong piece counts | pull request ikatson/rqbit#776 by Ahmed Nefzaoui, commit `e5b0c50b1`, open |
| `librqbit-core/src/magnet.rs` | `so=` selects at most 1,048,576 file indices | one short link could fill the memory | pull request ikatson/rqbit#776 by Ahmed Nefzaoui, commit `5f9670e6b`, open |
| `librqbit-tracker-comms/{Cargo.toml,src/tracker_comms.rs}` | at most 2 MiB of an HTTP tracker's reply is read | a tracker that never stops sending filled the memory | pull request ikatson/rqbit#776 by Ahmed Nefzaoui, commit `abd0d19e3`, open; its test module is adapted to 9.1.0 |
| `librqbit-tracker-comms/src/tracker_comms.rs` | an HTTP tracker request ends after 20 s in total; requests to one tracker are at least 5 s apart, as for UDP; at most 200 trackers of a torrent are asked | a tracker that never answers held its task for ever; an interval of 0 made a busy loop | own patch, not sent |
| `librqbit/src/torrent_state/live/mod.rs` | peer exchange: at most 50 added and 50 dropped peers per message and 1000 per connection; one sending task per connection | a peer could name peers without end | pull request ikatson/rqbit#776 by Ahmed Nefzaoui, commit `43a403765`, open |
| `librqbit/src/peer_info_reader/mod.rs` | a metadata piece before the extended handshake, and a size of 0, are errors; a second handshake changes nothing | a peer could cause a panic | pull request ikatson/rqbit#776 by Ahmed Nefzaoui, commit `199a0363e`, open |
| `librqbit/src/session.rs` | peers asked for a magnet link's metadata are held to the blocklist and allowlist | only the download's own connections were | pull request ikatson/rqbit#776 by Ahmed Nefzaoui, commit `4a225944b`, open |
| `librqbit/src/{peer_info_reader/mod,dht_utils}.rs` | metadata pieces are stored as they arrive and asked for 16 at a time; at most 16 MiB per peer and 64 MiB per lookup; new peer addresses wait while 128 peers are asked | memory followed the size a peer claims, up to 32 MiB for each of 128 peers, and the queue of addresses had no limit | own patch, not sent |
| `librqbit-core/src/{error,torrent_metainfo}.rs` | a torrent with more than 100,000 files or fewer piece hashes than pieces is refused; `torrent_outline` gives info hash and file count without building the file list | 200 bytes could claim 4 billion pieces, each of which costs memory | own patch, not sent |
| `librqbit/src/torrent_state/{mod,live/mod}.rs` | a panic in a task of a torrent puts the torrent into its error state | the task was gone and the download waited for ever | own patch, not sent |
| `librqbit/src/torrent_state/live/peers/mod.rs` | a torrent remembers at most 50,000 peers | trackers could name new peers without end | own patch, not sent |
| `librqbit-core/src/{lib,network_policy}.rs`, `librqbit-dht/src/{dht,dht/policy_tests,error,persistence}.rs`, `librqbit-tracker-comms/src/tracker_comms_udp.rs`, `librqbit/src/{error,lib,session,session/network_policy_tests,stream_connect}.rs` | the program can supply the HTTP client, a filter for tracker URLs, and a check of the address before every peer connection and every UDP tracker or DHT packet | a torrent could make the program contact this PC and the local network | pull request ikatson/rqbit#733 by Yancey, commit `719ac1dcc`, open; its change to the `rqbit` program is left out |
| `librqbit-dualstack-sockets/{Cargo.toml,src/{adapters,bind_device,bind_device/windows,connect,error,lib}.rs}` | on Windows, `adapters` lists the network adapters and `BindDevice` keeps a socket on one of them; TCP is also bound to the adapter's address | `BindDevice` always failed on Windows, so traffic could not be held to a VPN | own patch, not sent |
| `librqbit/src/session.rs` | `SessionOptions` takes a ready `BindDevice`; on Windows a bound session must be given an HTTP client and refuses a proxy | the caller decides on one snapshot of the adapters; the session's own HTTP client and a proxy would use any adapter | own patch, not sent |
| `librqbit-core/{Cargo.toml,src/{lib,name_lookup}.rs}`, `librqbit-dht/src/{dht,persistence}.rs`, `librqbit-tracker-comms/src/{tracker_comms,tracker_comms_udp}.rs`, `librqbit/src/{session,session/network_policy_tests}.rs` | `SessionOptions` takes a name lookup for UDP trackers and DHT start-up; a bound session without one resolves no names there | the system resolver may ask through any adapter, so names left outside the VPN | own patch, not sent |
| `librqbit-core/src/{lib,magnet,torrent_metainfo,web_seed}.rs`, `librqbit/src/{api,chunk_tracker,create_torrent_file,lib,piece_tracker,session,upnp_server_adapter}.rs`, `librqbit/src/http_api/handlers/{mod,torrents}.rs`, `librqbit/src/session_persistence/{json,mod,postgres}.rs`, `librqbit/src/torrent_state/{mod,live/mod,live/web_seed}.rs`, `librqbit/src/webseed/{mod,worker}.rs` | torrents download from their web seeds (BEP 19): `url-list` in a .torrent file and `ws=` in a magnet link | a torrent without a live peer downloaded nothing | pull request ikatson/rqbit#739 by zerx-lab, head `272a3bfa0`, open; adapted to 9.1.0; its test servers, end-to-end and interop tests, their dev-dependency and its change to the `rqbit` program are left out |
| `librqbit/src/webseed/worker.rs` | the URL of a file on a web seed is made for each request instead of for all files when the web seed is started | a torrent chooses the number of files, the length of the web seed's URL and of its own name; a .torrent file of a few MB could claim over 1 GB | own patch on pull request 739, not sent |
| `librqbit/src/{lib,session,session/network_policy_tests,webseed/worker}.rs` | the session's URL filter, until now for trackers only, is asked before every request to a web seed; a web seed it refuses is disabled. `TrackerUrlFilter` and `tracker_url_filter` are now `UrlFilter` and `url_filter` | an IP address in a web seed's URL could make the program contact this PC or the local network, or go around the VPN lock | own patch on pull requests 733 and 739, not sent |
| `librqbit/src/session.rs` | the .torrent file made from a magnet link carries its web seeds as `url-list` | the file is what a program saves and downloads from later, and the `ws=` addresses were lost in it | own patch on pull request 739, not sent |
| `librqbit/src/webseed/worker.rs` | a web seed that waits after a failure, or finds no piece to ask for, gives up its slot, one of 4 per torrent, to the web seed that waits longest | 4 web seeds that keep failing blocked all others for ever | own patch on pull request 739, not sent |
| `librqbit/src/session.rs`, `librqbit/src/webseed/{body,mod,worker}.rs` | the body of a web seed's answer is read by a task of its own, ahead of writing and checking it, at most 8 MiB for all web seeds of a session | a connection that is not read while a piece is written and checked stands still: 4.6 s instead of 2.7 s for 1 GiB from a local server (`docs/findings.md`) | own patch on pull request 739, not sent |
| `librqbit/Cargo.toml`, `librqbit/src/{file_ops,lib,piece_hash}.rs` | the pieces on disk are hashed with `aws-lc-rs`, which the HTTP client already brings, and a completed piece is read back 256 KiB at a time instead of 64 | hashing holds up the connection that sent the piece. The system's CryptoAPI reached 0.8 GiB/s on the test PC, `aws-lc-rs` 3.2 GiB/s (`docs/findings.md`) | own patch, not sent |
| `librqbit/src/torrent_state/live/mod.rs` | every 100 ms a debug line gives connected and seen peers, received and verified bytes | `scripts/benchmark-swarm.ps1` could not see them from outside | own patch, not sent |
| `librqbit/src/{chunk_tracker,piece_tracker}.rs`, `librqbit/src/torrent_state/live/{mod,peer/mod}.rs` | when a peer chokes us, its open requests are forgotten and its unfinished pieces go back to the queue with the blocks that arrived; whoever takes such a piece asks only for the rest. If a piece with blocks of several peers fails its hash check, no peer is dropped for it, and its blocks are not kept a second time. No more blocks are asked for of a piece that was given back or stolen | a choke drops open requests (BEP 3), but they kept their slots and pieces: the peer was never asked again and nobody else got the pieces until they were stolen | own patch, not sent |
| `librqbit/src/{peer_connection,peer_connection/tests,session}.rs`, `librqbit/src/torrent_state/live/{mod,peer/mod}.rs` | after the handshake a peer of a download may send nothing for 150 s instead of 10; connecting, handshake and writing keep their 10 s, and so does asking for metadata. A peer that leaves all our requests unanswered for 30 s is still dropped. Our keepalive goes out 90 s after our last message, also while pieces arrive that the peer is not told about | peers that choke us send a keepalive about every 2 minutes and were dropped long before. A seeder that choked us never got our keepalive while others sent pieces | own patch, not sent; the separate handshake timeout is the idea of pull request ikatson/rqbit#724 by zerx-lab, open, no code taken |
| `librqbit/src/torrent_state/live/{mod,waiting_peers,peer/mod,peers/mod}.rs` | when all slots are taken and an untried peer waits, the peer that gave nothing for the longest time, at least 30 s, gives way, at most one each second. Peers that have only failed get a free slot after all others | silent peers now stay, and must not keep good ones out | own patch, not sent |
| `librqbit/src/torrent_state/live/{mod,peer/stats/atomic,peers/mod}.rs` | a lost peer is tried again after 2 to 4 s instead of 10 to 20. The wait then doubles up to 5 to 10 minutes for a peer that ever sent data, and grows threefold up to 1 to 2 h for others. It starts anew after every connection that brought a block, not only after a whole piece, unless a piece failed its hash check | a peer that broke off once was away for 10 to 20 s, the next time for over a minute | own patch, not sent; shorter waits and the restart after a block are the idea of pull request ikatson/rqbit#708 by MemoDo-En, open, no code taken |
| `librqbit-dualstack-sockets/src/adapters.rs` | an adapter also carries the interface type and the description that Windows gives it | the app tells a VPN apart from Wi-Fi, Tailscale and other adapters; OpenVPN TAP says it is Ethernet, so only the description names it | own patch, not sent |

Code taken from an upstream pull request is credited in its row. Never copy code from GPL or AGPL projects.

## Updating

1. In a commit of its own, replace the crates of one repository with the new published version, leaving out the same
   files. Update the version and commit above, and take `LICENSE` again.
2. Re-apply each patch commit, one commit per patch.
3. Drop the patches that upstream now has, together with their rows.
4. Look for security advisories on rqbit by hand: a path dependency may not be matched by the dependency audit.
