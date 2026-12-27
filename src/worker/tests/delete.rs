use std::sync::atomic::{AtomicBool, Ordering::SeqCst};

use super::*;
use crate::handoff;
use crate::handoff::tests::{download, link_folder};

mod held;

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
        self.ask(Request::Delete {
            id,
            downloads,
            torrent: false,
        })
        .await
    }

    async fn delete_with_torrent(&self, id: &str, downloads: bool) -> Reply {
        let id = id.to_owned();
        self.ask(Request::Delete {
            id,
            downloads,
            torrent: true,
        })
        .await
    }

    /// An ended job that was added from `origin`, and the contents of its .torrent file.
    async fn plant_from(
        &self,
        name: &str,
        origin: &Path,
        files: Vec<JobFile>,
    ) -> (String, Vec<u8>) {
        let torrent = self.torrent(name, &[("a.srt", &subtitles(name))]).await;
        let new = NewJob {
            origin: Some(origin.to_owned()),
            ..torrent.new_job()
        };
        let id = plant(&self.config.state_dir, new, JobState::Done, files);
        (id, torrent.bytes)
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

/// Files only leave quarantine on Windows.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread")]
async fn a_second_download_lands_beside_the_first_and_is_deleted_alone() {
    bounded(async {
        let home = Home::new();
        let content = subtitles("twice");
        let torrent = home.torrent("Show", &[("a.srt", &content)]).await;
        let (_peer, address) = peer(&[&torrent], None).await;
        let _worker = home.start(NO_THREAT, vec![address]).await;
        let show = home.config.output_dir.join("Show");
        let (first, second) = (show.join("a.srt"), show.join("a (2).srt"));

        let mut ids = Vec::new();
        for path in [&first, &second] {
            let id = home.add(torrent.source(), None).await;
            let job = home.wait_for(&id, JobState::is_final).await;
            assert_eq!(job.state, JobState::Done, "{job:?}");
            assert_eq!(job.files[0].state, FileState::Clean { path: path.clone() });
            assert_eq!(fs::read_to_string(path).expect("read"), content);
            ids.push(id);
        }

        assert_eq!(home.delete(&ids[1], true).await, deleted(&[&second]));
        assert!(!second.exists());
        assert_eq!(fs::read_to_string(&first).expect("read"), content);
        assert_eq!(home.job(&ids[0]).await.state, JobState::Done);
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

#[tokio::test(flavor = "multi_thread")]
async fn the_torrent_file_a_job_was_added_from_is_moved_only_on_request() {
    bounded(async {
        let home = Home::new();
        let _worker = home.start(NO_THREAT, vec![]).await;
        let folder = home.root.path().join("mine");
        fs::create_dir(&folder).expect("create dir");
        // The user's folder may be a link, the file may not.
        let link = home.root.path().join("link");
        link_folder(&link, &folder);
        let origin = link.join("show.torrent");
        let torrent = home.torrent("show", &[("a.srt", "1234")]).await;
        fs::write(&origin, &torrent.bytes).expect("write");
        for with_torrent in [false, true] {
            let added = home
                .ask(Request::Add {
                    source: torrent.source(),
                    files: None,
                    origin: Some(origin.clone()),
                })
                .await;
            let Ok(Response::Added { id }) = added else {
                panic!("not added: {added:?}");
            };
            assert_eq!(home.job(&id).await.origin.as_ref(), Some(&origin));
            if with_torrent {
                let reply = home.delete_with_torrent(&id, false).await;
                assert_eq!(reply, deleted(&[&origin]));
            } else {
                assert_eq!(home.delete(&id, true).await, deleted(&[]));
            }
            assert!(home.is_gone(&id));
            assert_eq!(origin.exists(), !with_torrent);
        }
        assert!(folder.exists());
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_origin_must_be_the_absolute_path_of_a_torrent_file() {
    bounded(async {
        let home = Home::new();
        let _worker = home.start(NO_THREAT, vec![]).await;
        let torrent = home.torrent("show", &[("a.srt", "1234")]).await;
        let magnet = Source::Magnet(format!("magnet:?xt=urn:btih:{}", torrent.info_hash));
        let absolute = home.root.path().join("show.torrent");
        let relative = PathBuf::from("show.torrent");
        for (source, origin) in [(torrent.source(), relative), (magnet, absolute)] {
            let refused = home
                .ask(Request::Add {
                    source,
                    files: None,
                    origin: Some(origin),
                })
                .await;
            assert!(matches!(refused, Err(f) if f.kind == FailureKind::Invalid));
        }
        assert!(home.jobs().await.is_empty());
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_torrent_file_that_may_not_be_the_jobs_own_is_left_alone() {
    bounded(async {
        let home = Home::new();
        let folder = home.root.path().join("mine");
        fs::create_dir(&folder).expect("create dir");
        let changed = folder.join("changed.torrent");
        let longer = folder.join("longer.torrent");
        let linked = folder.join("linked.torrent");
        let directory = folder.join("directory.torrent");
        let missing = folder.join("no folder").join("missing.torrent");

        let (changed_id, mut bytes) = home.plant_from("changed", &changed, vec![]).await;
        // Same size, so only the content tells.
        *bytes.last_mut().expect("not empty") ^= 1;
        fs::write(&changed, bytes).expect("write");
        let (longer_id, mut bytes) = home.plant_from("longer", &longer, vec![]).await;
        bytes.push(b'e');
        fs::write(&longer, bytes).expect("write");
        let (linked_id, _) = home.plant_from("linked", &linked, vec![]).await;
        link_folder(&linked, &folder);
        let (directory_id, _) = home.plant_from("directory", &directory, vec![]).await;
        fs::create_dir(&directory).expect("create dir");
        let (missing_id, _) = home.plant_from("missing", &missing, vec![]).await;
        let _worker = home.start(NO_THREAT, vec![]).await;

        for (id, path, reason) in [
            (changed_id, &changed, "content has changed"),
            (longer_id, &longer, "content has changed"),
            (linked_id, &linked, "link"),
            (directory_id, &directory, "not a regular file"),
        ] {
            let reply = home.delete_with_torrent(&id, true).await;
            let Ok(Response::Deleted { trashed, problems }) = reply else {
                panic!("not deleted: {reply:?}");
            };
            assert!(trashed.is_empty());
            assert_eq!(problems.len(), 1, "{problems:?}");
            assert!(problems[0].contains(reason), "{reason}: {problems:?}");
            assert!(path.exists(), "{path:?}");
            assert!(home.is_gone(&id));
        }
        let reply = home.delete_with_torrent(&missing_id, true).await;
        assert_eq!(reply, deleted(&[]));
        assert!(home.is_gone(&missing_id));
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_torrent_file_that_two_jobs_came_from_goes_with_the_last_one() {
    bounded(async {
        let home = Home::new();
        let folder = home.root.path().join("mine");
        fs::create_dir(&folder).expect("create dir");
        let link = home.root.path().join("link");
        link_folder(&link, &folder);
        let origin = folder.join("shared.torrent");
        let (first, _) = home.plant_from("shared", &origin, vec![]).await;
        let same = link.join("shared.torrent");
        let (second, bytes) = home.plant_from("shared", &same, vec![]).await;
        fs::write(&origin, bytes).expect("write");
        let _worker = home.start(NO_THREAT, vec![]).await;

        let reply = home.delete_with_torrent(&first, false).await;
        let Ok(Response::Deleted { trashed, problems }) = reply else {
            panic!("not deleted: {reply:?}");
        };
        assert!(trashed.is_empty());
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains(&second), "{problems:?}");
        assert!(origin.exists());

        let reply = home.delete_with_torrent(&second, false).await;
        assert_eq!(reply, deleted(&[&same]));
        assert!(!origin.exists());
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_torrent_file_that_cannot_be_moved_keeps_the_job_and_its_downloads() {
    bounded(async {
        let home = Home::new();
        let origin = home.root.path().join("stuck.torrent");
        let download = home.config.output_dir.join("a.srt");
        write_file(&download, "1234");
        let files = vec![delivered(0, &download, 4)];
        let (id, bytes) = home.plant_from("kept", &origin, files).await;
        fs::write(&origin, bytes).expect("write");
        let _worker = home.start(NO_THREAT, vec![]).await;

        let before = home.jobs().await;
        let refused = home.delete_with_torrent(&id, true).await;
        assert!(matches!(refused, Err(f) if f.message.contains("stuck.torrent")));
        assert_eq!(home.jobs().await, before);
        assert!(origin.exists());
        assert!(download.exists());

        assert_eq!(home.delete(&id, true).await, deleted(&[&download]));
        assert!(home.is_gone(&id));
        assert!(origin.exists());
    })
    .await;
}
