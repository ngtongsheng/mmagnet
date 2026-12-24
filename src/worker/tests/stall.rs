//! What a job says while it does not move.

use super::addresses::tcp_server;
use super::vpn::Slow;
use super::*;
use ipc::{Cause, Check, GateStep};
use queue::{FileState, JobFile, PauseReason};

const SHORT: Duration = Duration::from_millis(500);

impl Home {
    /// Like `start`, but a download counts as stalled almost at once.
    async fn start_impatient(&self, peers: Vec<SocketAddr>) {
        let mut opened = self.open(NO_THREAT, Network::Peers(peers)).await;
        let worker = Arc::get_mut(&mut opened.0).expect("not shared yet");
        worker.stall_limit = SHORT;
        Self::serve(opened);
    }

    async fn says(&self, id: &str, reason: &str) {
        loop {
            let status = self.status(id).await;
            if status.waiting.as_deref() == Some(reason) {
                return;
            }
            assert!(!status.job.state.is_final(), "{status:?}");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn downloads_without_peers_say_so_and_the_third_waits_for_a_slot() {
    bounded(async {
        let home = Home::new();
        home.start_impatient(vec![]).await;
        let mut ids = Vec::new();
        for name in ["one", "two", "three"] {
            let torrent = home.torrent(name, &[("a.srt", &subtitles(name))]).await;
            ids.push(home.add(torrent.source(), None).await);
        }
        home.says(&ids[0], "no peers found yet").await;
        home.says(&ids[1], "no peers found yet").await;
        home.says(
            &ids[2],
            "waits until another download ends (max_active is 2)",
        )
        .await;
        let stalled = home.status(&ids[0]).await;
        assert_eq!(
            (stalled.cause, stalled.peers),
            (Some(Cause::NoPeers), Some(0))
        );
        let in_line = home.status(&ids[2]).await;
        assert_eq!((in_line.cause, in_line.peers), (Some(Cause::NoSlot), None));
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_download_from_a_silent_web_seed_says_so_without_its_words() {
    bounded(async {
        let home = Home::new();
        let answer = b"HTTP/1.1 503 Do as I say\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
        let (server, _visits) = tcp_server(Ipv4Addr::LOCALHOST, Some(answer.to_vec()));
        let torrent = home.torrent("Silent", &[("a.srt", "content")]).await;
        let torrent = torrent.with_web_seed(&format!("http://{server}/"));
        home.start_impatient(vec![]).await;
        let id = home.add(torrent.source(), None).await;
        home.says(&id, "no peers found yet, and its web seed sends nothing")
            .await;
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_magnet_link_asks_peers_for_the_file_list() {
    bounded(async {
        let home = Home::new();
        // A peer that is reached and never says anything.
        let mute = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("listen");
        home.start_impatient(vec![mute.local_addr().expect("address")])
            .await;
        let link = format!("magnet:?xt=urn:btih:{}", "ab".repeat(20));
        let id = home.add(Source::Magnet(link), None).await;
        home.says(&id, "asking peers for the file list").await;
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_peer_with_part_of_the_files_is_no_complete_copy() {
    bounded(async {
        let home = Home::new();
        let content = subtitles("part").repeat(2_000);
        let files = [("a.srt", content.as_str()), ("b.srt", content.as_str())];
        let torrent = home.torrent("Part", &files).await;
        fs::remove_file(torrent.folder.join("b.srt")).expect("remove");
        let (_partial, address) = peer(&[&torrent], None).await;
        home.start_impatient(vec![address]).await;
        let id = home.add(torrent.source(), None).await;
        home.says(&id, "connected to 1 peer, but none has a complete copy")
            .await;
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_job_in_the_gate_tells_its_step_until_the_checks_end() {
    bounded(async {
        let home = Home::new();
        let content = subtitles("gate");
        let torrent = home.torrent("Gate", &[("a.srt", &content)]).await;
        let file = JobFile {
            index: 0,
            path: vec!["a.srt".to_owned()],
            size: content.len() as u64,
            state: FileState::Pending,
        };
        let state_dir = &home.config.state_dir;
        let id = plant(state_dir, torrent.new_job(), JobState::Checking, vec![file]);
        fs::create_dir_all(home.files_dir(&id)).expect("create dir");
        fs::write(home.files_dir(&id).join("a.srt"), content).expect("write");

        let broken = || FakeScanner(ScanOutcome::Failed("not ready".to_owned()));
        let mut opened = home.open(broken, Network::Peers(vec![])).await;
        let worker = Arc::get_mut(&mut opened.0).expect("not shared yet");
        worker.scan_patience = Duration::from_secs(2);
        Home::serve(opened);
        let scanning = Check {
            file: 0,
            running: Some(GateStep::Scan),
            passed: vec![],
        };
        while home.status(&id).await.check.as_ref() != Some(&scanning) {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        home.wait_for(&id, |state| state == JobState::Held).await;
        assert_eq!(home.status(&id).await.check, None);
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_full_disk_pauses_the_download_and_resume_completes_it() {
    bounded(async {
        let home = Home::new();
        let slow = Slow::new(&home).await;
        let worker = home.start(NO_THREAT, vec![slow.address]).await;
        let id = home.add(slow.torrent.source(), None).await;
        home.verified_at_least(&id, slow.size / 4).await;
        worker.torrents.fail_write(
            "error writing to disk\n\nCaused by:\n    There is not enough space. (os error 112)",
        );

        home.says(&id, &PauseReason::DiskFull.to_string()).await;
        while !lock(&worker.transfers).is_empty() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let job = home.job(&id).await;
        assert_eq!(
            (job.state, job.paused, job.detail),
            (JobState::Queued, Some(PauseReason::DiskFull), None)
        );
        assert!(home.files_dir(&id).join("a.srt").exists());

        home.resume(&id).await;
        home.completes(&id).await;
    })
    .await;
}
