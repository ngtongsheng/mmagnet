//! Downloads from web seeds, and what a web seed must not be able to do.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;

use librqbit::storage::{BoxStorageFactory, StorageFactory, StorageFactoryExt, TorrentStorage};
use librqbit::{
    AddTorrentResponse, ManagedTorrent, ManagedTorrentShared, TorrentMetadata, WebSeedState,
    torrent_from_bytes,
};

use super::addresses::{ANY, ONLY_SECOND, SILENCE, guarded_session, link, redirect_to, tcp_server};
use super::vpn::{Pc, Relay, Slow, VPN};
use super::*;
use crate::safety::addresses::{AddressRule, is_public};
use crate::worker::pause::is_disk_full;

#[path = "../../../tests/support/web_server.rs"]
mod web_server;

use web_server::{Answers, WebServer};

/// Of the torrents that these tests make.
const PIECE: u64 = 16 << 10;

/// The .torrent file with a list of web seeds, which it must not have yet.
pub(super) fn with_web_seeds(mut torrent: Vec<u8>, urls: &[&str]) -> Vec<u8> {
    // The keys of the file are sorted, and this one is the last.
    assert_eq!(torrent.pop(), Some(b'e'));
    let urls = urls.iter().map(|url| format!("{}:{url}", url.len()));
    let list = format!("8:url-listl{}ee", urls.collect::<String>());
    torrent.extend(list.into_bytes());
    torrent
}

impl Torrent {
    pub(super) fn with_web_seed(self, url: &str) -> Self {
        Self {
            bytes: with_web_seeds(self.bytes, &[url]),
            ..self
        }
    }
}

impl Home {
    /// The torrent's files, slowly and through a relay, from a web server.
    async fn slow_web_seed(&self, torrent: Torrent) -> (Slow, WebServer) {
        let server = self.web_server(Answers::Exact);
        let address = server.url();
        let address = address.trim_start_matches("http://").trim_end_matches('/');
        let address = address.parse().expect("address");
        let (relay, address) = Relay::to(address, Duration::from_millis(20)).await;
        let size = |entry: io::Result<fs::DirEntry>| {
            let entry = entry.expect("entry");
            entry.metadata().expect("metadata").len()
        };
        let slow = Slow {
            size: fs::read_dir(&torrent.folder).expect("list").map(size).sum(),
            torrent: torrent.with_web_seed(&format!("http://{address}/")),
            relay,
            address,
            _seeder: None,
        };
        (slow, server)
    }

    fn web_server(&self, answers: Answers) -> WebServer {
        WebServer::start(self.root.path().join("seed"), answers)
    }

    /// The content of each file of a job that has ended, by the file's name.
    async fn delivered(&self, id: &str) -> Vec<(String, String)> {
        let job = self.job(id).await;
        let read = |file: &JobFile| {
            let path = match &file.state {
                FileState::Clean { path } => path.clone(),
                // Files cannot leave quarantine on other systems yet.
                _ if !cfg!(windows) => {
                    let folder = self.files_dir(id);
                    file.path.iter().fold(folder, |path, part| path.join(part))
                }
                other => panic!("not delivered: {other:?}"),
            };
            let name = file.path.last().expect("name").clone();
            (name, fs::read_to_string(path).expect("read"))
        };
        let mut files: Vec<_> = job.files.iter().map(read).collect();
        files.sort();
        files
    }
}

/// About `size` bytes, no two pieces the same.
fn long_subtitles(name: &str, size: usize) -> String {
    let mut text = String::new();
    let mut number = 0;
    while text.len() < size {
        text += &subtitles(&format!("{name} {number}"));
        number += 1;
    }
    text
}

