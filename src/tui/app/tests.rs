use std::path::PathBuf;

use rsmagnet::gate::HeldReason;
use rsmagnet::worker::ipc::{JobStatus, Preview, PreviewFile};

use super::super::fixtures::{held, job, listing, picking};
use super::*;

mod torrent_file;

fn picked(app: &App) -> Vec<usize> {
    match &app.screen {
        Screen::Picker(picker) => picker.tree.picked(),
        other => panic!("no picker: {other:?}"),
    }
}

fn added_files(request: Option<Request>) -> Vec<usize> {
    match request {
        Some(Request::Add {
            files: Some(files), ..
        }) => files,
        other => panic!("nothing added: {other:?}"),
    }
}

#[test]
fn allowlisted_files_are_preselected() {
    let mut app = picking(&[("a.mkv", true), ("setup.exe", false), ("a.srt", true)]);
    assert_eq!(picked(&app), [0, 2]);
    assert_eq!(added_files(app.apply()), [0, 2]);
    assert!(matches!(app.screen, Screen::Queue));
}

#[test]
fn any_file_can_be_picked_but_not_none() {
    let mut app = picking(&[("a.mkv", true), ("setup.exe", false)]);
    app.toggle();
    assert!(app.apply().is_none());
    assert!(app.notice.is_some());
    app.move_by(5);
    app.toggle();
    assert_eq!(added_files(app.apply()), [1]);
}

/// A torrent with padding files at the positions 1 and 2.
fn padded() -> Preview {
    let file = |index, name: &str, allowlisted| PreviewFile {
        index,
        path: vec!["S1".to_owned(), name.to_owned()],
        size: 1,
        allowlisted,
    };
    Preview {
        name: "Show".to_owned(),
        info_hash: "1".to_owned(),
        files: vec![
            file(0, "a.mkv", true),
            file(3, "b.exe", false),
            file(4, "c.mkv", true),
        ],
    }
}

/// The interface after `f` on a downloading job.
fn changing() -> (App, Request) {
    let mut app = listing(vec![job("1", "Show", JobState::Downloading, Vec::new())]);
    let request = app.change_files().expect("request");
    assert_eq!(request, Request::Files { id: "1".to_owned() });
    (app, request)
}

#[test]
fn changing_files_starts_from_the_choice_of_the_job_and_sends_torrent_positions() {
    let (mut app, request) = changing();
    let files = Response::Files {
        preview: padded(),
        picked: vec![3],
    };
    app.receive(&request, Ok(files));
    assert_eq!(picked(&app), [3]);
    // The last row is the last file, under its folder.
    app.move_by(9);
    app.toggle();
    let select = app.apply().expect("select");
    let expected = Request::Select {
        id: "1".to_owned(),
        files: vec![3, 4],
    };
    assert_eq!(select, expected);
    assert!(matches!(app.screen, Screen::Queue));
    app.receive(&select, Ok(Response::Selected));
    assert_eq!(app.notice.as_deref(), Some("changed the files of job 1"));
}

#[test]
fn a_refused_change_says_why_on_the_queue() {
    let (mut app, request) = changing();
    app.open_job();
    app.receive(
        &request,
        Err("the file list of job 1 is not known yet".to_owned()),
    );
    assert!(matches!(app.screen, Screen::Queue));
    let why = Some("the file list of job 1 is not known yet");
    assert_eq!(app.notice.as_deref(), why);

    let request = app.change_files().expect("request");
    let files = Response::Files {
        preview: padded(),
        picked: vec![0],
    };
    app.receive(&request, Ok(files));
    let select = app.apply().expect("select");
    app.receive(&select, Err("try again in a moment".to_owned()));
    assert!(matches!(app.screen, Screen::Queue));
    assert_eq!(app.notice.as_deref(), Some("try again in a moment"));
}

#[test]
fn a_job_file_list_that_comes_too_late_is_dropped() {
    let late = || {
        Ok(Response::Files {
            preview: padded(),
            picked: vec![0],
        })
    };
    let (mut app, request) = changing();
    app.start_add();
    app.receive(&request, late());
    assert!(matches!(app.screen, Screen::Add(_)));

    let (mut app, request) = changing();
    app.back();
    app.receive(&request, late());
    assert!(matches!(app.screen, Screen::Queue));
}

#[test]
fn only_queued_and_downloading_jobs_can_change_files() {
    for state in [
        JobState::Fetching,
        JobState::Checking,
        JobState::Done,
        JobState::Held,
        JobState::Rejected,
        JobState::Failed,
        JobState::Cancelled,
    ] {
        let mut app = listing(vec![job("1", "Show", state, Vec::new())]);
        assert_eq!(app.change_files(), None, "{state:?}");
    }
    let mut app = listing(vec![job("1", "Show", JobState::Queued, Vec::new())]);
    assert!(app.change_files().is_some());
}

