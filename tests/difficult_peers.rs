//! What a download should do with a peer that pauses or says nothing: the worker against one such
//! peer, on loopback only. The times are as short as the defects allow.
#![cfg(windows)]

#[path = "speed/data.rs"]
mod data;
#[path = "speed/difficult.rs"]
mod difficult;

use std::collections::HashSet;
use std::fs;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use difficult::{Behaviour, Chokes, Event};
use rsmagnet::config::Config;
use rsmagnet::gate::defender::Defender;
use rsmagnet::safety::allowlist::Allowlist;
use rsmagnet::worker::ipc::{Client, Request, Response, Source};
use rsmagnet::worker::queue::JobState;
use rsmagnet::worker::{self, Network, Notifier, Options, VpnSources};
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::timeout;

/// Tells the worker process where the only peer is.
const PEER: &str = "RSMAGNET_DIFFICULT_PEER";
const SEED: u64 = 11;
/// Slow enough that the download is not over before the peer has done what it does.
const RATE: u32 = 256 << 10;
/// For what should happen at once.
const SOON: Duration = Duration::from_secs(5);
/// Generous: for what must happen at all.
const LIMIT: Duration = Duration::from_secs(60);

#[tokio::test(flavor = "multi_thread")]
async fn asks_again_after_a_choke() {
    let chokes = Chokes {
        after: (Duration::from_secs(2), Duration::from_secs(2)),
        lasts: Duration::from_secs(1),
    };
    let mut download = Download::start(Behaviour {
        chokes: Some(chokes),
        // Keeps the client from giving the connection up.
        keep_alive: Duration::from_secs(1),
        ..Behaviour::plain(RATE)
    })
    .await;

    // What was asked for and not sent when the peer choked, or asked for while it did.
    let mut dropped = HashSet::new();
    loop {
        match download.next().await {
            Event::Requested(block) => {
                dropped.insert(block);
            }
            Event::Served(block) => {
                dropped.remove(&block);
            }
            Event::Choked => break,
            Event::Unchoked => {}
            Event::Closed => panic!("closed before the choke"),
        }
    }
    loop {
        match download.next().await {
            Event::Requested(block) => {
                dropped.insert(block);
            }
            Event::Unchoked => break,
            event => assert_ne!(event, Event::Closed, "closed during the choke"),
        }
    }
    assert!(!dropped.is_empty(), "no request was open at the choke");

    let all_again = timeout(SOON, async {
        while !dropped.is_empty() {
            match download.next().await {
                Event::Requested(block) => {
                    dropped.remove(&block);
                }
                event => assert_ne!(event, Event::Closed, "closed after the choke"),
            }
        }
    })
    .await;
    assert!(
        all_again.is_ok(),
        "{} dropped blocks were not asked for again after the unchoke",
        dropped.len()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_late_block_after_a_choke_does_no_harm() {
    let download = Download::start(Behaviour {
        chokes: Some(Chokes {
            after: (Duration::from_secs(1), Duration::from_secs(1)),
            lasts: Duration::from_millis(500),
        }),
        late_blocks: 8,
        ..Behaviour::plain(1 << 20)
    })
    .await;
    download.ends_on_its_first_connection().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_choke_and_an_unchoke_at_once_do_no_harm() {
    let download = Download::start(Behaviour {
        chokes: Some(Chokes {
            after: (Duration::from_secs(1), Duration::from_secs(1)),
            lasts: Duration::ZERO,
        }),
        ..Behaviour::plain(1 << 20)
    })
    .await;
    download.ends_on_its_first_connection().await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "turned on by loop 11 task 04: a silent peer is dropped after 10 s"]
async fn a_silent_peer_is_still_connected() {
    let mut download = Download::start(Behaviour {
        silence: Duration::from_secs(15),
        ..Behaviour::plain(RATE)
    })
    .await;
    let added = Instant::now();

    loop {
        match download.next().await {
            Event::Unchoked => break,
            Event::Closed => panic!("the silent peer was dropped after {:?}", added.elapsed()),
            _ => {}
        }
    }
    let asked = timeout(SOON, download.next()).await;
    assert!(
        matches!(asked, Ok(Event::Requested(_))),
        "nothing was asked of the peer: {asked:?}"
    );
}

/// Not a test of its own: the worker process of the tests above, started by them.
#[test]
#[ignore = "started by the other tests as their worker process"]
fn worker_process() {
    let Ok(peer) = std::env::var(PEER) else {
        return;
    };
    let options = Options {
        scanner: || Defender,
        scan_patience: LIMIT,
        network: Network::Peers(vec![peer.parse().expect("peer address")]),
        vpn: VpnSources::this_pc(),
        trash: |_| Err(std::io::Error::other("tests never use the Recycle Bin")),
        // Silent, because the tests move the install with RSMAGNET_HOME.
        notifier: Notifier::this_pc(),
        idle_timeout: Duration::from_secs(60),
        program: PathBuf::new(),
    };
    let config = Config::load().expect("config");
    tokio::runtime::Runtime::new()
        .expect("runtime")
        .block_on(worker::run(config, options))
        .expect("worker");
}

/// Killed when dropped, also if the test fails.
struct Worker(Child);

impl Drop for Worker {
    fn drop(&mut self) {
        // Fails only if it has exited already.
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A worker in an install of its own that downloads 4 MiB from one difficult peer.
struct Download {
    events: UnboundedReceiver<Event>,
    client: Client,
    // Before the folder, which the worker must let go of first.
    _worker: Worker,
    _home: tempfile::TempDir,
}

impl Download {
    async fn start(behaviour: Behaviour) -> Self {
        let home = tempfile::tempdir().expect("temp dir");
        let folder = home.path().join("seed");
        let torrent = data::make(&folder, 4, None).await;
        let data = fs::read(folder.join(data::FILE)).expect("read the data");
        let (address, events) = difficult::start(
            Ipv4Addr::LOCALHOST,
            data.into(),
            data::PIECE_LENGTH,
            behaviour,
            SEED,
        )
        .await;
        let (worker, mut client) = start_worker(home.path().to_path_buf(), address);
        let request = Request::Add {
            source: Source::Torrent(fs::read(torrent).expect("read the torrent")),
            files: None,
            origin: None,
        };
        let reply = client.request(&request).expect("reply");
        assert!(matches!(reply, Ok(Response::Added { .. })), "{reply:?}");
        Self {
            events,
            client,
            _worker: worker,
            _home: home,
        }
    }

    async fn next(&mut self) -> Event {
        let event = timeout(LIMIT, self.events.recv()).await;
        event.expect("something happens").expect("the peer runs")
    }

    /// Checks that every piece arrives and passes its hash check, through at least two chokes and
    /// without a new connection.
    async fn ends_on_its_first_connection(mut self) {
        let mut chokes = 0;
        loop {
            match self.next().await {
                Event::Choked => chokes += 1,
                Event::Closed => break,
                _ => {}
            }
        }
        assert!(chokes >= 2, "over after {chokes} chokes");
        let deadline = Instant::now() + LIMIT;
        while self.is_downloading() {
            assert!(Instant::now() < deadline, "the download does not end");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let more = self.events.try_recv();
        assert!(more.is_err(), "the peer was dropped, and then {more:?}");
    }

    fn is_downloading(&mut self) -> bool {
        let reply = self.client.request(&Request::List).expect("reply");
        let Ok(Response::Jobs(jobs)) = reply else {
            panic!("no list: {reply:?}");
        };
        let state = jobs.first().expect("the job").job.state;
        matches!(
            state,
            JobState::Queued | JobState::Fetching | JobState::Downloading
        )
    }
}

fn start_worker(home: PathBuf, peer: SocketAddr) -> (Worker, Client) {
    let child = Command::new(std::env::current_exe().expect("test binary"))
        .args(["--exact", "worker_process", "--ignored", "--nocapture"])
        .env("RSMAGNET_HOME", &home)
        .env(PEER, peer.to_string())
        .stdout(Stdio::null())
        .spawn()
        .expect("start worker");
    let worker = Worker(child);
    // What `Config::load` makes of `RSMAGNET_HOME` in the worker process.
    let config = Config {
        quarantine_dir: home.join("quarantine"),
        output_dir: home.join("output"),
        state_dir: home.join("state"),
        allowlist: Allowlist::default(),
        upload_limit_kbps: 100.try_into().expect("nonzero"),
        max_active: 2.try_into().expect("nonzero"),
        vpn_adapter: None,
    };
    let deadline = Instant::now() + LIMIT;
    loop {
        match Client::connect(&config) {
            Ok(client) => return (worker, client),
            Err(e) => assert!(Instant::now() < deadline, "no worker: {e}"),
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}
