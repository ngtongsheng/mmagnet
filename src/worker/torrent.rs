//! The BitTorrent side: file lists and downloads through one librqbit session. A torrent leaves the
//! session as soon as it is complete, so nothing is ever seeded.

use std::collections::HashSet;
use std::fmt;
use std::net::SocketAddr;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use anyhow::{Context, bail};
use librqbit::api::TorrentIdOrHash;
use librqbit::dht::{DhtPersistenceConfig, Id20};
use librqbit::limits::LimitsConfig;
use librqbit::{
    AddTorrent, AddTorrentOptions, AddTorrentResponse, DhtSessionConfig, Magnet, ManagedTorrent,
    OutboundPolicy, Session, SessionOptions, ValidatedTorrentMetaV1Info, torrent_from_bytes,
};
use librqbit_core::torrent_metainfo::{MAX_FILES, torrent_outline};
use tokio::sync::{Mutex, MutexGuard, OnceCell};
use tokio::time::MissedTickBehavior;
use tokio_util::sync::CancellationToken;

use super::ipc::Progress;
use super::pause::is_disk_full;
use super::route::{Route, reachable};
use super::stall::{Activity, Peers};
use super::{http, lock};
use crate::config::Config;
use crate::safety::addresses::{AddressRule, allows, is_public};
use crate::safety::paths::{EntryKind, TorrentEntry};

const KIBIBYTE: NonZeroU32 = NonZeroU32::new(1024).unwrap();
pub(super) const PROGRESS_INTERVAL: Duration = Duration::from_millis(500);
/// How much of another download goes through the limit at once. No more than the lowest limit lets
/// through in a second, or it would never pass.
const LIMITED_PIECE: usize = 16 << 10;

/// Where peers come from.
#[derive(Debug, Clone)]
pub enum Network {
    /// DHT and the torrent's trackers, at public addresses only.
    Public,
    /// These addresses only: no DHT, no trackers. For tests.
    Peers(Vec<SocketAddr>),
    /// Panics as soon as it is asked for peers.
    #[cfg(test)]
    Broken,
}

#[derive(Debug)]
pub enum MetadataError {
    /// The file list breaks a rule. Names in the message are escaped.
    Unsafe(String),
    /// Not a torrent, or nobody sent its metadata.
    Unavailable(String),
}

impl fmt::Display for MetadataError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsafe(problem) | Self::Unavailable(problem) => f.write_str(problem),
        }
    }
}

/// What a torrent says about itself. The names in it are not checked yet.
#[derive(Debug, Clone)]
pub struct Metadata {
    pub info_hash: String,
    pub name: String,
    pub entries: Vec<TorrentEntry>,
    /// Same order as `entries`.
    pub sizes: Vec<u64>,
    /// Contents of the .torrent file.
    pub torrent: Vec<u8>,
    /// Peers seen while fetching the metadata.
    peers: Vec<SocketAddr>,
}

impl Metadata {
    pub fn parse(torrent: Vec<u8>) -> Result<Self, MetadataError> {
        let invalid = |e| MetadataError::Unavailable(format!("not a valid .torrent file: {e}"));
        // Before the whole file list is built in memory.
        if torrent_outline(&torrent).map_err(invalid)?.file_count > MAX_FILES {
            let problem = librqbit_core::Error::BadTorrentTooManyFiles;
            return Err(MetadataError::Unsafe(problem.to_string()));
        }
        let parsed = torrent_from_bytes(&torrent).map_err(invalid)?;
        let info_hash = parsed.info_hash;
        let info = parsed
            .info
            .data
            .validate()
            .map_err(|e| MetadataError::Unsafe(e.to_string()))?;
        let (name, entries, sizes) = describe(&info, info_hash);
        Ok(Self {
            info_hash: info_hash.as_string(),
            name,
            entries,
            sizes,
            torrent,
            peers: Vec::new(),
        })
    }
}

