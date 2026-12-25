//! What a download should do with a peer that pauses, says nothing or breaks off: the worker against
//! such peers, on loopback only. The times are as short as the defects allow.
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
use std::sync::Arc;
use std::time::{Duration, Instant};

use difficult::{Behaviour, Chokes, Event};
use mmagnet::config::Config;
use mmagnet::gate::defender::Defender;
use mmagnet::safety::allowlist::Allowlist;
use mmagnet::worker::ipc::{Client, Request, Response, Source};
use mmagnet::worker::queue::JobState;
use mmagnet::worker::{self, Network, Notifier, Options, VpnSources};
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::timeout;

/// Tells the worker process where the only peers are, separated by commas.
const PEERS: &str = "MMAGNET_DIFFICULT_PEERS";
const SEED: u64 = 11;
/// Slow enough that the download is not over before the peer has done what it does.
const RATE: u32 = 256 << 10;
/// For what should happen at once.
const SOON: Duration = Duration::from_secs(5);
/// How many peers of one torrent the engine is connected to at most.
const SLOTS: usize = 128;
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

#[tokio::test(flavor = "multi_thread")]
async fn a_peer_that_breaks_off_is_tried_again_soon() {
    let mut download = Download::start(Behaviour {
        reset_after: Some(2),
        ..Behaviour::plain(RATE)
    })
    .await;
    let mut served = 0;
    while served < 2 {
        if let Event::Served(_) = download.next().await {
            served += 1;
        }
    }
    let again = timeout(SOON, async {
        while download.next().await != Event::Unchoked {}
    })
    .await;
    assert!(again.is_ok(), "no new connection {SOON:?} after the reset");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_peer_that_stops_answering_is_given_up() {
    let mut download = Download::start(Behaviour {
        mute_after: Some(2),
        ..Behaviour::plain(RATE)
    })
    .await;
    while download.next().await != Event::Closed {}
    let again = timeout(SOON, async {
        while !matches!(download.next().await, Event::Served(_)) {}
    })
    .await;
    assert!(again.is_ok(), "nothing more was asked of the peer");
}

#[tokio::test(flavor = "multi_thread")]
async fn silent_peers_in_all_slots_do_not_keep_a_good_one_out() {
    let silent = Behaviour {
        silence: Duration::from_secs(3600),
        ..Behaviour::plain(RATE)
    };
    let mut behaviours = vec![silent; SLOTS];
    behaviours.push(Behaviour::plain(RATE));
    let mut download = Download::start_with(&behaviours).await;
    let added = Instant::now();
    // The events of the good peer: it is the last.
    while !matches!(download.next().await, Event::Served(_)) {}
    let waited = added.elapsed();
    assert!(
        waited > SOON,
        "there was a free slot after {waited:?}, so this shows nothing"
    );
}

/// Not a test of its own: the worker process of the tests above, started by them.
#[test]
#[ignore = "started by the other tests as their worker process"]
fn worker_process() {
    let Ok(peers) = std::env::var(PEERS) else {
        return;
    };
    let peers = peers.split(',').map(|peer| peer.parse());
    let peers: Result<Vec<SocketAddr>, _> = peers.collect();
    let options = Options {
        scanner: || Defender,
        scan_patience: LIMIT,
        network: Network::Peers(peers.expect("peer addresses")),
        vpn: VpnSources::this_pc(),
        trash: |_| Err(std::io::Error::other("tests never use the Recycle Bin")),
        // Silent, because the tests move the install with MMAGNET_HOME.
        notifier: Notifier::this_pc(),
        awake: mmagnet::worker::Awake(std::sync::Arc::new(|| None)),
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

/// A worker in an install of its own that downloads 4 MiB from difficult peers.
struct Download {
    /// Of the last peer.
    events: UnboundedReceiver<Event>,
    client: Client,
    // Before the folder, which the worker must let go of first.
    _worker: Worker,
    _home: tempfile::TempDir,
}

impl Download {
    async fn start(behaviour: Behaviour) -> Self {
        Self::start_with(&[behaviour]).await
    }

    /// With one peer for each behaviour, named to the worker in this order.
    async fn start_with(behaviours: &[Behaviour]) -> Self {
        let home = tempfile::tempdir().expect("temp dir");
        let folder = home.path().join("seed");
        let torrent = data::make(&folder, 4, None).await;
        let data: Arc<[u8]> = fs::read(folder.join(data::FILE))
            .expect("read the data")
            .into();
        let mut addresses = Vec::new();
        let mut last = None;
        for (seed, behaviour) in (SEED..).zip(behaviours) {
            let (address, events) = difficult::start(
                Ipv4Addr::LOCALHOST,
                Arc::clone(&data),
                data::PIECE_LENGTH,
                *behaviour,
                seed,
            )
            .await;
            addresses.push(address.to_string());
            last = Some(events);
        }
        let events = last.expect("a peer");
        let (worker, mut client) = start_worker(home.path().to_path_buf(), &addresses.join(","));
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

fn start_worker(home: PathBuf, peers: &str) -> (Worker, Client) {
    let child = Command::new(std::env::current_exe().expect("test binary"))
        .args(["--exact", "worker_process", "--ignored", "--nocapture"])
        .env("MMAGNET_HOME", &home)
        .env(PEERS, peers)
        .stdout(Stdio::null())
        .spawn()
        .expect("start worker");
    let worker = Worker(child);
    // What `Config::load` makes of `MMAGNET_HOME` in the worker process.
    let config = Config {
        quarantine_dir: home.join("quarantine"),
        output_dir: home.join("output"),
        state_dir: home.join("state"),
        allowlist: Allowlist::default(),
        upload_limit_kbps: 100.try_into().expect("nonzero"),
        max_active: 2.try_into().expect("nonzero"),
        download_limit_kbps: None,
        keep_awake: true,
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
