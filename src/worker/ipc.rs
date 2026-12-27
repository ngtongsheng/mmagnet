//! How clients talk to the worker: one JSON line per request and per reply, over a named pipe on
//! Windows and a Unix socket elsewhere. Only the user who runs the worker can connect.

use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::IpAddr;
use std::num::{NonZeroU32, NonZeroUsize};
use std::path::{self, Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use interprocess::ConnectWaitMode;
use interprocess::local_socket::traits::StreamCommon as _;
use interprocess::local_socket::{ConnectOptions, ListenerOptions, Name, Stream, tokio as local};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt};

use super::queue::Job;
pub use super::stall::Cause;
use crate::config::Config;
use crate::gate::GateEvent;
pub use crate::gate::GateStep;
use crate::pasted;

/// Largest accepted .torrent file. Peers may send as much metadata for a magnet link.
pub const MAX_TORRENT_BYTES: usize = 16 << 20;
/// JSON spends up to four characters on each torrent byte.
const MAX_MESSAGE_BYTES: u64 = 4 * MAX_TORRENT_BYTES as u64 + (64 << 10);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
/// Longer than a new worker waits for an old one to finish exiting.
const START_TIMEOUT: Duration = Duration::from_secs(20);
const RETRY_INTERVAL: Duration = Duration::from_millis(50);

/// The client reads .torrent files itself. The worker goes back to one only to delete it, when the
/// user asks for that.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Source {
    Magnet(String),
    /// Contents of a .torrent file.
    Torrent(Vec<u8>),
}

impl Source {
    /// Takes what the user typed: a magnet link, an info hash, or the path of a .torrent file to
    /// read. The error says why it is none of these.
    pub fn read(typed: &Path) -> Result<Self, String> {
        if let Some(link) = typed.to_str().and_then(pasted::link) {
            return Ok(Self::Magnet(link));
        }
        let unreadable = |problem: String| {
            format!(
                "{} is not a magnet link or a readable .torrent file: {problem}",
                typed.display()
            )
        };
        let io_error = |e: io::Error| unreadable(e.to_string());
        // A device or a pipe could block for ever.
        if !fs::metadata(typed).map_err(io_error)?.is_file() {
            return Err(unreadable("not a regular file".to_owned()));
        }
        let mut torrent = Vec::new();
        File::open(typed)
            .map_err(io_error)?
            .take(MAX_TORRENT_BYTES as u64 + 1)
            .read_to_end(&mut torrent)
            .map_err(io_error)?;
        if torrent.len() > MAX_TORRENT_BYTES {
            return Err(unreadable(format!("larger than {MAX_TORRENT_BYTES} bytes")));
        }
        Ok(Self::Torrent(torrent))
    }

    /// The torrent's info hash, as a job holds it. `None` for what `Request::Preview` will refuse.
    pub fn info_hash(&self) -> Option<String> {
        match self {
            Self::Magnet(link) => super::parse_magnet(link).ok().map(|(hash, _)| hash),
            Self::Torrent(torrent) => super::info_hash(torrent).ok(),
        }
    }

