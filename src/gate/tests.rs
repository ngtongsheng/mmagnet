use std::fs;
use std::num::{NonZeroU32, NonZeroUsize};

use super::*;
use crate::safety::paths::EntryKind;

const SRT: &str = "1\n00:00:01,000 --> 00:00:04,000\nHello there.\n\n\
                   2\n00:00:05,000 --> 00:00:08,000\nGeneral greeting.\n";
const TORRENT: &str = "Some Show";

type FakeScan = fn(&Path) -> ScanOutcome;

struct FakeScanner(FakeScan);

impl Scanner for FakeScanner {
    fn scan(&self, file: &Path) -> ScanOutcome {
        (self.0)(file)
    }
}

const NO_THREAT: FakeScan = |_| ScanOutcome::NoThreat;
const THREAT: FakeScan = |_| ScanOutcome::Threat("Fake".to_owned());
const FAILED: FakeScan = |_| ScanOutcome::Failed("scanner broke".to_owned());
const REMOVED_BY_ANTIVIRUS: FakeScan = |file| {
    fs::remove_file(file).expect("remove");
    ScanOutcome::Failed("file not found".to_owned())
};

struct Fixture {
    root: tempfile::TempDir,
    entries: Vec<TorrentEntry>,
}

impl Fixture {
    /// Files are given as `/`-separated paths with their content.
    fn new(files: &[(&str, &str)]) -> Self {
        let root = tempfile::tempdir().expect("temp dir");
        let entries = files
            .iter()
            .map(|(path, content)| {
                let target = root.path().join("quarantine/job").join(path);
                fs::create_dir_all(target.parent().expect("parent")).expect("create dir");
                fs::write(target, content).expect("write");
                TorrentEntry {
                    path: path.split('/').map(str::to_owned).collect(),
                    kind: EntryKind::File,
                }
            })
            .collect();
        Self { root, entries }
    }

    fn job_dir(&self) -> PathBuf {
        self.root.path().join("quarantine").join("job")
    }

    fn output_dir(&self) -> PathBuf {
        self.root.path().join("output")
    }

    fn quarantined(&self, path: &str) -> bool {
        self.job_dir().join(path).exists()
    }

    fn process(&self, scan: FakeScan, selected: &[usize]) -> Result<Vec<Verdict>, JobError> {
        self.process_reporting(scan, selected, |_| {})
    }

    fn process_reporting(
        &self,
        scan: FakeScan,
        selected: &[usize],
        report: impl FnMut(GateEvent),
    ) -> Result<Vec<Verdict>, JobError> {
        let config = Config {
            quarantine_dir: self.root.path().join("quarantine"),
            output_dir: self.output_dir(),
            state_dir: self.root.path().join("state"),
            allowlist: Allowlist::default(),
            upload_limit_kbps: NonZeroU32::MIN,
            max_active: NonZeroUsize::MIN,
            vpn_adapter: None,
            download_limit_kbps: None,
            keep_awake: true,
        };
        let mut gate = Gate::new(&config, FakeScanner(scan)).expect("magika session");
        gate.process(&self.job(&self.job_dir()), selected, report)
    }

    fn events(&self, scan: FakeScan) -> Vec<GateEvent> {
        let mut events = Vec::new();
        self.process_reporting(scan, &[0], |event| events.push(event))
            .expect("safe job");
        events
    }

    fn job<'a>(&'a self, dir: &'a Path) -> FinishedJob<'a> {
        FinishedJob {
            dir,
            torrent_name: TORRENT,
            entries: &self.entries,
        }
    }

    fn held(&self, scan: FakeScan) -> Held {
        let verdicts = self.process(scan, &[0]).expect("safe job");
        let [Verdict::Held(held)] = verdicts.as_slice() else {
            panic!("not held: {verdicts:?}");
        };
        assert!(!self.output_dir().join(TORRENT).join("a.srt").is_file());
        held.clone()
    }
}

#[test]
fn files_are_held_with_the_matching_reason() {
    use HeldReason::*;
    let cases: [(&str, &str, FakeScan, HeldReason); 8] = [
        ("a.exe", SRT, NO_THREAT, NotAllowlisted),
        ("a.srt.exe", SRT, NO_THREAT, NotAllowlisted),
        ("a.mkv", "#!/bin/sh\necho hello\n", NO_THREAT, TypeMismatch),
        ("a.srt", SRT, FAILED, Unscanned),
        ("a.srt", SRT, THREAT, Threat),
        // A threat outranks reasons the user could override.
        ("a.exe", SRT, THREAT, Threat),
        ("a.mkv", SRT, THREAT, Threat),
        ("a.srt", SRT, REMOVED_BY_ANTIVIRUS, Missing),
    ];
    for (name, content, scan, expected) in cases {
        let fixture = Fixture::new(&[(name, content)]);
        assert_eq!(fixture.held(scan).reason, expected, "{name}");
        assert_eq!(fixture.quarantined(name), expected != Missing, "{name}");
    }
}

