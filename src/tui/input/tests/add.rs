use std::fs;
use std::path::{Path, PathBuf};

use rsmagnet::worker::ipc::{Preview, PreviewFile, Response};

use super::super::super::fixtures::{adding, folder};
use super::*;

/// The request for the file list of a file that holds this text.
fn preview(content: &str) -> Option<Request> {
    let source = Source::Torrent(content.as_bytes().to_vec());
    Some(Request::Preview { source })
}

fn selected(app: &App) -> usize {
    match &app.screen {
        Screen::Add(dialog) => dialog.row,
        other => panic!("no add dialog: {other:?}"),
    }
}

/// Answers the request for the file list, takes it as it is and returns the origin that is sent.
fn added_origin(app: &mut App, preview: Option<Request>) -> Option<PathBuf> {
    let file = PreviewFile {
        index: 0,
        path: vec!["a.mkv".to_owned()],
        size: 1,
        allowlisted: true,
    };
    let list = Preview {
        name: "Show".to_owned(),
        info_hash: "1".to_owned(),
        files: vec![file],
    };
    app.receive(&preview.expect("preview"), Ok(Response::Preview(list)));
    match press(app, KeyCode::Enter) {
        Some(Request::Add { origin, .. }) => origin,
        other => panic!("nothing added: {other:?}"),
    }
}

fn type_text(app: &mut App, text: &str) {
    for c in text.chars() {
        press(app, KeyCode::Char(c));
    }
}

#[test]
fn a_typed_or_picked_file_is_recorded_as_the_origin() {
    let downloads = folder(&["listed.torrent"]);
    let mut app = adding(downloads.path());
    let preview = press(&mut app, KeyCode::Enter);
    let listed = downloads.path().join("listed.torrent");
    assert_eq!(added_origin(&mut app, preview), Some(listed.clone()));

    let mut app = adding(downloads.path());
    let preview = click(&mut app, "listed.torrent");
    assert_eq!(added_origin(&mut app, preview), Some(listed.clone()));

    let mut app = adding(downloads.path());
    type_text(&mut app, &format!("\"{}\"", listed.display()));
    let preview = press(&mut app, KeyCode::Enter);
    assert_eq!(added_origin(&mut app, preview), Some(listed));
}

#[test]
fn a_queued_torrent_is_not_offered_even_in_a_dialog_opened_before_the_queue_was_read() {
    let downloads = folder(&["other.torrent", "queued.torrent"]);
    let queued =
        "d4:infod6:lengthi1e4:name1:a12:piece lengthi16384e6:pieces20:aaaaaaaaaaaaaaaaaaaaee";
    fs::write(downloads.path().join("queued.torrent"), queued).expect("file");
    let mut status = job("1", "Show", JobState::Done, Vec::new());
    status.job.info_hash = "4de9b0e9855b349178fb7a42f37dc0f2fac3018d".to_owned();
    let listed = Ok(Response::Jobs(vec![status]));

    let mut app = adding(downloads.path());
    app.receive(&Request::List, listed);
    assert_eq!(press(&mut app, KeyCode::Enter), preview("other.torrent"));

    app.back();
    app.back();
    app.start_add();
    assert_eq!(press(&mut app, KeyCode::Enter), preview("other.torrent"));
}

#[test]
fn a_relative_path_is_sent_as_an_absolute_one() {
    // Cargo runs the tests in the folder of the package.
    let typed = "Cargo.toml";
    let mut app = App::default();
    app.start_add();
    type_text(&mut app, typed);
    let preview = press(&mut app, KeyCode::Enter);
    let expected = std::path::absolute(Path::new(typed)).expect("absolute");
    assert_eq!(added_origin(&mut app, preview), Some(expected));
}

#[test]
fn a_magnet_link_has_no_origin() {
    let mut app = App::default();
    app.start_add();
    type_text(&mut app, "magnet:?x");
    let preview = press(&mut app, KeyCode::Enter);
    assert_eq!(added_origin(&mut app, preview), None);
}

