use std::path::PathBuf;

use rsmagnet::gate::HeldReason;

use super::super::fixtures::{held, job, listing, picking};
use super::*;

fn picked(app: &App) -> Vec<bool> {
    match &app.screen {
        Screen::Picker(picker) => picker.picked.clone(),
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
    assert_eq!(picked(&app), [true, false, true]);
    assert_eq!(added_files(app.download()), [0, 2]);
    assert!(matches!(app.screen, Screen::Queue));
}

#[test]
fn any_file_can_be_picked_but_not_none() {
    let mut app = picking(&[("a.mkv", true), ("setup.exe", false)]);
    app.toggle();
    assert!(app.download().is_none());
    assert!(app.notice.is_some());
    app.move_by(5);
    app.toggle();
    assert_eq!(added_files(app.download()), [1]);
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

#[test]
fn cancel_asks_first_and_only_for_running_jobs() {
    let jobs = vec![
        job("1", "Old", JobState::Done, Vec::new()),
        job("2", "New", JobState::Downloading, Vec::new()),
    ];
    let mut app = listing(jobs);
    app.ask_cancel();
    assert!(!app.asking());
    app.move_by(1);
    app.ask_cancel();
    assert!(app.asking());
    let expected = Request::Cancel { id: "2".to_owned() };
    assert_eq!(app.confirm(), Some(expected));
    assert!(matches!(app.screen, Screen::Queue));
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
