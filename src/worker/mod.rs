//! The background worker: one process per user that owns the queue and all downloads. The CLI and the
//! TUI are clients of it.

mod awake;
mod delete;
mod held_hash;
mod http;
pub mod ipc;
mod leak_check;
mod names;
mod notify;
mod panic;
mod pause;
pub mod queue;
pub mod route;
mod selection;
pub mod spawn;
mod stall;
mod sweep;
mod torrent;
mod torrent_link;
mod vpn;
mod web_download;

use std::collections::HashMap;
use std::fs::{self, File, TryLockError};
use std::io;
use std::num::{NonZeroU32, NonZeroUsize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use anyhow::Context;
use interprocess::local_socket::tokio::Listener;
use interprocess::local_socket::traits::tokio::Listener as _;
use tokio::sync::Notify;

use crate::config::{Config, MIN_DOWNLOAD_LIMIT_KBPS, MIN_UPLOAD_LIMIT_KBPS};
use crate::gate::scanner::{Patient, Scanner};
use crate::gate::{self, FinishedJob, Gate, HeldReason, JobError, ReleaseError, Verdict};
use crate::safety::allowlist::{FileClass, classify};
use crate::safety::paths::{EntryKind, TorrentEntry, check_paths};
pub use awake::Awake;
use ipc::{
    Check, Cleaned, Client, Connection, Failure, FailureKind, JobStatus, Preview, PreviewFile,
    Progress, Reply, Request, Response, Source,
};
use notify::Notices;
pub use notify::{Notification, Notifier};
use queue::{FileState, Job, JobFile, JobState, NewJob, Queue, QueueError, Reached};
use stall::Activity;
pub use torrent::Network;
pub(crate) use torrent::info_hash;
use torrent::{Line, Metadata, MetadataError, Torrents, parse_magnet};
use vpn::Vpn;
pub use vpn::VpnSources;
pub(crate) use vpn::unusable as unusable_adapter;

/// A preview keeps a person waiting; a job in the queue can be more patient.
const PREVIEW_TIMEOUT: Duration = Duration::from_secs(60);
const FETCH_TIMEOUT: Duration = Duration::from_secs(5 * 60);
/// How long antivirus may take to get ready after logon.
#[cfg(windows)]
const SCAN_PATIENCE: Duration = Duration::from_secs(2 * 60);
#[cfg(windows)]
const IDLE_TIMEOUT: Duration = Duration::from_secs(60);
/// How long a new worker waits for one that is just exiting.
const LOCK_TIMEOUT: Duration = Duration::from_secs(5);

pub struct Options<S> {
    /// Makes the antivirus for one job.
    pub scanner: fn() -> S,
    /// How long a job goes on repeating failed scans.
    pub scan_patience: Duration,
    pub network: Network,
    /// The VPN lock is read from here, never from the `Config` that the worker is given: that may
    /// be older than the lock.
    pub vpn: VpnSources,
    /// Moves one file to the Recycle Bin, or fails and leaves it in place.
    pub trash: fn(&Path) -> io::Result<()>,
    /// Shows the user what happened while they were not looking.
    pub notifier: Notifier,
    /// Holds the PC awake while a download moves, if the setting is on.
    pub awake: Awake,
    /// The worker exits after this long without unfinished jobs and without clients.
    pub idle_timeout: Duration,
    /// The worker's own executable. Once an update replaces it, the worker does not wait for
    /// `idle_timeout`: an open TUI asks often enough to keep an old worker alive for good.
    pub program: PathBuf,
}

/// Connects to the user's worker and starts it if needed.
pub fn connect(config: &Config) -> io::Result<Client> {
    Client::connect_or_start(config, || {
        spawn::detached(&std::env::current_exe()?, &[]).map(|_| ())
    })
}

/// Holds the reason if the last worker failed to start: it has no console to print it on.
fn log_file(config: &Config) -> PathBuf {
    config.state_dir.join("worker.log")
}

/// What the `worker` argument of the binary runs.
#[cfg(windows)]
pub fn main() -> anyhow::Result<()> {
    let config = Config::load()?;
    let log = log_file(&config);
    let options = Options {
        scanner: || gate::defender::Defender,
        scan_patience: SCAN_PATIENCE,
        network: Network::Public,
        vpn: VpnSources::this_pc(),
        trash: delete::move_to_recycle_bin,
        notifier: Notifier::this_pc(),
        awake: Awake::this_pc(),
        idle_timeout: IDLE_TIMEOUT,
        program: std::env::current_exe().context("cannot find the worker's own program")?,
    };
    let result = tokio::runtime::Runtime::new()
        .context("cannot start the async runtime")
        .and_then(|runtime| runtime.block_on(run(config, options)));
    if let Err(e) = &result {
        fs::write(&log, format!("{e:#}\n")).with_context(|| format!("{e:#}; also not logged"))?;
    }
    result
}

#[cfg(not(windows))]
pub fn main() -> anyhow::Result<()> {
    anyhow::bail!("the background worker only runs on Windows so far")
}

/// Serves clients and works through the queue until idle. Returns at once if a worker already runs.
pub async fn run<S: Scanner + 'static>(config: Config, options: Options<S>) -> anyhow::Result<()> {
    let idle_timeout = options.idle_timeout;
    let program = Program::new(options.program.clone());
    let Some((worker, listener, _lock)) = open(config, options).await? else {
        return Ok(());
    };
    worker.resume();
    worker.serve(listener, idle_timeout, &program).await;
    let line = worker.torrents.line();
    line.refuse("the background worker is exiting");
    line.close().await;
    Ok(())
}

