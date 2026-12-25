use mmagnet::worker::ipc::{Failure, Progress};
use mmagnet::worker::queue::{Job, PauseReason, Reached, WebSource};
use serde_json::Value;

use super::*;

fn status(id: &str, name: &str, state: JobState) -> JobStatus {
    JobStatus {
        job: Job {
            id: id.to_owned(),
            name: Some(name.to_owned()),
            info_hash: "ab".repeat(20),
            magnet: None,
            origin: None,
            requested: None,
            imported: false,
            web: None,
            state,
            paused: None,
            detail: None,
            files: vec![],
            reached: None,
        },
        progress: None,
        waiting: None,
        cause: None,
        peers: None,
        check: None,
    }
}

fn file(index: usize, path: &[&str], state: FileState) -> JobFile {
    JobFile {
        index,
        path: path.iter().map(|&part| part.to_owned()).collect(),
        size: 1000,
        state,
    }
}

fn held(reason: HeldReason, detail: &str) -> FileState {
    FileState::Held {
        reason,
        detail: detail.to_owned(),
    }
}

fn json(jobs: Vec<JobStatus>, network: NetworkStatus) -> Value {
    serde_json::to_value(QueueSnapshot::new(jobs, Some(network))).expect("serialize")
}

fn strings(value: &Value) -> Vec<&str> {
    match value {
        Value::String(text) => vec![text],
        Value::Array(items) => items.iter().flat_map(strings).collect(),
        Value::Object(fields) => fields.values().flat_map(strings).collect(),
        _ => vec![],
    }
}

#[test]
fn hostile_characters_do_not_reach_the_page() {
    const EVIL: &str = "a\u{202E}b\u{1b}[31m\u{200B}\nc";
    let mut job = status(EVIL, EVIL, JobState::Held);
    job.job.info_hash = EVIL.to_owned();
    job.job.detail = Some(EVIL.to_owned());
    job.waiting = Some(EVIL.to_owned());
    job.job.files = vec![file(0, &[EVIL, EVIL], held(HeldReason::Threat, EVIL))];
    let network = NetworkStatus {
        vpn_adapter: Some(EVIL.to_owned()),
        state: NetworkState::Held {
            reason: EVIL.to_owned(),
        },
    };
    let page = json(vec![job], network);
    assert_eq!(page["jobs"][0]["name"], "ab[31mc");
    assert_eq!(page["jobs"][0]["files"][0]["name"], "ab[31mc/ab[31mc");
    for text in strings(&page) {
        assert_eq!(text, printable(text));
    }
}

#[test]
fn a_torrent_file_is_named_without_its_folders_and_only_while_it_exists() {
    let folder = tempfile::tempdir().expect("temp");
    let torrent = folder.path().join("film.torrent");
    std::fs::write(&torrent, "").expect("write");
    let added_from = |origin: std::path::PathBuf| {
        let mut job = status("1", "film", JobState::Done);
        job.job.origin = Some(origin);
        json(vec![job], open_network())
    };

    let page = added_from(torrent);
    assert_eq!(page["jobs"][0]["torrent"], "film.torrent");
    let folder_name = folder.path().file_name().expect("name").to_string_lossy();
    for text in strings(&page) {
        assert!(!text.contains(&*folder_name), "{text}");
    }

    let gone = added_from(folder.path().join("gone.torrent"));
    assert_eq!(gone["jobs"][0]["torrent"], Value::Null);
}

fn open_network() -> NetworkStatus {
    NetworkStatus {
        vpn_adapter: None,
        state: NetworkState::Open,
    }
}

#[test]
fn a_web_download_is_marked_and_its_link_is_not_sent() {
    let mut job = status("w1", "manual.pdf", JobState::Downloading);
    job.job.web = Some(WebSource {
        url: "https://example.org/manual.pdf?key=secret".to_owned(),
        sha256: None,
        validator: None,
    });

    let sent = json(vec![job], open_network());

    assert_eq!(sent["jobs"][0]["web"], true);
    assert!(!sent.to_string().contains("example.org"), "{sent}");
}

