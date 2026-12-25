//! The queue as the page gets it: only what the design shows. `src/api.ts` mirrors these types, and
//! `src/queue-sample.json` is one that the tests of both sides read.

use std::sync::Arc;

use rsmagnet::gate::HeldReason;
use rsmagnet::text::printable;
use rsmagnet::worker::ipc::{
    Cause, Check, GateStep, JobStatus, NetworkState, NetworkStatus, Request, Response,
};
use rsmagnet::worker::queue::{FileState, JobFile, JobState};
use serde::Serialize;
use tauri::State;

use crate::worker_link::WorkerLink;

#[derive(Debug, Serialize)]
pub struct QueueSnapshot {
    jobs: Vec<JobView>,
    vpn: VpnView,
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

/// The error is a sentence for the user.
#[tauri::command]
pub async fn read_queue(link: State<'_, Arc<WorkerLink>>) -> Result<QueueSnapshot, String> {
    let link = Arc::clone(&link);
    let read = tauri::async_runtime::spawn_blocking(move || read(&link)).await;
    read.map_err(|e| e.to_string())
        .flatten()
        .map_err(|problem| format!("Cannot read the queue: {}", one_line(&problem)))
}

fn read(link: &WorkerLink) -> Result<QueueSnapshot, String> {
    let jobs = match ask(link, &Request::List)? {
        Response::Jobs(jobs) => jobs,
        _ => return Err(UNEXPECTED.to_owned()),
    };
    let network = match ask(link, &Request::Network)? {
        Response::Network(network) => network,
        _ => return Err(UNEXPECTED.to_owned()),
    };
    Ok(QueueSnapshot::new(jobs, network))
}

pub(crate) const UNEXPECTED: &str = "the background worker gave an unexpected answer";

fn ask(link: &WorkerLink, request: &Request) -> Result<Response, String> {
    link.request(request)
        .map_err(|e| e.to_string())?
        .map_err(|failure| failure.message)
}

/// Programs report problems over several lines.
pub(crate) fn one_line(text: &str) -> String {
    printable(&text.split_whitespace().collect::<Vec<_>>().join(" "))
}

impl QueueSnapshot {
    fn new(jobs: Vec<JobStatus>, network: NetworkStatus) -> Self {
        Self {
            jobs: jobs.into_iter().map(JobView::from).collect(),
            vpn: network.into(),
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