/// The executable as it was when the worker started.
struct Program {
    path: PathBuf,
    modified: Option<SystemTime>,
}

impl Program {
    fn new(path: PathBuf) -> Self {
        let modified = modified(&path);
        Self { path, modified }
    }

    /// False while the file is missing: an update may be about to put the new one there.
    fn is_replaced(&self) -> bool {
        modified(&self.path).is_some_and(|now| self.modified.is_some_and(|then| now != then))
    }
}

fn modified(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).and_then(|file| file.modified()).ok()
}

type Opened<S> = (Arc<Worker<S>>, Listener, File);

async fn open<S: Scanner + 'static>(
    config: Config,
    options: Options<S>,
) -> anyhow::Result<Option<Opened<S>>> {
    fs::create_dir_all(&config.state_dir)
        .with_context(|| format!("cannot create {}", config.state_dir.display()))?;
    let Some(lock) = lock_single_instance(&config.state_dir).await? else {
        return Ok(None);
    };
    let queue = Queue::open(&config.state_dir)
        .with_context(|| format!("cannot read the queue in {}", config.state_dir.display()))?;
    let listener = ipc::listen(&config).context("cannot listen for clients")?;
    match fs::remove_file(log_file(&config)) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => {
            return Err(e).context("cannot delete the old log");
        }
        _ => {}
    }
    let (vpn, access) = Vpn::new(options.vpn).await;
    let worker = Arc::new(Worker {
        torrents: Torrents::new(&config, options.network, access),
        vpn,
        leak_service: leak_check::Service::ipify(),
        links: torrent_link::Rules::public(),
        scanner: options.scanner,
        scan_patience: options.scan_patience,
        trash: options.trash,
        notices: Notices::new(options.notifier),
        awake: options.awake,
        keep_awake: AtomicBool::new(config.keep_awake),
        queue: Mutex::new(queue),
        transfers: Mutex::new(HashMap::new()),
        transfer_ended: Notify::new(),
        checks: Mutex::new(HashMap::new()),
        max_active: AtomicUsize::new(config.max_active.get()),
        stall_limit: stall::LIMIT,
        user_changes: tokio::sync::Mutex::new(()),
        selection: tokio::sync::Mutex::new(()),
        config,
    });
    Ok(Some((worker, listener, lock)))
}

/// The lock lasts as long as the returned file is open, so a crash releases it too.
async fn lock_single_instance(state_dir: &Path) -> io::Result<Option<File>> {
    let file = File::create(state_dir.join("worker.lock"))?;
    let deadline = Instant::now() + LOCK_TIMEOUT;
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(Some(file)),
            Err(TryLockError::WouldBlock) if Instant::now() < deadline => {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            Err(TryLockError::WouldBlock) => return Ok(None),
            Err(TryLockError::Error(e)) => return Err(e),
        }
    }
}

/// A job that is being fetched or downloaded right now.
#[derive(Default)]
struct Transfer {
    cancel: Arc<Notify>,
    progress: Option<Progress>,
    activity: Option<Activity>,
}

impl Transfer {
    /// Returns what tells this transfer from a later one of the same job.
    fn stop(&self) -> Arc<Notify> {
        self.cancel.notify_one();
        self.cancel.clone()
    }
}

/// Why a job ended early.
struct Ending {
    state: JobState,
    detail: String,
}

impl Ending {
    fn rejected(reason: impl ToString) -> Self {
        Self {
            state: JobState::Rejected,
            detail: reason.to_string(),
        }
    }

    fn failed(reason: impl ToString) -> Self {
        Self {
            state: JobState::Failed,
            detail: reason.to_string(),
        }
    }
}

impl From<MetadataError> for Ending {
    fn from(error: MetadataError) -> Self {
        match error {
            MetadataError::Unsafe(_) => Self::rejected(error),
            MetadataError::Unavailable(_) => Self::failed(error),
        }
    }
}

impl From<MetadataError> for Failure {
    fn from(error: MetadataError) -> Self {
        let kind = match error {
            MetadataError::Unsafe(_) => FailureKind::Refused,
            MetadataError::Unavailable(_) => FailureKind::Failed,
        };
        Self::new(kind, error)
    }
}

impl From<QueueError> for Failure {
    fn from(error: QueueError) -> Self {
        let kind = match error {
            QueueError::NoSuchJob(_) => FailureKind::NoSuchJob,
            QueueError::Duplicate(_) | QueueError::NotAllowed { .. } | QueueError::Save(_) => {
                FailureKind::Failed
            }
        };
        Self::new(kind, error)
    }
}

struct Worker<S> {
    /// As read at the start. A client can change the limits, `max_active` and `keep_awake` since.
    config: Config,
    max_active: AtomicUsize,
    keep_awake: AtomicBool,
    awake: Awake,
    /// Tests shorten it.
    stall_limit: Duration,
    scanner: fn() -> S,
    scan_patience: Duration,
    trash: fn(&Path) -> io::Result<()>,
    torrents: Torrents,
    vpn: Vpn,
    notices: Notices,
    /// Tests put in a local server.
    leak_service: leak_check::Service,
    links: torrent_link::Rules,
    /// Lock order: `transfers` before `queue` and before the locks in `vpn` and `torrents`.
    queue: Mutex<Queue>,
    transfers: Mutex<HashMap<String, Transfer>>,
    transfer_ended: Notify,
    /// The gate's progress on each job it is checking. Nothing else is locked while this is.
    checks: Mutex<HashMap<String, Check>>,
    /// Held while the user releases, deletes, cleans or sweeps, so no two of them touch the same job
    /// at once.
    user_changes: tokio::sync::Mutex<()>,
    /// Held while a choice of files changes, and from the moment a download is found complete until
    /// its job is `Checking`. So no file can be added to a download that is on its way to the gate.
    selection: tokio::sync::Mutex<()>,
}