#[test]
fn a_problem_becomes_one_line() {
    assert_eq!(one_line("not\r\n  started\u{202E}\n"), "not started");
}

/// `src/api.test.ts` reads the same file, so the two sides cannot drift apart.
#[test]
fn the_sample_of_the_page_is_what_the_window_sends() {
    let mut downloading = status("a1", "Night Film", JobState::Downloading);
    downloading.peers = Some(48);
    downloading.progress = Some(Progress {
        done_bytes: 600,
        total_bytes: 1000,
        bytes_per_second: 50,
        upload_bytes_per_second: 5,
    });
    downloading.job.files = vec![file(0, &["film.mkv"], FileState::Pending)];
    let folder = tempfile::tempdir().expect("temp");
    let torrent = folder.path().join("night-film.torrent");
    std::fs::write(&torrent, "").expect("write");
    downloading.job.origin = Some(torrent);

    let mut paused = status("a2", "paused.iso", JobState::Queued);
    paused.job.paused = Some(PauseReason::User);
    paused.job.reached = Some(Reached {
        done_bytes: 700,
        total_bytes: 1000,
    });
    paused.waiting = Some(PauseReason::User.to_string());
    paused.cause = Some(Cause::Paused);

    let mut checking = status("a3", "checked", JobState::Checking);
    checking.job.files = vec![file(4, &["cd1", "song.flac"], FileState::Pending)];
    checking.check = Some(Check {
        file: 4,
        running: Some(GateStep::AllowedType),
        passed: vec![GateStep::Scan],
    });

    let mut stopped = status("a4", "held", JobState::Held);
    let path = "secret-folder/film.mkv".into();
    stopped.job.files = vec![
        file(0, &["film.mkv"], FileState::Clean { path }),
        file(1, &["setup.exe"], held(HeldReason::NotAllowlisted, "exe")),
        file(
            2,
            &["film.srt"],
            FileState::Released {
                path: "secret-folder/film.srt".into(),
            },
        ),
    ];

    let mut failed = status("a5", "", JobState::Failed);
    failed.job.name = None;
    failed.job.detail = Some("no peer has the file list".to_owned());

    let network = NetworkStatus {
        vpn_adapter: Some("WireGuard".to_owned()),
        state: NetworkState::Locked { dns: true },
    };
    let sent = json(
        vec![downloading, paused, checking, stopped, failed],
        network,
    );
    let sample: Value =
        serde_json::from_str(include_str!("../../../src/queue-sample.json")).expect("sample");
    assert_eq!(sent, sample, "{sent:#}");
}

fn refused(kind: FailureKind) -> Reply {
    Err(Failure {
        kind,
        message: "bad request".to_owned(),
    })
}

#[test]
fn a_worker_too_old_to_know_the_network_gives_a_queue_without_vpn() {
    let queue = snapshot(|request| {
        Ok(match request {
            Request::List => Ok(Response::Jobs(vec![status("1", "a", JobState::Queued)])),
            _ => refused(FailureKind::Invalid),
        })
    })
    .expect("queue");
    let page = serde_json::to_value(queue).expect("serialize");
    assert_eq!(page["vpn"], Value::Null);
    assert_eq!(page["jobs"][0]["name"], "a");
}

#[test]
fn only_a_worker_that_cannot_be_reached_is_a_worker_error() {
    let gone = snapshot(|_| Err(io::ErrorKind::UnexpectedEof.into()));
    assert!(matches!(gone, Err(ReadError::Worker(_))), "{gone:?}");

    let unreadable = snapshot(|_| Err(io::ErrorKind::InvalidData.into()));
    assert!(matches!(unreadable, Err(ReadError::Other(_))));

    let failed = snapshot(|_| Ok(refused(FailureKind::Failed)));
    assert_eq!(
        failed.err(),
        Some(ReadError::Other(
            "Cannot read the queue: bad request".to_owned()
        ))
    );
}