fn bytes_per_second(kibibytes: NonZeroU32) -> NonZeroU32 {
    kibibytes.saturating_mul(KIBIBYTE)
}

/// Works for unsafe torrents too.
pub fn info_hash(torrent: &[u8]) -> anyhow::Result<String> {
    let outline = torrent_outline(torrent).context("not a valid .torrent file")?;
    Ok(outline.info_hash.as_string())
}

fn describe<B: AsRef<[u8]>>(
    info: &ValidatedTorrentMetaV1Info<B>,
    info_hash: Id20,
) -> (String, Vec<TorrentEntry>, Vec<u64>) {
    let name = info
        .name_or_else(|| format!("torrent-{}", info_hash.as_string()))
        .into_owned();
    let (entries, sizes) = info
        .iter_file_details()
        .map(|file| {
            let attributes = file.attrs();
            // Symlink first: an entry that is also marked as padding must not hide it.
            let kind = if attributes.symlink || file.symlink_path.is_some() {
                EntryKind::Symlink
            } else if attributes.padding {
                EntryKind::Padding
            } else {
                EntryKind::File
            };
            let path = file.filename.to_vec();
            (TorrentEntry { path, kind }, file.len)
        })
        .unzip();
    (name, entries, sizes)
}

/// Info hash and display name of a magnet link. Refuses anything else, because librqbit would also
/// download http links.
pub fn parse_magnet(link: &str) -> anyhow::Result<(String, Option<String>)> {
    if !link.starts_with("magnet:") {
        bail!("not a magnet link");
    }
    let magnet = Magnet::parse(link).context("not a valid magnet link")?;
    let info_hash = magnet
        .as_id20()
        .context("the magnet link has no BitTorrent v1 hash (btih)")?;
    Ok((info_hash.as_string(), magnet.name))
}

/// Makes a session contact only addresses that `rule` allows: peers, DHT nodes, trackers and web
/// seeds. With a `route`, the session also uses only its adapter, for names too, and no address of
/// an IP family that the adapter lacks.
pub(super) fn guard_on(
    options: SessionOptions,
    rule: AddressRule,
    route: Option<&Route>,
) -> anyhow::Result<SessionOptions> {
    let sources = route.map(Route::sources);
    let udp = reachable(rule, sources);
    let http = reachable(rule, sources.map(|sources| sources.for_http()));
    let mut options = SessionOptions {
        // Asked before every connection to a peer and every UDP packet.
        outbound_policy: Some(OutboundPolicy::new(move |address| {
            allows(rule, address) && udp(address.ip())
        })),
        url_filter: Some(Arc::new(move |url| match url.scheme() {
            "udp" => http::permits(url, udp),
            "http" | "https" => http::permits(url, http),
            _ => false,
        })),
        http_client: Some(http::client(rule, route)?),
        ..options
    };
    if let Some(route) = route {
        options.bind_device = Some(route.device().clone());
        options.name_lookup = Some(route.names().clone());
    }
    Ok(options)
}

/// What a session may use: the route of a lock, or without one any adapter. The error says why it
/// may use nothing.
pub(super) type Access = Result<Option<Route>, String>;

/// The same for every session of this worker.
struct Settings {
    network: Network,
    /// Bytes per second.
    upload_limit: std::sync::Mutex<NonZeroU32>,
    /// Bytes per second; `None` is no limit.
    download_limit: std::sync::Mutex<Option<NonZeroU32>>,
    quarantine_dir: PathBuf,
    state_dir: PathBuf,
    /// Tests put in what librqbit reports after a failed write.
    #[cfg(test)]
    write_error: std::sync::Mutex<Option<String>>,
}

