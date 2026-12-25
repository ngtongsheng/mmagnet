//! A whole download against a local swarm, with the real Magika, Defender and Mark of the Web. The
//! worker is a process of its own, so it can be killed. Nothing here reaches the network.
#![cfg(windows)]

use std::fs;
use std::net::{Ipv4Addr, SocketAddr};
use std::num::NonZeroU32;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use librqbit::limits::LimitsConfig;
use librqbit::spawn_utils::BlockingSpawner;
use librqbit::{
    AddTorrent, AddTorrentOptions, CreateTorrentOptions, ListenerOptions, Session, SessionOptions,
    create_torrent,
};
use mmagnet::config::Config;
use mmagnet::gate::HeldReason;
use mmagnet::gate::defender::Defender;
use mmagnet::safety::allowlist::Allowlist;
use mmagnet::worker::ipc::{Client, JobStatus, Request, Response, Source};
use mmagnet::worker::queue::{FileState, Job, JobState};
use mmagnet::worker::{self, Network, Notifier, Options, VpnSources};

/// Made with ffmpeg from its own test pattern.
const VIDEO: &[u8] = include_bytes!("fixtures/video.mkv");
const NAME: &str = "Clip";
/// Tells the worker process where the only peer is.
const PEER: &str = "MMAGNET_E2E_PEER";
/// Generous: Defender can be slow.
const LIMIT: Duration = Duration::from_secs(120);

/// Not a test of its own: the worker process of the tests below, started by them.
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

/// A separate install in a temp folder.
struct Install {
    root: tempfile::TempDir,
    config: Config,
}

impl Install {
    fn new() -> Self {
        let root = tempfile::tempdir().expect("temp dir");
        // What `Config::load` makes of `MMAGNET_HOME` in the worker process.
        let config = Config {
            quarantine_dir: root.path().join("quarantine"),
            output_dir: root.path().join("output"),
            state_dir: root.path().join("state"),
            allowlist: Allowlist::default(),
            upload_limit_kbps: NonZeroU32::new(100).expect("nonzero"),
            max_active: 2.try_into().expect("nonzero"),
            download_limit_kbps: None,
            keep_awake: true,
            vpn_adapter: None,
        };
        Self { root, config }
    }

