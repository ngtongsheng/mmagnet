//! The VPN lock: with stand-in adapters, and on Windows real sockets on the loopback adapter.

use std::sync::atomic::AtomicU64;

use librqbit_dualstack_sockets::Adapter;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use super::addresses::SILENCE;
use super::*;
use ipc::{NetworkState, NetworkStatus};

pub(super) const VPN: &str = "Test VPN";

/// The adapters of a PC, which a test can change.
#[derive(Clone, Default)]
pub(super) struct Pc(Arc<Mutex<Vec<Adapter>>>);

impl Pc {
    pub(super) fn sources(&self, chosen: Option<&str>) -> VpnSources {
        let chosen = chosen.map(str::to_owned);
        VpnSources {
            chosen: Arc::new(move || Ok(chosen.clone())),
            ..self.reading(Path::new("unused"))
        }
    }

    /// Reads the lock from this `config.toml`.
    fn reading(&self, config: &Path) -> VpnSources {
        let adapters = self.0.clone();
        let config = config.to_owned();
        VpnSources {
            adapters: Arc::new(move || Ok(lock(&adapters).clone())),
            chosen: Arc::new(move || {
                let text = crate::config::read_text(&config)?;
                Ok(Config::parse(&text, &config, config.parent())?.vpn_adapter)
            }),
        }
    }
}

/// Stands between the worker and a peer or a web seed, and counts.
#[derive(Default)]
pub(super) struct Relay {
    /// Between two blocks to the worker.
    pause: Duration,
    accepted: AtomicUsize,
    open: AtomicUsize,
    /// Sent to the worker.
    bytes: AtomicU64,
}

impl Relay {
    pub(super) async fn to(peer: SocketAddr, pause: Duration) -> (Arc<Self>, SocketAddr) {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .await
            .expect("listen");
        let address = listener.local_addr().expect("address");
        let relay = Arc::new(Self {
            pause,
            ..Default::default()
        });
        let counts = relay.clone();
        tokio::spawn(async move {
            while let Ok((worker, _)) = listener.accept().await {
                counts.accepted.fetch_add(1, Ordering::SeqCst);
                counts.open.fetch_add(1, Ordering::SeqCst);
                let counts = counts.clone();
                tokio::spawn(async move {
                    // Ends when either side closes.
                    let _ = counts.pass(worker, peer).await;
                    counts.open.fetch_sub(1, Ordering::SeqCst);
                });
            }
        });
        (relay, address)
    }

    async fn pass(&self, mut worker: TcpStream, peer: SocketAddr) -> io::Result<()> {
        let mut peer = TcpStream::connect(peer).await?;
        let (mut up, mut down) = ([0; 16 << 10], [0; 16 << 10]);
        loop {
            tokio::select! {
                read = worker.read(&mut up) => match read? {
                    0 => return Ok(()),
                    length => peer.write_all(&up[..length]).await?,
                },
                read = peer.read(&mut down) => match read? {
                    0 => return Ok(()),
                    length => {
                        worker.write_all(&down[..length]).await?;
                        self.bytes.fetch_add(length as u64, Ordering::SeqCst);
                        tokio::time::sleep(self.pause).await;
                    }
                },
            }
        }
    }

    pub(super) fn accepted(&self) -> usize {
        self.accepted.load(Ordering::SeqCst)
    }

    pub(super) fn open(&self) -> usize {
        self.open.load(Ordering::SeqCst)
    }

    pub(super) fn bytes(&self) -> u64 {
        self.bytes.load(Ordering::SeqCst)
    }
}

/// A torrent that takes some seconds to download.
pub(super) struct Slow {
    pub(super) torrent: Torrent,
    pub(super) size: u64,
    pub(super) relay: Arc<Relay>,
    pub(super) address: SocketAddr,
    /// None if the data comes from a web seed.
    pub(super) _seeder: Option<Arc<Session>>,
}

impl Slow {
    pub(super) async fn new(home: &Home) -> Self {
        let content = subtitles("slow").repeat(40_000);
        let torrent = home.torrent("Slow", &[("a.srt", &content)]).await;
        let (seeder, address) = peer(&[&torrent], NonZeroU32::new(512 << 10)).await;
        let (relay, address) = Relay::to(address, Duration::ZERO).await;
        Self {
            torrent,
            size: content.len() as u64,
            relay,
            address,
            _seeder: Some(seeder),
        }
    }

    /// The worker had `done` verified bytes when `sent` bytes had been sent to it.
    pub(super) fn assert_not_fetched_again(&self, done: u64, sent: u64) {
        let fetched = self.relay.bytes() - sent;
        // Besides the pieces there are only short messages.
        let missing = self.size - done;
        assert!(
            fetched <= missing + missing / 20,
            "{fetched} for {missing} missing"
        );
    }
}

