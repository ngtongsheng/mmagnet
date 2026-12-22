use std::sync::atomic::{AtomicBool, Ordering::SeqCst};

use super::*;
use crate::handoff;
use crate::handoff::tests::{download, link_folder};

const ID: &str = "0a1b2c3d";

fn deleted(trashed: &[&Path]) -> Reply {
    Ok(Response::Deleted {
        trashed: trashed.iter().map(|&path| path.to_owned()).collect(),
        problems: vec![],
    })
}

fn delivered(index: usize, path: &Path, size: usize) -> JobFile {
    JobFile {
        index,
        path: vec![format!("{index}.srt")],
        size: size as u64,
        state: FileState::Clean {
            path: path.to_owned(),
        },
    }
}

fn write_file(path: &Path, content: &str) {
    fs::create_dir_all(path.parent().expect("parent")).expect("create dir");
    fs::write(path, content).expect("write");
}

impl Home {
    async fn delete(&self, id: &str, downloads: bool) -> Reply {
        let id = id.to_owned();
        self.ask(Request::Delete { id, downloads }).await
    }

    /// A job without a transfer, as an earlier worker would have left it.
    async fn plant(&self, name: &str, state: JobState, files: Vec<JobFile>) -> String {
        let torrent = self.torrent(name, &[("a.srt", &subtitles(name))]).await;
        let id = plant(&self.config.state_dir, torrent.new_job(), state, files);
        write_file(&self.files_dir(&id).join("a.srt"), "left over");
        id
    }