/// Every change under these locks is complete before anything can panic.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl<S: Scanner + 'static> Worker<S> {
    async fn serve(
        self: &Arc<Self>,
        listener: Listener,
        idle_timeout: Duration,
        program: &Program,
    ) {
        tokio::select! {
            () = self.serve_clients(listener, idle_timeout, program) => {}
            never = self.watch_network() => match never {},
            never = self.stay_awake() => match never {},
        }
    }

    /// Looks about once a second and tells the holder only what changed. The hold ends with this
    /// future, which drops the sender.
    async fn stay_awake(&self) -> std::convert::Infallible {
        let holder = self.awake.holder();
        let mut held = false;
        let mut tick = tokio::time::interval(Duration::from_secs(1));
        loop {
            tick.tick().await;
            let wanted = self.keep_awake.load(Ordering::Relaxed) && awake::any_moves(&self.list());
            // A holder that is gone holds nothing, and there is nobody else to tell.
            if wanted != held && holder.send(wanted).is_ok() {
                held = wanted;
            }
        }
    }

    /// Returns when the worker should exit.
    async fn serve_clients(
        self: &Arc<Self>,
        listener: Listener,
        idle_timeout: Duration,
        program: &Program,
    ) {
        // Every client task holds a clone, so the count tells how many are connected.
        let clients = Arc::new(());
        let mut tick = tokio::time::interval((idle_timeout / 4).min(Duration::from_secs(1)));
        let mut busy_until = Instant::now();
        loop {
            tokio::select! {
                accepted = listener.accept() => match accepted {
                    Ok(stream) => {
                        let connection = Connection::new(stream);
                        tokio::spawn(self.clone().converse(connection, clients.clone()));
                    }
                    // The client is gone again. Pause, in case the error is permanent.
                    Err(_) => tokio::time::sleep(Duration::from_millis(100)).await,
                },
                _ = tick.tick() => {}
            }
            let unfinished = || lock(&self.queue).jobs().iter().any(Job::needs_worker);
            if Arc::strong_count(&clients) > 1 || unfinished() {
                busy_until = Instant::now();
            } else if busy_until.elapsed() >= idle_timeout || program.is_replaced() {
                return;
            }
        }
    }

    async fn converse(self: Arc<Self>, mut connection: Connection, _connected: Arc<()>) {
        loop {
            let received = ipc::receive(&mut connection).await;
            // After a broken message nobody knows where the next one starts.
            let broken = received.is_err();
            let reply = match received {
                Ok(Some(request)) => {
                    let problem = match &request {
                        Request::Ping
                        | Request::List
                        | Request::Clean
                        | Request::Sweep
                        | Request::SetLimits { .. }
                        | Request::SetDownloadOptions { .. }
                        | Request::Network
                        | Request::SetVpnLock { .. }
                        | Request::LeakCheck
                        | Request::PreviewWeb { .. }
                        | Request::AddWeb { .. } => panic::FAILED_ON_REQUEST,
                        _ => panic::FAILED_ON_TORRENT,
                    };
                    panic::contain(self.answer(request))
                        .await
                        .unwrap_or_else(|_| Err(Failure::new(FailureKind::Failed, problem)))
                }
                Ok(None) => return,
                Err(e) => Err(invalid(e)),
            };
            if ipc::reply(&mut connection, &reply).await.is_err() || broken {
                return;
            }
        }
    }

    async fn answer(self: &Arc<Self>, request: Request) -> Reply {
        match request {
            Request::Ping => Ok(Response::Pong),
            Request::Preview { source } => self.preview(source).await.map(Response::Preview),
            Request::Add {
                source,
                files,
                origin,
            } => self
                .add(source, files, origin)
                .map(|id| Response::Added { id }),
            Request::List => Ok(Response::Jobs(self.list())),
            Request::Cancel { id } => self.cancel(&id).await.map(|()| Response::Cancelled),
            Request::Pause { id } => self.pause(&id).await.map(|()| Response::Paused),
            Request::Resume { id } => self.resume_job(&id).map(|()| Response::Resumed),
            Request::Files { id } => self.files(&id),
            Request::Select { id, files } => {
                self.select(&id, files).await.map(|()| Response::Selected)
            }
            Request::Release { id, file } => self
                .release(id, file)
                .await
                .map(|path| Response::Released { path }),
            Request::Delete {
                id,
                downloads,
                torrent,
            } => self.delete(id, downloads, torrent).await,
            Request::DeleteHeld { id, file } => self.delete_held(id, file).await,
            Request::Clean => self.clean().await.map(Response::Cleaned),
            Request::Sweep => self.sweep().await.map(Response::Swept),
            Request::SetLimits {
                upload_limit_kbps,
                max_active,
            } => self
                .set_limits(upload_limit_kbps, max_active)
                .map(|()| Response::LimitsSet),
            Request::SetDownloadOptions {
                download_limit_kbps,
                keep_awake,
            } => self
                .set_download_options(download_limit_kbps, keep_awake)
                .map(|()| Response::DownloadOptionsSet),
            Request::Network => Ok(Response::Network(self.network())),
            Request::SetVpnLock { adapter } => {
                self.set_vpn_lock(adapter).await.map(Response::Network)
            }
            Request::LeakCheck => Ok(Response::LeakCheck(self.check_leak().await)),
            Request::FetchTorrent { url } => self.fetch_torrent(&url).await.map(Response::Torrent),
            Request::HashHeld { id, file } => self.hash_held(id, file).await.map(Response::Hash),
            Request::PreviewWeb { url } => self.preview_web(&url).await.map(Response::WebPreview),
            Request::AddWeb {
                url,
                name,
                size,
                sha256,
            } => self
                .add_web(&url, name, size, sha256)
                .map(|id| Response::Added { id }),
        }
    }

    async fn preview(&self, source: Source) -> Result<Preview, Failure> {
        let metadata = match source {
            Source::Torrent(torrent) => parse_added(torrent)??,
            Source::Magnet(link) => {
                parse_magnet(&link).map_err(invalid)?;
                let line = self.torrents.line();
                self.fetch(&line, &link, PREVIEW_TIMEOUT).await?
            }
        };
        self.describe(metadata)
    }

    fn describe(&self, metadata: Metadata) -> Result<Preview, Failure> {
        let safe = check_paths(&metadata.name, &metadata.entries)
            .map_err(|rejection| Failure::new(FailureKind::Refused, rejection))?;
        let files = safe
            .entries()
            .iter()
            .zip(&metadata.sizes)
            .enumerate()
            .filter(|(_, (entry, _))| entry.kind == EntryKind::File)
            .map(|(index, (entry, &size))| PreviewFile {
                index,
                path: entry.path.clone(),
                size,
                allowlisted: entry.path.last().is_some_and(|name| {
                    classify(name, &self.config.allowlist) == FileClass::Allowlisted
                }),
            })
            .collect();
        Ok(Preview {
            name: metadata.name,
            info_hash: metadata.info_hash,
            files,
        })
    }

    async fn fetch(
        &self,
        line: &Line,
        magnet: &str,
        timeout: Duration,
    ) -> Result<Metadata, MetadataError> {
        tokio::time::timeout(timeout, line.fetch(magnet))
            .await
            .unwrap_or_else(|_| {
                Err(MetadataError::Unavailable(format!(
                    "no peer sent the torrent's file list within {} s",
                    timeout.as_secs()
                )))
            })
    }

    fn add(
        self: &Arc<Self>,
        source: Source,
        requested: Option<Vec<usize>>,
        origin: Option<PathBuf>,
    ) -> Result<String, Failure> {
        if requested.as_ref().is_some_and(Vec::is_empty) {
            return Err(invalid("no files picked"));
        }
        // The worker has another working directory than the client.
        if origin.as_ref().is_some_and(|path| !path.is_absolute()) {
            return Err(invalid("the path of the .torrent file is not absolute"));
        }
        let new = match source {
            Source::Magnet(_) if origin.is_some() => {
                return Err(invalid("a magnet link comes from no .torrent file"));
            }
            Source::Magnet(link) => {
                let (info_hash, name) = parse_magnet(&link).map_err(invalid)?;
                NewJob {
                    name,
                    info_hash,
                    magnet: Some(link),
                    torrent: None,
                    origin: None,
                    requested,
                }
            }
            Source::Torrent(torrent) => {
                // An unsafe torrent still becomes a job, so its rejection shows up in the queue.
                let (info_hash, name) = match parse_added(torrent.clone())? {
                    Ok(metadata) => (metadata.info_hash, Some(metadata.name)),
                    Err(_) => (torrent::info_hash(&torrent).map_err(invalid)?, None),
                };
                NewJob {
                    name,
                    info_hash,
                    magnet: None,
                    torrent: Some(torrent),
                    origin,
                    requested,
                }
            }
        };
        let id = lock(&self.queue).add(new, |id| {
            // Unreadable counts as taken.
            self.job_dir(id).try_exists().unwrap_or(true)
        })?;
        self.start_transfers();
        Ok(id)
    }

    fn list(&self) -> Vec<JobStatus> {
        let transfers = lock(&self.transfers);
        let line = self.torrents.line();
        let max_active = self.max_active.load(Ordering::Relaxed);
        let status = |job: &Job| {
            let queued = job.state == JobState::Queued;
            let transfer = transfers.get(&job.id);
            let no_slot = queued && transfer.is_none() && transfers.len() >= max_active;
            // A job that is being checked or has ended can still have its transfer for a moment.
            let moving = matches!(job.state, JobState::Fetching | JobState::Downloading);
            let activity = transfer.filter(|_| moving).and_then(|t| t.activity);
            let conditions = stall::Conditions {
                paused: job.paused,
                held: line.held().filter(|_| queued),
                no_slot: no_slot.then_some(max_active),
                activity,
            };
            let (cause, waiting) = stall::reason(&conditions, self.stall_limit).unzip();
            JobStatus {
                job: job.without_link(),
                progress: transfer.and_then(|t| t.progress),
                waiting,
                cause,
                peers: match activity {
                    Some(Activity::Online { peers, .. }) => Some(peers.live),
                    _ => None,
                },
                check: lock(&self.checks).get(&job.id).cloned(),
            }
        };
        lock(&self.queue).jobs().iter().map(status).collect()
    }

    /// Returns once the download has stopped. Its data stays until the user cleans.
    async fn cancel(&self, id: &str) -> Result<(), Failure> {
        lock(&self.queue).change(id, |job| job.state = JobState::Cancelled)?;
        self.end_transfer(id).await;
        Ok(())
    }

    /// Stops the transfer of a job that has ended already, and waits until it is gone.
    async fn end_transfer(&self, id: &str) {
        let stopping = lock(&self.transfers).get(id).map(Transfer::stop);
        if let Some(stopping) = stopping {
            self.transfer_gone(id, &stopping).await;
        }
    }

    /// Waits for this one transfer only: a resumed job may already have the next one.
    async fn transfer_gone(&self, id: &str, stopping: &Arc<Notify>) {
        loop {
            let ended = self.transfer_ended.notified();
            let current = lock(&self.transfers).get(id).map(|t| t.cancel.clone());
            if current.is_none_or(|current| !Arc::ptr_eq(&current, stopping)) {
                return;
            }
            ended.await;
        }
    }

    async fn release(self: &Arc<Self>, id: String, file: usize) -> Result<PathBuf, Failure> {
        let _exclusive = self.user_changes.lock().await;
        let worker = self.clone();
        // Moving to another volume copies the whole file.
        tokio::task::spawn_blocking(move || worker.release_blocking(&id, file))
            .await
            .map_err(|e| Failure::new(FailureKind::Failed, e))?
    }

    fn release_blocking(&self, id: &str, file: usize) -> Result<PathBuf, Failure> {
        let failed = |problem: String| Failure::new(FailureKind::Failed, problem);
        let job = lock(&self.queue).get(id)?.clone();
        let state = job.files.iter().find(|f| f.index == file).map(|f| &f.state);
        let Some(FileState::Held { reason, .. }) = state else {
            return Err(invalid(format!("job {id} holds no file {file}")));
        };
        if job.state != JobState::Held {
            return Err(failed(format!("job {id} is still {}", job.state)));
        }
        let (name, entries) = self.contents(id).map_err(|e| failed(e.detail))?;
        let files_dir = self.files_dir(id);
        let finished = FinishedJob {
            dir: &files_dir,
            torrent_name: &name,
            entries: &entries,
        };
        let path = gate::release(&finished, file, *reason, &self.config.output_dir).map_err(
            |e| match e {
                ReleaseError::Refused(_) | ReleaseError::Job(_) => {
                    Failure::new(FailureKind::Refused, e)
                }
                ReleaseError::Move(_) => Failure::new(FailureKind::Failed, e),
            },
        )?;
        let is_held = |f: &JobFile| matches!(f.state, FileState::Held { .. });
        let last = job.files.iter().filter(|f| is_held(f)).count() == 1;
        let leftovers = if last {
            remove_folder(&self.job_dir(id)).err()
        } else {
            None
        };
        lock(&self.queue).change(id, |job| {
            if let Some(released) = job.files.iter_mut().find(|f| f.index == file) {
                released.state = FileState::Released { path: path.clone() };
            }
            if last {
                job.state = JobState::Done;
                job.detail = leftovers.map(leftovers_message);
            }
        })?;
        Ok(path)
    }

    async fn clean(self: &Arc<Self>) -> Result<Cleaned, Failure> {
        let _exclusive = self.user_changes.lock().await;
        let worker = self.clone();
        tokio::task::spawn_blocking(move || worker.clean_blocking())
            .await
            .map_err(|e| Failure::new(FailureKind::Failed, e))
    }

    fn clean_blocking(&self) -> Cleaned {
        let ended: Vec<String> = {
            // A cancelled job can still be closing its files.
            let transfers = lock(&self.transfers);
            lock(&self.queue)
                .jobs()
                .iter()
                .filter(|job| job.state.is_final() && !transfers.contains_key(&job.id))
                .map(|job| job.id.clone())
                .collect()
        };
        let mut cleaned = Cleaned {
            ids: Vec::new(),
            problems: Vec::new(),
        };
        for id in ended {
            match self.remove_job(&id) {
                Ok(()) => cleaned.ids.push(id),
                Err(QueueError::Save(e)) => cleaned.problems.push(format!("job {id}: {e}")),
                Err(e) => cleaned.problems.push(e.to_string()),
            }
        }
        cleaned
    }

    /// Deletes an ended job and what is left of it in quarantine.
    fn remove_job(&self, id: &str) -> Result<(), QueueError> {
        remove_folder(&self.job_dir(id)).map_err(QueueError::Save)?;
        lock(&self.queue).remove(id)
    }

    /// Continues after a restart. Jobs being checked are complete, so they go straight to the gate.
    fn resume(self: &Arc<Self>) {
        let complete: Vec<String> = lock(&self.queue)
            .jobs()
            .iter()
            .filter(|job| job.state == JobState::Checking)
            .map(|job| job.id.clone())
            .collect();
        for id in complete {
            tokio::spawn(self.clone().check(id));
        }
        self.start_transfers();
    }

    /// Takes effect at once. A lower `max_active` stops nothing, it only delays the next job.
    fn set_limits(
        self: &Arc<Self>,
        upload_limit_kbps: NonZeroU32,
        max_active: NonZeroUsize,
    ) -> Result<(), Failure> {
        if upload_limit_kbps.get() < MIN_UPLOAD_LIMIT_KBPS {
            return Err(invalid(format!(
                "the upload limit must be at least {MIN_UPLOAD_LIMIT_KBPS} KiB/s"
            )));
        }
        self.torrents.set_upload_limit(upload_limit_kbps);
        self.max_active.store(max_active.get(), Ordering::Relaxed);
        self.start_transfers();
        Ok(())
    }

    /// Takes effect at once, also for running downloads.
    fn set_download_options(
        &self,
        download_limit_kbps: Option<NonZeroU32>,
        keep_awake: bool,
    ) -> Result<(), Failure> {
        if download_limit_kbps.is_some_and(|limit| limit.get() < MIN_DOWNLOAD_LIMIT_KBPS) {
            return Err(invalid(format!(
                "the download limit must be at least {MIN_DOWNLOAD_LIMIT_KBPS} KiB/s"
            )));
        }
        self.torrents.set_download_limit(download_limit_kbps);
        self.keep_awake.store(keep_awake, Ordering::Relaxed);
        Ok(())
    }

    /// Starts queued jobs that are not paused, oldest first, while there is room and a network to use.
    fn start_transfers(self: &Arc<Self>) {
        let mut transfers = lock(&self.transfers);
        let line = self.torrents.line();
        if line.held().is_some() {
            return;
        }
        let queue = lock(&self.queue);
        for job in queue.jobs() {
            if transfers.len() >= self.max_active.load(Ordering::Relaxed) {
                return;
            }
            let is_ready = job.state == JobState::Queued && job.paused.is_none();
            if is_ready && !transfers.contains_key(&job.id) {
                let transfer = Transfer::default();
                let cancel = transfer.cancel.clone();
                transfers.insert(job.id.clone(), transfer);
                tokio::spawn(self.clone().transfer(job.clone(), line.clone(), cancel));
            }
        }
    }

    /// Takes one job from the queue to the gate, or back in line if it is paused or the network is
    /// lost.
    async fn transfer(self: Arc<Self>, job: Job, line: Arc<Line>, cancel: Arc<Notify>) {
        let panicked = if job.web.is_some() {
            panic::FAILED_ON_REQUEST
        } else {
            panic::FAILED_ON_TORRENT
        };
        let mut stopped = false;
        let mut result = tokio::select! {
            // First, so that a download that is complete already does not go back in line.
            biased;
            result = panic::contain(self.download(&line, &job)) => {
                result.unwrap_or_else(|_| Err(Ending::failed(panicked)))
            }
            // Never `Ok`: the download is incomplete and must not reach the gate.
            () = cancel.notified() => {
                stopped = true;
                Err(Ending::failed("the download was stopped"))
            }
            () = line.refused() => Err(Ending::failed("the network is gone")),
        };
        // Before anything else: the gate needs files that nobody writes to, and nothing may seed. A
        // web download has let go of its file already, and is no torrent of the session.
        let stopping = async {
            match job.web {
                Some(_) => Ok(()),
                None => line.stop(&job.info_hash).await,
            }
        };
        match panic::contain(stopping).await {
            Ok(Ok(())) => {}
            Ok(Err(e)) => {
                stopped = false;
                result = Err(Ending::failed(format!("the download did not stop: {e:#}")));
            }
            Err(_) => {
                stopped = false;
                result = Err(Ending::failed(panic::FAILED_ON_TORRENT));
            }
        }
        let complete = result.is_ok();
        let failed = matches!(&result, Err(ending) if ending.state == JobState::Failed);
        // A cancelled job stays `Cancelled`: the queue refuses to put it back in line.
        let waits = stopped
            || (failed
                && (self.pause_if_disk_full(&job.id, &result)
                    || self.has_lost_network(&line).await));
        // Its session must be gone once no transfer is left.
        drop(line);
        let changed = match result {
            Ok(selection) => {
                let changed = self.advance(&job.id, |job| job.state = JobState::Checking);
                drop(selection);
                changed
            }
            Err(_) if waits => self.back_in_line(&job.id),
            Err(ending) => self.end(&job.id, ending.state, Some(ending.detail)),
        };
        lock(&self.transfers).remove(&job.id);
        self.transfer_ended.notify_waiters();
        self.start_transfers();
        if complete && changed {
            self.clone().check(job.id).await;
        }
    }

    /// Puts an unfinished job back in line, with the numbers its transfer reported last.
    fn back_in_line(&self, id: &str) -> bool {
        let progress = lock(&self.transfers).get(id).and_then(|t| t.progress);
        let reached = progress.map(|progress| Reached {
            done_bytes: progress.done_bytes,
            total_bytes: progress.total_bytes,
        });
        self.advance(id, |job| {
            job.state = JobState::Queued;
            job.detail = None;
            job.reached = reached.or(job.reached);
        })
    }

    /// Returns with the choice of files locked, see [`Line::download`].
    async fn download(
        &self,
        line: &Line,
        job: &Job,
    ) -> Result<tokio::sync::MutexGuard<'_, ()>, Ending> {
        if let Some(web) = &job.web {
            return self.download_web(line, job, web).await;
        }
        let id = job.id.as_str();
        // A failed change means the job was cancelled or cannot be saved; either way it has ended.
        let ended = || Ending::failed("the job has already ended");
        if !self.advance(id, |job| job.state = JobState::Fetching) {
            return Err(ended());
        }
        let metadata = match (self.saved_torrent(id)?, &job.magnet) {
            (Some(torrent), _) => Metadata::parse(torrent)?,
            (None, Some(magnet)) => {
                self.report(id, None, Activity::FetchingFileList);
                let metadata = self.fetch(line, magnet, FETCH_TIMEOUT).await?;
                lock(&self.queue)
                    .save_torrent(id, &metadata.torrent)
                    .map_err(Ending::failed)?;
                metadata
            }
            (None, None) => return Err(Ending::failed("the job's .torrent file is gone")),
        };
        let safe = check_paths(&metadata.name, &metadata.entries).map_err(Ending::rejected)?;
        // Read again: the user may have changed it after `job` was copied, until it was `Fetching`.
        let requested = lock(&self.queue)
            .get(id)
            .map_err(Ending::failed)?
            .requested
            .clone();
        let selected = selection::wanted(requested, safe, &self.config.allowlist);
        if selected.is_empty() {
            return Err(Ending::rejected("no file in it is on the allowlist"));
        }
        let files =
            selection::job_files(&selected, safe, &metadata.sizes).map_err(Ending::failed)?;

        let folder = self.files_dir(id);
        self.prepare_folder(&folder, files.iter().map(|file| file.size))
            .map_err(Ending::failed)?;
        let started = self.advance(id, |job| {
            job.name = Some(metadata.name.clone());
            job.files = files;
            job.state = JobState::Downloading;
        });
        if !started {
            return Err(ended());
        }
        line.download(
            &metadata,
            selected,
            &folder,
            &self.selection,
            |progress, activity| self.report(id, progress, activity),
        )
        .await
        .map_err(|e| Ending::failed(format!("{e:#}")))
    }

    /// Keeps what a running transfer says about itself, for `list`.
    fn report(&self, id: &str, progress: Option<Progress>, activity: Activity) {
        if let Some(transfer) = lock(&self.transfers).get_mut(id) {
            transfer.progress = progress.or(transfer.progress);
            transfer.activity = Some(activity);
        }
    }

    /// A folder that exists belongs to an interrupted download, which has claimed its space already.
    fn prepare_folder(
        &self,
        folder: &Path,
        sizes: impl Iterator<Item = u64>,
    ) -> anyhow::Result<()> {
        if folder.try_exists()? {
            return Ok(());
        }
        self.check_space(sizes)?;
        fs::create_dir_all(folder).context("cannot create the job's folder")
    }

    fn check_space(&self, sizes: impl Iterator<Item = u64>) -> anyhow::Result<()> {
        let quarantine = &self.config.quarantine_dir;
        fs::create_dir_all(quarantine)
            .with_context(|| format!("cannot create {}", quarantine.display()))?;
        let needed = sizes.fold(0, u64::saturating_add);
        let free =
            crate::disk::free_space(quarantine).context("cannot read the free disk space")?;
        if needed > free {
            anyhow::bail!("not enough disk space: {needed} bytes needed, {free} free");
        }
        Ok(())
    }

    /// Runs the gate on a stopped, complete download.
    async fn check(self: Arc<Self>, id: String) {
        let worker = self.clone();
        let job_id = id.clone();
        let result = tokio::task::spawn_blocking(move || worker.check_blocking(&job_id)).await;
        // Here, so that it goes also after an error or a panic.
        lock(&self.checks).remove(&id);
        let (state, detail) = match result {
            Ok(Ok(ending)) => ending,
            Ok(Err(ending)) => (ending.state, Some(ending.detail)),
            Err(e) => (JobState::Failed, Some(format!("the checks crashed: {e}"))),
        };
        self.end(&id, state, detail);
    }

    fn check_blocking(&self, id: &str) -> Result<(JobState, Option<String>), Ending> {
        let (name, entries) = self.contents(id)?;
        check_paths(&name, &entries).map_err(Ending::rejected)?;
        let files_dir = self.files_dir(id);
        let finished = FinishedJob {
            dir: &files_dir,
            torrent_name: &name,
            entries: &entries,
        };
        let scanner = Patient::new((self.scanner)(), self.scan_patience);
        let mut gate = Gate::new(&self.config, scanner)
            .map_err(|e| Ending::failed(format!("cannot load the file type model: {e}")))?;
        let files = lock(&self.queue)
            .get(id)
            .map_err(Ending::failed)?
            .files
            .clone();
        let mut held = Vec::new();
        for file in files {
            // One file at a time, so a restart repeats only the check that was interrupted.
            let state = if file.state == FileState::Pending {
                lock(&self.checks).insert(id.to_owned(), Check::new(file.index));
                let report = |event| {
                    if let Some(check) = lock(&self.checks).get_mut(id) {
                        check.record(event);
                    }
                };
                let verdicts =
                    gate.process(&finished, &[file.index], report)
                        .map_err(|e| match e {
                            JobError::Unsafe(_) => Ending::rejected(e),
                            JobError::NoSuchFile(_) => Ending::failed(e),
                        })?;
                let state = verdicts.into_iter().next().map_or_else(
                    || FileState::Held {
                        reason: HeldReason::Unscanned,
                        detail: "the gate gave no verdict".to_owned(),
                    },
                    |verdict| match verdict {
                        Verdict::Clean(path) => FileState::Clean { path },
                        Verdict::Held(held) => FileState::Held {
                            reason: held.reason,
                            detail: held.detail,
                        },
                    },
                );
                lock(&self.queue)
                    .change(id, |job| {
                        if let Some(f) = job.files.iter_mut().find(|f| f.index == file.index) {
                            f.state = state.clone();
                        }
                    })
                    .map_err(Ending::failed)?;
                state
            } else {
                file.state
            };
            if matches!(state, FileState::Held { .. }) {
                held.push(file.index);
            }
        }
        let (state, leftovers) = if held.is_empty() {
            (JobState::Done, remove_folder(&self.job_dir(id)))
        } else {
            (JobState::Held, remove_all_but(&finished, &held))
        };
        Ok((state, leftovers.err().map(leftovers_message)))
    }

    /// Saves a change to a running job. If it returns false the job must not go on: it was
    /// cancelled meanwhile, or the change could not be saved.
    fn advance(&self, id: &str, edit: impl FnOnce(&mut Job)) -> bool {
        let (changed, was, job) = {
            let mut queue = lock(&self.queue);
            let was = queue.get(id).ok().cloned();
            let changed = match queue.change(id, edit) {
                Ok(()) => true,
                Err(e @ QueueError::Save(_)) => {
                    queue.fail_unsaved(id, &e);
                    false
                }
                Err(_) => false,
            };
            (changed, was, queue.get(id).ok().cloned())
        };
        if let (Some(was), Some(job)) = (was, job) {
            self.announce(&was, &job);
        }
        changed
    }

    fn end(&self, id: &str, state: JobState, detail: Option<String>) -> bool {
        self.advance(id, |job| {
            job.state = state;
            job.detail = detail;
        })
    }

    fn saved_torrent(&self, id: &str) -> Result<Option<Vec<u8>>, Ending> {
        lock(&self.queue)
            .torrent(id)
            .map_err(|e| Ending::failed(format!("cannot read the job's .torrent file: {e}")))
    }

    /// Name and whole file list of a download. A handoff's come from the queue, never again from its
    /// manifest: that is gone once the job's folder is deleted. So do those of a web download.
    fn contents(&self, id: &str) -> Result<(String, Vec<TorrentEntry>), Ending> {
        let job = lock(&self.queue).get(id).map_err(Ending::failed)?.clone();
        if job.imported || job.web.is_some() {
            // `index` is a file's place in this list, also after an earlier one was deleted.
            let places = job
                .files
                .iter()
                .map(|file| file.index + 1)
                .max()
                .unwrap_or(0);
            let deleted = TorrentEntry {
                path: vec!["deleted".to_owned()],
                kind: EntryKind::Padding,
            };
            let mut entries = vec![deleted; places];
            for file in job.files {
                entries[file.index] = TorrentEntry {
                    path: file.path,
                    kind: EntryKind::File,
                };
            }
            return Ok((job.name.unwrap_or_default(), entries));
        }
        let torrent = self
            .saved_torrent(id)?
            .ok_or_else(|| Ending::failed("the job's .torrent file is gone"))?;
        let metadata = Metadata::parse(torrent)?;
        Ok((metadata.name, metadata.entries))
    }

    fn job_dir(&self, id: &str) -> PathBuf {
        self.config.quarantine_dir.join(id)
    }

    /// The folder the torrent's paths are relative to.
    fn files_dir(&self, id: &str) -> PathBuf {
        self.job_dir(id).join("files")
    }
}