#[tokio::test(flavor = "multi_thread")]
async fn a_single_file_downloads_from_a_web_seed_without_any_peer() {
    bounded(async {
        let home = Home::new();
        let content = long_subtitles("single", 300_000);
        let folder = home.root.path().join("seed");
        fs::create_dir(&folder).expect("create dir");
        let file = folder.join("single.srt");
        fs::write(&file, &content).expect("write");
        let options = CreateTorrentOptions {
            piece_length: Some(16 << 10),
            ..Default::default()
        };
        let created = create_torrent(&file, options, &BlockingSpawner::new(1))
            .await
            .expect("create torrent");
        let server = home.web_server(Answers::Exact);
        let torrent = Torrent {
            bytes: created.as_bytes().expect("encode").to_vec(),
            info_hash: created.info_hash().as_string(),
            folder,
        };
        let torrent = torrent.with_web_seed(&format!("{}single.srt", server.url()));

        let _worker = home.start(NO_THREAT, vec![]).await;
        let id = home.add(torrent.source(), None).await;
        home.completes(&id).await;
        let expected = [("single.srt".to_owned(), content)];
        assert_eq!(home.delivered(&id).await, expected);
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn several_files_download_from_a_web_seed_without_any_peer() {
    bounded(async {
        let home = Home::new();
        let (first, second) = (long_subtitles("a", 90_000), long_subtitles("b", 50_000));
        let files = [
            ("a.srt", first.as_str()),
            ("Extra parts/b #1 100%.srt", second.as_str()),
        ];
        let server = home.web_server(Answers::Exact);
        let torrent = home.torrent("Some Show", &files).await;
        let torrent = torrent.with_web_seed(&server.url());

        let _worker = home.start(NO_THREAT, vec![]).await;
        let id = home.add(torrent.source(), None).await;
        home.completes(&id).await;
        let expected = [
            ("a.srt".to_owned(), first),
            ("b #1 100%.srt".to_owned(), second),
        ];
        assert_eq!(home.delivered(&id).await, expected);
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bad_web_seed_does_not_end_the_job_and_a_peer_completes_it() {
    for answers in [
        Answers::WholeFile,
        Answers::TooShort,
        Answers::NotFound,
        Answers::WrongData,
    ] {
        bounded(async {
            let home = Home::new();
            let content = long_subtitles("bad", 1 << 20);
            let server = home.web_server(answers);
            let torrent = home.torrent("Bad", &[("a.srt", &content)]).await;
            let torrent = torrent.with_web_seed(&server.url());
            // Slow enough for the web seed to be asked first.
            let (_peer, address) = peer(&[&torrent], NonZeroU32::new(512 << 10)).await;

            let _worker = home.start(NO_THREAT, vec![address]).await;
            let id = home.add(torrent.source(), None).await;
            home.completes(&id).await;
            assert!(!server.asked().is_empty(), "{answers:?}: never asked");
            let expected = [("a.srt".to_owned(), content)];
            assert_eq!(home.delivered(&id).await, expected, "{answers:?}");
        })
        .await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn wrong_data_alone_never_completes_a_job() {
    bounded(async {
        let home = Home::new();
        let content = long_subtitles("wrong", 100_000);
        let server = home.web_server(Answers::WrongData);
        let torrent = home.torrent("Wrong", &[("a.srt", &content)]).await;
        let torrent = torrent.with_web_seed(&server.url());

        let _worker = home.start(NO_THREAT, vec![]).await;
        let id = home.add(torrent.source(), None).await;
        while server.asked().len() < 2 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        tokio::time::sleep(SILENCE).await;
        // Two pieces with a wrong hash were enough to drop the web seed.
        assert_eq!(server.asked().len(), 2);
        let status = home.status(&id).await;
        assert_eq!(status.job.state, JobState::Downloading);
        assert_eq!(status.progress.map(|progress| progress.done_bytes), Some(0));
        assert!(!home.config.output_dir.exists());
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn only_bytes_of_wanted_pieces_are_requested() {
    bounded(async {
        let home = Home::new();
        let contents = ["a", "b", "c"].map(|name| long_subtitles(name, 70_000));
        let files = [
            ("a.srt", contents[0].as_str()),
            ("b.srt", contents[1].as_str()),
            ("c.srt", contents[2].as_str()),
        ];
        let server = home.web_server(Answers::Exact);
        let torrent = home.torrent("Three", &files).await;
        let torrent = torrent.with_web_seed(&server.url());

        // Where each file begins and ends in the torrent, in the torrent's order.
        let parsed = torrent_from_bytes(&torrent.bytes).expect("torrent");
        let info = parsed.info.data.validate().expect("valid");
        let mut end = 0;
        let places: Vec<_> = info
            .iter_file_details()
            .map(|file| {
                let start = end;
                end += file.len;
                (file.filename.to_vec().join("/"), start, end)
            })
            .collect();
        // It shares its first and its last piece with the other two.
        let (name, start, end) = places[1].clone();
        let wanted = start / PIECE * PIECE..end.div_ceil(PIECE) * PIECE;

        let _worker = home.start(NO_THREAT, vec![]).await;
        let id = home.add(torrent.source(), Some(vec![1])).await;
        home.completes(&id).await;
        let content = fs::read_to_string(torrent.folder.join(&name)).expect("read");
        assert_eq!(home.delivered(&id).await, [(name, content)]);

        let mut requested = 0;
        for asked in server.asked() {
            let is_it = |place: &&(String, u64, u64)| asked.path == format!("Three/{}", place.0);
            let (_, offset, _) = places.iter().find(is_it).expect("a file of the torrent");
            let (first, last) = (offset + asked.first, offset + asked.last);
            assert!(
                wanted.contains(&first) && wanted.contains(&last),
                "{asked:?}"
            );
            requested += last - first + 1;
        }
        assert_eq!(requested, wanted.end - wanted.start);
    })
    .await;
}

/// Adds a torrent to a session of its own.
async fn added(session: &Arc<Session>, torrent: &Torrent, options: AddTorrentOptions) -> Added {
    let torrent = AddTorrent::from_bytes(torrent.bytes.clone());
    let added = session.add_torrent(torrent, Some(options)).await;
    added.expect("add").into_handle().expect("handle")
}

type Added = Arc<ManagedTorrent>;

/// What the web seed at `url` fails with, in a session with this rule.
async fn refusal(rule: AddressRule, url: &str) -> (WebSeedState, String) {
    let home = Home::new();
    let torrent = home.torrent("Refused", &[("a.srt", "content")]).await;
    let torrent = torrent.with_web_seed(url);
    let session = guarded_session(rule, None).await;
    let folder = home.root.path().join("download");
    let options = AddTorrentOptions {
        output_folder: Some(folder.to_str().expect("unicode").to_owned()),
        ..Default::default()
    };
    let handle = added(&session, &torrent, options).await;
    let refused = loop {
        let web_seed = handle.web_seeds().remove(0);
        if let Some(error) = web_seed.last_error {
            break (web_seed.state, error);
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    session.stop().await;
    refused
}

#[tokio::test(flavor = "multi_thread")]
async fn a_web_seed_on_this_pc_or_the_local_network_gets_no_connection() {
    bounded(async {
        let (server, visits) = tcp_server(Ipv4Addr::LOCALHOST, None);
        let port = server.port();
        for (host, by_filter) in [
            ("127.0.0.1", true),
            ("2130706433", true),
            ("[::ffff:127.0.0.1]", true),
            ("localhost", false),
            // No server: one there would make the firewall ask.
            ("192.168.1.1", true),
            ("10.0.0.1", true),
        ] {
            let (state, error) = refusal(is_public, &format!("http://{host}:{port}/")).await;
            let refused = error.contains("refused by the URL filter");
            assert_eq!(refused, by_filter, "{host}: {error}");
            assert_eq!(state == WebSeedState::Disabled, by_filter, "{host}");
            assert!(visits.try_recv().is_err(), "{host}");
        }
        // The same without the rule, or the silence would prove nothing.
        for host in ["127.0.0.1", "localhost"] {
            refusal(ANY, &format!("http://{host}:{port}/")).await;
            assert!(visits.try_recv().is_ok(), "{host}");
            while visits.try_recv().is_ok() {}
        }
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_web_seed_that_redirects_to_a_refused_address_is_not_followed() {
    bounded(async {
        let (target, visits) = tcp_server(Ipv4Addr::LOCALHOST, None);
        for host in ["127.0.0.1", "localhost"] {
            let url = format!("http://{host}:{}/", target.port());
            let allowed = Ipv4Addr::new(127, 0, 0, 2);
            let (web_seed, asked) = tcp_server(allowed, Some(redirect_to(&url)));
            let web_seed = format!("http://{web_seed}/");
            refusal(ONLY_SECOND, &web_seed).await;
            assert!(asked.try_recv().is_ok(), "the web seed is allowed");
            assert!(visits.try_recv().is_err(), "{host}");
            refusal(ANY, &web_seed).await;
            assert!(visits.try_recv().is_ok(), "{host}");
            while visits.try_recv().is_ok() {}
        }
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_web_seed_may_redirect_five_times() {
    bounded(async {
        for (redirects, followed) in [(5, true), (6, false)] {
            let (mut next, visits) = tcp_server(Ipv4Addr::LOCALHOST, None);
            for _ in 0..redirects {
                let reply = redirect_to(&format!("http://{next}/"));
                (next, _) = tcp_server(Ipv4Addr::LOCALHOST, Some(reply));
            }
            refusal(ANY, &format!("http://{next}/")).await;
            assert_eq!(visits.try_recv().is_ok(), followed, "{redirects}");
        }
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failing_web_seed_gives_its_slot_to_an_untried_one() {
    bounded(async {
        let home = Home::new();
        let content = long_subtitles("slots", 1 << 20);
        let mut mute = Vec::new();
        for _ in 0..4 {
            let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await;
            mute.push(listener.expect("listen"));
        }
        let good = home.web_server(Answers::Exact);
        let mut urls: Vec<_> = mute
            .iter()
            .map(|listener| format!("http://{}/", listener.local_addr().expect("address")))
            .collect();
        urls.push(good.url());
        let urls: Vec<_> = urls.iter().map(String::as_str).collect();
        let mut torrent = home.torrent("Slots", &[("a.srt", &content)]).await;
        torrent.bytes = with_web_seeds(torrent.bytes, &urls);

        let _worker = home.start(NO_THREAT, vec![]).await;
        let id = home.add(torrent.source(), None).await;
        let mut connections = Vec::new();
        for listener in &mute {
            connections.push(listener.accept().await.expect("accept"));
        }
        tokio::time::sleep(SILENCE).await;
        assert_eq!(good.asked(), [], "only four at a time");

        // From now on the four fail, again and again.
        drop((connections, mute));
        home.completes(&id).await;
        let expected = [("a.srt".to_owned(), content)];
        assert_eq!(home.delivered(&id).await, expected);
    })
    .await;
}

/// How long an idle connection may stay open.
const IDLE: Duration = Duration::from_secs(6);

async fn disconnected_within(slow: &Slow, limit: Duration) {
    let begun = Instant::now();
    while slow.relay.open() > 0 {
        assert!(begun.elapsed() < limit, "still connected");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Counts the requests, also one that is still on its way through the relay.
async fn asked_until_now(server: &WebServer) -> usize {
    tokio::time::sleep(Duration::from_millis(200)).await;
    server.asked().len()
}

/// What a web seed is doing when the network is taken from it.
#[derive(Debug, Clone, Copy)]
enum Moment {
    Sending,
    /// Everything it has is there, so its connection is idle.
    Idle,
}

/// A running download from a web seed at that moment, with its id and verified bytes.
async fn interrupted(home: &Home, moment: Moment) -> (Slow, WebServer, String, u64) {
    /// What the web seed has of the torrent in `Moment::Idle`.
    const AVAILABLE: usize = 6 * PIECE as usize;
    let content = long_subtitles("a", 2 << 20);
    let (slow, server) = match moment {
        Moment::Sending => {
            let torrent = home.torrent("Slow", &[("a.srt", &content)]).await;
            home.slow_web_seed(torrent).await
        }
        Moment::Idle => {
            // Whole pieces, so none needs both files, in whichever order the torrent has them.
            let files = [
                ("a.srt", &content[..AVAILABLE]),
                ("b.srt", &content[..2 << 20]),
            ];
            let torrent = home.torrent("Slow", &files).await;
            fs::rename(torrent.folder.join("b.srt"), home.root.path().join("b.srt"))
                .expect("take away");
            home.slow_web_seed(torrent).await
        }
    };
    let id = home.add(slow.torrent.source(), None).await;
    let done = match moment {
        Moment::Sending => home.verified_at_least(&id, slow.size / 4).await,
        Moment::Idle => {
            let done = home.verified_at_least(&id, AVAILABLE as u64).await;
            while !server.asked().iter().any(|a| a.path.ends_with("b.srt")) {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            done
        }
    };
    assert!(slow.relay.open() > 0, "{moment:?}");
    (slow, server, id, done)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_paused_download_leaves_its_web_seed_alone_and_continues_from_its_data() {
    for moment in [Moment::Sending, Moment::Idle] {
        bounded(async {
            let home = Home::new();
            let _worker = home.start(NO_THREAT, vec![]).await;
            let (slow, server, id, done) = interrupted(&home, moment).await;
            home.pause(&id).await;
            let asked = asked_until_now(&server).await;
            disconnected_within(&slow, IDLE).await;
            let (accepted, bytes) = (slow.relay.accepted(), slow.relay.bytes());
            tokio::time::sleep(SILENCE).await;
            assert_eq!(server.asked().len(), asked, "{moment:?}");
            assert_eq!(slow.relay.accepted(), accepted, "{moment:?}");

            if let Moment::Idle = moment {
                let missing = slow.torrent.folder.join("b.srt");
                fs::rename(home.root.path().join("b.srt"), missing).expect("bring back");
            }
            home.resume(&id).await;
            home.completes(&id).await;
            if let Moment::Sending = moment {
                slow.assert_not_fetched_again(done, bytes);
            }
        })
        .await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_lock_disconnects_web_seeds_before_it_answers() {
    for moment in [Moment::Sending, Moment::Idle] {
        bounded(async {
            let home = Home::new();
            home.start_vpn(vec![], Pc::default().sources(None)).await;
            let (slow, server, id, _) = interrupted(&home, moment).await;
            home.lock_to(Some(VPN)).await;
            // The relay needs a moment to notice.
            disconnected_within(&slow, Duration::from_millis(500)).await;
            let asked = asked_until_now(&server).await;
            home.assert_waits(&id, "not connected").await;
            let accepted = slow.relay.accepted();
            tokio::time::sleep(SILENCE).await;
            assert_eq!(server.asked().len(), asked, "{moment:?}");
            assert_eq!(slow.relay.accepted(), accepted, "{moment:?}");
        })
        .await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_magnet_download_from_a_web_seed_continues_after_a_restart() {
    bounded(async {
        let home = Home::new();
        let content = long_subtitles("magnet", 2 << 20);
        let torrent = home.torrent("Slow", &[("a.srt", &content)]).await;
        // It knows the file list and has no data.
        let empty = home.root.path().join("empty");
        fs::create_dir(&empty).expect("create dir");
        let informed = Torrent {
            bytes: torrent.bytes.clone(),
            info_hash: torrent.info_hash.clone(),
            folder: empty,
        };
        let (_informed, address) = peer(&[&informed], None).await;
        let (slow, _server) = home.slow_web_seed(torrent).await;
        let web_seed = format!("&ws=http%3A%2F%2F{}%2F", slow.address);
        let link = link(&slow.torrent.info_hash, &[]) + &web_seed;

        let options = Options {
            scanner: NO_THREAT,
            scan_patience: Duration::ZERO,
            network: Network::Peers(vec![address]),
            vpn: no_vpn_lock(),
            trash: fake_trash,
            notifier: home.notifier(),
            awake: home.awake(),
            idle_timeout: Duration::from_secs(1),
            program: PathBuf::new(),
        };
        let worker = tokio::spawn(run(home.config.clone(), options));
        while Client::connect(&home.config).is_err() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let id = home.add(Source::Magnet(link), None).await;
        let done = home.verified_at_least(&id, slow.size / 4).await;
        home.pause(&id).await;
        worker.await.expect("worker").expect("clean exit");
        disconnected_within(&slow, IDLE).await;
        let bytes = slow.relay.bytes();

        let _worker = home.start(NO_THREAT, vec![]).await;
        home.resume(&id).await;
        home.completes(&id).await;
        slow.assert_not_fetched_again(done, bytes);
        let expected = [("a.srt".to_owned(), content)];
        assert_eq!(home.delivered(&id).await, expected);
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_torrent_file_made_from_a_magnet_link_keeps_its_web_seeds() {
    bounded(async {
        let home = Home::new();
        let torrent = home.torrent("Magnet", &[("a.srt", "content")]).await;
        let (_peer, address) = peer(&[&torrent], None).await;
        let session = guarded_session(ANY, None).await;
        let link = link(&torrent.info_hash, &[]) + "&ws=http%3A%2F%2Fweb.example%2Fa%20b%2F";
        let options = AddTorrentOptions {
            list_only: true,
            initial_peers: Some(vec![address]),
            ..Default::default()
        };
        let added = session
            .add_torrent(AddTorrent::from_url(link), Some(options))
            .await;
        let Ok(AddTorrentResponse::ListOnly(listed)) = added else {
            panic!("not listed");
        };
        let made = torrent_from_bytes(&listed.torrent_bytes).expect("torrent");
        assert_eq!(made.url_list, ["http://web.example/a b/"]);
        assert_eq!(made.info_hash.as_string(), torrent.info_hash);
        session.stop().await;
    })
    .await;
}

/// Storage that takes no data.
#[derive(Clone, Copy)]
enum BrokenStorage {
    DiskFull,
    Panics,
    /// Takes data, but hardly any.
    Slow,
}

impl StorageFactory for BrokenStorage {
    type Storage = Self;

    fn create(&self, _: &ManagedTorrentShared, _: &TorrentMetadata) -> anyhow::Result<Self> {
        Ok(*self)
    }

    fn clone_box(&self) -> BoxStorageFactory {
        self.boxed()
    }
}

impl TorrentStorage for BrokenStorage {
    fn init(&mut self, _: &ManagedTorrentShared, _: &TorrentMetadata) -> anyhow::Result<()> {
        Ok(())
    }

    fn pread_exact(&self, _: usize, _: u64, buffer: &mut [u8]) -> anyhow::Result<()> {
        buffer.fill(0);
        Ok(())
    }

    fn pwrite_all(&self, _: usize, _: u64, _: &[u8]) -> anyhow::Result<()> {
        match self {
            Self::DiskFull => Err(io::Error::from_raw_os_error(112).into()),
            Self::Panics => panic!("a test's storage"),
            Self::Slow => {
                thread::sleep(Duration::from_millis(500));
                Ok(())
            }
        }
    }

    fn remove_file(&self, _: usize, _: &Path) -> anyhow::Result<()> {
        Ok(())
    }

    fn remove_directory_if_empty(&self, _: &Path) -> anyhow::Result<()> {
        Ok(())
    }

    fn ensure_file_length(&self, _: usize, _: u64) -> anyhow::Result<()> {
        Ok(())
    }

    fn take(&self) -> anyhow::Result<Box<dyn TorrentStorage>> {
        Ok(Box::new(*self))
    }
}

/// The error that a download into this storage ends with.
async fn error_with(storage: BrokenStorage, torrent: &Torrent, peers: Vec<SocketAddr>) -> String {
    let session = guarded_session(ANY, None).await;
    let options = AddTorrentOptions {
        storage_factory: Some(storage.boxed()),
        output_folder: Some("unused".to_owned()),
        initial_peers: Some(peers),
        ..Default::default()
    };
    let handle = added(&session, torrent, options).await;
    let error = loop {
        if let Some(error) = handle.stats().error {
            break error;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    session.stop().await;
    error
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failed_write_or_a_panic_stops_a_web_seed_download_like_one_from_a_peer() {
    bounded(async {
        let home = Home::new();
        let server = home.web_server(Answers::Exact);
        let from_peer = home.torrent("Broken", &[("a.srt", "content")]).await;
        let (_peer, address) = peer(&[&from_peer], None).await;
        let from_web = Torrent {
            bytes: from_peer.bytes.clone(),
            info_hash: from_peer.info_hash.clone(),
            folder: from_peer.folder.clone(),
        };
        let from_web = from_web.with_web_seed(&server.url());

        let expected = error_with(BrokenStorage::DiskFull, &from_peer, vec![address]).await;
        assert!(is_disk_full(&expected), "{expected}");
        let error = error_with(BrokenStorage::DiskFull, &from_web, vec![]).await;
        assert_eq!(error, expected);

        let error = error_with(BrokenStorage::Panics, &from_web, vec![]).await;
        assert!(error.contains("panic while downloading"), "{error}");
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_web_seed_faster_than_the_disk_does_not_fill_the_memory() {
    const SIZE: u64 = 64 << 20;
    /// What the engine reads ahead, and as much again for buffers of the system.
    const AT_MOST: u64 = 16 << 20;
    bounded(async {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("listen");
        let url = format!("http://{}/", listener.local_addr().expect("address"));
        let sent = Arc::new(AtomicU64::new(0));
        let count = sent.clone();
        thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            // The first part of the request. An answer before it would be refused.
            stream.read_exact(&mut [0]).expect("request");
            let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {SIZE}\r\n\r\n");
            stream.write_all(head.as_bytes()).expect("answer");
            // Until the download is stopped.
            while stream.write_all(&[1; 64 << 10]).is_ok() {
                count.fetch_add(64 << 10, Ordering::SeqCst);
            }
        });
        // All of it in one request.
        let torrent = Torrent {
            bytes: with_web_seeds(raw_torrent(&["a.srt"], SIZE, SIZE), &[&url]),
            info_hash: String::new(),
            folder: PathBuf::new(),
        };
        let session = guarded_session(ANY, None).await;
        let options = AddTorrentOptions {
            storage_factory: Some(BrokenStorage::Slow.boxed()),
            output_folder: Some("unused".to_owned()),
            ..Default::default()
        };
        let _handle = added(&session, &torrent, options).await;
        while sent.load(Ordering::SeqCst) < 1 << 20 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        tokio::time::sleep(SILENCE).await;
        let sent = sent.load(Ordering::SeqCst);
        assert!(sent < AT_MOST, "{sent} bytes");
        session.stop().await;
    })
    .await;
}
