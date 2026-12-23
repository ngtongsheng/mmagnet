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
        // Nothing of a refused request is taken.
        assert_eq!(home.job(&ids[1]).await.state, JobState::Queued);
    })
    .await;
}

async fn tell(config: &Config) -> WorkerUpdate {
    let config = config.clone();
    tokio::task::spawn_blocking(move || tell_worker(&config))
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
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_older_worker_gives_a_readable_reason() {
    bounded(async {
        let home = Home::new();
        fs::create_dir_all(&home.config.state_dir).expect("create dir");
        let listener = ipc::listen(&home.config).expect("listen");
        // Like a worker that knows nothing but `ping`: it calls every other request invalid.
        tokio::spawn(async move {
            let mut connection = Connection::new(listener.accept().await.expect("accept"));
            while let Ok(Some(request)) = ipc::receive(&mut connection).await {
                let reply = match request {
                    Request::Ping => Ok(Response::Pong),
                    _ => Err(invalid("unknown variant")),
                };
                ipc::reply(&mut connection, &reply).await.expect("reply");
            }
        });
        let WorkerUpdate::NotTaken(reason) = tell(&home.config).await else {
            panic!("taken");
        };
        assert!(reason.contains("after it restarts"), "{reason}");
    })
    .await;
}
