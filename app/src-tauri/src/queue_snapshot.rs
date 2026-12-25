//! The queue as the page gets it: only what the design shows. `src/api.ts` mirrors these types, and
//! `src/queue-sample.json` is one that the tests of both sides read.

use std::io;

use mmagnet::config::{Config, ConfigError};
use mmagnet::gate::HeldReason;
use mmagnet::text::printable;
use mmagnet::worker::ipc::{
    Cause, Check, FailureKind, GateStep, JobStatus, NetworkState, NetworkStatus, Reply, Request,
    Response,
};
use mmagnet::worker::queue::{FileState, JobFile, JobState};
use mmagnet::worker::spawn;
use serde::Serialize;

use crate::worker_link::connect;

#[derive(Debug, Serialize)]
pub struct QueueSnapshot {
    jobs: Vec<JobView>,
    /// `None` from a worker that is too old to say.
    vpn: Option<VpnView>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct JobView {
    id: String,
    name: Option<String>,
    info_hash: String,
    state: JobState,
    paused: bool,
    /// Why the job was rejected or failed, or what went wrong on the side.
    detail: Option<String>,
    /// Why the job does not move, as a sentence and as a code.
    waiting: Option<String>,
    cause: Option<Cause>,
    peers: Option<u32>,
    progress: Option<ProgressView>,
    /// How far an unfinished download got before it went back in line.
    reached: Option<ReachedView>,
    files: Vec<FileView>,
    check: Option<CheckView>,
    /// The name of the .torrent file the job was added from, while that file exists. Never its path.
    torrent: Option<String>,
    /// A web download. Never its link.
    web: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ProgressView {
    done_bytes: u64,
    total_bytes: u64,
    bytes_per_second: u64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ReachedView {
    done_bytes: u64,
    total_bytes: u64,
}

#[derive(Debug, Serialize)]
struct FileView {
    /// Position in the torrent's file list.
    index: usize,
    /// With its folders inside the torrent.
    name: String,
    size: u64,
    #[serde(flatten)]
    state: FileStateView,
}

/// Without the paths of delivered files: the page never handles paths.
#[derive(Debug, Serialize)]
#[serde(tag = "state", rename_all = "kebab-case")]
enum FileStateView {
    Pending,
    Clean,
    Held { reason: HeldReason, detail: String },
    Released,
}

#[derive(Debug, Serialize)]
struct CheckView {
    /// The `index` of the file.
    file: usize,
    running: Option<GateStep>,
    passed: Vec<GateStep>,
}

#[derive(Debug, Serialize)]
struct VpnView {
    adapter: Option<String>,
    #[serde(flatten)]
    state: VpnStateView,
}

#[derive(Debug, Serialize)]
#[serde(tag = "state", rename_all = "kebab-case")]
enum VpnStateView {
    /// No lock.
    Open,
    Locked,
    /// Nothing goes out and all jobs wait.
    Held {
        reason: String,
    },
}

/// Why there is no queue. The message is a sentence for the user.
#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "kind", content = "message", rename_all = "lowercase")]
pub enum ReadError {
    /// No worker can be reached.
    Worker(String),
    Other(String),
}

impl ReadError {
    fn worker(problem: impl ToString) -> Self {
        Self::Worker(cannot_read(problem))
    }

    fn other(problem: impl ToString) -> Self {
        Self::Other(cannot_read(problem))
    }
}

fn cannot_read(problem: impl ToString) -> String {
    format!("Cannot read the queue: {}", one_line(&problem.to_string()))
}

/// With `start`, a worker is started if none runs.
#[tauri::command]
pub async fn read_queue(start: bool) -> Result<QueueSnapshot, ReadError> {
    tauri::async_runtime::spawn_blocking(move || {
        // The running program is the worker too, as in `mmagnet::worker::connect`.
        read(Config::load(), start, || {
            spawn::detached(&std::env::current_exe()?, &[]).map(drop)
        })
    })
    .await
    .map_err(ReadError::other)
    .flatten()
}

/// One read of the queue, over a connection that is closed with it. The config is taken as it was
/// loaded, so a corrected `config.toml` needs no restart.
pub fn read(
    config: Result<Config, ConfigError>,
    start: bool,
    spawn: impl FnOnce() -> io::Result<()>,
) -> Result<QueueSnapshot, ReadError> {
    let config = config.map_err(ReadError::other)?;
    let mut client = connect(&config, start, spawn).map_err(ReadError::worker)?;
    snapshot(|request| client.request(request))
}

/// `send` carries one request to the worker and brings its answer.
fn snapshot(
    mut send: impl FnMut(&Request) -> io::Result<Reply>,
) -> Result<QueueSnapshot, ReadError> {
    let mut ask = |request| {
        send(&request).map_err(|e| match e.kind() {
            // A worker was reached, but its answer makes no sense.
            io::ErrorKind::InvalidData => ReadError::other(e),
            _ => ReadError::worker(e),
        })
    };
    let jobs = match ask(Request::List)? {
        Ok(Response::Jobs(jobs)) => jobs,
        Ok(_) => return Err(ReadError::other(UNEXPECTED)),
        Err(failure) => return Err(ReadError::other(failure.message)),
    };
    let network = match ask(Request::Network)? {
        Ok(Response::Network(network)) => Some(network),
        Ok(_) => return Err(ReadError::other(UNEXPECTED)),
        // An older worker does not know the request.
        Err(failure) if failure.kind == FailureKind::Invalid => None,
        Err(failure) => return Err(ReadError::other(failure.message)),
    };
    Ok(QueueSnapshot::new(jobs, network))
}

pub(crate) const UNEXPECTED: &str = "the background worker gave an unexpected answer";

/// Programs report problems over several lines.
pub(crate) fn one_line(text: &str) -> String {
    printable(&text.split_whitespace().collect::<Vec<_>>().join(" "))
}

impl QueueSnapshot {
    fn new(jobs: Vec<JobStatus>, network: Option<NetworkStatus>) -> Self {
        Self {
            jobs: jobs.into_iter().map(JobView::from).collect(),
            vpn: network.map(VpnView::from),
        }
    }
}

impl From<JobStatus> for JobView {
    fn from(status: JobStatus) -> Self {
        let job = status.job;
        Self {
            id: printable(&job.id),
            name: job.name.as_deref().map(printable),
            info_hash: printable(&job.info_hash),
            state: job.state,
            paused: job.paused.is_some(),
            detail: job.detail.as_deref().map(printable),
            waiting: status.waiting.as_deref().map(printable),
            cause: status.cause,
            peers: status.peers,
            progress: status.progress.map(|progress| ProgressView {
                done_bytes: progress.done_bytes,
                total_bytes: progress.total_bytes,
                bytes_per_second: progress.bytes_per_second,
            }),
            reached: job.reached.map(|reached| ReachedView {
                done_bytes: reached.done_bytes,
                total_bytes: reached.total_bytes,
            }),
            files: job.files.into_iter().map(FileView::from).collect(),
            check: status.check.map(CheckView::from),
            torrent: job
                .origin
                .filter(|path| path.is_file())
                .and_then(|path| {
                    path.file_name()
                        .map(|name| name.to_string_lossy().into_owned())
                })
                .map(|name| printable(&name)),
            web: job.web.is_some(),
        }
    }
}

impl From<JobFile> for FileView {
    fn from(file: JobFile) -> Self {
        Self {
            index: file.index,
            name: printable(&file.path.join("/")),
            size: file.size,
            state: match file.state {
                FileState::Pending => FileStateView::Pending,
                FileState::Clean { .. } => FileStateView::Clean,
                FileState::Held { reason, detail } => FileStateView::Held {
                    reason,
                    detail: printable(&detail),
                },
                FileState::Released { .. } => FileStateView::Released,
            },
        }
    }
}

impl From<Check> for CheckView {
    fn from(check: Check) -> Self {
        Self {
            file: check.file,
            running: check.running,
            passed: check.passed,
        }
    }
}

impl From<NetworkStatus> for VpnView {
    fn from(network: NetworkStatus) -> Self {
        Self {
            adapter: network.vpn_adapter.as_deref().map(printable),
            state: match network.state {
                NetworkState::Open => VpnStateView::Open,
                NetworkState::Locked { .. } => VpnStateView::Locked,
                NetworkState::Held { reason } => VpnStateView::Held {
                    reason: printable(&reason),
                },
            },
        }
    }
}

#[cfg(test)]
mod tests;