#[test]
fn a_file_list_nobody_waits_for_is_dropped() {
    let mut app = picking(&[("a.mkv", true)]);
    app.back();
    app.start_add();
    for c in "magnet:?new".chars() {
        app.type_char(c);
    }
    assert!(app.submit().is_some());
    let old = Source::Magnet("magnet:?old".to_owned());
    let failed = Err("too slow".to_owned());
    app.receive(&Request::Preview { source: old }, failed);
    assert!(matches!(app.screen, Screen::Loading { .. }));
    assert_eq!(app.notice, None);
}

#[test]
fn a_failed_file_list_returns_to_what_was_typed() {
    let mut app = App::default();
    app.start_add();
    for c in "  \"magnet:?x\" ".chars() {
        app.type_char(c);
    }
    let request = app.submit().expect("preview");
    let source = Source::Magnet("magnet:?x".to_owned());
    assert_eq!(request, Request::Preview { source });
    app.receive(&request, Err("no peer".to_owned()));
    assert!(app.typed().is_some_and(|typed| typed.contains("magnet:?x")));
    assert_eq!(app.notice.as_deref(), Some("no peer"));
}

#[test]
fn something_that_is_no_torrent_stays_on_the_input() {
    let mut app = App::default();
    app.start_add();
    for c in "no-such-file.torrent".chars() {
        app.type_char(c);
    }
    assert!(app.submit().is_none());
    assert!(matches!(app.screen, Screen::Add(_)));
    assert!(
        app.notice
            .as_deref()
            .is_some_and(|n| n.contains("no-such-file"))
    );
}

#[test]
fn release_asks_about_the_file_before_it_sends() {
    let files = vec![
        held(0, "a.mkv", HeldReason::Threat, "Trojan"),
        held(4, "setup.exe", HeldReason::NotAllowlisted, "not allowed"),
    ];
    let mut app = listing(vec![job("1", "Show", JobState::Held, files.clone())]);
    app.open_job();
    app.move_by(1);
    assert!(app.confirm().is_none(), "nothing was asked");

    app.ask_release();
    let question = app.dialog.as_ref().map(|dialog| &dialog.question);
    let Some(Question::Release(release)) = question else {
        panic!("no question: {question:?}");
    };
    assert_eq!(release.file, files[1]);

    let request = app.confirm();
    let expected = Request::Release {
        id: "1".to_owned(),
        file: 4,
    };
    assert_eq!(request, Some(expected.clone()));
    assert!(matches!(app.screen, Screen::Job { row: 1, .. }));

    let path = PathBuf::from("out");
    app.receive(&expected, Ok(Response::Released { path }));
    assert_eq!(app.notice.as_deref(), Some("released to out"));
}

#[test]
fn threats_and_missing_files_cannot_be_released() {
    for reason in [HeldReason::Threat, HeldReason::Missing] {
        let files = vec![held(0, "a.mkv", reason, "x")];
        let mut app = listing(vec![job("1", "Show", JobState::Held, files)]);
        app.open_job();
        assert!(app.releasable().is_none(), "{reason}");
        app.ask_release();
        assert!(!app.asking(), "{reason}");
    }
}

#[test]
fn nothing_is_released_while_the_job_is_checked() {
    let files = vec![held(0, "a.exe", HeldReason::NotAllowlisted, "x")];
    let mut app = listing(vec![job("1", "Show", JobState::Checking, files)]);
    app.open_job();
    assert!(app.releasable().is_none());
}

#[test]
fn a_question_closes_when_it_no_longer_applies() {
    let files = vec![held(0, "a.exe", HeldReason::NotAllowlisted, "x")];
    let mut app = listing(vec![job("1", "Show", JobState::Held, files)]);
    app.open_job();
    app.ask_release();
    assert!(app.asking());
    app.receive(
        &Request::List,
        Ok(Response::Jobs(vec![job(
            "1",
            "Show",
            JobState::Done,
            Vec::new(),
        )])),
    );
    assert!(!app.asking());
    assert!(matches!(app.screen, Screen::Job { .. }));

    app.receive(&Request::List, Ok(Response::Jobs(Vec::new())));
    assert!(matches!(app.screen, Screen::Queue));
}

fn delivered(index: usize, name: &str) -> JobFile {
    JobFile {
        index,
        path: vec![name.to_owned()],
        size: 1,
        state: FileState::Clean {
            path: PathBuf::from(name),
        },
    }
}

fn relist(app: &mut App, jobs: Vec<JobStatus>) {
    app.receive(&Request::List, Ok(Response::Jobs(jobs)));
}

fn tick_label(app: &App) -> Option<&str> {
    let dialog = app.dialog.as_ref().expect("question");
    let tick_box = dialog.modal.tick_boxes.first();
    tick_box.map(|tick_box| tick_box.label.as_str())
}

fn delete(id: &str, downloads: bool) -> Request {
    Request::Delete {
        id: id.to_owned(),
        downloads,
        torrent: false,
    }
}