fn invalid(problem: impl ToString) -> Failure {
    Failure::new(FailureKind::Invalid, problem)
}

/// The outer error is for bytes that are no torrent at all, the inner one for an unsafe torrent.
fn parse_added(torrent: Vec<u8>) -> Result<Result<Metadata, MetadataError>, Failure> {
    if torrent.len() > ipc::MAX_TORRENT_BYTES {
        return Err(invalid(".torrent file is too large"));
    }
    match Metadata::parse(torrent) {
        Err(e @ MetadataError::Unavailable(_)) => Err(invalid(e)),
        parsed => Ok(parsed),
    }
}

#[allow(
    clippy::disallowed_methods,
    reason = "only called with the quarantine folder of a job in the queue, and a link is removed without what it points to"
)]
fn remove_folder(folder: &Path) -> io::Result<()> {
    match fs::remove_dir_all(folder) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Deletes what librqbit wrote besides the held files: fragments of files the user did not pick, and
/// folders that are empty now.
fn remove_all_but(job: &FinishedJob<'_>, held: &[usize]) -> io::Result<()> {
    let mut folders = Vec::new();
    for (index, entry) in job.entries.iter().enumerate() {
        let path: PathBuf = job
            .dir
            .iter()
            .chain(entry.path.iter().map(AsRef::as_ref))
            .collect();
        folders.extend(
            path.ancestors()
                .skip(1)
                .take(entry.path.len() - 1)
                .map(Path::to_owned),
        );
        if entry.kind == EntryKind::File && !held.contains(&index) {
            match fs::remove_file(&path) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                _ => {}
            }
        }
    }
    remove_empty_folders(folders)
}

/// Folders that are gone or still hold something are fine.
fn remove_empty_folders(mut folders: Vec<PathBuf>) -> io::Result<()> {
    // Longest first, so a folder comes after everything inside it.
    folders.sort_unstable_by_key(|folder| std::cmp::Reverse(folder.as_os_str().len()));
    folders.dedup();
    for folder in folders {
        match fs::remove_dir(&folder) {
            Err(e)
                if !matches!(
                    e.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::DirectoryNotEmpty
                ) =>
            {
                return Err(e);
            }
            _ => {}
        }
    }
    Ok(())
}

fn leftovers_message(error: io::Error) -> String {
    format!("some leftovers are still in quarantine, clean up to retry: {error}")
}

#[cfg(test)]
mod tests;