impl Settings {
    fn apply_limits(&self, session: &Session) {
        // Held while the session is told, so an older value never lands after a newer one.
        let limit = lock(&self.upload_limit);
        // librqbit lets a second's worth out at once after every change, also to the same value.
        if session.ratelimits.get_upload_bps() != Some(*limit) {
            session.ratelimits.set_upload_bps(Some(*limit));
        }
        let limit = lock(&self.download_limit);
        if session.ratelimits.get_download_bps() != *limit {
            session.ratelimits.set_download_bps(*limit);
        }
    }
}

pub struct Torrents {
    settings: Arc<Settings>,
    line: std::sync::Mutex<Arc<Line>>,
}

impl Torrents {
    pub(super) fn new(config: &Config, network: Network, access: Access) -> Self {
        let settings = Arc::new(Settings {
            network,
            upload_limit: bytes_per_second(config.upload_limit_kbps).into(),
            download_limit: config.download_limit_kbps.map(bytes_per_second).into(),
            quarantine_dir: config.quarantine_dir.clone(),
            state_dir: config.state_dir.clone(),
            #[cfg(test)]
            write_error: Default::default(),
        });
        let line = Arc::new(Line::new(settings.clone(), access));
        Self {
            settings,
            line: line.into(),
        }
    }

    /// The line in use now.
    pub(super) fn line(&self) -> Arc<Line> {
        lock(&self.line).clone()
    }

    /// Returns the old line, which the caller must close.
    pub(super) fn replace(&self, access: Access) -> Arc<Line> {
        let new = Arc::new(Line::new(self.settings.clone(), access));
        std::mem::replace(&mut *lock(&self.line), new)
    }

    /// Caps all uploads from now on, also those of running downloads.
    pub fn set_upload_limit(&self, kibibytes_per_second: NonZeroU32) {
        *lock(&self.settings.upload_limit) = bytes_per_second(kibibytes_per_second);
        if let Some(session) = self.line().session.get() {
            self.settings.apply_limits(session);
        }
    }

    /// Caps all downloads from now on, also the running ones; `None` ends the cap.
    pub fn set_download_limit(&self, kibibytes_per_second: Option<NonZeroU32>) {
        *lock(&self.settings.download_limit) = kibibytes_per_second.map(bytes_per_second);
        if let Some(session) = self.line().session.get() {
            self.settings.apply_limits(session);
        }
    }

    /// Verified bytes of each file on disk. `None` if the torrent cannot take another choice of
    /// files now: it is not in the session, its files are still being checked, or it has failed.
    pub fn file_progress(&self, info_hash: &str) -> anyhow::Result<Option<Vec<u64>>> {
        let torrent = self.line().active(info_hash)?;
        let progress = torrent.map(|t| t.stats().file_progress);
        Ok(progress.filter(|files| !files.is_empty()))
    }

    /// Replaces the files that an active download gets. The caller holds the lock that
    /// [`Line::download`] was given.
    pub async fn select(&self, info_hash: &str, files: &[usize]) -> anyhow::Result<()> {
        let line = self.line();
        let (Some(session), Some(torrent)) = (line.session.get(), line.active(info_hash)?) else {
            bail!("the torrent is not active");
        };
        let files: HashSet<usize> = files.iter().copied().collect();
        session.update_only_files(&torrent, &files).await
    }

    /// The running download stops as if a write had failed with this.
    #[cfg(test)]
    pub fn fail_write(&self, error: &str) {
        *lock(&self.settings.write_error) = Some(error.to_owned());
    }

    /// The files that librqbit downloads.
    #[cfg(test)]
    pub fn selected(&self, info_hash: &str) -> Option<Vec<usize>> {
        let mut files = self.line().active(info_hash).ok()??.only_files()?;
        files.sort_unstable();
        Some(files)
    }

    /// Uploaded bytes of each torrent in the session. `None` if BitTorrent was never started.
    #[cfg(test)]
    pub fn uploads(&self) -> Option<Vec<u64>> {
        self.line().session.get().map(|session| {
            session
                .with_torrents(|torrents| torrents.map(|(_, t)| t.stats().uploaded_bytes).collect())
        })
    }
}

