use std::net::{Ipv4Addr, SocketAddr};
use std::num::{NonZeroU32, NonZeroUsize};

use librqbit::limits::LimitsConfig;
use librqbit::spawn_utils::BlockingSpawner;
use librqbit::{
    AddTorrent, AddTorrentOptions, CreateTorrentOptions, ListenerOptions, Session, SessionOptions,
    create_torrent,
};

use super::*;
use crate::gate::scanner::ScanOutcome;
use crate::safety::allowlist::Allowlist;
use queue::tests::{ALL_STATES, plant};

mod addresses;
mod delete;
mod held_hash;
mod hostile;
mod leak_check;
mod limits;
mod notify;
mod pause;
mod pinned_sockets;
mod route;
mod selection;
mod stall;
mod sweep;
mod torrent_link;
mod vpn;
mod web_download;
mod web_seeds;

const LIMIT: Duration = Duration::from_secs(60);
const NEVER_IDLE: Duration = Duration::from_secs(600);

struct FakeScanner(ScanOutcome);

impl Scanner for FakeScanner {
    fn scan(&self, _file: &Path) -> ScanOutcome {
        self.0.clone()
    }
}

const NO_THREAT: fn() -> FakeScanner = || FakeScanner(ScanOutcome::NoThreat);
#[cfg(windows)]
const THREAT: fn() -> FakeScanner = || FakeScanner(ScanOutcome::Threat("Fake".to_owned()));

/// Different for each `line`, so every torrent gets its own info hash.
fn subtitles(line: &str) -> String {
    format!(
        "1\n00:00:01,000 --> 00:00:04,000\nHello there, {line}.\n\n\
         2\n00:00:05,000 --> 00:00:08,000\nGeneral greeting.\n"
    )
}

/// Tests must never fill the real Recycle Bin. A file called `stuck` cannot be moved.
fn fake_trash(path: &Path) -> io::Result<()> {
    if path.file_stem().is_some_and(|name| name == "stuck") {
        return Err(io::Error::other("the Recycle Bin is not available"));
    }
    fs::remove_file(path)
}

fn no_vpn_lock() -> VpnSources {
    VpnSources {
        adapters: Arc::new(|| panic!("without a lock nobody looks at the adapters")),
        chosen: Arc::new(|| Ok(None)),
    }
}

struct Home {
    root: tempfile::TempDir,
    config: Config,
    /// The notifications of this home's workers.
    told: Arc<Mutex<Vec<Notification>>>,
    /// How many holds on the PC this home's workers have now.
    holds: Arc<AtomicUsize>,
}

impl Home {
    fn new() -> Self {
        let root = tempfile::tempdir().expect("temp dir");
        let config = Config {
            quarantine_dir: root.path().join("quarantine"),
            output_dir: root.path().join("output"),
            state_dir: root.path().join("state"),
            allowlist: Allowlist::default(),
            upload_limit_kbps: NonZeroU32::new(100).expect("nonzero"),
            download_limit_kbps: None,
            max_active: NonZeroUsize::new(2).expect("nonzero"),
            keep_awake: true,
            vpn_adapter: None,
        };
        Self {
            root,
            config,
            told: Arc::default(),
            holds: Arc::default(),
        }
    }

    /// Records instead of showing anything.
    fn notifier(&self) -> Notifier {
        let told = self.told.clone();
        Notifier(Arc::new(move |notification| lock(&told).push(notification)))
    }

    /// Counts instead of keeping the PC awake.
    fn awake(&self) -> Awake {
        struct Held(Arc<AtomicUsize>);
        impl Drop for Held {
            fn drop(&mut self) {
                self.0.fetch_sub(1, Ordering::SeqCst);
            }
        }
        let holds = self.holds.clone();
        Awake(Arc::new(move || {
            holds.fetch_add(1, Ordering::SeqCst);
            Some(Box::new(Held(holds.clone())) as awake::Hold)
        }))
    }

    /// A worker that has not begun its work yet.
    async fn open(&self, scanner: fn() -> FakeScanner, network: Network) -> Opened<FakeScanner> {
        self.open_with(scanner, network, no_vpn_lock()).await
    }

