//! The BitTorrent side: file lists and downloads through one librqbit session. A torrent leaves the
//! session as soon as it is complete, so nothing is ever seeded.

use std::collections::HashSet;
use std::fmt;
use std::net::SocketAddr;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::Arc;
use std::time::Duration;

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

use super::ipc::Progress;
use super::route::{Route, reachable};
use super::{http, lock};
use crate::config::Config;
use crate::safety::addresses::{AddressRule, allows, is_public};
use crate::safety::paths::{EntryKind, TorrentEntry};

const KIBIBYTE: NonZeroU32 = NonZeroU32::new(1024).unwrap();
const PROGRESS_INTERVAL: Duration = Duration::from_millis(500);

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

/// Makes a session contact only addresses that `rule` allows: peers, DHT nodes and trackers.
pub(super) fn guard(options: SessionOptions, rule: AddressRule) -> anyhow::Result<SessionOptions> {
    guard_on(options, rule, None)
}

/// Like [`guard`]. With a `route`, the session also uses only its adapter, for names too, and no
/// address of an IP family that the adapter lacks.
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
        tracker_url_filter: Some(Arc::new(move |url| match url.scheme() {
            "udp" => http::permits(url, udp),
            _ => http::permits(url, http),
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

pub struct Torrents {
    /// Opened by the first job that needs it: an idle worker makes no connections.
    session: OnceCell<Arc<Session>>,
    network: Network,
    /// Bytes per second.
    upload_limit: std::sync::Mutex<NonZeroU32>,
    quarantine_dir: PathBuf,
    dht_file: PathBuf,
}

impl Torrents {
    pub fn new(config: &Config, network: Network) -> Self {
        Self {
            session: OnceCell::new(),
            network,
            upload_limit: bytes_per_second(config.upload_limit_kbps).into(),
            quarantine_dir: config.quarantine_dir.clone(),
            dht_file: config.state_dir.join("dht.json"),
        }
    }

    pub(super) fn options(&self) -> anyhow::Result<SessionOptions> {
        let public = matches!(self.network, Network::Public);
        let options = SessionOptions {
            dht: public.then(|| DhtSessionConfig {
                persistence: Some(DhtPersistenceConfig {
                    config_filename: Some(self.dht_file.clone()),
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
                upload_bps: Some(*lock(&self.upload_limit)),
                download_bps: None,
            },
            ..Default::default()
        };
        if public {
            guard(options, is_public)
        } else {
            Ok(options)
        }
    }

    async fn session(&self) -> anyhow::Result<&Arc<Session>> {
        let open =
            || async { Session::new_with_opts(self.quarantine_dir.clone(), self.options()?).await };
        let session = self
            .session
            .get_or_try_init(open)
            .await
            .context("cannot start BitTorrent")?;
        // A change made while the session was opening found none to tell.
        self.apply_upload_limit(session);
        Ok(session)
    }

    /// Caps all uploads from now on, also those of running downloads.
    pub fn set_upload_limit(&self, kibibytes_per_second: NonZeroU32) {
        *lock(&self.upload_limit) = bytes_per_second(kibibytes_per_second);
        if let Some(session) = self.session.get() {
            self.apply_upload_limit(session);
        }
    }

    fn apply_upload_limit(&self, session: &Session) {
        // Held while the session is told, so an older value never lands after a newer one.
        let limit = lock(&self.upload_limit);
        // librqbit lets a second's worth out at once after every change, also to the same value.
        if session.ratelimits.get_upload_bps() != Some(*limit) {
            session.ratelimits.set_upload_bps(Some(*limit));
        }
    }

    fn known_peers(&self) -> Vec<SocketAddr> {
        match &self.network {
            Network::Public => Vec::new(),
            Network::Peers(peers) => peers.clone(),
            #[cfg(test)]
            Network::Broken => panic!("broken network"),
        }
    }

    /// Asks peers for a magnet link's metadata. Waits for as long as it takes and writes no files.
    pub async fn fetch(&self, magnet: &str) -> Result<Metadata, MetadataError> {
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
    /// [`Self::select`] can change the files meanwhile, under the `selection` lock. The lock is
    /// returned, so the download stays complete for as long as the caller holds it.
    pub async fn download<'a>(
        &self,
        metadata: &Metadata,
        files: Vec<usize>,
        folder: &Path,
        selection: &'a Mutex<()>,
        report: impl Fn(Progress),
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
        handle.wait_until_initialized().await?;
        if let Some(locked) = lock_if_finished(&handle, selection).await {
            return Ok(locked);
        }
        session.unpause(&handle).await?;

        let mut tick = tokio::time::interval(PROGRESS_INTERVAL);
        tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                result = handle.wait_until_completed() => result?,
                _ = tick.tick() => {
                    let stats = handle.stats();
                    if let Some(error) = stats.error {
                        bail!("download stopped: {}", error.lines().next().unwrap_or_default());
                    }
                    let (download, upload) = stats.live.map_or((0, 0), |live| {
                        (live.download_speed.as_bytes(), live.upload_speed.as_bytes())
                    });
                    report(Progress {
                        done_bytes: stats.progress_bytes,
                        total_bytes: stats.total_bytes,
                        bytes_per_second: download,
                        upload_bytes_per_second: upload,
                    });
                }
            }
            // Also after a tick: librqbit does not announce that unpicking a file completed it.
            if let Some(locked) = lock_if_finished(&handle, selection).await {
                return Ok(locked);
            }
        }
    }

    /// Verified bytes of each file on disk. `None` if the torrent cannot take another choice of
    /// files now: it is not in the session, its files are still being checked, or it has failed.
    pub fn file_progress(&self, info_hash: &str) -> anyhow::Result<Option<Vec<u64>>> {
        let progress = self.active(info_hash)?.map(|t| t.stats().file_progress);
        Ok(progress.filter(|files| !files.is_empty()))
    }

    /// Replaces the files that an active download gets. The caller holds the lock that
    /// [`Self::download`] was given.
    pub async fn select(&self, info_hash: &str, files: &[usize]) -> anyhow::Result<()> {
        let session = self.session().await?;
        let torrent = self
            .active(info_hash)?
            .context("the torrent is not active")?;
        let files: HashSet<usize> = files.iter().copied().collect();
        session.update_only_files(&torrent, &files).await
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

    pub async fn shut_down(&self) {
        if let Some(session) = self.session.get() {
            session.stop().await;
        }
    }

    /// The files that librqbit downloads.
    #[cfg(test)]
    pub fn selected(&self, info_hash: &str) -> Option<Vec<usize>> {
        let mut files = self.active(info_hash).ok()??.only_files()?;
        files.sort_unstable();
        Some(files)
    }

    /// Uploaded bytes of each torrent in the session. `None` if BitTorrent was never started.
    #[cfg(test)]
    pub fn uploads(&self) -> Option<Vec<u64>> {
        self.session.get().map(|session| {
            session
                .with_torrents(|torrents| torrents.map(|(_, t)| t.stats().uploaded_bytes).collect())
        })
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