/// One librqbit session and the network that it is held to for life. Another network needs another
/// line, opened after this one is closed: both would use the same DHT port.
pub(super) struct Line {
    settings: Arc<Settings>,
    route: Option<Route>,
    /// Opened by the first job that needs it: an idle worker makes no connections.
    session: OnceCell<Arc<Session>>,
    /// Why nothing may use the line any more. Set before `closed`.
    refusal: OnceLock<String>,
    /// Stops the session and its tasks.
    closed: CancellationToken,
}

impl Line {
    fn new(settings: Arc<Settings>, access: Access) -> Self {
        let (route, refusal) = match access {
            Ok(route) => (route, None),
            Err(reason) => (None, Some(reason)),
        };
        let line = Self {
            settings,
            route,
            session: OnceCell::new(),
            refusal: OnceLock::new(),
            closed: CancellationToken::new(),
        };
        if let Some(reason) = refusal {
            line.refuse(&reason);
        }
        line
    }

    pub fn route(&self) -> Option<&Route> {
        self.route.as_ref()
    }

    /// Why nothing may use this line, if so.
    pub fn held(&self) -> Option<&str> {
        self.refusal.get().map(String::as_str)
    }

    /// From now on nothing leaves through this line, and its connections close. The first reason
    /// stays.
    pub fn refuse(&self, reason: &str) {
        self.refusal.get_or_init(|| reason.to_owned());
        self.closed.cancel();
    }

    /// Returns once the line is refused.
    pub async fn refused(&self) {
        self.closed.cancelled().await;
    }

    /// Returns once the session of a refused line has let go of its sockets. The caller must have
    /// ended all downloads on it.
    pub async fn close(&self) {
        // Waits for one that is just opening. A refused line opens none after that.
        let session = self.session.get_or_try_init(|| async { Err(()) }).await;
        if let Ok(session) = session {
            session.stop().await;
        }
    }

    pub(super) fn options(&self) -> anyhow::Result<SessionOptions> {
        let public = matches!(self.settings.network, Network::Public);
        // The id and port in the file would link the address behind the lock to the normal one.
        let dht_file = match self.route {
            Some(_) => "dht-vpn.json",
            None => "dht.json",
        };
        let options = SessionOptions {
            dht: public.then(|| DhtSessionConfig {
                persistence: Some(DhtPersistenceConfig {
                    config_filename: Some(self.settings.state_dir.join(dht_file)),
                    ..Default::default()
                }),
                ..Default::default()
            }),
            disable_trackers: !public,
            disable_local_service_discovery: true,
            // No open port, so no port forwarding and no firewall prompt either.
            listen: None,
            persistence: None,
            ratelimits: LimitsConfig {
                upload_bps: Some(*lock(&self.settings.upload_limit)),
                download_bps: *lock(&self.settings.download_limit),
            },
            ..Default::default()
        };
        let rule: AddressRule = if public { is_public } else { |_| true };
        guard_on(options, rule, self.route.as_ref())
    }

    /// Refuses every address and tracker as soon as the line is refused.
    fn revocable(&self, mut options: SessionOptions) -> SessionOptions {
        let policy = options.outbound_policy.take();
        let closed = self.closed.clone();
        options.outbound_policy = Some(OutboundPolicy::new(move |address| {
            !closed.is_cancelled() && policy.as_ref().is_none_or(|p| p.check(address).is_ok())
        }));
        let filter = options.url_filter.take();
        let closed = self.closed.clone();
        options.url_filter = Some(Arc::new(move |url| {
            !closed.is_cancelled() && filter.as_ref().is_none_or(|filter| filter(url))
        }));
        options
    }