#[test]
fn the_scan_is_reported_before_the_type_and_a_failed_one_never_as_passed() {
    use GateEvent::{Passed, Started};
    use GateStep::{AllowedType, Content, Scan};
    let not_allowed = Fixture::new(&[("a.exe", SRT)]);
    assert_eq!(
        not_allowed.events(NO_THREAT),
        [Started(Scan), Passed(Scan), Started(AllowedType)]
    );
    assert_eq!(not_allowed.events(THREAT), [Started(Scan)]);
    assert_eq!(
        Fixture::new(&[("a.srt", SRT)]).events(FAILED),
        [
            Started(Scan),
            Started(AllowedType),
            Passed(AllowedType),
            Started(Content),
            Passed(Content),
        ]
    );
}

#[test]
fn a_file_that_is_already_gone_is_missing() {
    let fixture = Fixture::new(&[("a.srt", SRT)]);
    fs::remove_file(fixture.job_dir().join("a.srt")).expect("remove");
    assert_eq!(fixture.held(NO_THREAT).reason, HeldReason::Missing);
}

#[test]
fn a_failed_scan_is_mentioned_beside_another_reason() {
    let held = Fixture::new(&[("a.exe", SRT)]).held(FAILED);
    assert_eq!(held.reason, HeldReason::NotAllowlisted);
    assert!(held.detail.contains("scanner broke"), "{}", held.detail);
}

#[test]
fn an_unsafe_job_or_unknown_file_moves_nothing() {
    let mut fixture = Fixture::new(&[("a.srt", SRT)]);
    assert_eq!(
        fixture.process(NO_THREAT, &[0, 1]),
        Err(JobError::NoSuchFile(1))
    );
    fixture.entries.push(TorrentEntry {
        path: vec!["..".to_owned(), "b.srt".to_owned()],
        kind: EntryKind::File,
    });
    let result = fixture.process(NO_THREAT, &[0]);
    assert!(matches!(result, Err(JobError::Unsafe(_))), "{result:?}");
    assert!(fixture.quarantined("a.srt"));
}

#[test]
fn threats_and_missing_files_are_never_released() {
    let fixture = Fixture::new(&[("a.srt", SRT)]);
    for reason in [HeldReason::Threat, HeldReason::Missing] {
        let dir = fixture.job_dir();
        let result = release(&fixture.job(&dir), 0, reason, &fixture.output_dir());
        assert!(matches!(result, Err(ReleaseError::Refused(r)) if r == reason));
    }
    assert!(fixture.quarantined("a.srt"));
    assert!(!fixture.output_dir().exists());
}

/// Files can only be marked, and so only leave quarantine, on Windows.
#[cfg(windows)]
mod moving {
    use super::*;

    fn assert_delivered(path: &Path, content: &str) {
        assert_eq!(fs::read_to_string(path).expect("read"), content);
        let mut stream = path.as_os_str().to_owned();
        stream.push(":Zone.Identifier");
        assert_eq!(
            fs::read_to_string(stream).expect("mark"),
            "[ZoneTransfer]\r\nZoneId=3\r\n"
        );
    }

    /// Unlike a symlink, a junction needs no special rights to create.
    fn junction(link: &Path, target: &Path) {
        fs::create_dir_all(target).expect("create target");
        // cmd reads `/` as an option, so the paths must use backslashes only.
        let native = |path: &Path| path.iter().collect::<PathBuf>();
        let status = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .args([native(link), native(target)])
            .stdout(std::process::Stdio::null())
            .status()
            .expect("run mklink");
        assert!(status.success());
    }

    #[test]
    fn clean_selected_files_move_out_marked_and_the_rest_stays() {
        let fixture = Fixture::new(&[("subs/a.srt", SRT), ("b.srt", SRT), ("c.exe", SRT)]);
        let verdicts = fixture.process(NO_THREAT, &[2, 0]).expect("safe job");
        let moved = fixture
            .output_dir()
            .join(TORRENT)
            .join("subs")
            .join("a.srt");
        assert!(matches!(&verdicts[0], Verdict::Held(h) if h.reason == HeldReason::NotAllowlisted));
        assert_eq!(verdicts[1], Verdict::Clean(moved.clone()));
        assert_delivered(&moved, SRT);
        assert!(!fixture.quarantined("subs/a.srt"));
        assert!(fixture.quarantined("b.srt"));
        assert!(!fixture.output_dir().join(TORRENT).join("b.srt").exists());
    }

    #[test]
    fn a_delivered_file_has_passed_every_step_and_one_that_stays_has_not_moved() {
        use GateEvent::{Passed, Started};
        use GateStep::Move;
        let fixture = Fixture::new(&[("a.srt", SRT)]);
        let events = fixture.events(NO_THREAT);
        assert_eq!(events[events.len() - 2..], [Started(Move), Passed(Move)]);

        let fixture = Fixture::new(&[("a.srt", SRT)]);
        fs::create_dir_all(fixture.output_dir()).expect("create dir");
        let in_the_way = fixture.output_dir().join(TORRENT);
        fs::write(&in_the_way, "mine").expect("write");
        assert_eq!(fixture.events(NO_THREAT).last(), Some(&Started(Move)));
        assert_eq!(fs::read_to_string(&in_the_way).expect("read"), "mine");
        assert!(fixture.quarantined("a.srt"));
    }