    async fn open_with(
        &self,
        scanner: fn() -> FakeScanner,
        network: Network,
        vpn: VpnSources,
    ) -> Opened<FakeScanner> {
        let options = Options {
            scanner,
            scan_patience: Duration::ZERO,
            network,
            vpn,
            trash: fake_trash,
            notifier: self.notifier(),
            awake: self.awake(),
            idle_timeout: NEVER_IDLE,
            program: PathBuf::new(),
        };
        open(self.config.clone(), options)
            .await
            .expect("open")
            .expect("only worker")
    }

    /// A worker in this process. It dies with the test's runtime.
    async fn start(
        &self,
        scanner: fn() -> FakeScanner,
        peers: Vec<SocketAddr>,
    ) -> Arc<Worker<FakeScanner>> {
        self.start_on(scanner, Network::Peers(peers)).await
    }

    async fn start_on(
        &self,
        scanner: fn() -> FakeScanner,
        network: Network,
    ) -> Arc<Worker<FakeScanner>> {
        Self::serve(self.open(scanner, network).await)
    }

    fn serve((worker, listener, lock): Opened<FakeScanner>) -> Arc<Worker<FakeScanner>> {
        worker.resume();
        let served = worker.clone();
        tokio::spawn(async move {
            let program = Program::new(PathBuf::new());
            served.serve(listener, NEVER_IDLE, &program).await;
            drop(lock);
        });
        worker
    }

    /// Makes a torrent of files given as `/`-separated paths with their content.
    async fn torrent(&self, name: &str, files: &[(&str, &str)]) -> Torrent {
        let folder = self.root.path().join("seed").join(name);
        for (path, content) in files {
            let target = folder.join(path);
            fs::create_dir_all(target.parent().expect("parent")).expect("create dir");
            fs::write(target, content).expect("write");
        }
        let options = CreateTorrentOptions {
            name: Some(name),
            piece_length: Some(16 << 10),
            ..Default::default()
        };
        let created = create_torrent(&folder, options, &BlockingSpawner::new(1))
            .await
            .expect("create torrent");
        Torrent {
            bytes: created.as_bytes().expect("encode").to_vec(),
            info_hash: created.info_hash().as_string(),
            folder,
        }
    }

    async fn ask(&self, request: Request) -> Reply {
        let config = self.config.clone();
        tokio::task::spawn_blocking(move || {
            Client::connect(&config)
                .expect("connect")
                .request(&request)
                .expect("reply")
        })
        .await
        .expect("client thread")
    }

    async fn add(&self, source: Source, files: Option<Vec<usize>>) -> String {
        let request = Request::Add {
            source,
            files,
            origin: None,
        };
        match self.ask(request).await {
            Ok(Response::Added { id }) => id,
            other => panic!("not added: {other:?}"),
        }
    }

    async fn jobs(&self) -> Vec<Job> {
        match self.ask(Request::List).await {
            Ok(Response::Jobs(jobs)) => jobs.into_iter().map(|status| status.job).collect(),
            other => panic!("no list: {other:?}"),
        }
    }

    async fn job(&self, id: &str) -> Job {
        let mut jobs = self.jobs().await;
        let index = jobs.iter().position(|job| job.id == id).expect("listed");
        jobs.swap_remove(index)
    }

