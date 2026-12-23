//! Other BitTorrent clients on this machine that have the data.

use std::fs;
use std::net::{Ipv4Addr, SocketAddr};
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use librqbit::limits::LimitsConfig;
use librqbit::{AddTorrent, AddTorrentOptions, ListenerOptions, Session, SessionOptions};

use super::{data, forwarder};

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