    /// What the worker records at add, so that deleting the job can find the file again: the absolute
    /// path of the .torrent file that was read. A magnet link has no file, and a message to the
    /// worker cannot carry a path that is not Unicode.
    pub fn origin(&self, typed: &Path) -> Option<PathBuf> {
        match self {
            Self::Magnet(_) => None,
            Self::Torrent(_) => path::absolute(typed)
                .ok()
                .filter(|path| path.to_str().is_some()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Request {
    /// Proves that the worker answers.
    Ping,
    /// Lists a torrent's files without downloading them.
    Preview {
        source: Source,
    },
    /// `files` are positions from the preview. `None` picks every allowlisted file. `origin` is the
    /// absolute path of the .torrent file that `source` was read from.
    Add {
        source: Source,
        files: Option<Vec<usize>>,
        #[serde(default)]
        origin: Option<PathBuf>,
    },
    List,
    Cancel {
        id: String,
    },
    /// Stops a queued, fetching or downloading job until it is resumed. Its data stays. The answer
    /// comes once the transfer has ended.
    Pause {
        id: String,
    },
    /// Puts a paused job back in line at its old place.
    Resume {
        id: String,
    },
    /// Lists all files of a job and which of them are picked.
    Files {
        id: String,
    },
    /// Replaces the choice of files of a queued or downloading job. `files` are positions from
    /// the preview.
    Select {
        id: String,
        files: Vec<usize>,
    },
    /// Moves a held file out of quarantine, on the user's explicit decision only.
    Release {
        id: String,
        file: usize,
    },
    /// Stops a job if needed and deletes it with all it has in quarantine. `downloads` also moves
    /// the files it delivered to the Recycle Bin, `torrent` the .torrent file it was added from.
    /// Fails while the job is being checked.
    Delete {
        id: String,
        downloads: bool,
        #[serde(default)]
        torrent: bool,
    },
    /// Deletes a held file for good. Its job stays while it has other held files; after the last
    /// one it is done if it delivered files, and is deleted otherwise. Answered with `Deleted`.
    DeleteHeld {
        id: String,
        file: usize,
    },
    /// Deletes all ended jobs and what is left of them in quarantine.
    Clean,
    /// Takes in what another install left ready in the quarantine, and rescans files whose scan
    /// failed. The answer comes before the checks end.
    Sweep,
    /// Replaces the two settings that a running worker can change. Both are the resulting values.
    SetLimits {
        upload_limit_kbps: NonZeroU32,
        max_active: NonZeroUsize,
    },
    /// Replaces the download limit, `None` for no limit, and whether a moving download keeps the PC
    /// awake. A request of its own, because an older worker refuses a field it does not know.
    SetDownloadOptions {
        download_limit_kbps: Option<NonZeroU32>,
        keep_awake: bool,
    },
    /// Asks for the VPN lock and what it means for the network now.
    Network,
    /// Holds all traffic to this adapter, or ends that with `None`. The answer comes once nothing
    /// uses the old network any more. It does not save the setting.
    SetVpnLock {
        adapter: Option<String>,
    },
    /// Asks a public service which address it sees. Only the user's request may lead to this.
    LeakCheck,
    /// The bytes of the .torrent file that an https link names. Adds nothing.
    FetchTorrent {
        url: String,
    },
    /// The SHA-256 of a held file.
    HashHeld {
        id: String,
        file: usize,
    },
    /// Name and size of the file behind an https link. Downloads and adds nothing.
    PreviewWeb {
        url: String,
    },
    /// Downloads exactly the file that a `PreviewWeb` told of. Answered with `Added`. No answer to
    /// these two is `Invalid`: clients take that for an older worker.
    AddWeb {
        url: String,
        name: String,
        size: u64,
        sha256: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Response {
    Pong,
    Preview(Preview),
    Added {
        id: String,
    },
    Jobs(Vec<JobStatus>),
    Cancelled,
    Paused,
    Resumed,
    Files {
        preview: Preview,
        /// Positions of the picked files, in ascending order.
        picked: Vec<usize>,
    },
    Selected,
    Released {
        path: PathBuf,
    },
    Deleted {
        /// Files that are in the Recycle Bin now.
        trashed: Vec<PathBuf>,
        /// One message for each file or folder that was left alone.
        problems: Vec<String>,
    },
    Cleaned(Cleaned),
    Swept(Swept),
    LimitsSet,
    DownloadOptionsSet,
    Network(NetworkStatus),
    LeakCheck(LeakReport),
    Torrent(Vec<u8>),
    /// 64 hex characters.
    Hash(String),
    WebPreview(WebPreview),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeakReport {
    /// Host name of the one service that is asked.
    pub service: String,
    /// The adapter of the lock.
    pub vpn_adapter: Option<String>,
    /// The address seen through the lock. None without a lock.
    pub locked: Option<Sighting>,
    /// The address seen over the normal connection.
    pub normal: Sighting,
    pub verdict: LeakVerdict,
}

/// What the service saw of one connection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Sighting {
    Seen(IpAddr),
    /// Why there is no address.
    Unknown(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LeakVerdict {
    /// The lock shows another address than the normal connection.
    Hidden,
    /// Both show the same address.
    Exposed,
    /// The lock works, but there is nothing to compare its address with.
    Unknown,
    /// Nothing came through the lock, or all traffic is held.
    NoConnection,
    /// There is no lock.
    Off,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetworkStatus {
    /// The adapter that all traffic is held to. Also missing if the setting could not be read; then
    /// the state is `Held`.
    pub vpn_adapter: Option<String>,
    pub state: NetworkState,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NetworkState {
    /// No lock.
    Open,
    /// All traffic uses the adapter. Without `dns` it has no DNS server, so no name resolves.
    Locked { dns: bool },
    /// Nothing goes out and all jobs wait.
    Held { reason: String },
}

/// Names in it come from strangers and may hold control characters.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Preview {
    pub name: String,
    pub info_hash: String,
    pub files: Vec<PreviewFile>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreviewFile {
    pub index: usize,
    pub path: Vec<String>,
    pub size: u64,
    pub allowlisted: bool,
}

/// The file behind a link. Its name comes from a stranger, but has passed the rules for paths.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebPreview {
    pub name: String,
    pub size: u64,
    pub allowlisted: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JobStatus {
    pub job: Job,
    /// Only while downloading.
    pub progress: Option<Progress>,
    /// Why a job does not move: it is paused, cannot start now, or its download is stalled. Missing
    /// from a worker that was started by an older version.
    #[serde(default)]
    pub waiting: Option<String>,
    /// Which kind of reason `waiting` gives. Set exactly when that is.
    #[serde(default)]
    pub cause: Option<Cause>,
    /// Peers that are connected now. Only while the job is online.
    #[serde(default)]
    pub peers: Option<u32>,
    /// What the gate is doing. Only while the job is being checked.
    #[serde(default)]
    pub check: Option<Check>,
}

/// The gate's work on one file of a job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Check {
    /// Position in the torrent's file list.
    pub file: usize,
    /// The step that was started last and has not passed.
    pub running: Option<GateStep>,
    /// In the order they passed. A step that failed is not in it.
    pub passed: Vec<GateStep>,
}

impl Check {
    pub(super) fn new(file: usize) -> Self {
        Self {
            file,
            running: None,
            passed: Vec::new(),
        }
    }

    pub(super) fn record(&mut self, event: GateEvent) {
        match event {
            GateEvent::Started(step) => self.running = Some(step),
            GateEvent::Passed(step) => {
                self.running = None;
                self.passed.push(step);
            }
        }
    }
}

/// Counts whole pieces, so the total is a little more than the size of the picked files.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Progress {
    pub done_bytes: u64,
    pub total_bytes: u64,
    pub bytes_per_second: u64,
    /// Sent to other peers. Missing from a worker that was started by an older version.
    #[serde(default)]
    pub upload_bytes_per_second: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cleaned {
    pub ids: Vec<String>,
    /// One message for each job that could not be deleted.
    pub problems: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Swept {
    /// Handoffs that were just rejected, and every job that is being checked now.
    pub ids: Vec<String>,
    /// One message for each folder or job that has to wait for a later sweep.
    pub problems: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FailureKind {
    /// The request itself makes no sense.
    Invalid,
    NoSuchJob,
    /// A safety rule forbids it.
    Refused,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Failure {
    pub kind: FailureKind,
    pub message: String,
}

impl Failure {
    pub(super) fn new(kind: FailureKind, message: impl ToString) -> Self {
        Self {
            kind,
            message: message.to_string(),
        }
    }
}

pub type Reply = Result<Response, Failure>;

fn encode(message: &impl Serialize) -> io::Result<Vec<u8>> {
    let mut line = serde_json::to_vec(message)?;
    line.push(b'\n');
    if line.len() as u64 > MAX_MESSAGE_BYTES {
        return Err(invalid("message too long"));
    }
    Ok(line)
}

/// `None` means the other side hung up between messages.
fn decode<T: DeserializeOwned>(line: &[u8]) -> io::Result<Option<T>> {
    match line.split_last() {
        None => Ok(None),
        Some((b'\n', json)) => Ok(Some(serde_json::from_slice(json)?)),
        Some(_) if line.len() as u64 >= MAX_MESSAGE_BYTES => Err(invalid("message too long")),
        Some(_) => Err(invalid("message ended early")),
    }
}

fn invalid(problem: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, problem)
}

pub(super) type Connection = tokio::io::BufReader<local::Stream>;

pub(super) async fn receive(connection: &mut Connection) -> io::Result<Option<Request>> {
    let mut line = Vec::new();
    connection
        .take(MAX_MESSAGE_BYTES)
        .read_until(b'\n', &mut line)
        .await?;
    decode(&line)
}

pub(super) async fn reply(connection: &mut Connection, reply: &Reply) -> io::Result<()> {
    // Without an answer the client would take the worker for dead.
    let line = encode(reply).or_else(|e| {
        encode(&Reply::Err(Failure::new(
            FailureKind::Failed,
            format!("cannot send the answer: {e}"),
        )))
    })?;
    connection.write_all(&line).await?;
    connection.flush().await
}

/// Fails if another process already listens for this user.
pub(super) fn listen(config: &Config) -> io::Result<local::Listener> {
    current_user_only(ListenerOptions::new().name(endpoint(config)?))?.create_tokio()
}

/// One name per state folder, so each user and each test gets a separate worker.
#[cfg(windows)]
fn endpoint(config: &Config) -> io::Result<Name<'static>> {
    use interprocess::local_socket::{GenericNamespaced, ToNsName};
    use std::hash::{DefaultHasher, Hash, Hasher};

    // Hashed because a pipe name can hold neither a backslash nor a long path.
    let mut hasher = DefaultHasher::new();
    config.state_dir.hash(&mut hasher);
    format!("mmagnet-{:016x}", hasher.finish()).to_ns_name::<GenericNamespaced>()
}

#[cfg(unix)]
fn endpoint(config: &Config) -> io::Result<Name<'static>> {
    use interprocess::local_socket::{GenericFilePath, ToFsName};

    config
        .state_dir
        .join("worker.sock")
        .to_fs_name::<GenericFilePath>()
}

/// Windows lets everyone read from a new pipe unless told otherwise. This admits its owner and the
/// system only.
#[cfg(windows)]
fn current_user_only(options: ListenerOptions<'_>) -> io::Result<ListenerOptions<'_>> {
    use interprocess::os::windows::local_socket::ListenerOptionsExt;
    use interprocess::os::windows::security_descriptor::SecurityDescriptor;

    let rules = widestring::u16cstr!("D:P(A;;GA;;;OW)(A;;GA;;;SY)");
    Ok(options.security_descriptor(SecurityDescriptor::deserialize(rules)?))
}

#[cfg(unix)]
fn current_user_only(options: ListenerOptions<'_>) -> io::Result<ListenerOptions<'_>> {
    use interprocess::os::unix::local_socket::ListenerOptionsExt;

    // The worker holds its lock by now, so a socket file that is still there is a leftover.
    Ok(options.mode(0o600).try_overwrite(true))
}

/// What `Invalid` as the answer to a newer request means.
pub const OLDER_WORKER: &str = "the running worker is an older version";

/// A connection to the worker. Any number of requests can follow each other on it.
pub struct Client {
    stream: BufReader<Stream>,
}

impl Client {
    /// Has the worker fetch the .torrent file that a link names.
    pub fn fetch_torrent(&mut self, url: &str) -> Result<Vec<u8>, String> {
        let url = url.to_owned();
        match self.newer(&Request::FetchTorrent { url })? {
            Response::Torrent(torrent) => Ok(torrent),
            _ => Err("the worker gave an unexpected answer".to_owned()),
        }
    }

    pub fn hash_held(&mut self, id: &str, file: usize) -> Result<String, String> {
        let id = id.to_owned();
        match self.newer(&Request::HashHeld { id, file })? {
            Response::Hash(hash) => Ok(hash),
            _ => Err("the worker gave an unexpected answer".to_owned()),
        }
    }

    /// Asks what an older worker does not know.
    fn newer(&mut self, request: &Request) -> Result<Response, String> {
        match self.request(request) {
            Ok(Ok(response)) => Ok(response),
            Ok(Err(failure)) if failure.kind == FailureKind::Invalid => {
                Err(OLDER_WORKER.to_owned())
            }
            Ok(Err(failure)) => Err(failure.message),
            Err(e) => Err(format!("cannot reach the worker: {e}")),
        }
    }

    /// Connects to a worker that is already running.
    pub fn connect(config: &Config) -> io::Result<Self> {
        let stream = ConnectOptions::new()
            .name(endpoint(config)?)
            .wait_mode(ConnectWaitMode::Timeout(CONNECT_TIMEOUT))
            .connect_sync()?;
        let mut client = Self {
            stream: BufReader::new(stream),
        };
        // A worker that is about to exit can still accept a connection, but never answers.
        match client.request(&Request::Ping)? {
            Ok(Response::Pong) => Ok(client),
            _ => Err(invalid("the worker gave an unexpected answer")),
        }
    }

    /// Connects, calling `start` first if no worker is running.
    pub fn connect_or_start(
        config: &Config,
        start: impl FnOnce() -> io::Result<()>,
    ) -> io::Result<Self> {
        let mut deadline = Instant::now() + START_TIMEOUT;
        let mut start = Some(start);
        loop {
            let error = match Self::connect(config) {
                Ok(client) => return Ok(client),
                Err(e) => e,
            };
            match error.kind() {
                // Refused: a socket file whose worker is gone.
                io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused => {
                    if let Some(start) = start.take() {
                        start()?;
                        // Starting can itself take long, right after logon for example.
                        deadline = Instant::now() + START_TIMEOUT;
                    }
                }
                io::ErrorKind::PermissionDenied => return Err(error),
                _ => {}
            }
            if Instant::now() >= deadline {
                let log = super::log_file(config);
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    format!(
                        "the background worker does not answer ({error}); if it failed to start, \
                         the reason is in {}",
                        log.display()
                    ),
                ));
            }
            thread::sleep(RETRY_INTERVAL);
        }
    }

    pub fn request(&mut self, request: &Request) -> io::Result<Reply> {
        self.stream.get_mut().write_all(&encode(request)?)?;
        let mut line = Vec::new();
        (&mut self.stream)
            .take(MAX_MESSAGE_BYTES)
            .read_until(b'\n', &mut line)?;
        decode(&line)?.ok_or_else(|| io::ErrorKind::UnexpectedEof.into())
    }

    /// Process id of the worker, if the system can tell. Unix ids are signed, Windows ids are not.
    pub fn worker_pid(&self) -> io::Result<Option<i64>> {
        let pid = self.stream.get_ref().peer_creds()?.pid();
        Ok(pid.map(i64::from))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reply_of_an_older_worker_still_parses() {
        let reply = r#"{"Ok":{"jobs":[{"progress":null,"job":{"id":"1","name":null,
            "info_hash":"a","magnet":null,"requested":null,"state":"queued","detail":null,
            "files":[]}}]}}"#;
        let reply: Reply = serde_json::from_str(reply).expect("parse");
        let Ok(Response::Jobs(jobs)) = reply else {
            panic!("no list: {reply:?}");
        };
        let status = &jobs[0];
        assert_eq!(
            (&status.waiting, status.cause, status.peers, &status.check),
            (&None, None, None, &None)
        );
        assert_eq!(status.job.reached, None);
    }

    #[test]
    fn only_a_torrent_file_has_an_origin() {
        let file = Source::Torrent(Vec::new());
        let magnet = Source::Magnet("magnet:?x".to_owned());
        assert_eq!(magnet.origin(Path::new("magnet:?x")), None);
        let recorded = file.origin(Path::new("a.torrent")).expect("origin");
        assert!(recorded.is_absolute() && recorded.ends_with("a.torrent"));
        #[cfg(windows)]
        {
            use std::ffi::OsString;
            use std::os::windows::ffi::OsStringExt;

            // Half of a surrogate pair, which Windows allows in a file name.
            let name = OsString::from_wide(&[0xD800]);
            assert_eq!(file.origin(Path::new(&name)), None);
        }
    }

    #[test]
    fn requests_have_a_stable_wire_format() {
        let cases = [
            (Request::List, r#"{"op":"list"}"#),
            (
                Request::SetLimits {
                    upload_limit_kbps: NonZeroU32::MIN,
                    max_active: NonZeroUsize::MIN,
                },
                r#"{"op":"set-limits","upload_limit_kbps":1,"max_active":1}"#,
            ),
            (Request::Network, r#"{"op":"network"}"#),
            (
                Request::SetVpnLock {
                    adapter: Some("My VPN".to_owned()),
                },
                r#"{"op":"set-vpn-lock","adapter":"My VPN"}"#,
            ),
            (
                Request::SetVpnLock { adapter: None },
                r#"{"op":"set-vpn-lock","adapter":null}"#,
            ),
            (Request::LeakCheck, r#"{"op":"leak-check"}"#),
            (
                Request::Pause { id: "1".to_owned() },
                r#"{"op":"pause","id":"1"}"#,
            ),
            (
                Request::Resume { id: "1".to_owned() },
                r#"{"op":"resume","id":"1"}"#,
            ),
            (
                Request::Add {
                    source: Source::Magnet("magnet:?x".to_owned()),
                    files: Some(vec![1]),
                    origin: None,
                },
                r#"{"op":"add","source":{"magnet":"magnet:?x"},"files":[1],"origin":null}"#,
            ),
            (
                Request::Delete {
                    id: "1".to_owned(),
                    downloads: false,
                    torrent: true,
                },
                r#"{"op":"delete","id":"1","downloads":false,"torrent":true}"#,
            ),
            (
                Request::DeleteHeld {
                    id: "1".to_owned(),
                    file: 0,
                },
                r#"{"op":"delete-held","id":"1","file":0}"#,
            ),
            (
                Request::PreviewWeb {
                    url: "https://a/b".to_owned(),
                },
                r#"{"op":"preview-web","url":"https://a/b"}"#,
            ),
            (
                Request::AddWeb {
                    url: "https://a/b".to_owned(),
                    name: "b".to_owned(),
                    size: 1,
                    sha256: None,
                },
                r#"{"op":"add-web","url":"https://a/b","name":"b","size":1,"sha256":null}"#,
            ),
            (
                Request::Preview {
                    source: Source::Torrent(vec![100, 255]),
                },
                r#"{"op":"preview","source":{"torrent":[100,255]}}"#,
            ),
        ];
        for (request, json) in cases {
            let line = encode(&request).expect("encode");
            assert_eq!(line, format!("{json}\n").as_bytes());
            assert_eq!(decode(&line).expect("decode"), Some(request));
        }
    }

    #[test]
    fn requests_of_an_older_client_touch_no_torrent_file() {
        let add = br#"{"op":"add","source":{"magnet":"magnet:?x"},"files":null}
"#;
        let add = decode(add).expect("decode");
        assert!(matches!(add, Some(Request::Add { origin: None, .. })));
        let delete = br#"{"op":"delete","id":"1","downloads":true}
"#;
        let delete = decode(delete).expect("decode");
        assert!(matches!(
            delete,
            Some(Request::Delete { torrent: false, .. })
        ));
    }

    #[test]
    fn a_torrent_of_the_largest_size_fits_in_a_message() {
        let source = Source::Torrent(vec![255; MAX_TORRENT_BYTES]);
        assert!(
            encode(&Request::Add {
                source,
                files: None,
                origin: None,
            })
            .is_ok()
        );
        let source = Source::Torrent(vec![255; MAX_TORRENT_BYTES + (64 << 10)]);
        assert!(encode(&Request::Preview { source }).is_err());
    }

    #[test]
    fn broken_messages_are_errors() {
        assert_eq!(decode::<Request>(b"").expect("hung up"), None);
        for line in [
            &b"{\"op\":\"list\"}"[..],
            b"{\"op\":\"format\"}\n",
            b"{\"op\":\"cancel\"}\n",
            b"\n",
        ] {
            assert!(decode::<Request>(line).is_err(), "{line:?}");
        }
    }
}
