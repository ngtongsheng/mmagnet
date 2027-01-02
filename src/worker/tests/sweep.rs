use std::sync::atomic::{AtomicBool, Ordering::SeqCst};

use super::*;
use crate::handoff::tests::{download, link_folder, tamper};
use crate::handoff::{self, Handoff};
use ipc::Swept;

const ID: &str = "0a1b2c3d";

impl Home {
    async fn sweep(&self) -> Swept {
        match self.ask(Request::Sweep).await {
            Ok(Response::Swept(swept)) => swept,
            other => panic!("not swept: {other:?}"),
        }
    }

    async fn clean(&self) -> Vec<String> {
        match self.ask(Request::Clean).await {
            Ok(Response::Cleaned(cleaned)) if cleaned.problems.is_empty() => cleaned.ids,
            other => panic!("not cleaned: {other:?}"),
        }
    }

    fn job_dir(&self, id: &str) -> PathBuf {
        self.config.quarantine_dir.join(id)
    }

    /// Leaves a job in the quarantine as another install would.
    fn hand_off(&self, id: &str, files: &[(&str, &str)]) -> Handoff {
        let handoff = download(&self.config.quarantine_dir, id, "Show", files);
        handoff::write(&self.config.quarantine_dir, &handoff).expect("written");
        handoff
    }
}

fn swept(ids: &[&str]) -> Swept {
    Swept {
        ids: ids.iter().map(|&id| id.to_owned()).collect(),
        problems: vec![],
    }
}