    async fn wait_for(&self, id: &str, wanted: impl Fn(JobState) -> bool) -> Job {
        loop {
            let job = self.job(id).await;
            if wanted(job.state) {
                return job;
            }
            assert!(!job.state.is_final(), "ended early: {job:?}");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    fn files_dir(&self, id: &str) -> PathBuf {
        self.config.quarantine_dir.join(id).join("files")
    }
}

/// A job is saved as `Downloading` just before its torrent joins the session.
async fn wait_for_torrents(worker: &Worker<FakeScanner>, count: usize) {
    while worker.torrents.uploads().map(|torrents| torrents.len()) != Some(count) {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

struct Torrent {
    bytes: Vec<u8>,
    info_hash: String,
    folder: PathBuf,
}

impl Torrent {
    fn source(&self) -> Source {
        Source::Torrent(self.bytes.clone())
    }

    fn new_job(&self) -> NewJob {
        NewJob {
            name: None,
            info_hash: self.info_hash.clone(),
            magnet: None,
            torrent: Some(self.bytes.clone()),
            origin: None,
            requested: None,
        }
    }
}

/// Another BitTorrent client on this machine that has the torrents' folders.
async fn peer(torrents: &[&Torrent], upload_bps: Option<NonZeroU32>) -> (Arc<Session>, SocketAddr) {
    let options = SessionOptions {
        dht: None,
        disable_trackers: true,
        disable_local_service_discovery: true,
        listen: Some(ListenerOptions {
            listen_addr: (Ipv4Addr::LOCALHOST, 0).into(),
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
        .expect("peer session");
    for torrent in torrents {
        let options = AddTorrentOptions {
            overwrite: true,
            output_folder: Some(torrent.folder.to_str().expect("unicode").to_owned()),
            ..Default::default()
        };
        session
            .add_torrent(AddTorrent::from_bytes(torrent.bytes.clone()), Some(options))
            .await
            .expect("add")
            .into_handle()
            .expect("handle")
            .wait_until_initialized()
            .await
            .expect("initialized");
    }
    let address = session.listen_addr().expect("listening");
    (session, address)
}

async fn bounded(test: impl Future<Output = ()>) {
    tokio::time::timeout(LIMIT, test)
        .await
        .expect("test timed out");
}

/// One file at `<path>`, each component given as raw bytes.
fn raw_torrent(path: &[&str], length: u64, piece_length: u64) -> Vec<u8> {
    let path: String = path.iter().map(|c| format!("{}:{c}", c.len())).collect();
    let hashes = "a".repeat(20 * usize::try_from(length.div_ceil(piece_length)).expect("pieces"));
    let hashes = format!("{}:{hashes}", hashes.len());
    format!(
        "d4:infod5:filesld6:lengthi{length}e4:pathl{path}eee4:name4:evil\
         12:piece lengthi{piece_length}e6:pieces{hashes}ee"
    )
    .into_bytes()
}

#[cfg(windows)]
#[tokio::test(flavor = "multi_thread")]
async fn a_magnet_download_ends_in_the_output_folder_and_is_not_seeded() {
    bounded(async {
        let home = Home::new();
        let content = subtitles("magnet");
        let files = [
            ("a.srt", content.as_str()),
            ("extras/fragment.js", "alert(1)"),
            ("readme.txt", "hi"),
        ];
        let torrent = home.torrent("Some Show", &files).await;
        let (_peer, address) = peer(&[&torrent], None).await;
        let worker = home.start(NO_THREAT, vec![address]).await;
        let magnet = Source::Magnet(format!("magnet:?xt=urn:btih:{}", torrent.info_hash));

        let source = magnet.clone();
        let Ok(Response::Preview(preview)) = home.ask(Request::Preview { source }).await else {
            panic!("no preview");
        };
        assert_eq!(preview.name, "Some Show");
        let allowlisted: Vec<_> = preview.files.iter().filter(|f| f.allowlisted).collect();
        assert_eq!(preview.files.len(), 3);
        assert_eq!(allowlisted.len(), 1);
        assert_eq!(allowlisted[0].path, ["a.srt"]);
        assert!(!home.config.quarantine_dir.exists());

        let id = home.add(magnet, None).await;
        let job = home.wait_for(&id, JobState::is_final).await;
        let target = home.config.output_dir.join("Some Show").join("a.srt");
        assert_eq!(job.state, JobState::Done, "{job:?}");
        assert_eq!(job.detail, None);
        assert_eq!(job.files.len(), 1);
        assert_eq!(
            job.files[0].state,
            FileState::Clean {
                path: target.clone()
            }
        );
        assert_eq!(fs::read_to_string(target).expect("read"), content);
        assert_eq!(worker.torrents.uploads(), Some(vec![]));
        assert!(!home.config.quarantine_dir.join(&id).exists());
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_unsafe_torrent_ends_rejected_with_nothing_written() {
    bounded(async {
        let home = Home::new();
        let worker = home.start(NO_THREAT, vec![]).await;
        // The first is refused by librqbit already, the others by this crate only.
        for path in [&["..", "a.srt"][..], &["C:", "a.srt"], &["con.srt"]] {
            let source = Source::Torrent(raw_torrent(path, 5, 16 << 10));
            let id = home.add(source.clone(), None).await;
            let job = home.wait_for(&id, JobState::is_final).await;
            assert_eq!(job.state, JobState::Rejected, "{job:?}");
            assert!(job.detail.is_some());
            let refused = home.ask(Request::Preview { source }).await;
            assert!(matches!(refused, Err(f) if f.kind == FailureKind::Refused));
        }
        assert!(!home.config.quarantine_dir.exists());
        assert!(!home.config.output_dir.exists());
        assert_eq!(worker.torrents.uploads(), None);
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_torrent_larger_than_the_disk_fails() {
    bounded(async {
        let home = Home::new();
        let worker = home.start(NO_THREAT, vec![]).await;
        let torrent = raw_torrent(&["a.mkv"], 1 << 45, 1 << 31);
        let id = home.add(Source::Torrent(torrent), None).await;
        let job = home.wait_for(&id, JobState::is_final).await;
        assert_eq!(job.state, JobState::Failed);
        assert!(job.detail.expect("detail").contains("disk space"));
        assert_eq!(worker.torrents.uploads(), None);
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_restart_continues_unfinished_jobs_and_leaves_ended_ones_alone() {
    bounded(async {
        let mut home = Home::new();
        home.config.max_active = NonZeroUsize::MIN;
        let content = subtitles("restart");
        let mut torrents = Vec::new();
        for state in ALL_STATES {
            let name = state.to_string();
            torrents.push(home.torrent(&name, &[("a.srt", &content)]).await);
        }
        let mut ids = Vec::new();
        for (torrent, state) in torrents.iter().zip(ALL_STATES) {
            let known = !matches!(state, JobState::Queued | JobState::Fetching);
            let files = known.then(|| JobFile {
                index: 0,
                path: vec!["a.srt".to_owned()],
                size: content.len() as u64,
                state: FileState::Pending,
            });
            let state_dir = &home.config.state_dir;
            let id = plant(
                state_dir,
                torrent.new_job(),
                state,
                files.into_iter().collect(),
            );
            // An interrupted download has holes; one being checked is complete.
            let on_disk = match state {
                JobState::Downloading => Some("\0".repeat(content.len())),
                JobState::Checking => Some(content.clone()),
                _ => None,
            };
            if let Some(on_disk) = on_disk {
                fs::create_dir_all(home.files_dir(&id)).expect("create dir");
                fs::write(home.files_dir(&id).join("a.srt"), on_disk).expect("write");
            }
            ids.push(id);
        }
        // Not offered by the peer: the job being checked must not need it.
        let offered: Vec<_> = torrents
            .iter()
            .zip(ALL_STATES)
            .filter(|(_, state)| *state != JobState::Checking)
            .map(|(torrent, _)| torrent)
            .collect();
        let (_peer, address) = peer(&offered, None).await;
        let worker = home.start(NO_THREAT, vec![address]).await;

        // Files cannot leave quarantine on other systems yet.
        let finished = if cfg!(windows) {
            JobState::Done
        } else {
            JobState::Held
        };
        for (id, before) in ids.iter().zip(ALL_STATES) {
            if before.is_final() {
                assert_eq!(home.job(id).await.state, before);
            } else {
                let job = home.wait_for(id, JobState::is_final).await;
                assert_eq!(job.state, finished, "{before}: {job:?}");
            }
        }
        assert_eq!(worker.torrents.uploads(), Some(vec![]));
        let saved = Queue::open(&home.config.state_dir).expect("open");
        assert_eq!(saved.jobs(), home.jobs().await);
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_download_that_was_complete_before_the_restart_never_goes_online() {
    bounded(async {
        let home = Home::new();
        let content = subtitles("complete");
        let torrent = home.torrent("Complete", &[("a.srt", &content)]).await;
        let state_dir = &home.config.state_dir;
        let id = plant(state_dir, torrent.new_job(), JobState::Downloading, vec![]);
        fs::create_dir_all(home.files_dir(&id)).expect("create dir");
        fs::write(home.files_dir(&id).join("a.srt"), content).expect("write");

        // Nobody has the torrent, so only the files on disk can finish the job.
        let worker = home.start(NO_THREAT, vec![]).await;
        let job = home.wait_for(&id, JobState::is_final).await;
        assert!(
            matches!(job.state, JobState::Done | JobState::Held),
            "{job:?}"
        );
        assert_eq!(worker.torrents.uploads(), Some(vec![]));
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn concurrent_clients_see_one_queue() {
    bounded(async {
        let home = Arc::new(Home::new());
        // Takes connections but never answers. Without any peer, the jobs would fail at once and
        // the last check would find none to repeat.
        let silent = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let peer = silent.local_addr().expect("address");
        let _worker = home.start(NO_THREAT, vec![peer]).await;
        let mut clients = Vec::new();
        for number in 0..8 {
            let home = home.clone();
            clients.push(tokio::spawn(async move {
                let magnet = format!("magnet:?xt=urn:btih:{number:040x}");
                home.add(Source::Magnet(magnet), None).await
            }));
        }
        let mut added = Vec::new();
        for client in clients {
            added.push(client.await.expect("client"));
        }
        added.sort();
        let (first, second) = tokio::join!(home.jobs(), home.jobs());
        let ids = |jobs: Vec<Job>| {
            let mut ids: Vec<_> = jobs.into_iter().map(|job| job.id).collect();
            ids.sort();
            ids
        };
        assert_eq!(ids(first), added);
        assert_eq!(ids(second), added);

        let again = Source::Magnet(format!("magnet:?xt=urn:btih:{:040X}", 7));
        let refused = home
            .ask(Request::Add {
                source: again,
                files: None,
                origin: None,
            })
            .await;
        assert!(matches!(refused, Err(f) if f.message.contains("already in the queue")));
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refused_request_adds_nothing_and_keeps_the_connection() {
    bounded(async {
        let home = Home::new();
        let _worker = home.start(NO_THREAT, vec![]).await;
        let config = home.config.clone();
        let requests = [
            (
                Source::Magnet("http://127.0.0.1/a.torrent".to_owned()),
                None,
            ),
            (Source::Magnet("magnet:?dn=no-hash".to_owned()), None),
            (Source::Torrent(b"no torrent".to_vec()), None),
            (
                Source::Torrent(raw_torrent(&["a.srt"], 5, 16 << 10)),
                Some(vec![]),
            ),
        ];
        let talk = move || {
            let mut client = Client::connect(&config).expect("connect");
            for (source, files) in requests {
                let reply = client.request(&Request::Add {
                    source,
                    files,
                    origin: None,
                });
                let refused = reply.expect("reply").expect_err("refused");
                assert_eq!(refused.kind, FailureKind::Invalid);
            }
            client.request(&Request::List).expect("reply")
        };
        let list = tokio::task::spawn_blocking(talk).await.expect("client");
        assert_eq!(list, Ok(Response::Jobs(vec![])));
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn cancel_stops_a_download_and_makes_room_and_clean_deletes_it() {
    bounded(async {
        let home = Home::new();
        let worker = home.start(NO_THREAT, vec![]).await;
        let mut ids = Vec::new();
        for name in ["one", "two", "three"] {
            let content = subtitles(name);
            let torrent = home.torrent(name, &[("a.srt", &content)]).await;
            ids.push(home.add(torrent.source(), None).await);
        }
        let downloading = |state| state == JobState::Downloading;
        home.wait_for(&ids[0], downloading).await;
        home.wait_for(&ids[1], downloading).await;
        assert_eq!(home.job(&ids[2]).await.state, JobState::Queued);

        let id = ids[0].clone();
        let cancelled = home.ask(Request::Cancel { id: id.clone() }).await;
        assert_eq!(cancelled, Ok(Response::Cancelled));
        assert_eq!(home.job(&id).await.state, JobState::Cancelled);
        home.wait_for(&ids[2], downloading).await;
        let again = home.ask(Request::Cancel { id: id.clone() }).await;
        assert_eq!(again, Ok(Response::Cancelled));
        let unknown = Request::Cancel {
            id: "nope".to_owned(),
        };
        let unknown = home.ask(unknown).await;
        assert!(matches!(unknown, Err(f) if f.kind == FailureKind::NoSuchJob));

        // A folder the queue does not know belongs to another install.
        let foreign = home.config.quarantine_dir.join("foreign");
        fs::create_dir(&foreign).expect("create dir");
        assert!(home.files_dir(&id).exists());
        let Ok(Response::Cleaned(cleaned)) = home.ask(Request::Clean).await else {
            panic!("not cleaned");
        };
        assert_eq!(cleaned.problems, Vec::<String>::new());
        assert_eq!(cleaned.ids, [id.as_str()]);
        assert!(!home.config.quarantine_dir.join(&id).exists());
        assert!(foreign.exists());
        assert_eq!(home.jobs().await.len(), 2);
        wait_for_torrents(&worker, 2).await;
    })
    .await;
}

#[cfg(windows)]
#[tokio::test(flavor = "multi_thread")]
async fn held_files_stay_until_released_and_leftovers_do_not() {
    bounded(async {
        let home = Home::new();
        let content = subtitles("held");
        let files = [
            ("a.srt", content.as_str()),
            ("docs/deep/skipped.txt", "skipped"),
            ("docs/notes.txt", "notes"),
        ];
        let torrent = home.torrent("Held", &files).await;
        let (_peer, address) = peer(&[&torrent], None).await;
        let _worker = home.start(NO_THREAT, vec![address]).await;
        let Ok(Response::Preview(preview)) = home
            .ask(Request::Preview {
                source: torrent.source(),
            })
            .await
        else {
            panic!("no preview");
        };
        let index = |name: &str| {
            let is_it = |f: &&PreviewFile| f.path.last().is_some_and(|last| last == name);
            preview.files.iter().find(is_it).expect("file").index
        };
        let notes = index("notes.txt");
        let picked = Some(vec![notes, index("a.srt")]);
        let id = home.add(torrent.source(), picked).await;
        let job = home.wait_for(&id, JobState::is_final).await;
        assert_eq!(job.state, JobState::Held, "{job:?}");
        assert_eq!(job.detail, None);
        let state = |job: &Job, index| {
            let file = job.files.iter().find(|f| f.index == index).expect("file");
            file.state.clone()
        };
        assert!(matches!(
            state(&job, index("a.srt")),
            FileState::Clean { .. }
        ));
        assert!(matches!(
            state(&job, notes),
            FileState::Held {
                reason: HeldReason::NotAllowlisted,
                ..
            }
        ));
        let docs = home.files_dir(&id).join("docs");
        assert!(docs.join("notes.txt").exists());
        assert!(!docs.join("deep").exists());

        let release = |file| Request::Release {
            id: id.clone(),
            file,
        };
        let not_held = home.ask(release(index("a.srt"))).await;
        assert!(matches!(not_held, Err(f) if f.kind == FailureKind::Invalid));
        let target = home.config.output_dir.join("Held").join("docs");
        let released = Response::Released {
            path: target.join("notes.txt"),
        };
        assert_eq!(home.ask(release(notes)).await, Ok(released));
        let job = home.job(&id).await;
        assert_eq!(job.state, JobState::Done);
        assert!(matches!(state(&job, notes), FileState::Released { .. }));
        assert!(!home.config.quarantine_dir.join(&id).exists());
        assert_eq!(
            fs::read_to_string(target.join("notes.txt")).expect("read"),
            "notes"
        );
    })
    .await;
}

#[cfg(windows)]
#[tokio::test(flavor = "multi_thread")]
async fn a_threat_is_never_released() {
    bounded(async {
        let home = Home::new();
        let torrent = home
            .torrent("Threat", &[("a.srt", &subtitles("threat"))])
            .await;
        let (_peer, address) = peer(&[&torrent], None).await;
        let _worker = home.start(THREAT, vec![address]).await;
        let id = home.add(torrent.source(), None).await;
        let job = home.wait_for(&id, JobState::is_final).await;
        assert_eq!(job.state, JobState::Held);
        let release = Request::Release { id, file: 0 };
        let refused = home.ask(release).await;
        assert!(matches!(refused, Err(f) if f.kind == FailureKind::Refused));
        assert!(!home.config.output_dir.exists());
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn uploads_stay_below_the_cap() {
    bounded(async {
        const CAP: u64 = 64 << 10;
        let mut home = Home::new();
        home.config.upload_limit_kbps = NonZeroU32::new(64).expect("nonzero");
        let content = "0123456789abcdef".repeat((8 << 20) / 16);
        let torrent = home.torrent("Large", &[("a.srt", &content)]).await;
        // One slow peer has everything. The other has nothing and wants what the worker gets.
        let megabyte = NonZeroU32::new(1 << 20);
        let (_seeder, seeder) = peer(&[&torrent], megabyte).await;
        let empty = Torrent {
            bytes: torrent.bytes.clone(),
            info_hash: torrent.info_hash.clone(),
            folder: home.root.path().join("empty"),
        };
        let (_leecher, leecher) = peer(&[&empty], None).await;

        // Continues with half the file, so there is something to upload from the first second.
        let state_dir = &home.config.state_dir;
        let id = plant(state_dir, torrent.new_job(), JobState::Downloading, vec![]);
        let (half, missing) = content.split_at(content.len() / 2);
        let on_disk = half.to_owned() + &"\0".repeat(missing.len());
        fs::create_dir_all(home.files_dir(&id)).expect("create dir");
        fs::write(home.files_dir(&id).join("a.srt"), on_disk).expect("write");
        let started = Instant::now();
        let worker = home.start(NO_THREAT, vec![seeder, leecher]).await;
        let mut most = 0;
        let mut reported = 0;
        loop {
            let Ok(Response::Jobs(jobs)) = home.ask(Request::List).await else {
                panic!("no list");
            };
            let status = jobs.iter().find(|s| s.job.id == id).expect("listed");
            if status.job.state.is_final() {
                break;
            }
            let speed = status.progress.map_or(0, |p| p.upload_bytes_per_second);
            reported = reported.max(speed);
            let uploaded = worker.torrents.uploads().unwrap_or_default();
            let uploaded = uploaded.first().copied().unwrap_or(0);
            // One second's worth may go out at once in the beginning.
            let allowed = CAP * (started.elapsed().as_secs() + 2);
            assert!(uploaded <= allowed, "{uploaded} of {allowed} allowed");
            most = most.max(uploaded);
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(most > 0, "nothing was uploaded, so the cap was not tested");
        assert!(reported > 0, "the upload speed was never reported");
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_worker_exits_when_idle_but_not_under_a_client() {
    bounded(async {
        let home = Home::new();
        let idle_timeout = Duration::from_millis(400);
        let options = Options {
            scanner: NO_THREAT,
            scan_patience: Duration::ZERO,
            network: Network::Peers(vec![]),
            vpn: no_vpn_lock(),
            trash: fake_trash,
            notifier: home.notifier(),
            awake: home.awake(),
            idle_timeout,
            program: PathBuf::new(),
        };
        let worker = tokio::spawn(run(home.config.clone(), options));
        let config = home.config.clone();
        let connect = move || loop {
            match Client::connect(&config) {
                Ok(client) => return client,
                Err(_) => std::thread::sleep(Duration::from_millis(20)),
            }
        };
        let client = tokio::task::spawn_blocking(connect).await.expect("client");
        tokio::time::sleep(idle_timeout * 4).await;
        assert!(!worker.is_finished());
        drop(client);
        worker.await.expect("worker").expect("clean exit");
        assert!(Client::connect(&home.config).is_err());
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_replaced_program_ends_the_worker_despite_a_polling_client() {
    bounded(async {
        let home = Home::new();
        let program = home.root.path().join("program");
        fs::write(&program, "old").expect("write");
        let options = Options {
            scanner: NO_THREAT,
            scan_patience: Duration::ZERO,
            network: Network::Peers(vec![]),
            vpn: no_vpn_lock(),
            trash: fake_trash,
            notifier: home.notifier(),
            awake: home.awake(),
            idle_timeout: NEVER_IDLE,
            program: program.clone(),
        };
        let worker = tokio::spawn(run(home.config.clone(), options));
        // Like the TUI: a new connection for each request, again and again.
        let config = home.config.clone();
        let (answered, mut answers) = tokio::sync::mpsc::unbounded_channel();
        std::thread::spawn(move || {
            while !answered.is_closed() {
                if Client::connect(&config).is_ok() {
                    let _ = answered.send(());
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        });
        answers.recv().await.expect("answer");
        fs::remove_file(&program).expect("remove");
        tokio::time::sleep(Duration::from_millis(1500)).await;
        assert!(!worker.is_finished());
        fs::write(&program, "new").expect("write");
        worker.await.expect("worker").expect("clean exit");
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_second_worker_steps_back() {
    bounded(async {
        let home = Home::new();
        let _worker = home.start(NO_THREAT, vec![]).await;
        let options = Options {
            scanner: NO_THREAT,
            scan_patience: Duration::ZERO,
            network: Network::Peers(vec![]),
            vpn: no_vpn_lock(),
            trash: fake_trash,
            notifier: home.notifier(),
            awake: home.awake(),
            idle_timeout: NEVER_IDLE,
            program: PathBuf::new(),
        };
        run(home.config.clone(), options)
            .await
            .expect("exits without an error");
        assert!(home.jobs().await.is_empty());
    })
    .await;
}