    async fn open(&self) -> anyhow::Result<Arc<Session>> {
        if let Some(reason) = self.held() {
            bail!("{reason}");
        }
        let running = self.closed.child_token();
        // If opening fails half-way, this ends what runs already, such as the DHT node.
        let unfinished = running.clone().drop_guard();
        let options = SessionOptions {
            cancellation_token: Some(running),
            ..self.revocable(self.options()?)
        };
        let folder = self.settings.quarantine_dir.clone();
        let session = Session::new_with_opts(folder, options).await?;
        unfinished.disarm();
        Ok(session)
    }

    async fn session(&self) -> anyhow::Result<&Arc<Session>> {
        let session = self
            .session
            .get_or_try_init(|| self.open())
            .await
            .context("cannot start BitTorrent")?;
        // A change made while the session was opening found none to tell.
        self.settings.apply_limits(session);
        Ok(session)
    }

    /// Waits until the download limit, which is one for everything, lets through some of the
    /// `wanted` bytes, and says how many. Without a limit that is all of them, and no session opens.
    pub async fn admit(&self, wanted: usize) -> anyhow::Result<usize> {
        if lock(&self.settings.download_limit).is_none() {
            return Ok(wanted);
        }
        let piece = wanted.min(LIMITED_PIECE);
        if let Some(length) = NonZeroU32::new(u32::try_from(piece)?) {
            let session = self.session().await?;
            session.ratelimits.prepare_for_download(length).await?;
        }
        Ok(piece)
    }

    #[cfg(test)]
    pub fn take_write_error(&self) -> Option<String> {
        lock(&self.settings.write_error).take()
    }

    fn known_peers(&self) -> Vec<SocketAddr> {
        match &self.settings.network {
            Network::Public => Vec::new(),
            Network::Peers(peers) => peers.clone(),
            #[cfg(test)]
            Network::Broken => panic!("broken network"),
        }
    }

    /// Asks peers for a magnet link's metadata. Waits until the line is refused, if need be, and
    /// writes no files.
    pub async fn fetch(&self, magnet: &str) -> Result<Metadata, MetadataError> {
        tokio::select! {
            biased;
            () = self.refused() => {
                Err(MetadataError::Unavailable(self.held().unwrap_or_default().to_owned()))
            }
            fetched = self.ask_peers(magnet) => fetched,
        }
    }

    async fn ask_peers(&self, magnet: &str) -> Result<Metadata, MetadataError> {
        let options = AddTorrentOptions {
            list_only: true,
            initial_peers: Some(self.known_peers()),
            ..Default::default()
        };
        let listed = async {
            let session = self.session().await?;
            match session
                .add_torrent(AddTorrent::from_url(magnet), Some(options))
                .await?
            {
                AddTorrentResponse::ListOnly(listed) => Ok(listed),
                _ => bail!("librqbit added a torrent that should only be listed"),
            }
        }
        .await
        .map_err(|e| match e.downcast_ref::<librqbit_core::Error>() {
            Some(refused) => MetadataError::Unsafe(refused.to_string()),
            None => MetadataError::Unavailable(format!("{e:#}")),
        })?;
        let (name, entries, sizes) = describe(&listed.info, listed.info_hash);
        Ok(Metadata {
            info_hash: listed.info_hash.as_string(),
            name,
            entries,
            sizes,
            torrent: listed.torrent_bytes.to_vec(),
            peers: listed.seen_peers,
        })
    }

