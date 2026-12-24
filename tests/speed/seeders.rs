//! Other BitTorrent clients on this machine that have the data: seeders made from rsmagnet's own
//! engine, and peers that behave like those of a real swarm.

use std::fs;
use std::net::{Ipv4Addr, SocketAddr};
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use librqbit::limits::LimitsConfig;
use librqbit::{AddTorrent, AddTorrentOptions, ListenerOptions, Session, SessionOptions};

use super::difficult::{self, Behaviour, Chokes};
use super::{data, forwarder};

/// The seed of every time of the difficult peers.
const SEED: u64 = 11;
/// Of a piece of `data::PIECE_LENGTH`.
const BLOCKS_PER_PIECE: u32 = data::PIECE_LENGTH / (16 << 10);

/// Starts `count` seeders of what `make` wrote into `folder` and returns their addresses. Each is a
/// session of its own with an own loopback address: a client may drop a second peer with the same id
/// or the same address. They listen on loopback only, so Windows asks nothing about a firewall. They
/// run as long as the sessions are kept.
pub async fn start(
    folder: &Path,
    count: u8,
    upload_kib: Option<u32>,
    delay: Option<Duration>,
) -> (Vec<SocketAddr>, Vec<Arc<Session>>) {
    let torrent = fs::read(folder.join(data::TORRENT)).expect("read the torrent");
    let upload_bps = upload_kib.map(|kib| {
        let bytes = kib.checked_mul(1024).and_then(NonZeroU32::new);
        bytes.expect("upload limit")
    });
    let mut addresses = Vec::new();
    let mut sessions = Vec::new();
    for number in 0..count {
        // 127.0.0.2 and on.
        let last = number.checked_add(2).expect("few seeders");
        let ip = Ipv4Addr::new(127, 0, 0, last);
        let session = seeder(folder, &torrent, ip, upload_bps).await;
        let mut address = session.listen_addr().expect("listening");
        if let Some(delay) = delay {
            address = forwarder::start(ip, address, delay).expect("forwarder");
        }
        addresses.push(address);
        sessions.push(session);
    }
    (addresses, sessions)
}

/// Starts `count` difficult peers with what `make` wrote into `folder`, each on a loopback address of
/// its own, and returns their addresses. They run as long as the runtime.
pub async fn difficult(folder: &Path, count: u8) -> Vec<SocketAddr> {
    let data: Arc<[u8]> = fs::read(folder.join(data::FILE))
        .expect("read the data")
        .into();
    let mut addresses = Vec::new();
    for number in 0..count {
        let last = number.checked_add(2).expect("few peers");
        let (address, _) = difficult::start(
            Ipv4Addr::new(127, 0, 0, last),
            Arc::clone(&data),
            data::PIECE_LENGTH,
            mixed(number),
            SEED + u64::from(number),
        )
        .await;
        addresses.push(address);
    }
    addresses
}

/// The mix of every eight peers: one is slow and alone has the last piece, two choke, two say
/// nothing at first, two reset their connection once, and one does all three of these.
fn mixed(number: u8) -> Behaviour {
    let plain = Behaviour {
        last_piece: false,
        ..Behaviour::plain(512 << 10)
    };
    let chokes = Some(Chokes {
        after: (Duration::from_secs(10), Duration::from_secs(30)),
        lasts: Duration::from_secs(5),
    });
    let silence = Duration::from_secs(40);
    let reset_after = |pieces| Some(pieces * BLOCKS_PER_PIECE);
    match number % 8 {
        0 => Behaviour::plain(256 << 10),
        1 | 2 => Behaviour { chokes, ..plain },
        3 | 4 => Behaviour { silence, ..plain },
        5 => Behaviour {
            reset_after: reset_after(4),
            ..plain
        },
        6 => Behaviour {
            reset_after: reset_after(8),
            ..plain
        },
        _ => Behaviour {
            chokes,
            silence,
            reset_after: reset_after(12),
            ..plain
        },
    }
}

async fn seeder(
    folder: &Path,
    torrent: &[u8],
    ip: Ipv4Addr,
    upload_bps: Option<NonZeroU32>,
) -> Arc<Session> {
    let options = SessionOptions {
        dht: None,
        disable_trackers: true,
        disable_local_service_discovery: true,
        listen: Some(ListenerOptions {
            listen_addr: (ip, 0).into(),
            ..Default::default()
        }),
        ratelimits: LimitsConfig {
            upload_bps,
            download_bps: None,
        },
        ..Default::default()
    };
    let session = Session::new_with_opts(PathBuf::from("unused"), options)
        .await
        .expect("seeder session");
    let options = AddTorrentOptions {
        overwrite: true,
        output_folder: Some(folder.to_str().expect("unicode").to_owned()),
        ..Default::default()
    };
    let handle = session
        .add_torrent(AddTorrent::from_bytes(torrent.to_vec()), Some(options))
        .await
        .expect("add")
        .into_handle()
        .expect("handle");
    handle.wait_until_initialized().await.expect("initialized");
    assert!(handle.stats().finished, "the data does not match");
    session
}