#[test]
fn delete_is_offered_for_every_job_but_one_being_checked() {
    for state in [
        JobState::Queued,
        JobState::Fetching,
        JobState::Downloading,
        JobState::Done,
        JobState::Held,
        JobState::Rejected,
        JobState::Failed,
        JobState::Cancelled,
    ] {
        let mut app = listing(vec![job("1", "Show", state, Vec::new())]);
        app.ask_delete();
        assert!(app.asking(), "{state:?}");
    }
    let mut app = listing(vec![job("1", "Show", JobState::Checking, Vec::new())]);
    app.ask_delete();
    assert!(!app.asking());
    app.open_job();
    app.ask_delete();
    assert!(!app.asking());
}

#[test]
fn the_tick_box_is_only_for_delivered_files_and_off_each_time() {
    let mut app = listing(vec![job("1", "Show", JobState::Done, Vec::new())]);
    app.ask_delete();
    assert_eq!(tick_label(&app), None);
    assert_eq!(app.confirm(), Some(delete("1", false)));

    let files = vec![
        delivered(0, "a.mkv"),
        held(1, "b.exe", HeldReason::NotAllowlisted, "x"),
    ];
    let mut app = listing(vec![job("2", "Show", JobState::Held, files)]);
    app.ask_delete();
    let label = "Also move 1 file from Downloads to the Recycle Bin";
    assert_eq!(tick_label(&app), Some(label));
    app.toggle_tick(0);
    assert_eq!(app.confirm(), Some(delete("2", true)));

    app.ask_delete();
    app.toggle_tick(0);
    app.back();
    app.ask_delete();
    assert_eq!(app.confirm(), Some(delete("2", false)));
}

#[test]
fn a_delete_question_closes_when_its_job_changes_or_vanishes() {
    let downloading = || job("1", "Show", JobState::Downloading, Vec::new());
    let changes = [
        vec![job("1", "Show", JobState::Checking, Vec::new())],
        vec![job("1", "Show", JobState::Done, Vec::new())],
        vec![job(
            "1",
            "Show",
            JobState::Downloading,
            vec![delivered(0, "a")],
        )],
        Vec::new(),
    ];
    for change in changes {
        let mut app = listing(vec![downloading()]);
        app.ask_delete();
        relist(&mut app, vec![downloading()]);
        assert!(app.asking());
        relist(&mut app, change);
        assert!(!app.asking());
        assert_eq!(app.confirm(), None);
    }
}

#[test]
fn the_reply_to_a_delete_is_told_with_its_problems() {
    let mut app = App::default();
    let deleted = Response::Deleted {
        trashed: vec![PathBuf::from("a")],
        problems: vec!["b was left alone".to_owned(), "c stayed".to_owned()],
    };
    app.receive(&delete("1", true), Ok(deleted));
    assert_eq!(
        app.notice.as_deref(),
        Some("deleted job 1, 1 file is in the Recycle Bin; 2 problems: b was left alone; c stayed")
    );
    app.receive(&delete("1", true), Err("job 1 was kept".to_owned()));
    assert_eq!(app.notice.as_deref(), Some("job 1 was kept"));
}

#[test]
fn the_selection_moves_to_a_neighbour_of_a_deleted_job() {
    let done = |id: &str| job(id, id, JobState::Done, Vec::new());
    let mut app = listing(vec![done("1"), done("2"), done("3")]);
    app.move_by(1);
    app.open_job();
    relist(&mut app, vec![done("1"), done("3")]);
    assert!(matches!(app.screen, Screen::Queue));
    assert_eq!(app.selected, 1);
    relist(&mut app, vec![done("1")]);
    assert_eq!(app.selected, 0);
}

#[test]
fn the_selection_follows_its_job_and_jumps_to_a_new_one() {
    let done = |id: &str| job(id, id, JobState::Done, Vec::new());
    let mut app = listing(vec![done("1"), done("2")]);
    app.move_by(1);
    app.receive(
        &Request::List,
        Ok(Response::Jobs(vec![done("2"), done("3")])),
    );
    assert_eq!(app.selected, 0);

    let added = Request::Add {
        source: Source::Magnet("magnet:?x".to_owned()),
        files: None,
        origin: None,
    };
    app.receive(&added, Ok(Response::Added { id: "4".to_owned() }));
    app.receive(
        &Request::List,
        Ok(Response::Jobs(vec![done("2"), done("4")])),
    );
    assert_eq!(app.selected, 1);
}

#[test]
fn the_first_click_selects_a_job_and_the_second_opens_it() {
    let done = |id: &str| job(id, id, JobState::Done, Vec::new());
    let mut app = listing(vec![done("1"), done("2")]);
    app.click_row(1);
    assert!(matches!(app.screen, Screen::Queue));
    assert_eq!(app.selected, 1);
    app.click_row(1);
    assert!(matches!(&app.screen, Screen::Job { id, .. } if id == "2"));
}
