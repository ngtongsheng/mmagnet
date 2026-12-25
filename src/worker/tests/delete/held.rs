//! Deleting one held file of a job.

use super::*;
use crate::gate::HeldReason;

fn held(index: usize, path: &[&str], reason: HeldReason) -> JobFile {
    JobFile {
        index,
        path: path.iter().map(|&name| name.to_owned()).collect(),
        size: 4,
        state: FileState::Held {
            reason,
            detail: "why".to_owned(),
        },
    }
}

fn deleted_for_good() -> Reply {
    deleted(&[])
}

fn refused(reply: &Reply, kind: FailureKind) -> bool {
    matches!(reply, Err(failure) if failure.kind == kind)
}

impl Home {
    async fn delete_held(&self, id: &str, file: usize) -> Reply {
        let id = id.to_owned();
        self.ask(Request::DeleteHeld { id, file }).await
    }

    /// A job without a transfer, with its held files in quarantine.
    async fn plant_held(&self, state: JobState, files: Vec<JobFile>) -> String {
        let torrent = self.torrent("Show", &[("a.srt", &subtitles("held"))]).await;
        let new = NewJob {
            name: Some("Show".to_owned()),
            ..torrent.new_job()
        };
        let id = plant(&self.config.state_dir, new, state, files.clone());
        for file in files {
            if matches!(file.state, FileState::Held { .. }) {
                let path: PathBuf = file.path.iter().collect();
                write_file(&self.files_dir(&id).join(path), "held");
            }
        }
        id
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn one_of_two_held_files_goes_and_the_job_stays_held() {
    bounded(async {
        let home = Home::new();
        let other = held(1, &["b.exe"], HeldReason::NotAllowlisted);
        // A threat cannot be released, but it can be deleted.
        let files = vec![
            held(0, &["sub", "a.exe"], HeldReason::Threat),
            other.clone(),
        ];
        let id = home.plant_held(JobState::Held, files).await;
        let _worker = home.start(NO_THREAT, vec![]).await;

        assert_eq!(home.delete_held(&id, 0).await, deleted_for_good());
        let job = home.job(&id).await;
        assert_eq!((job.state, job.files), (JobState::Held, vec![other]));
        assert!(!home.files_dir(&id).join("sub").join("a.exe").exists());
        assert!(home.files_dir(&id).join("b.exe").exists());
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn after_the_last_held_file_a_job_with_delivered_files_is_done() {
    bounded(async {
        let home = Home::new();
        let path = home.config.output_dir.join("Show").join("a.srt");
        write_file(&path, "mine");
        let kept = delivered(0, &path, 4);
        let files = vec![kept.clone(), held(1, &["b.exe"], HeldReason::Unscanned)];
        let id = home.plant_held(JobState::Held, files).await;
        let _worker = home.start(NO_THREAT, vec![]).await;

        assert_eq!(home.delete_held(&id, 1).await, deleted_for_good());
        let job = home.job(&id).await;
        assert_eq!((job.state, job.detail), (JobState::Done, None));
        assert_eq!(job.files, vec![kept]);
        assert!(!home.config.quarantine_dir.join(&id).exists());
        assert!(path.exists());
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn after_the_last_held_file_a_job_without_delivered_files_is_deleted() {
    bounded(async {
        let home = Home::new();
        let files = vec![held(0, &["a.exe"], HeldReason::NotAllowlisted)];
        let id = home.plant_held(JobState::Held, files).await;
        let _worker = home.start(NO_THREAT, vec![]).await;

        assert_eq!(home.delete_held(&id, 0).await, deleted_for_good());
        assert!(home.is_gone(&id));
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_missing_file_counts_as_removed() {
    bounded(async {
        let home = Home::new();
        let files = vec![held(0, &["sub", "a.exe"], HeldReason::Missing)];
        let id = home.plant_held(JobState::Held, files).await;
        fs::remove_dir_all(home.files_dir(&id)).expect("remove");
        let _worker = home.start(NO_THREAT, vec![]).await;

        assert_eq!(home.delete_held(&id, 0).await, deleted_for_good());
        assert!(home.is_gone(&id));
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn only_a_held_file_of_a_held_job_is_deleted() {
    bounded(async {
        let home = Home::new();
        let path = home.config.output_dir.join("Show").join("a.srt");
        write_file(&path, "mine");
        let files = vec![
            delivered(0, &path, 4),
            held(1, &["b.exe"], HeldReason::NotAllowlisted),
        ];
        let id = home.plant_held(JobState::Held, files.clone()).await;
        let _worker = home.start(NO_THREAT, vec![]).await;

        for not_held in [0, 7] {
            let reply = home.delete_held(&id, not_held).await;
            assert!(refused(&reply, FailureKind::Refused), "{reply:?}");
        }
        assert_eq!(home.job(&id).await.files, files);
        assert!(path.exists() && home.files_dir(&id).join("b.exe").exists());
        let unknown = home.delete_held("nope", 0).await;
        assert!(refused(&unknown, FailureKind::NoSuchJob), "{unknown:?}");
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_job_that_is_not_held_keeps_its_files() {
    bounded(async {
        let home = Home::new();
        let files = vec![held(0, &["a.exe"], HeldReason::NotAllowlisted)];
        let id = home.plant_held(JobState::Cancelled, files.clone()).await;
        let _worker = home.start(NO_THREAT, vec![]).await;

        let reply = home.delete_held(&id, 0).await;
        assert!(refused(&reply, FailureKind::Failed), "{reply:?}");
        assert_eq!(home.job(&id).await.files, files);
        assert!(home.files_dir(&id).join("a.exe").exists());
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_link_in_place_of_a_held_file_or_its_folder_is_not_followed() {
    bounded(async {
        let home = Home::new();
        let elsewhere = home.root.path().join("mine");
        write_file(&elsewhere.join("a.exe"), "mine");
        let files = vec![
            held(0, &["a.exe"], HeldReason::NotAllowlisted),
            held(1, &["sub", "a.exe"], HeldReason::NotAllowlisted),
        ];
        let id = home.plant_held(JobState::Held, files.clone()).await;
        let folder = home.files_dir(&id);
        fs::remove_file(folder.join("a.exe")).expect("remove");
        link_folder(&folder.join("a.exe"), &elsewhere);
        fs::remove_dir_all(folder.join("sub")).expect("remove");
        link_folder(&folder.join("sub"), &elsewhere);
        let _worker = home.start(NO_THREAT, vec![]).await;

        for linked in [0, 1] {
            let reply = home.delete_held(&id, linked).await;
            assert!(refused(&reply, FailureKind::Failed), "{reply:?}");
        }
        assert_eq!(home.job(&id).await.files, files);
        assert!(elsewhere.join("a.exe").exists());
    })
    .await;
}

/// A handed over job has no torrent, so a file's number is its place in the job's list.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread")]
async fn a_deleted_file_of_a_handed_over_job_leaves_the_numbers_of_the_others() {
    bounded(async {
        let home = Home::new();
        let quarantine = &home.config.quarantine_dir;
        let files = [("a.exe", "one"), ("b.exe", "two"), ("c.exe", "three")];
        let handoff = download(quarantine, ID, "Show", &files);
        handoff::write(quarantine, &handoff).expect("written");
        let _worker = home.start(NO_THREAT, vec![]).await;
        home.ask(Request::Sweep).await.expect("swept");
        home.wait_for(ID, JobState::is_final).await;

        assert_eq!(home.delete_held(ID, 0).await, deleted_for_good());
        let release = Request::Release {
            id: ID.to_owned(),
            file: 2,
        };
        let path = home.config.output_dir.join("Show").join("c.exe");
        let released = Ok(Response::Released { path: path.clone() });
        assert_eq!(home.ask(release).await, released);
        assert_eq!(fs::read_to_string(path).expect("read"), "three");
        assert!(home.files_dir(ID).join("b.exe").exists());
    })
    .await;
}