    fn is_gone(&self, id: &str) -> bool {
        let torrent = self.config.state_dir.join("torrents").join(id);
        let saved = Queue::open(&self.config.state_dir).expect("open");
        saved.get(id).is_err()
            && !torrent.with_extension("torrent").exists()
            && !self.config.quarantine_dir.join(id).exists()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn active_and_queued_jobs_are_stopped_and_deleted_and_the_next_one_starts() {
    bounded(async {
        let home = Home::new();
        let worker = home.start(NO_THREAT, vec![]).await;
        let mut ids = Vec::new();
        for name in ["one", "two", "three", "four"] {
            let torrent = home.torrent(name, &[("a.srt", &subtitles(name))]).await;
            ids.push(home.add(torrent.source(), None).await);
        }
        let downloading = |state| state == JobState::Downloading;
        home.wait_for(&ids[0], downloading).await;
        home.wait_for(&ids[1], downloading).await;

        assert_eq!(home.job(&ids[2]).await.state, JobState::Queued);
        assert_eq!(home.delete(&ids[2], true).await, deleted(&[]));
        assert!(home.is_gone(&ids[2]));

        assert!(home.files_dir(&ids[0]).exists());
        assert_eq!(home.delete(&ids[0], false).await, deleted(&[]));
        assert!(home.is_gone(&ids[0]));
        home.wait_for(&ids[3], downloading).await;
        assert_eq!(home.job(&ids[1]).await.state, JobState::Downloading);
        assert_eq!(home.jobs().await.len(), 2);
        assert_eq!(worker.torrents.uploads().map(|t| t.len()), Some(2));
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ended_jobs_are_deleted_one_by_one_and_downloads_stay_unless_asked_for() {
    bounded(async {
        let home = Home::new();
        let ended = ALL_STATES.into_iter().filter(|state| state.is_final());
        let mut jobs = Vec::new();
        for state in ended {
            let name = state.to_string();
            let path = home.config.output_dir.join(&name).join("a.srt");
            write_file(&path, "mine");
            let id = home.plant(&name, state, vec![delivered(0, &path, 4)]).await;
            jobs.push((id, path));
        }
        let _worker = home.start(NO_THREAT, vec![]).await;
        while let Some((id, path)) = jobs.pop() {
            assert_eq!(home.delete(&id, false).await, deleted(&[]));
            assert!(home.is_gone(&id));
            assert!(path.exists());
            let left: Vec<_> = home.jobs().await.into_iter().map(|job| job.id).collect();
            let expected: Vec<_> = jobs.iter().map(|(id, _)| id.clone()).collect();
            assert_eq!(left, expected);
            assert!(expected.iter().all(|id| home.files_dir(id).exists()));
        }
        let unknown = home.delete("nope", true).await;
        assert!(matches!(unknown, Err(f) if f.kind == FailureKind::NoSuchJob));
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_job_being_checked_is_not_deleted() {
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
        let quarantine = &home.config.quarantine_dir;
        let handoff = download(quarantine, ID, "Show", &[("a.srt", &subtitles("slow"))]);
        handoff::write(quarantine, &handoff).expect("written");
        let _worker = home.start(SLOW, vec![]).await;
        home.ask(Request::Sweep).await.expect("swept");
        let refused = home.delete(ID, true).await;
        assert!(matches!(refused, Err(f) if f.message.contains("try again shortly")));
        assert_eq!(home.job(ID).await.state, JobState::Checking);
        assert!(home.files_dir(ID).join("a.srt").exists());

        drop(finish);
        home.wait_for(ID, JobState::is_final).await;
        assert!(home.delete(ID, false).await.is_ok());
        assert!(home.is_gone(ID));
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn only_unchanged_files_inside_the_output_folder_go_to_the_recycle_bin() {
    bounded(async {
        let home = Home::new();
        let output = &home.config.output_dir;
        let elsewhere = home.root.path().join("elsewhere");
        let good = output.join("Show").join("s1").join("good.srt");
        let missing = output.join("Show").join("s2").join("missing.srt");
        let changed = output.join("Other").join("changed.srt");
        let shared = output.join("Shared").join("shared.srt");
        let outside = elsewhere.join("outside.srt");
        for path in [&good, &shared, &outside] {
            write_file(path, "1234");
        }
        write_file(&changed, "edited by the user");
        fs::create_dir_all(missing.parent().expect("parent")).expect("create dir");
        link_folder(&output.join("Link"), &elsewhere);
        let climbing = output.join("..").join("elsewhere").join("outside.srt");
        let linked = output.join("Link").join("outside.srt");
        let skipped = [
            (&changed, "size"),
            (&outside, "outside"),
            (&climbing, "outside"),
            (&linked, "link"),
            (output, "outside"),
            (&shared, "delivered it too"),
        ];
        let mut files = vec![delivered(0, &good, 4), delivered(1, &missing, 4)];
        for (path, _) in skipped {
            files.push(delivered(files.len(), path, 4));
        }
        let id = home.plant("mixed", JobState::Done, files).await;
        let other = vec![delivered(0, &shared, 4)];
        let other = home.plant("other", JobState::Done, other).await;
        let _worker = home.start(NO_THREAT, vec![]).await;

        let reply = home.delete(&id, true).await;
        let Ok(Response::Deleted { trashed, problems }) = reply else {
            panic!("not deleted: {reply:?}");
        };
        assert_eq!(trashed, [good]);
        assert_eq!(problems.len(), skipped.len(), "{problems:?}");
        for (problem, (_, reason)) in problems.iter().zip(skipped) {
            assert!(problem.contains(reason), "{reason}: {problem}");
        }
        assert!(home.is_gone(&id));
        assert!(!output.join("Show").exists());
        for path in [&changed, &shared, &outside, &linked] {
            assert!(path.exists(), "{path:?}");
        }

        assert_eq!(home.delete(&other, true).await, deleted(&[&shared]));
        assert!(!output.join("Shared").exists());
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_that_cannot_be_moved_keeps_the_job_for_another_try() {
    bounded(async {
        let home = Home::new();
        let show = home.config.output_dir.join("Show");
        let (first, stuck) = (show.join("first.srt"), show.join("stuck.srt"));
        write_file(&first, "1234");
        write_file(&stuck, "1234");
        let files = vec![delivered(0, &first, 4), delivered(1, &stuck, 4)];
        let id = home.plant("kept", JobState::Done, files).await;
        let _worker = home.start(NO_THREAT, vec![]).await;

        let before = home.jobs().await;
        let refused = home.delete(&id, true).await;
        assert!(matches!(refused, Err(f) if f.message.contains("stuck.srt")));
        assert_eq!(home.jobs().await, before);
        assert!(home.files_dir(&id).exists());
        assert!(stuck.exists());

        fs::remove_file(&stuck).expect("remove");
        assert_eq!(home.delete(&id, true).await, deleted(&[]));
        assert!(home.is_gone(&id));
        assert!(!show.exists());
        assert!(home.config.output_dir.exists());
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_handed_over_job_is_deleted_with_its_downloads() {
    bounded(async {
        let home = Home::new();
        let quarantine = &home.config.quarantine_dir;
        let handoff = download(quarantine, ID, "Show", &[("a.srt", "1234")]);
        handoff::write(quarantine, &handoff).expect("written");
        let path = home.config.output_dir.join("Show").join("a.srt");
        write_file(&path, "1234");
        let mut job = super::super::sweep::ready_job(handoff);
        job.state = JobState::Done;
        job.files[0].state = FileState::Released { path: path.clone() };
        let mut queue = Queue::open(&home.config.state_dir).expect("open");
        queue.import(job).expect("import");

        let _worker = home.start(NO_THREAT, vec![]).await;
        assert_eq!(home.delete(ID, true).await, deleted(&[&path]));
        assert!(home.is_gone(ID));
        assert!(!path.exists());
        // Its manifest is gone too, so a sweep does not bring it back.
        home.ask(Request::Sweep).await.expect("swept");
        assert!(home.jobs().await.is_empty());
    })
    .await;
}
