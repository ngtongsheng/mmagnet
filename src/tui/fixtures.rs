//! Jobs and torrents for the tests of the interface.

use rsmagnet::gate::HeldReason;
use rsmagnet::worker::ipc::{JobStatus, Preview, PreviewFile, Progress, Request, Response, Source};
use rsmagnet::worker::queue::{FileState, Job, JobFile, JobState};

use super::app::{App, Screen};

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
            requested: None,
            imported: false,
            state,
            detail: None,
            files,
        },
        progress: (state == JobState::Downloading).then_some(Progress {
            done_bytes: 45,
            total_bytes: 100,
            bytes_per_second: 1_300_000,
            upload_bytes_per_second: 51_200,
        }),
    }
}

/// The interface after the queue has been read.
pub fn listing(jobs: Vec<JobStatus>) -> App {
    let mut app = App::default();
    app.receive(&Request::List, Ok(Response::Jobs(jobs)));
    app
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
    };
    let preview = Preview {
        name: "Some Show".to_owned(),
        info_hash: "test".to_owned(),
        files,
    };
    app.receive(&Request::Preview { source }, Ok(Response::Preview(preview)));
    app
}