    fn start(&self, peer: SocketAddr) -> (Worker, Client) {
        let child = Command::new(std::env::current_exe().expect("test binary"))
            .args(["--exact", "worker_process", "--ignored", "--nocapture"])
            .env("MMAGNET_HOME", self.root.path())
            .env(PEER, peer.to_string())
            .stdout(Stdio::null())
            .spawn()
            .expect("start worker");
        let worker = Worker(child);
        let deadline = Instant::now() + LIMIT;
        loop {
            match Client::connect(&self.config) {
                Ok(client) => return (worker, client),
                Err(e) => assert!(Instant::now() < deadline, "no worker: {e}"),
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// Makes a torrent of the files and a second BitTorrent client on this machine that has them.
    async fn seed(
        &self,
        files: &[(&str, &[u8])],
        upload_bps: Option<NonZeroU32>,
    ) -> (Vec<u8>, Arc<Session>, SocketAddr) {
        let folder = self.root.path().join("seed").join(NAME);
        fs::create_dir_all(&folder).expect("create dir");
        for (name, content) in files {
            fs::write(folder.join(name), content).expect("write");
        }
        let options = CreateTorrentOptions {
            name: Some(NAME),
            piece_length: Some(16 << 10),
            ..Default::default()
        };
        let torrent = create_torrent(&folder, options, &BlockingSpawner::new(1))
            .await
            .expect("create torrent")
            .as_bytes()
            .expect("encode")
            .to_vec();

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
        let options = AddTorrentOptions {
            overwrite: true,
            output_folder: Some(folder.to_str().expect("unicode").to_owned()),
            ..Default::default()
        };
        session
            .add_torrent(AddTorrent::from_bytes(torrent.clone()), Some(options))
            .await
            .expect("add")
            .into_handle()
            .expect("handle")
            .wait_until_initialized()
            .await
            .expect("initialized");
        let address = session.listen_addr().expect("listening");
        (torrent, session, address)
    }

    /// The path a passed file must have, with its content and its Mark of the Web.
    fn assert_delivered(&self, job: &Job, name: &str, content: &[u8]) {
        let path = self.config.output_dir.join(NAME).join(name);
        assert_eq!(
            state_of(job, name),
            &FileState::Clean { path: path.clone() }
        );
        assert_eq!(fs::read(&path).expect("read"), content);
        let mut mark = path.into_os_string();
        mark.push(":Zone.Identifier");
        assert_eq!(
            fs::read_to_string(mark).expect("mark"),
            "[ZoneTransfer]\r\nZoneId=3\r\n"
        );
    }
}

fn state_of<'a>(job: &'a Job, name: &str) -> &'a FileState {
    let file = job.files.iter().find(|file| file.path == [name]);
    &file.expect("picked").state
}

fn add(client: &mut Client, torrent: Vec<u8>) -> String {
    let request = Request::Add {
        source: Source::Torrent(torrent),
        files: None,
        origin: None,
    };
    match send(client, &request) {
        Response::Added { id } => id,
        other => panic!("not added: {other:?}"),
    }
}

fn send(client: &mut Client, request: &Request) -> Response {
    client.request(request).expect("reply").expect("accepted")
}

fn half_way(status: &JobStatus) -> bool {
    status.job.state == JobState::Downloading
        && status
            .progress
            .is_some_and(|p| p.done_bytes > 0 && p.done_bytes < p.total_bytes)
}

/// Polls the only job until `wanted`, which must come before the job ends otherwise.
fn wait_for(client: &mut Client, wanted: impl Fn(&JobStatus) -> bool) -> JobStatus {
    let deadline = Instant::now() + LIMIT;
    loop {
        let reply = client.request(&Request::List).expect("reply");
        let Ok(Response::Jobs(mut jobs)) = reply else {
            panic!("no list: {reply:?}");
        };
        let status = jobs.pop().expect("a job");
        if wanted(&status) {
            return status;
        }
        assert!(!status.job.state.is_final(), "ended early: {status:?}");
        assert!(Instant::now() < deadline, "too slow: {status:?}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_video_comes_out_marked_and_a_program_named_like_one_is_held() {
    let install = Install::new();
    let system = std::env::var_os("SystemRoot").expect("SystemRoot");
    let program = fs::read(PathBuf::from(system).join("System32").join("where.exe")).expect("read");
    let files = [("video.mkv", VIDEO), ("fake.mkv", program.as_slice())];
    let (torrent, _peer, address) = install.seed(&files, None).await;
    let (_worker, mut client) = install.start(address);

    let id = add(&mut client, torrent);
    let job = wait_for(&mut client, |status| status.job.state.is_final()).job;

    assert_eq!(job.state, JobState::Held, "{job:?}");
    install.assert_delivered(&job, "video.mkv", VIDEO);
    let fake = state_of(&job, "fake.mkv");
    assert!(
        matches!(
            fake,
            FileState::Held {
                reason: HeldReason::TypeMismatch,
                ..
            }
        ),
        "{fake:?}"
    );
    let quarantined = install.config.quarantine_dir.join(id).join("files");
    assert_eq!(
        fs::read(quarantined.join("fake.mkv")).expect("read"),
        program
    );
    assert!(
        !install
            .config
            .output_dir
            .join(NAME)
            .join("fake.mkv")
            .exists()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_download_survives_its_worker_being_killed() {
    let install = Install::new();
    // Slow enough to be caught half way.
    let slow = NonZeroU32::new(32 << 10);
    let (torrent, _peer, address) = install.seed(&[("video.mkv", VIDEO)], slow).await;
    let (worker, mut client) = install.start(address);
    let id = add(&mut client, torrent);
    wait_for(&mut client, half_way);

    drop(client);
    drop(worker);
    assert!(!install.config.output_dir.exists());
    let quarantined = install.config.quarantine_dir.join(&id).join("files");
    assert!(quarantined.join("video.mkv").exists());

    let (_worker, mut client) = install.start(address);
    let job = wait_for(&mut client, |status| status.job.state.is_final()).job;

    assert_eq!((job.id.as_str(), job.state), (id.as_str(), JobState::Done));
    install.assert_delivered(&job, "video.mkv", VIDEO);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_choice_changed_half_way_is_what_comes_out_and_the_job_can_be_deleted() {
    let install = Install::new();
    let slow = NonZeroU32::new(32 << 10);
    let files = [("first.mkv", VIDEO), ("second.mkv", VIDEO)];
    let (torrent, _peer, address) = install.seed(&files, slow).await;
    let (_worker, mut client) = install.start(address);
    let id = add(&mut client, torrent);
    wait_for(&mut client, half_way);

    let request = Request::Files { id: id.clone() };
    let Response::Files { preview, picked } = send(&mut client, &request) else {
        panic!("no file list");
    };
    assert_eq!(picked.len(), 2);
    let second = preview
        .files
        .iter()
        .find(|file| file.path == ["second.mkv"]);
    let request = Request::Select {
        id: id.clone(),
        files: vec![second.expect("listed").index],
    };
    assert_eq!(send(&mut client, &request), Response::Selected);
    let job = wait_for(&mut client, |status| status.job.state.is_final()).job;

    assert_eq!(job.state, JobState::Done, "{job:?}");
    assert_eq!(job.files.len(), 1, "{job:?}");
    install.assert_delivered(&job, "second.mkv", VIDEO);
    let output = install.config.output_dir.join(NAME);
    assert!(!output.join("first.mkv").exists());

    let request = Request::Delete {
        id: id.clone(),
        downloads: false,
        torrent: false,
    };
    let gone = Response::Deleted {
        trashed: Vec::new(),
        problems: Vec::new(),
    };
    assert_eq!(send(&mut client, &request), gone);
    assert_eq!(
        send(&mut client, &Request::List),
        Response::Jobs(Vec::new())
    );
    assert!(!install.config.quarantine_dir.join(&id).exists());
    assert!(output.join("second.mkv").exists());
}
