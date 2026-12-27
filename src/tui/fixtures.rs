//! Jobs and torrents for the tests of the interface.

use std::fs::{self, File};
use std::num::{NonZeroU32, NonZeroUsize};
use std::path::Path;
use std::time::{Duration, SystemTime};

use mmagnet::adapter_kind::AdapterKind;
use mmagnet::config::Config;
use mmagnet::gate::HeldReason;
use mmagnet::safety::allowlist::Allowlist;
use mmagnet::settings::AdapterChoice;
use mmagnet::worker::ipc::{
    JobStatus, NetworkState, NetworkStatus, Preview, PreviewFile, Progress, Request, Response,
    Source,
};
use mmagnet::worker::queue::{FileState, Job, JobFile, JobState};

use super::app::{App, Screen};
use tempfile::TempDir;

/// A temp folder with these files, each newer than the one before and holding its own name.
pub fn folder(names: &[&str]) -> TempDir {
    let folder = tempfile::tempdir().expect("temp dir");
    for (age, name) in names.iter().rev().enumerate() {
        let path = folder.path().join(name);
        fs::write(&path, name).expect("file");
        let age = Duration::from_secs(60 * (age as u64 + 1));
        let file = File::options().write(true).open(path).expect("open");
        file.set_modified(SystemTime::now() - age).expect("time");
    }
    folder
}

/// The add dialog, with this as the downloads folder.
pub fn adding(downloads: &Path) -> App {
    let mut app = App::default();
    app.downloads = Some(downloads.to_owned());
    app.start_add();
    app
}

/// A config with these two settings. No test touches its folders.
pub fn config(upload_limit_kbps: u32, max_active: usize) -> Config {
    Config {
        quarantine_dir: "quarantine".into(),
        output_dir: "output".into(),
        state_dir: "state".into(),
        allowlist: Allowlist::default(),
        upload_limit_kbps: NonZeroU32::new(upload_limit_kbps).expect("nonzero"),
        download_limit_kbps: None,
        max_active: NonZeroUsize::new(max_active).expect("nonzero"),
        keep_awake: true,
        vpn_adapter: None,
    }
}

pub fn held(index: usize, name: &str, reason: HeldReason, detail: &str) -> JobFile {
    JobFile {
        index,
        path: vec![name.to_owned()],
        size: 3 << 20,
        state: FileState::Held {
            reason,
            detail: detail.to_owned(),
        },
    }
}

pub fn job(id: &str, name: &str, state: JobState, files: Vec<JobFile>) -> JobStatus {
    JobStatus {
        job: Job {
            id: id.to_owned(),
            name: Some(name.to_owned()),
            info_hash: id.to_owned(),
            magnet: None,
            origin: None,
            requested: None,
            imported: false,
            web: None,
            state,
            paused: None,
            detail: None,
            files,
            reached: None,
        },
        progress: (state == JobState::Downloading).then_some(Progress {
            done_bytes: 45,
            total_bytes: 100,
            bytes_per_second: 1_300_000,
            upload_bytes_per_second: 51_200,
        }),
        waiting: None,
        cause: None,
        peers: None,
        check: None,
    }
}

/// The interface after the queue has been read.
pub fn listing(jobs: Vec<JobStatus>) -> App {
    let mut app = App::default();
    app.receive(&Request::List, Ok(Response::Jobs(jobs)));
    app
}

/// An adapter that is connected, or listed as not connected.
pub fn adapter(name: &str, connected: bool) -> AdapterChoice {
    AdapterChoice {
        name: name.to_owned(),
        kind: AdapterKind::Other,
        connected,
        problem: (!connected).then(|| "not connected".to_owned()),
    }
}

/// Takes in what the worker says about the lock.
pub fn network(app: &mut App, vpn_adapter: Option<&str>, state: NetworkState) {
    let status = NetworkStatus {
        vpn_adapter: vpn_adapter.map(str::to_owned),
        state,
    };
    app.receive(&Request::Network, Ok(Response::Network(status)));
}

/// The interface showing the file picker for these files.
pub fn picking(files: &[(&str, bool)]) -> App {
    let source = Source::Magnet("magnet:?xt=urn:btih:test".to_owned());
    let files = files
        .iter()
        .enumerate()
        .map(|(index, &(name, allowlisted))| PreviewFile {
            index,
            path: name.split('/').map(str::to_owned).collect(),
            size: 1 << 20,
            allowlisted,
        })
        .collect();
    let mut app = App::default();
    app.screen = Screen::Loading {
        typed: String::new(),
        source: source.clone(),
        origin: None,
    };
    let preview = Preview {
        name: "Some Show".to_owned(),
        info_hash: "test".to_owned(),
        files,
    };
    app.receive(&Request::Preview { source }, Ok(Response::Preview(preview)));
    app
}
