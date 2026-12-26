//! What the user is told about, and how often.

use super::vpn::{Pc, Slow, VPN};
use super::*;
use crate::handoff::tests::{download, tamper};
use queue::{JobFile, PauseReason};

/// Long enough for a notification that should not come to arrive.
const QUIET: Duration = Duration::from_millis(300);
const UNSCANNED: fn() -> FakeScanner = || FakeScanner(ScanOutcome::Failed("not ready".to_owned()));

impl Home {
    fn heard(&self) -> Vec<Notification> {
        lock(&self.told).clone()
    }

    /// Everything told so far, once there are at least `count` and no further one follows.
    async fn told(&self, count: usize) -> Vec<Notification> {
        while lock(&self.told).len() < count {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        tokio::time::sleep(QUIET).await;
        let told = self.heard();
        assert_eq!(told.len(), count, "{told:?}");
        told
    }

    async fn answered(&self, request: Request, expected: Response) {
        assert_eq!(self.ask(request).await, Ok(expected));
    }
}

fn notification(job: &str, title: &str, lines: &[&str]) -> Notification {
    Notification {
        title: title.to_owned(),
        lines: lines.iter().map(|&line| line.to_owned()).collect(),
        job: Some(job.to_owned()),
        held: title.ends_with("held back"),
    }
}

/// A job with neither a .torrent file nor a link fails at once.
fn hopeless(name: &str) -> NewJob {
    NewJob {
        name: Some(name.to_owned()),
        info_hash: "ab".repeat(20),
        magnet: None,
        torrent: None,
        origin: None,
        requested: None,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_finished_download_is_told_once() {
    bounded(async {
        let home = Home::new();
        let content = subtitles("done");
        let torrent = home.torrent("Done", &[("a.srt", &content)]).await;
        let (_peer, address) = peer(&[&torrent], None).await;
        let _worker = home.start(NO_THREAT, vec![address]).await;
        let id = home.add(torrent.source(), None).await;
        home.completes(&id).await;
        // Files cannot leave quarantine on other systems yet.
        let expected = if cfg!(windows) {
            notification(&id, "Download complete", &["Done"])
        } else {
            notification(&id, "1 file held back", &["Done", "open mmagnet to decide"])
        };
        assert_eq!(home.told(1).await, [expected]);
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn held_files_are_counted_and_checking_them_again_says_nothing() {
    bounded(async {
        let home = Home::new();
        let content = subtitles("held");
        let files = [("a.srt", content.as_str()), ("b.srt", content.as_str())];
        let torrent = home.torrent("Held", &files).await;
        let (_peer, address) = peer(&[&torrent], None).await;
        let _worker = home.start(UNSCANNED, vec![address]).await;
        let id = home.add(torrent.source(), None).await;
        home.wait_for(&id, |state| state == JobState::Held).await;
        let held = notification(
            &id,
            "2 files held back",
            &["Held", "open mmagnet to decide"],
        );
        assert_eq!(home.told(1).await, std::slice::from_ref(&held));

        for _ in 0..2 {
            let Ok(Response::Swept(swept)) = home.ask(Request::Sweep).await else {
                panic!("not swept");
            };
            assert_eq!(swept.ids, [id.as_str()]);
            home.wait_for(&id, |state| state == JobState::Held).await;
        }
        assert_eq!(home.told(1).await, [held]);
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn failed_and_rejected_jobs_are_told_with_the_reason() {
    bounded(async {
        let home = Home::new();
        let failing = plant(
            &home.config.state_dir,
            hopeless("Gone"),
            JobState::Queued,
            vec![],
        );
        let _worker = home.start(NO_THREAT, vec![]).await;
        home.wait_for(&failing, JobState::is_final).await;
        let failed = notification(
            &failing,
            "Download failed",
            &["Gone", "the job's .torrent file is gone"],
        );
        assert_eq!(home.told(1).await, std::slice::from_ref(&failed));

        let torrent = home.torrent("Program", &[("a.exe", "MZ")]).await;
        let id = home.add(torrent.source(), None).await;
        home.wait_for(&id, JobState::is_final).await;
        let rejected = notification(
            &id,
            "Download rejected",
            &["Program", "no file in it is on the allowlist"],
        );
        assert_eq!(home.told(2).await, [failed, rejected]);
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refused_handoff_is_told_once() {
    bounded(async {
        let home = Home::new();
        let quarantine = &home.config.quarantine_dir;
        let mut handoff = download(quarantine, "0a1b2c3d", "Show", &[("a.srt", "1")]);
        handoff.version += 1;
        tamper(quarantine, "0a1b2c3d", &handoff);
        let _worker = home.start(NO_THREAT, vec![]).await;
        for _ in 0..2 {
            let swept = home.ask(Request::Sweep).await;
            assert!(matches!(swept, Ok(Response::Swept(_))), "{swept:?}");
        }
        let told = home.told(1).await;
        assert_eq!(told[0].title, "Download rejected");
        assert_eq!(told[0].lines[0], "job 0a1b2c3d");
        assert!(told[0].lines[1].contains("refused"), "{told:?}");
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_restart_during_the_checks_tells_the_end_once() {
    bounded(async {
        let home = Home::new();
        let content = subtitles("restart");
        let torrent = home.torrent("Restart", &[("a.srt", &content)]).await;
        let file = JobFile {
            index: 0,
            path: vec!["a.srt".to_owned()],
            size: content.len() as u64,
            state: FileState::Pending,
        };
        let state_dir = &home.config.state_dir;
        let id = plant(state_dir, torrent.new_job(), JobState::Checking, vec![file]);
        fs::create_dir_all(home.files_dir(&id)).expect("create dir");
        fs::write(home.files_dir(&id).join("a.srt"), &content).expect("write");
        let _worker = home.start(UNSCANNED, vec![]).await;
        home.wait_for(&id, |state| state == JobState::Held).await;
        assert_eq!(home.told(1).await[0].title, "1 file held back");
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn what_the_user_does_is_not_told() {
    bounded(async {
        let home = Home::new();
        // Nobody has the torrents, so no download ever ends.
        let _worker = home.start(NO_THREAT, vec![]).await;
        let mut ids = Vec::new();
        for name in ["cancelled", "deleted", "paused"] {
            let torrent = home.torrent(name, &[("a.srt", &subtitles(name))]).await;
            ids.push(home.add(torrent.source(), None).await);
        }
        let [cancelled, deleted, paused] = [0, 1, 2].map(|i| ids[i].clone());
        let request = Request::Cancel { id: cancelled };
        home.answered(request, Response::Cancelled).await;
        let request = Request::Delete {
            id: deleted,
            downloads: false,
            torrent: false,
        };
        let nothing_trashed = Response::Deleted {
            trashed: vec![],
            problems: vec![],
        };
        home.answered(request, nothing_trashed).await;
        let request = Request::Pause { id: paused };
        home.answered(request, Response::Paused).await;
        assert_eq!(home.told(0).await, []);
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_full_disk_is_told_once() {
    bounded(async {
        let home = Home::new();
        let slow = Slow::new(&home).await;
        let worker = home.start(NO_THREAT, vec![slow.address]).await;
        let id = home.add(slow.torrent.source(), None).await;
        home.verified_at_least(&id, slow.size / 4).await;
        worker
            .torrents
            .fail_write("error writing to disk (os error 112)");
        while home.job(&id).await.paused != Some(PauseReason::DiskFull) {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let full = notification(&id, "Download paused: the disk is full", &["Slow"]);
        assert_eq!(home.told(1).await, [full]);
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn hostile_names_become_short_plain_text() {
    bounded(async {
        let home = Home::new();
        let name = format!(
            "<toast>&amp;\u{1b}[31m\r\n\u{202E}\u{0}end {}",
            "x".repeat(5_000)
        );
        let id = plant(
            &home.config.state_dir,
            hopeless(&name),
            JobState::Queued,
            vec![],
        );
        let _worker = home.start(NO_THREAT, vec![]).await;
        home.wait_for(&id, JobState::is_final).await;
        let shown = home.told(1).await[0].lines[0].clone();
        let start = "<toast>&amp;[31m end xxx";
        assert!(shown.starts_with(start), "{shown}");
        assert!(shown.ends_with("x…"), "{shown}");
        assert_eq!(shown.chars().count(), 81);
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_lock_that_the_user_sets_is_not_told() {
    bounded(async {
        let home = Home::new();
        let slow = Slow::new(&home).await;
        home.start_vpn(vec![slow.address], Pc::default().sources(None))
            .await;
        let id = home.add(slow.torrent.source(), None).await;
        home.verified_at_least(&id, 1).await;
        home.lock_to(Some(VPN)).await;
        home.assert_waits(&id, "not connected").await;
        // Past the next looks at the adapters.
        tokio::time::sleep(Duration::from_millis(2500)).await;
        assert_eq!(home.told(0).await, []);
    })
    .await;
}

#[cfg(windows)]
#[tokio::test(flavor = "multi_thread")]
async fn a_lost_adapter_is_told_once_for_all_jobs_and_not_again_soon() {
    use super::vpn::windows::vpn_at;

    bounded(async {
        let home = Home::new();
        let slow = Slow::new(&home).await;
        // Nobody has it, so it keeps running.
        let second = home
            .torrent("Second", &[("a.srt", &subtitles("second"))])
            .await;
        let pc = Pc::default();
        pc.set(vec![vpn_at(Ipv4Addr::LOCALHOST)]);
        home.start_vpn(vec![slow.address], pc.sources(Some(VPN)))
            .await;
        let id = home.add(slow.torrent.source(), None).await;
        let other = home.add(second.source(), None).await;
        home.wait_for(&other, |state| state == JobState::Downloading)
            .await;
        home.verified_at_least(&id, 1).await;

        pc.set(Vec::new());
        let told = home.told(1).await;
        assert_eq!(told[0].title, "Downloads stopped by the VPN lock");
        assert_eq!(told[0].job, None);
        assert!(told[0].lines[0].contains("not connected"), "{told:?}");

        pc.set(vec![vpn_at(Ipv4Addr::LOCALHOST)]);
        home.wait_for(&other, |state| state == JobState::Downloading)
            .await;
        pc.set(Vec::new());
        home.wait_for(&other, |state| state == JobState::Queued)
            .await;
        // Past the next look at the adapters, and then until its change of network has ended.
        tokio::time::sleep(Duration::from_millis(2500)).await;
        home.lock_to(Some(VPN)).await;
        assert_eq!(home.told(1).await, told);
    })
    .await;
}

#[cfg(windows)]
#[test]
fn only_the_installed_app_makes_a_notification_clickable() {
    use crate::worker::notify::toast::on_screen;

    let held = notification(
        "0a1b2c3d",
        "1 file held back",
        &["Film", "open mmagnet to decide"],
    );
    assert_eq!(on_screen(&held, None), (held.lines.clone(), None));

    let app = PathBuf::from(r"C:\Apps\Magnet.exe");
    let click = (app.clone(), ["show".to_owned(), "0a1b2c3d".to_owned()]);
    let lines = vec!["Film".to_owned(), "Click to see why".to_owned()];
    assert_eq!(
        on_screen(&held, Some(app.clone())),
        (lines, Some(click.clone()))
    );

    let done = notification("0a1b2c3d", "Download complete", &["Film"]);
    assert_eq!(
        on_screen(&done, Some(app.clone())),
        (done.lines.clone(), Some(click))
    );

    let of_no_job = Notification { job: None, ..done };
    assert_eq!(on_screen(&of_no_job, Some(app)).1, None);
}

#[cfg(windows)]
#[test]
fn the_picture_is_the_one_beside_the_app() {
    use crate::worker::notify::toast::picture_beside;

    let folder = tempfile::tempdir().expect("temp dir");
    let app = folder.path().join("Magnet.exe");
    assert_eq!(picture_beside(&app), None);

    let picture = folder.path().join("Magnet.png");
    fs::create_dir(&picture).expect("folder");
    assert_eq!(picture_beside(&app), None);

    fs::remove_dir(&picture).expect("remove");
    fs::write(&picture, "").expect("file");
    assert_eq!(picture_beside(&app), Some(picture));
}

#[cfg(windows)]
#[test]
#[ignore = "shows a real notification and writes mmagnet's app id into the registry"]
fn a_real_notification_is_shown() {
    let test = notification(
        "0a1b2c3d",
        "mmagnet test",
        &["<b>a & b</b>", "sent by a test"],
    );
    crate::worker::notify::toast::show(&test, crate::desktop_app::installed()).expect("shown");
}