impl Home {
    pub(super) async fn start_vpn(&self, peers: Vec<SocketAddr>, vpn: VpnSources) {
        let network = Network::Peers(peers);
        Self::serve(self.open_with(NO_THREAT, network, vpn).await);
    }

    pub(super) async fn status(&self, id: &str) -> JobStatus {
        let Ok(Response::Jobs(jobs)) = self.ask(Request::List).await else {
            panic!("no list");
        };
        let mut jobs = jobs.into_iter();
        jobs.find(|status| status.job.id == id).expect("listed")
    }

    pub(super) async fn assert_waits(&self, id: &str, reason: &str) {
        let status = self.status(id).await;
        assert_eq!(status.job.state, JobState::Queued, "{status:?}");
        assert_eq!(status.job.detail, None);
        let waiting = status.waiting.expect("a reason");
        assert!(waiting.contains(reason), "{waiting}");
    }

    /// Returns the verified bytes once there are at least this many.
    pub(super) async fn verified_at_least(&self, id: &str, wanted: u64) -> u64 {
        loop {
            let status = self.status(id).await;
            assert!(!status.job.state.is_final(), "{status:?}");
            let done = status.progress.map_or(0, |progress| progress.done_bytes);
            if done >= wanted {
                return done;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    pub(super) async fn completes(&self, id: &str) {
        let job = self.wait_for(id, JobState::is_final).await;
        // Files cannot leave quarantine on other systems yet.
        let finished = if cfg!(windows) {
            JobState::Done
        } else {
            JobState::Held
        };
        assert_eq!(job.state, finished, "{job:?}");
        assert_eq!(self.status(id).await.waiting, None);
    }

    async fn network(&self, request: Request) -> NetworkStatus {
        match self.ask(request).await {
            Ok(Response::Network(status)) => status,
            other => panic!("no network status: {other:?}"),
        }
    }

    pub(super) async fn lock_to(&self, adapter: Option<&str>) -> NetworkStatus {
        let adapter = adapter.map(str::to_owned);
        self.network(Request::SetVpnLock { adapter }).await
    }
}

fn assert_held(status: &NetworkStatus, expected: &str) {
    let NetworkState::Held { reason } = &status.state else {
        panic!("not held: {status:?}");
    };
    assert!(reason.contains(expected), "{reason}");
}

fn magnet(number: u8) -> Source {
    Source::Magnet(format!("magnet:?xt=urn:btih:{number:040x}"))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_lock_is_answered_once_the_old_connections_are_closed() {
    bounded(async {
        let home = Home::new();
        let slow = Slow::new(&home).await;
        home.start_vpn(vec![slow.address], Pc::default().sources(None))
            .await;
        let id = home.add(slow.torrent.source(), None).await;
        let done = home.verified_at_least(&id, slow.size / 4).await;
        let accepted = slow.relay.accepted();

        // No change.
        let status = home.lock_to(None).await;
        assert_eq!(status.vpn_adapter, None);
        assert_eq!(status.state, NetworkState::Open);
        assert_eq!(slow.relay.accepted(), accepted);
        assert!(slow.relay.open() > 0);

        let status = home.lock_to(Some(VPN)).await;
        assert_eq!(slow.relay.open(), 0);
        assert_eq!(status.vpn_adapter.as_deref(), Some(VPN));
        assert_held(&status, "not connected");
        home.assert_waits(&id, "not connected").await;
        assert_eq!(home.network(Request::Network).await, status);
        assert_eq!(home.lock_to(Some(VPN)).await, status);
        let (accepted, bytes) = (slow.relay.accepted(), slow.relay.bytes());
        tokio::time::sleep(SILENCE).await;
        assert_eq!(slow.relay.accepted(), accepted);

        assert_eq!(home.lock_to(None).await.state, NetworkState::Open);
        home.completes(&id).await;
        slow.assert_not_fetched_again(done, bytes);

        let adapter = Some(" ".to_owned());
        let refused = home.ask(Request::SetVpnLock { adapter }).await;
        assert!(matches!(refused, Err(f) if f.kind == FailureKind::Invalid));
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_setting_is_read_again_after_the_worker_listens() {
    bounded(async {
        let home = Home::new();
        let slow = Slow::new(&home).await;
        assert_eq!(home.config.vpn_adapter, None);
        let config = home.root.path().join("config.toml");
        fs::write(&config, format!("vpn_adapter = '{VPN}'")).expect("write config");
        home.start_vpn(vec![slow.address], Pc::default().reading(&config))
            .await;
        let status = home.network(Request::Network).await;
        assert_eq!(status.vpn_adapter.as_deref(), Some(VPN));
        assert_held(&status, "not connected");
        let id = home.add(slow.torrent.source(), None).await;
        tokio::time::sleep(SILENCE).await;
        home.assert_waits(&id, "not connected").await;
        assert_eq!(slow.relay.accepted(), 0);
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_unreadable_setting_holds_everything_until_it_can_be_read() {
    bounded(async {
        let home = Home::new();
        let slow = Slow::new(&home).await;
        let config = home.root.path().join("config.toml");
        fs::write(&config, "vpn_adapter = 1").expect("write config");
        home.start_vpn(vec![slow.address], Pc::default().reading(&config))
            .await;
        let id = home.add(slow.torrent.source(), None).await;
        tokio::time::sleep(SILENCE).await;
        home.assert_waits(&id, "cannot be read").await;
        assert_held(&home.network(Request::Network).await, "cannot be read");
        assert_eq!(slow.relay.accepted(), 0);

        fs::write(&config, "").expect("write config");
        home.completes(&id).await;
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_held_job_can_be_changed_cancelled_and_deleted() {
    bounded(async {
        let home = Home::new();
        home.start_vpn(vec![], Pc::default().sources(Some(VPN)))
            .await;
        let torrent = home.torrent("Two", &[("a.srt", "1"), ("b.srt", "2")]).await;
        let source = torrent.source();
        let preview = home.ask(Request::Preview { source }).await;
        assert!(matches!(preview, Ok(Response::Preview(_))), "{preview:?}");

        let id = home.add(torrent.source(), None).await;
        let select = Request::Select {
            id: id.clone(),
            files: vec![1],
        };
        assert_eq!(home.ask(select).await, Ok(Response::Selected));
        home.assert_waits(&id, "not connected").await;
        let Ok(Response::Files { picked, .. }) = home.ask(Request::Files { id: id.clone() }).await
        else {
            panic!("no files");
        };
        assert_eq!(picked, [1]);

        let cancel = Request::Cancel { id: id.clone() };
        assert_eq!(home.ask(cancel).await, Ok(Response::Cancelled));
        let status = home.status(&id).await;
        assert_eq!(status.job.state, JobState::Cancelled);
        assert_eq!(status.waiting, None);

        let id = home.add(magnet(1), None).await;
        home.assert_waits(&id, "not connected").await;
        let delete = Request::Delete {
            id: id.clone(),
            downloads: false,
            torrent: false,
        };
        let deleted = home.ask(delete).await;
        assert!(matches!(deleted, Ok(Response::Deleted { .. })));
        assert!(home.jobs().await.iter().all(|job| job.id != id));
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_magnet_preview_ends_with_the_reason_when_the_network_is_held() {
    bounded(async {
        let home = Home::new();
        // Takes connections but never answers.
        let silent = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .await
            .expect("listen");
        let peer = silent.local_addr().expect("address");
        home.start_vpn(vec![peer], Pc::default().sources(None))
            .await;
        // A job that looks for its file list does the same.
        let id = home.add(magnet(1), None).await;
        let source = magnet(2);
        let (preview, ()) = tokio::join!(home.ask(Request::Preview { source }), async {
            let connections = [silent.accept().await, silent.accept().await];
            home.lock_to(Some(VPN)).await;
            drop(connections);
        });
        let failure = preview.expect_err("held");
        assert!(failure.message.contains("not connected"), "{failure:?}");
        home.assert_waits(&id, "not connected").await;

        let asked = Instant::now();
        let source = magnet(2);
        let failure = home.ask(Request::Preview { source }).await;
        let failure = failure.expect_err("held");
        assert!(failure.message.contains("not connected"), "{failure:?}");
        assert!(asked.elapsed() < Duration::from_secs(1));
    })
    .await;
}

#[cfg(windows)]
pub(super) mod windows {
    use super::*;
    use crate::worker::route::Route;

    /// The look every second, and closing the session.
    const REACTION: Duration = Duration::from_secs(3);

    impl Pc {
        pub(in crate::worker::tests) fn set(&self, adapters: Vec<Adapter>) {
            *lock(&self.0) = adapters;
        }
    }

    impl Home {
        async fn wait_until_queued(&self, id: &str) {
            while self.job(id).await.state != JobState::Queued {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        }
    }

    /// The loopback adapter as a VPN with this address.
    pub(in crate::worker::tests) fn vpn_at(address: Ipv4Addr) -> Adapter {
        let mut adapters = librqbit_dualstack_sockets::adapters()
            .expect("adapters")
            .into_iter();
        Adapter {
            name: VPN.to_owned(),
            addresses: vec![address.into()],
            dns_servers: Vec::new(),
            weak_host_send: false,
            ..adapters.find(|a| a.loopback).expect("loopback adapter")
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_job_waits_for_a_missing_adapter_and_completes_once_it_is_there() {
        bounded(async {
            let home = Home::new();
            let slow = Slow::new(&home).await;
            let pc = Pc::default();
            home.start_vpn(vec![slow.address], pc.sources(Some(VPN)))
                .await;
            let id = home.add(slow.torrent.source(), None).await;
            tokio::time::sleep(SILENCE).await;
            home.assert_waits(&id, "not connected").await;
            assert_eq!(slow.relay.accepted(), 0);

            pc.set(vec![vpn_at(Ipv4Addr::LOCALHOST)]);
            home.completes(&id).await;
            assert!(slow.relay.accepted() > 0);
            let status = home.network(Request::Network).await;
            assert_eq!(status.vpn_adapter.as_deref(), Some(VPN));
            assert_eq!(status.state, NetworkState::Locked { dns: false });
        })
        .await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_download_waits_while_the_adapter_is_away_and_continues() {
        bounded(async {
            let home = Home::new();
            let slow = Slow::new(&home).await;
            let pc = Pc::default();
            pc.set(vec![vpn_at(Ipv4Addr::LOCALHOST)]);
            home.start_vpn(vec![slow.address], pc.sources(Some(VPN)))
                .await;
            let id = home.add(slow.torrent.source(), None).await;
            let done = home.verified_at_least(&id, slow.size / 4).await;

            pc.set(Vec::new());
            let gone = Instant::now();
            while slow.relay.open() > 0 {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            home.wait_until_queued(&id).await;
            assert!(gone.elapsed() < REACTION, "{:?}", gone.elapsed());
            home.assert_waits(&id, "not connected").await;
            assert!(home.files_dir(&id).join("a.srt").exists());
            let (accepted, bytes) = (slow.relay.accepted(), slow.relay.bytes());
            tokio::time::sleep(SILENCE).await;
            assert_eq!(slow.relay.accepted(), accepted);

            // The same adapter with another address.
            pc.set(vec![vpn_at(Ipv4Addr::new(127, 0, 0, 2))]);
            home.completes(&id).await;
            slow.assert_not_fetched_again(done, bytes);
        })
        .await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_job_that_fails_before_the_loss_is_noticed_waits_too() {
        bounded(async {
            let home = Home::new();
            let pc = Pc::default();
            pc.set(vec![vpn_at(Ipv4Addr::LOCALHOST)]);
            // Without any peer the search for a file list fails at once.
            home.start_vpn(vec![], pc.sources(Some(VPN))).await;
            let failing = home.add(magnet(1), None).await;
            while home.job(&failing).await.state != JobState::Failed {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            pc.set(Vec::new());
            let id = home.add(magnet(2), None).await;
            home.wait_until_queued(&id).await;
            tokio::time::sleep(SILENCE).await;
            home.assert_waits(&id, "not connected").await;
        })
        .await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_changed_adapter_gets_a_new_session_and_an_unchanged_one_does_not() {
        bounded(async {
            let home = Home::new();
            let slow = Slow::new(&home).await;
            let pc = Pc::default();
            let adapter = vpn_at(Ipv4Addr::LOCALHOST);
            pc.set(vec![adapter.clone()]);
            home.start_vpn(vec![slow.address], pc.sources(Some(VPN)))
                .await;
            let id = home.add(slow.torrent.source(), None).await;
            home.verified_at_least(&id, 1).await;
            let accepted = slow.relay.accepted();

            let mut second_address = adapter.clone();
            let second = Ipv4Addr::new(127, 0, 0, 2);
            second_address.addresses.push(second.into());
            pc.set(vec![second_address]);
            tokio::time::sleep(Duration::from_millis(1500)).await;
            assert_eq!(slow.relay.accepted(), accepted);

            let dns_servers = vec![second.into()];
            pc.set(vec![Adapter {
                dns_servers,
                ..adapter
            }]);
            home.completes(&id).await;
            assert!(slow.relay.accepted() > accepted);
            let status = home.network(Request::Network).await;
            assert_eq!(status.state, NetworkState::Locked { dns: true });
        })
        .await;
    }

    #[test]
    fn the_locked_session_has_its_own_dht_file() {
        let home = Home::new();
        let file = |access| {
            let torrents = Torrents::new(&home.config, Network::Public, access);
            let options = torrents.line().options().expect("options");
            assert_eq!(options.bind_device.is_some(), options.name_lookup.is_some());
            let dht = options.dht.expect("DHT").persistence.expect("persistence");
            let is_bound = options.bind_device.is_some();
            (is_bound, dht.config_filename.expect("file"))
        };
        let route = Route::new(&vpn_at(Ipv4Addr::LOCALHOST)).expect("route");
        let (is_bound, locked) = file(Ok(Some(route)));
        assert!(is_bound);
        let (is_bound, open) = file(Ok(None));
        assert!(!is_bound);
        assert_ne!(locked, open);
        assert_eq!(locked.parent(), open.parent());
    }
}