    /// Downloads the files into `folder`, continuing with what is already there. Returns when they
    /// are complete; the caller must then call [`Self::stop`], also after dropping this future.
    ///
    /// [`Torrents::select`] can change the files meanwhile, under the `selection` lock. The lock is
    /// returned, so the download stays complete for as long as the caller holds it.
    pub async fn download<'a>(
        &self,
        metadata: &Metadata,
        files: Vec<usize>,
        folder: &Path,
        selection: &'a Mutex<()>,
        report: impl Fn(Option<Progress>, Activity),
    ) -> anyhow::Result<MutexGuard<'a, ()>> {
        let folder = folder
            .to_str()
            .context("the quarantine path is not valid Unicode")?;
        let mut peers = metadata.peers.clone();
        peers.extend(self.known_peers());
        let options = AddTorrentOptions {
            // Stays offline while the files on disk are checked: they may already be complete.
            paused: true,
            only_files: Some(files),
            // Needed to continue in existing files. The folder belongs to this job alone.
            overwrite: true,
            output_folder: Some(folder.to_owned()),
            initial_peers: Some(peers),
            ..Default::default()
        };
        let session = self.session().await?;
        let torrent = AddTorrent::from_bytes(metadata.torrent.clone());
        let AddTorrentResponse::Added(_, handle) =
            session.add_torrent(torrent, Some(options)).await?
        else {
            bail!("the same torrent is still active");
        };
        report(None, Activity::CheckingFiles);
        handle.wait_until_initialized().await?;
        if let Some(locked) = lock_if_finished(&handle, selection).await {
            return Ok(locked);
        }
        session.unpause(&handle).await?;

        let mut tick = tokio::time::interval(PROGRESS_INTERVAL);
        tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let (mut received, mut last_byte) = (0, Instant::now());
        loop {
            tokio::select! {
                result = handle.wait_until_completed() => result?,
                _ = tick.tick() => {
                    let stats = handle.stats();
                    let error = stats.error;
                    #[cfg(test)]
                    let error = lock(&self.settings.write_error).take().or(error);
                    if let Some(error) = error {
                        // The first line, but all of it for a full disk: the cause is at the end.
                        let told = match error.lines().next() {
                            Some(first) if !is_disk_full(&error) => first,
                            _ => &error,
                        };
                        bail!("download stopped: {told}");
                    }
                    let live = stats.live.as_ref();
                    let now = live.map_or(0, |live| live.snapshot.fetched_bytes);
                    if now != received {
                        (received, last_byte) = (now, Instant::now());
                    }
                    let peers = live.map_or_else(Peers::default, |live| {
                        let counts = &live.snapshot.peer_stats;
                        Peers {
                            seen: counts.seen,
                            live: counts.live,
                            seeders: counts.live_seeders,
                        }
                    });
                    let progress = Progress {
                        done_bytes: stats.progress_bytes,
                        total_bytes: stats.total_bytes,
                        bytes_per_second: live.map_or(0, |live| live.download_speed.as_bytes()),
                        upload_bytes_per_second: live.map_or(0, |live| live.upload_speed.as_bytes()),
                    };
                    let activity = Activity::Online {
                        peers,
                        web_seeds: handle.web_seeds().len(),
                        silent: last_byte.elapsed(),
                    };
                    report(Some(progress), activity);
                }
            }
            // Also after a tick: librqbit does not announce that unpicking a file completed it.
            if let Some(locked) = lock_if_finished(&handle, selection).await {
                return Ok(locked);
            }
        }
    }

    fn active(&self, info_hash: &str) -> anyhow::Result<Option<Arc<ManagedTorrent>>> {
        let id = TorrentIdOrHash::Hash(Id20::from_str(info_hash)?);
        Ok(self.session.get().and_then(|session| session.get(id)))
    }

    /// Takes a torrent out of the session and closes its files, which stay on disk.
    pub async fn stop(&self, info_hash: &str) -> anyhow::Result<()> {
        let Some(session) = self.session.get() else {
            return Ok(());
        };
        let id = TorrentIdOrHash::Hash(Id20::from_str(info_hash)?);
        if session.get(id).is_some() {
            session.delete(id, false).await?;
        }
        Ok(())
    }
}

/// Looks again under the lock, because files may have been added while waiting for it.
async fn lock_if_finished<'a>(
    torrent: &ManagedTorrent,
    selection: &'a Mutex<()>,
) -> Option<MutexGuard<'a, ()>> {
    if !torrent.stats().finished {
        return None;
    }
    let locked = selection.lock().await;
    torrent.stats().finished.then_some(locked)
}
