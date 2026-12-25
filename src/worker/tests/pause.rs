//! Pausing and resuming jobs.

use super::addresses::SILENCE;
use super::vpn::{Pc, Slow, VPN};
use super::*;
use queue::PauseReason;

impl Home {
    pub(super) async fn pause(&self, id: &str) {
        let paused = self.ask(Request::Pause { id: id.to_owned() }).await;
        assert_eq!(paused, Ok(Response::Paused));
    }

    pub(super) async fn resume(&self, id: &str) {
        let resumed = self.ask(Request::Resume { id: id.to_owned() }).await;
        assert_eq!(resumed, Ok(Response::Resumed));
    }

    async fn assert_paused(&self, id: &str) {
        self.assert_waits(id, "paused").await;
        assert_eq!(self.job(id).await.paused, Some(PauseReason::User));
    }

    async fn small(&self, name: &str) -> Torrent {
        self.torrent(name, &[("a.srt", &subtitles(name))]).await
    }
}

fn downloading(state: JobState) -> bool {
    state == JobState::Downloading
}

async fn disconnected(slow: &Slow) {
    while slow.relay.open() > 0 {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Runs `pausing` up to the point where it waits for the transfer.
async fn begin(pausing: std::pin::Pin<&mut impl Future<Output = Result<(), Failure>>>) {
    tokio::select! {
        biased;
        ended = pausing => panic!("nothing to wait for: {ended:?}"),
        () = std::future::ready(()) => {}
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_paused_download_keeps_its_data_and_continues_from_it() {
    bounded(async {
        let home = Home::new();
        let slow = Slow::new(&home).await;
        let worker = home.start(NO_THREAT, vec![slow.address]).await;
        let id = home.add(slow.torrent.source(), None).await;
        let done = home.verified_at_least(&id, slow.size / 4).await;

        home.pause(&id).await;
        home.assert_paused(&id).await;
        assert!(lock(&worker.transfers).is_empty());
        let status = home.status(&id).await;
        assert_eq!((status.progress, status.peers), (None, None));
        let reached = status.job.reached.expect("numbers");
        assert!(reached.done_bytes > 0 && reached.done_bytes <= reached.total_bytes);
        let reopened = Queue::open(&home.config.state_dir).expect("reopen");
        assert_eq!(reopened.get(&id).expect("job").reached, Some(reached));
        disconnected(&slow).await;
        assert!(home.files_dir(&id).join("a.srt").exists());
        assert!(!home.config.output_dir.exists());
        let (accepted, bytes) = (slow.relay.accepted(), slow.relay.bytes());
        home.pause(&id).await;
        tokio::time::sleep(SILENCE).await;
        home.assert_paused(&id).await;
        assert_eq!(slow.relay.accepted(), accepted);

        let again = Request::Add {
            source: slow.torrent.source(),
            files: None,
            origin: None,
        };
        let refused = home.ask(again).await;
        assert!(matches!(refused, Err(f) if f.message.contains("already in the queue")));

        home.resume(&id).await;
        assert_eq!(home.job(&id).await.paused, None);
        home.resume(&id).await;
        home.completes(&id).await;
        slow.assert_not_fetched_again(done, bytes);
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_paused_job_makes_room_and_keeps_its_place_in_line() {
    bounded(async {
        let mut home = Home::new();
        home.config.max_active = NonZeroUsize::MIN;
        // Nobody has the torrents, so no download ever ends.
        let _worker = home.start(NO_THREAT, vec![]).await;
        let mut ids = Vec::new();
        for name in ["one", "two", "three"] {
            let torrent = home.small(name).await;
            ids.push(home.add(torrent.source(), None).await);
        }
        home.wait_for(&ids[0], downloading).await;
        home.pause(&ids[0]).await;
        home.wait_for(&ids[1], downloading).await;
        home.assert_paused(&ids[0]).await;

        home.resume(&ids[0]).await;
        let resumed = home.job(&ids[0]).await;
        assert_eq!((resumed.state, resumed.paused), (JobState::Queued, None));
        home.pause(&ids[1]).await;
        home.wait_for(&ids[0], downloading).await;
        assert_eq!(home.job(&ids[2]).await.state, JobState::Queued);
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_worker_with_only_paused_jobs_exits_and_the_next_one_starts_none() {
    bounded(async {
        let home = Home::new();
        let slow = Slow::new(&home).await;
        let options = Options {
            scanner: NO_THREAT,
            scan_patience: Duration::ZERO,
            network: Network::Peers(vec![slow.address]),
            vpn: no_vpn_lock(),
            trash: fake_trash,
            notifier: home.notifier(),
            awake: home.awake(),
            idle_timeout: Duration::from_secs(1),
            program: PathBuf::new(),
        };
        let worker = tokio::spawn(run(home.config.clone(), options));
        while Client::connect(&home.config).is_err() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let id = home.add(slow.torrent.source(), None).await;
        let done = home.verified_at_least(&id, slow.size / 4).await;
        home.pause(&id).await;
        worker.await.expect("worker").expect("clean exit");
        disconnected(&slow).await;
        let (accepted, bytes) = (slow.relay.accepted(), slow.relay.bytes());

        let _worker = home.start(NO_THREAT, vec![slow.address]).await;
        tokio::time::sleep(SILENCE).await;
        home.assert_paused(&id).await;
        assert_eq!(slow.relay.accepted(), accepted);
        home.resume(&id).await;
        home.completes(&id).await;
        slow.assert_not_fetched_again(done, bytes);
    })
    .await;
}

#[cfg(windows)]
#[tokio::test(flavor = "multi_thread")]
async fn a_job_paused_under_the_lock_does_not_start_when_the_adapter_returns() {
    bounded(async {
        let home = Home::new();
        let slow = Slow::new(&home).await;
        let pc = Pc::default();
        home.start_vpn(vec![slow.address], pc.sources(Some(VPN)))
            .await;
        let id = home.add(slow.torrent.source(), None).await;
        home.assert_waits(&id, "not connected").await;
        home.pause(&id).await;
        home.assert_paused(&id).await;

        pc.set(vec![super::vpn::windows::vpn_at(Ipv4Addr::LOCALHOST)]);
        while home.lock_to(Some(VPN)).await.state != (ipc::NetworkState::Locked { dns: false }) {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        tokio::time::sleep(SILENCE).await;
        home.assert_paused(&id).await;
        assert_eq!(slow.relay.accepted(), 0);
        home.resume(&id).await;
        home.completes(&id).await;
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_lock_that_changes_during_a_pause_leaves_the_job_paused() {
    bounded(async {
        let home = Home::new();
        let slow = Slow::new(&home).await;
        home.start_vpn(vec![slow.address], Pc::default().sources(None))
            .await;
        let id = home.add(slow.torrent.source(), None).await;
        for _ in 0..3 {
            home.verified_at_least(&id, 1).await;
            tokio::join!(home.pause(&id), home.lock_to(Some(VPN)));
            home.assert_paused(&id).await;
            disconnected(&slow).await;
            let accepted = slow.relay.accepted();
            tokio::join!(home.pause(&id), home.lock_to(None));
            tokio::time::sleep(Duration::from_millis(300)).await;
            home.assert_paused(&id).await;
            assert_eq!(slow.relay.accepted(), accepted);
            home.resume(&id).await;
        }
        home.completes(&id).await;
    })
    .await;
}

/// One thread, so the transfer cannot end between the calls.
#[tokio::test]
async fn a_resume_while_the_transfer_still_ends_is_not_lost() {
    bounded(async {
        let home = Home::new();
        let slow = Slow::new(&home).await;
        let worker = home.start(NO_THREAT, vec![slow.address]).await;
        let id = home.add(slow.torrent.source(), None).await;
        home.verified_at_least(&id, 1).await;
        {
            let mut pausing = std::pin::pin!(worker.pause(&id));
            begin(pausing.as_mut()).await;
            worker.resume_job(&id).expect("resume");
            assert_eq!(lock(&worker.transfers).len(), 1);
            assert_eq!(pausing.await, Ok(()));
        }
        home.verified_at_least(&id, 1).await;
        assert_eq!(home.job(&id).await.paused, None);

        // The last request wins.
        {
            let mut pausing = std::pin::pin!(worker.pause(&id));
            begin(pausing.as_mut()).await;
            worker.resume_job(&id).expect("resume");
            assert_eq!(worker.pause(&id).await, Ok(()));
            assert_eq!(pausing.await, Ok(()));
        }
        home.assert_paused(&id).await;
        home.resume(&id).await;
        home.completes(&id).await;
    })
    .await;
}

/// One thread, so the download is complete but not yet taken note of when the pause begins.
#[tokio::test]
async fn a_download_that_completes_during_a_pause_goes_to_the_gate() {
    bounded(async {
        let home = Home::new();
        let torrent = home.small("Complete").await;
        let state_dir = &home.config.state_dir;
        let id = plant(state_dir, torrent.new_job(), JobState::Downloading, vec![]);
        fs::create_dir_all(home.files_dir(&id)).expect("create dir");
        fs::write(home.files_dir(&id).join("a.srt"), subtitles("Complete")).expect("write");

        let opened = home.open(NO_THREAT, Network::Peers(vec![])).await;
        let worker = opened.0.clone();
        let selection = worker.selection.lock().await;
        Home::serve(opened);
        let size = subtitles("Complete").len() as u64;
        loop {
            let progress = worker.torrents.file_progress(&torrent.info_hash);
            if progress.expect("progress") == Some(vec![size]) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        // Until the download waits for the lock.
        tokio::time::sleep(Duration::from_millis(500)).await;
        drop(selection);
        let refused = worker.pause(&id).await.expect_err("complete");
        assert!(refused.message.contains("already complete"), "{refused:?}");
        assert_eq!(home.job(&id).await.paused, None);
        home.completes(&id).await;
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_paused_job_can_be_changed_cancelled_and_deleted() {
    bounded(async {
        let home = Home::new();
        let _worker = home.start(NO_THREAT, vec![]).await;
        let torrent = home.torrent("Two", &[("a.srt", "1"), ("b.srt", "2")]).await;
        let id = home.add(torrent.source(), None).await;
        home.wait_for(&id, downloading).await;
        home.pause(&id).await;
        let select = Request::Select {
            id: id.clone(),
            files: vec![1],
        };
        assert_eq!(home.ask(select).await, Ok(Response::Selected));
        home.assert_paused(&id).await;
        home.resume(&id).await;
        let job = home.wait_for(&id, downloading).await;
        let picked: Vec<_> = job.files.iter().map(|file| file.index).collect();
        assert_eq!(picked, [1]);

        home.pause(&id).await;
        let cancel = Request::Cancel { id: id.clone() };
        assert_eq!(home.ask(cancel).await, Ok(Response::Cancelled));
        let status = home.status(&id).await;
        assert_eq!(status.job.state, JobState::Cancelled);
        assert_eq!((status.job.paused, status.waiting), (None, None));

        let id = home.add(torrent.source(), None).await;
        home.pause(&id).await;
        let delete = Request::Delete {
            id: id.clone(),
            downloads: false,
            torrent: false,
        };
        let deleted = home.ask(delete).await;
        assert!(matches!(deleted, Ok(Response::Deleted { .. })));
        assert!(!home.config.quarantine_dir.join(&id).exists());
        assert!(home.jobs().await.iter().all(|job| job.id != id));
    })
    .await;
}

#[tokio::test]
async fn a_checking_or_ended_job_is_neither_paused_nor_resumed() {
    let home = Home::new();
    let mut ids = Vec::new();
    for state in ALL_STATES {
        let torrent = home.small(&state.to_string()).await;
        let state_dir = &home.config.state_dir;
        ids.push(plant(state_dir, torrent.new_job(), state, vec![]));
    }
    // It has not begun its work, so the jobs stay as they are.
    let (worker, _listener, _lock) = home.open(NO_THREAT, Network::Peers(vec![])).await;
    let before = lock(&worker.queue).jobs().to_vec();
    for (id, state) in ids.iter().zip(ALL_STATES) {
        if !matches!(
            state,
            JobState::Queued | JobState::Fetching | JobState::Downloading
        ) {
            for refused in [worker.pause(id).await, worker.resume_job(id)] {
                let message = refused.expect_err("refused").message;
                assert!(message.contains(&state.to_string()), "{message}");
            }
        }
    }
    assert_eq!(lock(&worker.queue).jobs(), before);
    let unknown = worker.pause("nope").await;
    assert!(matches!(unknown, Err(f) if f.kind == FailureKind::NoSuchJob));
}
