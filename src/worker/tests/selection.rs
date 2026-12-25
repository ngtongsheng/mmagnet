use super::*;

/// The piece length of the test torrents.
const PIECE: usize = 16 << 10;
const SLOW: Option<NonZeroU32> = NonZeroU32::new(1 << 20);

/// Subtitles of exactly this many pieces, so the file shares none with its neighbours.
fn pieces(line: &str, count: usize) -> String {
    let mut content = subtitles(line);
    while content.len() < count * PIECE {
        content = content.repeat(2);
    }
    content.truncate(count * PIECE);
    content
}

fn downloading(state: JobState) -> bool {
    state == JobState::Downloading
}

fn failure(reply: Reply) -> Failure {
    reply.expect_err("refused")
}

impl Home {
    async fn select(&self, id: &str, files: &[usize]) -> Reply {
        let (id, files) = (id.to_owned(), files.to_vec());
        self.ask(Request::Select { id, files }).await
    }

    async fn files(&self, id: &str) -> (Preview, Vec<usize>) {
        match self.ask(Request::Files { id: id.to_owned() }).await {
            Ok(Response::Files { preview, picked }) => (preview, picked),
            other => panic!("no files: {other:?}"),
        }
    }

    /// Positions of the files with these names.
    async fn positions<const N: usize>(&self, torrent: &Torrent, names: [&str; N]) -> [usize; N] {
        let source = torrent.source();
        let Ok(Response::Preview(preview)) = self.ask(Request::Preview { source }).await else {
            panic!("no preview");
        };
        names.map(|name| {
            let is_it = |f: &&PreviewFile| f.path == [name];
            preview.files.iter().find(is_it).expect("file").index
        })
    }

