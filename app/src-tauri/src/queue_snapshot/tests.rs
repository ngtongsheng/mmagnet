use rsmagnet::worker::ipc::Progress;
use rsmagnet::worker::queue::{Job, PauseReason, Reached};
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
    serde_json::to_value(QueueSnapshot::new(jobs, network)).expect("serialize")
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
