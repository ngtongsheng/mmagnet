use super::*;
use crate::settings::{WorkerUpdate, tell_worker};

const LOW: u32 = 16;
const HIGH: u32 = 1024;

fn kibibytes(limit: u32) -> NonZeroU32 {
    NonZeroU32::new(limit).expect("nonzero")
}

fn limits(upload: u32, max_active: usize) -> Request {
    Request::SetLimits {
        upload_limit_kbps: kibibytes(upload),
        max_active: NonZeroUsize::new(max_active).expect("nonzero"),
    }
}

/// The most that may go out in `time` at the low limit, with the second that may go at once and
/// blocks that were on their way already.
fn allowed_at_low(time: Duration) -> u64 {
    u64::from(LOW << 10) * (time.as_secs() + 3)
}

async fn set(home: &Home, upload: u32, max_active: usize) {
    let reply = home.ask(limits(upload, max_active)).await;
    assert_eq!(reply, Ok(Response::LimitsSet));
}

fn uploaded(worker: &Worker<FakeScanner>) -> u64 {
    let uploads = worker.torrents.uploads().unwrap_or_default();
    uploads.first().copied().unwrap_or(0)
}

async fn wait_for_upload(worker: &Worker<FakeScanner>, bytes: u64) {
    while uploaded(worker) < bytes {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// A large torrent, a slow peer that has all of it and a fast one that wants it from the worker.
struct Swarm {
    torrent: Torrent,
    content: String,
    peers: Vec<SocketAddr>,
    _sessions: [Arc<Session>; 2],
}

impl Swarm {
    async fn new(home: &Home) -> Self {
        let content = "0123456789abcdef".repeat((8 << 20) / 16);
        let torrent = home.torrent("Large", &[("a.srt", &content)]).await;
        // Slow enough that the download outlasts the measurements.
        let (seeder, seeder_address) = peer(&[&torrent], NonZeroU32::new(256 << 10)).await;
        let empty = Torrent {
            bytes: torrent.bytes.clone(),
            info_hash: torrent.info_hash.clone(),
            folder: home.root.path().join("empty"),
        };
        let (leecher, leecher_address) = peer(&[&empty], None).await;
        Self {
            torrent,
            content,
            peers: vec![seeder_address, leecher_address],
            _sessions: [seeder, leecher],
        }
    }
}

/// Plants a job that continues with half the file, so there is something to upload from the first
/// second.
fn plant_half_done(home: &Home, swarm: &Swarm) -> String {
    let job = swarm.torrent.new_job();
    let id = plant(&home.config.state_dir, job, JobState::Downloading, vec![]);
    let (half, missing) = swarm.content.split_at(swarm.content.len() / 2);
    let on_disk = half.to_owned() + &"\0".repeat(missing.len());
    fs::create_dir_all(home.files_dir(&id)).expect("create dir");
    fs::write(home.files_dir(&id).join("a.srt"), on_disk).expect("write");
    id
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_cap_applies_to_a_running_download() {
    bounded(async {
        let mut home = Home::new();
        home.config.upload_limit_kbps = kibibytes(LOW);
        let swarm = Swarm::new(&home).await;
        let id = plant_half_done(&home, &swarm);
        let worker = home.start(NO_THREAT, swarm.peers.clone()).await;
        wait_for_upload(&worker, 1).await;

        set(&home, HIGH, 2).await;
        let before = uploaded(&worker);
        let raised = Instant::now();
        // The low limit would take half a minute for this.
        wait_for_upload(&worker, before + (512 << 10)).await;
        assert!(raised.elapsed() < Duration::from_secs(10));

        let lowered = Instant::now();
        set(&home, LOW, 2).await;
        // What the high limit let through is still on its way out.
        tokio::time::sleep(Duration::from_secs(2)).await;
        let before = uploaded(&worker);
        tokio::time::sleep(Duration::from_secs(3)).await;
        let gained = uploaded(&worker).saturating_sub(before);
        let allowed = allowed_at_low(lowered.elapsed());
        assert!(
            gained > 0,
            "nothing was uploaded, so the cap was not tested"
        );
        assert!(gained <= allowed, "{gained} of {allowed} allowed");
        assert_eq!(home.job(&id).await.state, JobState::Downloading);
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_cap_set_before_the_session_opens_is_used() {
    bounded(async {
        let mut home = Home::new();
        home.config.upload_limit_kbps = kibibytes(HIGH);
        let swarm = Swarm::new(&home).await;
        let id = plant_half_done(&home, &swarm);
        let (worker, _listener, _lock) = home
            .open(NO_THREAT, Network::Peers(swarm.peers.clone()))
            .await;
        assert_eq!(
            worker.torrents.uploads(),
            None,
            "BitTorrent is open already"
        );

        // Also starts the planted job, which opens the session.
        let started = Instant::now();
        let max_active = home.config.max_active;
        worker
            .set_limits(kibibytes(LOW), max_active)
            .expect("set limits");
        wait_for_upload(&worker, 1).await;
        tokio::time::sleep(Duration::from_secs(3)).await;
        let sent = uploaded(&worker);
        let allowed = allowed_at_low(started.elapsed());
        assert!(sent <= allowed, "{sent} of {allowed} allowed");
        assert_eq!(worker.list()[0].job.id, id);
        assert_eq!(worker.list()[0].job.state, JobState::Downloading);
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_max_active_starts_queued_jobs_and_stops_none() {
    bounded(async {
        let mut home = Home::new();
        home.config.max_active = NonZeroUsize::MIN;
        // Nobody has the torrents, so no download ever ends.
        let _worker = home.start(NO_THREAT, vec![]).await;
        let mut torrents = Vec::new();
        for name in ["one", "two", "three"] {
            let content = subtitles(name);
            torrents.push(home.torrent(name, &[("a.srt", &content)]).await);
        }
        let first = home.add(torrents[0].source(), None).await;
        let second = home.add(torrents[1].source(), None).await;
        let downloading = |state| state == JobState::Downloading;
        home.wait_for(&first, downloading).await;
        assert_eq!(home.job(&second).await.state, JobState::Queued);

        set(&home, 100, 2).await;
        home.wait_for(&second, downloading).await;
        assert_eq!(home.job(&first).await.state, JobState::Downloading);

        set(&home, 100, 1).await;
        let third = home.add(torrents[2].source(), None).await;
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert_eq!(home.job(&first).await.state, JobState::Downloading);
        assert_eq!(home.job(&second).await.state, JobState::Downloading);
        assert_eq!(home.job(&third).await.state, JobState::Queued);
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_cap_below_the_minimum_is_refused() {
    bounded(async {
        let mut home = Home::new();
        home.config.max_active = NonZeroUsize::MIN;
        let _worker = home.start(NO_THREAT, vec![]).await;
        let mut ids = Vec::new();
        for name in ["one", "two"] {
            let content = subtitles(name);
            let torrent = home.torrent(name, &[("a.srt", &content)]).await;
            ids.push(home.add(torrent.source(), None).await);
        }
        let refused = home.ask(limits(LOW - 1, 2)).await;
        assert!(matches!(refused, Err(f) if f.kind == FailureKind::Invalid));
        let refused = home.ask(download_options(Some(LOW - 1), true)).await;
        assert!(matches!(refused, Err(f) if f.kind == FailureKind::Invalid));
        // Nothing of a refused request is taken.
        assert_eq!(home.job(&ids[1]).await.state, JobState::Queued);
    })
    .await;
}

async fn tell(config: &Config) -> WorkerUpdate {
    tell_changed(config, false).await
}

async fn tell_changed(config: &Config, download_options_changed: bool) -> WorkerUpdate {
    let config = config.clone();
    tokio::task::spawn_blocking(move || tell_worker(&config, download_options_changed))
        .await
        .expect("client thread")
}

#[tokio::test(flavor = "multi_thread")]
async fn a_running_worker_is_told_and_none_is_started() {
    bounded(async {
        let home = Home::new();
        assert_eq!(tell(&home.config).await, WorkerUpdate::NoWorker);
        assert!(Client::connect(&home.config).is_err());
        assert!(!home.config.state_dir.exists());

        let _worker = home.start(NO_THREAT, vec![]).await;
        assert_eq!(tell(&home.config).await, WorkerUpdate::Active);
        let changed = tell_changed(&home.config, true).await;
        assert_eq!(changed, WorkerUpdate::Active);
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_older_worker_gives_a_readable_reason() {
    bounded(async {
        let home = Home::new();
        fs::create_dir_all(&home.config.state_dir).expect("create dir");
        let listener = ipc::listen(&home.config).expect("listen");
        // Like a worker that knows nothing but `ping`, then like one that does not know the download
        // options: it calls every other request invalid.
        tokio::spawn(async move {
            for knows_limits in [false, true] {
                let mut connection = Connection::new(listener.accept().await.expect("accept"));
                while let Ok(Some(request)) = ipc::receive(&mut connection).await {
                    let reply = match request {
                        Request::Ping => Ok(Response::Pong),
                        // Takes the two older settings from the second time on.
                        Request::SetLimits { .. } if knows_limits => Ok(Response::LimitsSet),
                        _ => Err(invalid("unknown variant")),
                    };
                    ipc::reply(&mut connection, &reply).await.expect("reply");
                }
            }
        });
        let WorkerUpdate::NotTaken(reason) = tell(&home.config).await else {
            panic!("taken");
        };
        assert!(reason.contains("after it restarts"), "{reason}");
        let WorkerUpdate::NotTaken(reason) = tell_changed(&home.config, true).await else {
            panic!("taken");
        };
        assert!(reason.contains("after it restarts"), "{reason}");
    })
    .await;
}

fn download_options(limit: Option<u32>, keep_awake: bool) -> Request {
    Request::SetDownloadOptions {
        download_limit_kbps: limit.map(kibibytes),
        keep_awake,
    }
}

async fn set_options(home: &Home, limit: Option<u32>, keep_awake: bool) {
    let reply = home.ask(download_options(limit, keep_awake)).await;
    assert_eq!(reply, Ok(Response::DownloadOptionsSet));
}

/// A download of this many KiB from a peer that sends as fast as it is asked.
async fn start_download(home: &Home, kibibytes: usize) -> (String, Arc<Session>) {
    let content = "0123456789abcdef".repeat(kibibytes * 64);
    let torrent = home.torrent("Capped", &[("a.srt", &content)]).await;
    let (seeder, address) = peer(&[&torrent], None).await;
    home.start(NO_THREAT, vec![address]).await;
    (home.add(torrent.source(), None).await, seeder)
}

fn downloaded(state: JobState) -> bool {
    matches!(state, JobState::Checking | JobState::Done | JobState::Held)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_download_limit_holds_back_a_download() {
    bounded(async {
        let mut home = Home::new();
        home.config.download_limit_kbps = Some(kibibytes(64));
        let started = Instant::now();
        let (id, _seeder) = start_download(&home, 320).await;
        home.wait_for(&id, downloaded).await;
        // Five seconds' worth, of which one may go at once.
        let taken = started.elapsed();
        assert!(taken >= Duration::from_secs(3), "{taken:?}");
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_download_limit_and_its_end_apply_to_a_running_download() {
    bounded(async {
        let home = Home::new();
        let content = "0123456789abcdef".repeat(1024 * 64);
        let torrent = home.torrent("Capped", &[("a.srt", &content)]).await;
        // The peer is slow enough that the download is still running when the limit arrives.
        let (_seeder, address) = peer(&[&torrent], Some(kibibytes(128 << 10))).await;
        let worker = home.start(NO_THREAT, vec![address]).await;
        set_options(&home, Some(LOW), true).await;
        let id = home.add(torrent.source(), None).await;
        // 1 MiB takes a minute at the low limit.
        tokio::time::sleep(Duration::from_secs(3)).await;
        assert_eq!(home.job(&id).await.state, JobState::Downloading);
        let done = worker.list()[0]
            .progress
            .map_or(0, |progress| progress.done_bytes);
        assert!(done <= u64::from(LOW << 10) * 6, "{done} bytes");

        set_options(&home, None, true).await;
        let ended = Instant::now();
        home.wait_for(&id, downloaded).await;
        assert!(ended.elapsed() < Duration::from_secs(20));
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_session_keeps_the_download_limit() {
    bounded(async {
        let home = Home::new();
        let worker = home.start(NO_THREAT, vec![]).await;
        set_options(&home, Some(64), true).await;
        // What a change of the VPN lock does: another line, which opens another session.
        worker.torrents.replace(Ok(None));
        let options = worker.torrents.line().options().expect("options");
        assert_eq!(options.ratelimits.download_bps, Some(kibibytes(64 << 10)));
    })
    .await;
}

/// Waits until the fake holds the PC this often.
async fn holds(home: &Home, wanted: usize) {
    while home.holds.load(Ordering::SeqCst) != wanted {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_pc_is_held_awake_while_a_job_moves_and_the_setting_is_on() {
    bounded(async {
        let home = Home::new();
        // Nobody has the torrent, so the download goes on until it counts as stalled.
        let _worker = home.start(NO_THREAT, vec![]).await;
        let torrent = home.torrent("Held", &[("a.srt", "content")]).await;
        let id = home.add(torrent.source(), None).await;
        holds(&home, 1).await;

        set_options(&home, None, false).await;
        holds(&home, 0).await;
        set_options(&home, None, true).await;
        holds(&home, 1).await;

        let pause = Request::Pause { id: id.clone() };
        assert_eq!(home.ask(pause).await, Ok(Response::Paused));
        holds(&home, 0).await;
        let resume = Request::Resume { id: id.clone() };
        assert_eq!(home.ask(resume).await, Ok(Response::Resumed));
        holds(&home, 1).await;

        let cancel = Request::Cancel { id };
        assert_eq!(home.ask(cancel).await, Ok(Response::Cancelled));
        holds(&home, 0).await;
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stalled_download_lets_the_pc_sleep() {
    bounded(async {
        let home = Home::new();
        let mut opened = home.open(NO_THREAT, Network::Peers(vec![])).await;
        let worker = Arc::get_mut(&mut opened.0).expect("not shared yet");
        worker.stall_limit = Duration::from_secs(4);
        Home::serve(opened);
        let torrent = home.torrent("Stalled", &[("a.srt", "content")]).await;
        home.add(torrent.source(), None).await;
        holds(&home, 1).await;
        holds(&home, 0).await;
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn only_a_job_that_moves_counts() {
    bounded(async {
        let home = Home::new();
        let worker = home.start(NO_THREAT, vec![]).await;
        let torrent = home.torrent("Any", &[("a.srt", "content")]).await;
        home.add(torrent.source(), None).await;
        let status = worker.list().remove(0);
        let moves = |state, waiting: Option<&str>| {
            let mut status = status.clone();
            status.job.state = state;
            status.waiting = waiting.map(str::to_owned);
            awake::any_moves(&[status])
        };
        for state in [
            JobState::Fetching,
            JobState::Downloading,
            JobState::Checking,
        ] {
            assert!(moves(state, None), "{state:?}");
            assert!(!moves(state, Some("no peers found yet")), "{state:?}");
        }
        // Queued is what a job is that the VPN lock holds.
        for state in [JobState::Queued, JobState::Done, JobState::Held] {
            assert!(!moves(state, None), "{state:?}");
        }
    })
    .await;
}