    async fn wait_for_bytes(&self, id: &str, wanted: u64) {
        self.wait_for(id, downloading).await;
        loop {
            let Ok(Response::Jobs(jobs)) = self.ask(Request::List).await else {
                panic!("no list");
            };
            let status = jobs.iter().find(|s| s.job.id == id).expect("listed");
            assert_eq!(status.job.state, JobState::Downloading, "{status:?}");
            if status.progress.is_some_and(|p| p.done_bytes >= wanted) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// Waits for the end and checks that exactly these files arrived, complete.
    async fn expect_delivered(&self, id: &str, show: &str, files: &[(usize, &str, &str)]) {
        let job = self.wait_for(id, JobState::is_final).await;
        // Files cannot leave quarantine on other systems yet.
        let (state, folder) = if cfg!(windows) {
            (JobState::Done, self.config.output_dir.join(show))
        } else {
            (JobState::Held, self.files_dir(id))
        };
        assert_eq!(job.state, state, "{job:?}");
        let positions: Vec<_> = files.iter().map(|(index, ..)| *index).collect();
        assert_eq!(job.requested.as_ref(), Some(&positions));
        let listed: Vec<_> = job.files.iter().map(|file| file.index).collect();
        assert_eq!(listed, positions);
        for (_, name, content) in files {
            let arrived = fs::read_to_string(folder.join(name)).expect("read");
            assert!(arrived == *content, "{name} is not complete");
        }
        let count = fs::read_dir(folder).expect("read dir").count();
        assert_eq!(count, files.len());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_unpicked_during_the_download_is_not_delivered() {
    bounded(async {
        let home = Home::new();
        let (small, large) = (pieces("small", 2), pieces("large", 512));
        let files = [("a.srt", large.as_str()), ("b.srt", small.as_str())];
        let torrent = home.torrent("Less", &files).await;
        let (_peer, address) = peer(&[&torrent], SLOW).await;
        let _worker = home.start(NO_THREAT, vec![address]).await;
        let [a, b] = home.positions(&torrent, ["a.srt", "b.srt"]).await;
        let id = home.add(torrent.source(), None).await;
        home.wait_for_bytes(&id, 1).await;
        assert_eq!(home.files(&id).await.1, [a.min(b), a.max(b)]);

        assert_eq!(home.select(&id, &[b]).await, Ok(Response::Selected));
        let (preview, picked) = home.files(&id).await;
        assert_eq!(picked, [b]);
        assert_eq!(preview.files.len(), 2);
        let expected = [(b, "b.srt", small.as_str())];
        home.expect_delivered(&id, "Less", &expected).await;
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_added_during_the_download_is_delivered() {
    bounded(async {
        let home = Home::new();
        let (first, second) = (pieces("first", 128), pieces("second", 32));
        let files = [("a.srt", first.as_str()), ("b.srt", second.as_str())];
        let torrent = home.torrent("More", &files).await;
        let (_peer, address) = peer(&[&torrent], SLOW).await;
        let _worker = home.start(NO_THREAT, vec![address]).await;
        let [a, b] = home.positions(&torrent, ["a.srt", "b.srt"]).await;
        let id = home.add(torrent.source(), Some(vec![a])).await;
        home.wait_for(&id, downloading).await;

        // Out of order and with a repetition.
        let both = [a.max(b), a.min(b), a.max(b)];
        assert_eq!(home.select(&id, &both).await, Ok(Response::Selected));
        let mut expected = [(a, "a.srt", first.as_str()), (b, "b.srt", second.as_str())];
        expected.sort_unstable();
        home.expect_delivered(&id, "More", &expected).await;
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_added_to_a_complete_download_keeps_it_from_the_gate() {
    bounded(async {
        let home = Home::new();
        let (first, second) = (pieces("first", 2), pieces("second", 32));
        let files = [("a.srt", first.as_str()), ("b.srt", second.as_str())];
        let torrent = home.torrent("Race", &files).await;
        let (_peer, address) = peer(&[&torrent], SLOW).await;
        let worker = home.start(NO_THREAT, vec![address]).await;
        let [a, b] = home.positions(&torrent, ["a.srt", "b.srt"]).await;

        // The download completes, but cannot go on to the gate while the choice is locked.
        let locked = worker.selection.lock().await;
        let id = home.add(torrent.source(), Some(vec![a])).await;
        let complete = || {
            let progress = worker.torrents.file_progress(&torrent.info_hash);
            progress
                .expect("progress")
                .is_some_and(|files| files[a] == first.len() as u64)
        };
        while !complete() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        // Long enough for the download to notice.
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert_eq!(home.job(&id).await.state, JobState::Downloading);
        let mut both = [a, b];
        both.sort_unstable();
        let changed = worker.select_locked(&id, &both).await;
        assert_eq!(changed, Ok(true));
        drop(locked);

        let mut expected = [(a, "a.srt", first.as_str()), (b, "b.srt", second.as_str())];
        expected.sort_unstable();
        home.expect_delivered(&id, "Race", &expected).await;
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn unpicking_the_last_missing_file_finishes_the_job() {
    bounded(async {
        let home = Home::new();
        let (there, missing) = (pieces("there", 2), pieces("missing", 2));
        let files = [("a.srt", there.as_str()), ("b.srt", missing.as_str())];
        let torrent = home.torrent("Last", &files).await;
        fs::remove_file(torrent.folder.join("b.srt")).expect("remove");
        let (_peer, address) = peer(&[&torrent], None).await;
        let _worker = home.start(NO_THREAT, vec![address]).await;
        let [a] = home.positions(&torrent, ["a.srt"]).await;
        let id = home.add(torrent.source(), None).await;
        home.wait_for_bytes(&id, there.len() as u64).await;

        assert_eq!(home.select(&id, &[a]).await, Ok(Response::Selected));
        let expected = [(a, "a.srt", there.as_str())];
        home.expect_delivered(&id, "Last", &expected).await;
    })
    .await;
}

#[test]
fn a_change_survives_a_restart() {
    // Dropping the runtime ends the worker, as killing its process would.
    let process = || tokio::runtime::Runtime::new().expect("runtime");
    let home = Home::new();
    let (first, second) = (pieces("first", 2), pieces("second", 2));
    let files = [("a.srt", first.as_str()), ("b.srt", second.as_str())];
    let mut started = None;
    process().block_on(bounded(async {
        let torrent = home.torrent("Again", &files).await;
        let _worker = home.start(NO_THREAT, vec![]).await;
        let [a, b] = home.positions(&torrent, ["a.srt", "b.srt"]).await;
        let id = home.add(torrent.source(), Some(vec![a])).await;
        home.wait_for(&id, downloading).await;
        assert_eq!(home.select(&id, &[b]).await, Ok(Response::Selected));
        started = Some((torrent, id, b));
    }));
    let (torrent, id, b) = started.expect("started");
    process().block_on(bounded(async {
        let (_peer, address) = peer(&[&torrent], None).await;
        let _worker = home.start(NO_THREAT, vec![address]).await;
        let expected = [(b, "b.srt", second.as_str())];
        home.expect_delivered(&id, "Again", &expected).await;
    }));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_queued_job_starts_with_the_new_choice() {
    bounded(async {
        let mut home = Home::new();
        home.config.max_active = NonZeroUsize::MIN;
        let _worker = home.start(NO_THREAT, vec![]).await;
        let blocking = home.torrent("One", &[("a.srt", "1")]).await;
        let blocking = home.add(blocking.source(), None).await;
        home.wait_for(&blocking, downloading).await;
        let torrent = home.torrent("Two", &[("a.srt", "1"), ("b.srt", "2")]).await;
        let [a, b] = home.positions(&torrent, ["a.srt", "b.srt"]).await;
        let id = home.add(torrent.source(), None).await;
        assert_eq!(home.files(&id).await.1, [a.min(b), a.max(b)]);

        assert_eq!(home.select(&id, &[b]).await, Ok(Response::Selected));
        assert_eq!(home.job(&id).await.state, JobState::Queued);
        assert_eq!(home.files(&id).await.1, [b]);
        let cancel = Request::Cancel { id: blocking };
        assert_eq!(home.ask(cancel).await, Ok(Response::Cancelled));
        let job = home.wait_for(&id, downloading).await;
        assert_eq!(job.files.len(), 1);
        assert_eq!(job.files[0].index, b);

        // The file list of a magnet link is not known before it starts.
        let magnet = Source::Magnet(format!("magnet:?xt=urn:btih:{:040x}", 1));
        let id = home.add(magnet, None).await;
        let unknown = failure(home.ask(Request::Files { id: id.clone() }).await);
        assert!(unknown.message.contains("not known yet"), "{unknown:?}");
        let unknown = failure(home.select(&id, &[0]).await);
        assert!(unknown.message.contains("not known yet"), "{unknown:?}");
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_impossible_choice_or_state_is_refused_and_changes_nothing() {
    bounded(async {
        let home = Home::new();
        let mut ids = Vec::new();
        for state in ALL_STATES {
            let name = state.to_string();
            let torrent = home.torrent(&name, &[("a.srt", &subtitles(&name))]).await;
            let file = JobFile {
                index: 0,
                path: vec!["a.srt".to_owned()],
                size: 1,
                state: FileState::Pending,
            };
            let state_dir = &home.config.state_dir;
            ids.push(plant(state_dir, torrent.new_job(), state, vec![file]));
        }
        // Without `resume` nothing works on the jobs, so each keeps its state.
        let options = Options {
            scanner: NO_THREAT,
            scan_patience: Duration::ZERO,
            network: Network::Peers(vec![]),
            vpn: no_vpn_lock(),
            trash: fake_trash,
            notifier: home.notifier(),
            awake: home.awake(),
            idle_timeout: NEVER_IDLE,
            program: PathBuf::new(),
        };
        let opened = open(home.config.clone(), options).await.expect("open");
        let (worker, _listener, _lock) = opened.expect("only worker");
        for (id, state) in ids.iter().zip(ALL_STATES) {
            // Opening the queue puts interrupted downloads back in line.
            if matches!(state, JobState::Fetching | JobState::Downloading) {
                let mut queue = lock(&worker.queue);
                let mut enter = |state| queue.change(id, |job| job.state = state).expect("change");
                enter(JobState::Fetching);
                if state == JobState::Downloading {
                    enter(JobState::Downloading);
                }
            }
            let before = lock(&worker.queue).get(id).expect("job").clone();
            assert_eq!(before.state, state);
            for bad in [vec![], vec![1], vec![0, usize::MAX]] {
                let refused = worker.select(id, bad).await.expect_err("refused");
                if matches!(state, JobState::Queued | JobState::Downloading) {
                    assert_eq!(refused.kind, FailureKind::Invalid, "{state}: {refused:?}");
                }
            }
            if state != JobState::Queued {
                let refused = worker.select(id, vec![0]).await.expect_err("refused");
                // Downloading, but librqbit does not have it yet.
                let reason = if state == JobState::Downloading {
                    "try again in a moment".to_owned()
                } else {
                    format!("is {state}")
                };
                assert!(refused.message.contains(&reason), "{refused:?}");
            }
            assert_eq!(lock(&worker.queue).get(id).expect("job"), &before);
        }
        let unknown = worker.select("nope", vec![0]).await.expect_err("refused");
        assert_eq!(unknown.kind, FailureKind::NoSuchJob);

        let import = |job: &mut Job| job.imported = true;
        lock(&worker.queue).change(&ids[0], import).expect("change");
        let refused = worker.select(&ids[0], vec![0]).await.expect_err("refused");
        assert!(refused.message.contains("another install"), "{refused:?}");
    })
    .await;
}

/// Two files that share no piece: `small.srt` of one piece, then `huge.srt` of 8 TiB.
fn huge_torrent() -> Vec<u8> {
    const PIECE_LENGTH: u64 = 1 << 30;
    const HUGE_PIECES: usize = 1 << 13;
    let huge = PIECE_LENGTH * HUGE_PIECES as u64;
    let hashes = "a".repeat(20 * (HUGE_PIECES + 1));
    format!(
        "d4:infod5:filesld6:lengthi{PIECE_LENGTH}e4:pathl9:small.srteed6:lengthi{huge}e\
         4:pathl8:huge.srteee4:name4:Huge12:piece lengthi{PIECE_LENGTH}e6:pieces{}:{hashes}ee",
        hashes.len()
    )
    .into_bytes()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_larger_than_the_disk_is_refused_and_the_old_choice_stays() {
    bounded(async {
        let home = Home::new();
        let worker = home.start(NO_THREAT, vec![]).await;
        let source = Source::Torrent(huge_torrent());
        let id = home.add(source, Some(vec![0])).await;
        home.wait_for(&id, downloading).await;
        // Until librqbit is ready.
        assert_eq!(home.select(&id, &[0]).await, Ok(Response::Selected));
        let before = home.job(&id).await;

        let refused = failure(home.select(&id, &[0, 1]).await);
        assert!(refused.message.contains("disk space"), "{refused:?}");
        assert_eq!(home.job(&id).await, before);
        assert_eq!(worker.torrents.selected(&before.info_hash), Some(vec![0]));
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_change_that_cannot_be_saved_is_undone() {
    bounded(async {
        let home = Home::new();
        let torrent = home
            .torrent("Save", &[("a.srt", "1"), ("b.srt", "2")])
            .await;
        let worker = home.start(NO_THREAT, vec![]).await;
        let id = home.add(torrent.source(), Some(vec![0])).await;
        home.wait_for(&id, downloading).await;
        assert_eq!(home.select(&id, &[0]).await, Ok(Response::Selected));
        let before = home.job(&id).await;

        // A folder in the way of the temporary file.
        let obstacle = home.config.state_dir.join("jobs.tmp");
        fs::create_dir(&obstacle).expect("block");
        let refused = failure(home.select(&id, &[1]).await);
        assert!(refused.message.contains("cannot save"), "{refused:?}");
        assert_eq!(home.job(&id).await, before);
        assert_eq!(worker.torrents.selected(&torrent.info_hash), Some(vec![0]));

        fs::remove_dir(&obstacle).expect("unblock");
        assert_eq!(home.select(&id, &[1]).await, Ok(Response::Selected));
        assert_eq!(worker.torrents.selected(&torrent.info_hash), Some(vec![1]));
    })
    .await;
}