#[cfg(windows)]
#[tokio::test(flavor = "multi_thread")]
async fn a_valid_handoff_ends_done_and_only_listed_files_leave() {
    bounded(async {
        let home = Home::new();
        let content = subtitles("handoff");
        home.hand_off(ID, &[("s/a.srt", &content)]);
        fs::write(home.files_dir(ID).join("unlisted.srt"), &content).expect("write");
        let worker = home.start(NO_THREAT, vec![]).await;

        assert_eq!(home.sweep().await, swept(&[ID]));
        let job = home.wait_for(ID, JobState::is_final).await;
        assert_eq!(job.state, JobState::Done, "{job:?}");
        assert_eq!(job.detail, None);
        let show = home.config.output_dir.join("Show");
        let moved = show.join("s").join("a.srt");
        assert_eq!(fs::read_to_string(moved).expect("read"), content);
        assert_eq!(fs::read_dir(show).expect("list").count(), 1);
        assert!(!home.job_dir(ID).exists());

        assert_eq!(home.sweep().await, swept(&[]));
        assert_eq!(home.jobs().await.len(), 1);
        assert_eq!(worker.torrents.uploads(), None);
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_tampered_handoff_ends_rejected_with_nothing_moved() {
    bounded(async {
        type Tamper = fn(&mut Handoff);
        let cases: [(&str, Tamper); 4] = [
            ("00000001", |h| {
                h.files[0].path = vec!["..".into(), "a.srt".into()]
            }),
            ("00000002", |h| h.files[0].size -= 1),
            ("00000003", |h| h.job_id = ID.to_owned()),
            ("00000004", |h| h.version += 1),
        ];
        let home = Home::new();
        let content = subtitles("tampered");
        let quarantine = &home.config.quarantine_dir;
        for (id, change) in cases {
            let mut handoff = download(quarantine, id, "Show", &[("a.srt", &content)]);
            change(&mut handoff);
            tamper(quarantine, id, &handoff);
        }
        // Would leave the job's folder if it were followed.
        fs::write(quarantine.join("00000001").join("a.srt"), &content).expect("write");
        let elsewhere = home.root.path().join("elsewhere");
        fs::create_dir(&elsewhere).expect("create dir");
        fs::write(elsewhere.join("handoff.json"), "mine").expect("write");
        link_folder(&quarantine.join("00000005"), &elsewhere);

        let _worker = home.start(NO_THREAT, vec![]).await;
        let mut answer = home.sweep().await;
        answer.ids.sort();
        let ids = ["00000001", "00000002", "00000003", "00000004", "00000005"];
        assert_eq!(answer, swept(&ids));
        for id in ids {
            let job = home.job(id).await;
            assert_eq!(job.state, JobState::Rejected);
            assert!(job.detail.is_some_and(|d| d.contains("refused")), "{id}");
        }
        assert!(!home.config.output_dir.exists());
        for (id, _) in cases {
            assert!(home.files_dir(id).join("a.srt").exists());
        }
        assert_eq!(home.sweep().await, swept(&[]));
        assert_eq!(home.jobs().await.len(), ids.len());

        assert_eq!(home.clean().await.len(), ids.len());
        assert_eq!(fs::read_dir(quarantine).expect("list").count(), 0);
        assert!(elsewhere.join("handoff.json").exists());
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_quarantine_that_cannot_be_listed_is_told_and_a_missing_one_is_empty() {
    bounded(async {
        let home = Home::new();
        let quarantine = &home.config.quarantine_dir;
        let _worker = home.start(NO_THREAT, vec![]).await;
        if quarantine.exists() {
            fs::remove_dir(quarantine).expect("remove");
        }
        assert_eq!(home.sweep().await, swept(&[]));

        fs::write(quarantine, "a file in its place").expect("write");
        let answer = home.sweep().await;
        assert!(answer.ids.is_empty());
        assert_eq!(answer.problems.len(), 1, "{answer:?}");
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_folder_without_a_manifest_is_left_alone() {
    bounded(async {
        let home = Home::new();
        let quarantine = &home.config.quarantine_dir;
        download(quarantine, ID, "Show", &[("a.srt", "unfinished")]);
        let mut misnamed = download(quarantine, "copy", "Show", &[("a.srt", "1")]);
        misnamed.job_id = "copy".to_owned();
        tamper(quarantine, "copy", &misnamed);
        let _worker = home.start(NO_THREAT, vec![]).await;

        let answer = home.sweep().await;
        assert_eq!(answer.ids, Vec::<String>::new());
        assert_eq!(answer.problems.len(), 1, "{answer:?}");
        assert!(answer.problems[0].contains("copy"), "{answer:?}");
        assert!(home.jobs().await.is_empty());
        assert!(home.clean().await.is_empty());
        for id in [ID, "copy"] {
            assert!(home.files_dir(id).join("a.srt").exists());
        }
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn sweeping_twice_imports_once_and_keeps_threats_held() {
    bounded(async {
        const THREAT: fn() -> FakeScanner = || FakeScanner(ScanOutcome::Threat("Fake".to_owned()));
        let home = Home::new();
        home.hand_off(ID, &[("a.srt", &subtitles("twice"))]);
        let _worker = home.start(THREAT, vec![]).await;
        assert_eq!(home.sweep().await, swept(&[ID]));
        let held = home.wait_for(ID, JobState::is_final).await;
        assert_eq!(held.state, JobState::Held);
        // The folder and its manifest are still there.
        assert!(home.files_dir(ID).join("a.srt").exists());
        assert_eq!(home.sweep().await, swept(&[]));
        assert_eq!(home.jobs().await, [held]);
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_later_sweep_scans_unscanned_files_again() {
    static READY: AtomicBool = AtomicBool::new(false);
    const LATE: fn() -> FakeScanner = || {
        FakeScanner(if READY.load(SeqCst) {
            ScanOutcome::NoThreat
        } else {
            ScanOutcome::Failed("not ready".to_owned())
        })
    };
    let reason = |job: &Job, index: usize| match &job.files[index].state {
        FileState::Held { reason, .. } => Some(*reason),
        _ => None,
    };
    bounded(async {
        let home = Home::new();
        let content = subtitles("unscanned");
        home.hand_off(ID, &[("a.srt", &content), ("notes.txt", "notes")]);
        let _worker = home.start(LATE, vec![]).await;
        home.sweep().await;
        let job = home.wait_for(ID, JobState::is_final).await;
        assert_eq!(reason(&job, 0), Some(HeldReason::Unscanned));
        assert_eq!(reason(&job, 1), Some(HeldReason::NotAllowlisted));

        READY.store(true, SeqCst);
        assert_eq!(home.sweep().await, swept(&[ID]));
        let job = home.wait_for(ID, JobState::is_final).await;
        assert_eq!(job.state, JobState::Held);
        // Files cannot leave quarantine on other systems yet.
        let expected = (!cfg!(windows)).then_some(HeldReason::NotMoved);
        assert_eq!(reason(&job, 0), expected);
        assert_eq!(reason(&job, 1), Some(HeldReason::NotAllowlisted));
        assert_eq!(home.sweep().await, swept(&[]));
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_long_scan_does_not_block_other_clients() {
    static FINISH: AtomicBool = AtomicBool::new(false);
    const SLOW: fn() -> FakeScanner = || {
        while !FINISH.load(SeqCst) {
            std::thread::sleep(Duration::from_millis(10));
        }
        FakeScanner(ScanOutcome::NoThreat)
    };
    /// Lets the scan end also if the test fails, or the runtime would wait for it for ever.
    struct Finish;
    impl Drop for Finish {
        fn drop(&mut self) {
            FINISH.store(true, SeqCst);
        }
    }
    bounded(async {
        let finish = Finish;
        let home = Home::new();
        home.hand_off(ID, &[("a.srt", &subtitles("slow"))]);
        let _worker = home.start(SLOW, vec![]).await;
        assert_eq!(home.sweep().await, swept(&[ID]));
        assert_eq!(home.job(ID).await.state, JobState::Checking);
        assert!(home.clean().await.is_empty());
        // Still busy, so the second client is told to wait for the same job.
        assert_eq!(home.sweep().await, swept(&[ID]));
        drop(finish);
        home.wait_for(ID, JobState::is_final).await;
        assert_eq!(home.jobs().await.len(), 1);
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_sweep_that_was_interrupted_is_finished_after_a_restart() {
    bounded(async {
        let home = Home::new();
        let handoffs = [
            home.hand_off(ID, &[("a.srt", &subtitles("pending"))]),
            home.hand_off("ffffffff", &[("b.srt", &subtitles("moved"))]),
        ];
        let moved = FileState::Clean {
            path: home.config.output_dir.join("b.srt"),
        };
        let mut queue = Queue::open(&home.config.state_dir).expect("open");
        for (handoff, state) in handoffs.iter().zip([FileState::Pending, moved]) {
            let mut job = super::super::sweep::ready_job(handoff.clone());
            job.files[0].state = state;
            queue.import(job).expect("import");
        }
        // The crash came after the last file had left and its folder was deleted.
        fs::remove_dir_all(home.job_dir("ffffffff")).expect("remove");

        let _worker = home.start(NO_THREAT, vec![]).await;
        home.sweep().await;
        let pending = home.wait_for(ID, JobState::is_final).await;
        // Files cannot leave quarantine on other systems yet.
        let finished = if cfg!(windows) {
            JobState::Done
        } else {
            JobState::Held
        };
        assert_eq!(pending.state, finished, "{pending:?}");
        let emptied = home.wait_for("ffffffff", JobState::is_final).await;
        assert_eq!(emptied.state, JobState::Done, "{emptied:?}");
        assert_eq!(home.jobs().await.len(), 2);
    })
    .await;
}