    /// Puts the user's own files, given by name, where the torrent's would go.
    fn occupy(fixture: &Fixture, names: &[String]) -> PathBuf {
        let folder = fixture.output_dir().join(TORRENT);
        fs::create_dir_all(&folder).expect("create dir");
        for name in names {
            fs::write(folder.join(name), "mine").expect("write");
        }
        folder
    }

    #[test]
    fn an_existing_destination_is_never_overwritten_and_the_next_copies_are_numbered() {
        let fixture = Fixture::new(&[("a.b.srt", SRT)]);
        let folder = occupy(&fixture, &["A.B.SRT".to_owned()]);
        for expected in ["a.b (2).srt", "a.b (3).srt"] {
            fs::write(fixture.job_dir().join("a.b.srt"), SRT).expect("write");
            let verdicts = fixture.process(NO_THREAT, &[0]).expect("safe job");
            let moved = folder.join(expected);
            assert_eq!(verdicts, [Verdict::Clean(moved.clone())]);
            assert_delivered(&moved, SRT);
            assert!(!fixture.quarantined("a.b.srt"));
        }
        let existing = fs::read_to_string(folder.join("A.B.SRT")).expect("read");
        assert_eq!(existing, "mine");
        assert_eq!(fs::read_dir(&folder).expect("list").count(), 3);
    }

    #[test]
    fn a_released_file_without_extension_is_numbered_too() {
        let fixture = Fixture::new(&[("README", "hello")]);
        let folder = occupy(&fixture, &["README".to_owned()]);
        let dir = fixture.job_dir();
        let reason = HeldReason::NotAllowlisted;
        let moved =
            release(&fixture.job(&dir), 0, reason, &fixture.output_dir()).expect("released");
        assert_eq!(moved, folder.join("README (2)"));
        assert_delivered(&moved, "hello");
        assert_eq!(
            fs::read_to_string(folder.join("README")).expect("read"),
            "mine"
        );
    }

    #[test]
    fn a_file_stays_when_no_numbered_name_is_left() {
        let fixture = Fixture::new(&[("a.srt", SRT)]);
        let mut names = vec!["a.srt".to_owned()];
        names.extend((2..=99).map(|number| format!("a ({number}).srt")));
        let folder = occupy(&fixture, &names);
        let verdicts = fixture.process(NO_THREAT, &[0]).expect("safe job");
        let [Verdict::Held(held)] = verdicts.as_slice() else {
            panic!("not held: {verdicts:?}");
        };
        assert_eq!(held.reason, HeldReason::NotMoved);
        assert!(held.detail.contains("already has"), "{}", held.detail);
        assert!(fixture.quarantined("a.srt"));
        assert_eq!(fs::read_dir(&folder).expect("list").count(), names.len());
        for name in names {
            assert_eq!(fs::read_to_string(folder.join(name)).expect("read"), "mine");
        }
    }

    #[test]
    fn a_file_stays_when_the_numbered_name_is_too_long() {
        // 255 characters, the most that Windows takes.
        let name = format!("{}.srt", "a".repeat(251));
        let fixture = Fixture::new(&[(&name, SRT)]);
        let folder = occupy(&fixture, std::slice::from_ref(&name));
        let verdicts = fixture.process(NO_THREAT, &[0]).expect("safe job");
        assert!(matches!(&verdicts[0], Verdict::Held(h) if h.reason == HeldReason::NotMoved));
        assert!(fixture.quarantined(&name));
        assert_eq!(fs::read_dir(&folder).expect("list").count(), 1);
    }

    #[test]
    fn junctions_in_source_or_destination_are_refused() {
        let fixture = Fixture::new(&[("subs/a.srt", SRT)]);
        let elsewhere = fixture.root.path().join("elsewhere");
        fs::create_dir_all(fixture.output_dir()).expect("create dir");
        let link = fixture.output_dir().join(TORRENT);
        junction(&link, &elsewhere);
        assert_eq!(fixture.held(NO_THREAT).reason, HeldReason::NotMoved);
        assert!(fixture.quarantined("subs/a.srt"));
        assert_eq!(fs::read_dir(&elsewhere).expect("list").count(), 0);
        fs::remove_dir(&link).expect("remove junction");

        let subs = fixture.job_dir().join("subs");
        fs::rename(&subs, elsewhere.join("subs")).expect("rename");
        junction(&subs, &elsewhere.join("subs"));
        assert_eq!(fixture.held(NO_THREAT).reason, HeldReason::NotMoved);
        assert!(elsewhere.join("subs").join("a.srt").exists());
    }

    #[test]
    fn other_held_files_can_be_released_and_are_marked() {
        for reason in [
            HeldReason::NotAllowlisted,
            HeldReason::TypeMismatch,
            HeldReason::Unscanned,
        ] {
            let fixture = Fixture::new(&[("a.txt", "hello")]);
            let dir = fixture.job_dir();
            let moved =
                release(&fixture.job(&dir), 0, reason, &fixture.output_dir()).expect("released");
            assert_delivered(&moved, "hello");
            assert!(!fixture.quarantined("a.txt"));
        }
    }
}