#[test]
fn enter_on_an_empty_field_takes_the_selected_file_newest_first() {
    let downloads = folder(&["old.torrent", "new.torrent"]);
    let mut app = adding(downloads.path());
    assert_eq!(press(&mut app, KeyCode::Enter), preview("new.torrent"));

    let mut app = adding(downloads.path());
    for _ in 0..3 {
        press(&mut app, KeyCode::Down);
    }
    assert_eq!(selected(&app), 1);
    press(&mut app, KeyCode::Char(' '));
    assert_eq!(press(&mut app, KeyCode::Enter), preview("old.torrent"));
}

#[test]
fn up_down_and_the_wheel_select_from_any_focus() {
    let downloads = folder(&["a.torrent", "b.torrent", "c.torrent"]);
    let mut app = adding(downloads.path());
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Down);
    assert_eq!(selected(&app), 1);
    mouse_on(&mut app, MouseEventKind::ScrollDown, "b.torrent");
    assert_eq!(selected(&app), 2);
    mouse_on(&mut app, MouseEventKind::ScrollUp, "b.torrent");
    press(&mut app, KeyCode::Up);
    assert_eq!(selected(&app), 0);
}

#[test]
fn typed_text_wins_over_the_selected_file() {
    let downloads = folder(&["listed.torrent"]);
    let other = folder(&["typed.torrent"]);
    let path = other.path().join("typed.torrent");
    let mut app = adding(downloads.path());
    for c in path.to_string_lossy().chars() {
        press(&mut app, KeyCode::Char(c));
    }
    assert_eq!(press(&mut app, KeyCode::Enter), preview("typed.torrent"));

    // A typo is reported, and does not open the selected file instead.
    let mut app = adding(downloads.path());
    press(&mut app, KeyCode::Char('x'));
    assert_eq!(press(&mut app, KeyCode::Enter), None);
    assert!(app.notice.is_some());
}

#[test]
fn a_click_on_a_file_or_on_the_button_opens_it() {
    let downloads = folder(&["old.torrent", "new.torrent"]);
    let mut app = adding(downloads.path());
    press(&mut app, KeyCode::Char('x'));
    assert_eq!(click(&mut app, "old.torrent"), preview("old.torrent"));
    // Back from loading, the text is still there.
    press(&mut app, KeyCode::Esc);
    assert_eq!(typed(&app), "x");

    let mut app = adding(downloads.path());
    assert_eq!(click(&mut app, "List files"), preview("new.torrent"));
}

#[test]
fn enter_on_cancel_cancels_and_a_held_enter_takes_nothing() {
    let downloads = folder(&["a.torrent"]);
    let mut app = adding(downloads.path());
    let held = KeyEvent::new_with_kind(KeyCode::Enter, KeyModifiers::NONE, KeyEventKind::Repeat);
    assert_eq!(send(&mut app, held), None);
    assert!(matches!(app.screen, Screen::Add(_)));

    // From the field, Tab goes round to Cancel.
    press(&mut app, KeyCode::Tab);
    assert_eq!(press(&mut app, KeyCode::Enter), None);
    assert!(matches!(app.screen, Screen::Queue));
}

#[test]
fn an_empty_list_leaves_enter_with_nothing_to_do() {
    let downloads = folder(&["note.txt"]);
    let mut app = adding(downloads.path());
    press(&mut app, KeyCode::Down);
    assert_eq!(press(&mut app, KeyCode::Enter), None);
    assert!(matches!(app.screen, Screen::Add(_)));
    assert_eq!(app.notice, None);
}

#[test]
fn the_folder_is_read_again_after_loading() {
    let downloads = folder(&["a.torrent"]);
    let mut app = adding(downloads.path());
    let request = press(&mut app, KeyCode::Enter).expect("preview");
    fs::write(downloads.path().join("late.torrent"), "late.torrent").expect("file");
    app.receive(&request, Err("no file list".to_owned()));
    assert_eq!(press(&mut app, KeyCode::Enter), preview("late.torrent"));
}
