use std::collections::VecDeque;
use std::time::Instant;

use mmagnet::gate::HeldReason;
use mmagnet::worker::ipc::Source;
use mmagnet::worker::queue::{FileState, JobFile, JobState};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};

use super::super::fixtures::{folder, held, job, listing, picking};
use super::super::view;
use super::*;

mod add;
mod open;
mod paste;
mod pause;
mod settings;
mod vpn;

fn send(app: &mut App, key: KeyEvent) -> Option<Request> {
    handle(app, &mut Regions::default(), &Event::Key(key))
}

fn press(app: &mut App, code: KeyCode) -> Option<Request> {
    send(app, KeyEvent::from(code))
}

fn typed(app: &App) -> &str {
    app.typed().expect("add dialog")
}

/// Draws the screen and then uses the mouse on the first place that shows `text`.
fn mouse_on(app: &mut App, kind: MouseEventKind, text: &str) -> Option<Request> {
    let mut regions = Regions::default();
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).expect("terminal");
    let draw = |frame: &mut ratatui::Frame| view::draw(frame, app, &mut regions);
    terminal.draw(draw).expect("draw");
    let buffer = terminal.backend().buffer();
    let position = (0..buffer.content.len()).find(|&start| {
        let cells = buffer.content[start..].iter().map(|cell| cell.symbol());
        cells.take(text.chars().count()).collect::<String>() == text
    });
    let (column, row) = buffer.pos_of(position.unwrap_or_else(|| panic!("no {text:?}")));
    let mouse = MouseEvent {
        kind,
        column,
        row,
        modifiers: KeyModifiers::NONE,
    };
    handle(app, &mut regions, &Event::Mouse(mouse))
}

fn click(app: &mut App, text: &str) -> Option<Request> {
    mouse_on(app, MouseEventKind::Down(MouseButton::Left), text)
}

/// A job view with a releasable file, the question open.
fn asking() -> App {
    let files = vec![held(0, "a.exe", HeldReason::NotAllowlisted, "x")];
    let mut app = listing(vec![job("1", "Show", JobState::Held, files)]);
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('r'));
    assert!(app.asking());
    app
}

fn release() -> Request {
    Request::Release {
        id: "1".to_owned(),
        file: 0,
    }
}

/// A queue with one done job that delivered a file.
fn delivered() -> App {
    let file = JobFile {
        index: 0,
        path: vec!["a.mkv".to_owned()],
        size: 1,
        state: FileState::Clean {
            path: "a.mkv".into(),
        },
    };
    listing(vec![job("1", "Show", JobState::Done, vec![file])])
}

fn delete(downloads: bool) -> Request {
    Request::Delete {
        id: "1".to_owned(),
        downloads,
        torrent: false,
    }
}

#[test]
fn delete_asks_and_enter_on_the_fresh_question_changes_nothing() {
    let mut app = delivered();
    press(&mut app, KeyCode::Char('d'));
    assert!(app.asking());
    assert_eq!(press(&mut app, KeyCode::Enter), None);
    assert!(!app.asking());

    press(&mut app, KeyCode::Char('d'));
    assert_eq!(press(&mut app, KeyCode::Char('y')), Some(delete(false)));
    press(&mut app, KeyCode::Char('d'));
    press(&mut app, KeyCode::Tab);
    assert_eq!(press(&mut app, KeyCode::Enter), Some(delete(false)));
}

#[test]
fn the_tick_box_of_delete_reaches_the_request_and_resets() {
    let mut app = delivered();
    press(&mut app, KeyCode::Char('d'));
    press(&mut app, KeyCode::Char(' '));
    assert_eq!(press(&mut app, KeyCode::Char('y')), Some(delete(true)));

    press(&mut app, KeyCode::Char('d'));
    assert_eq!(press(&mut app, KeyCode::Char('y')), Some(delete(false)));

    // By Tab and Enter alone: to the tick box, on, then round to Delete.
    press(&mut app, KeyCode::Char('d'));
    for code in [KeyCode::BackTab, KeyCode::Enter, KeyCode::BackTab] {
        assert_eq!(press(&mut app, code), None);
    }
    assert_eq!(press(&mut app, KeyCode::Enter), Some(delete(true)));
}

#[test]
fn a_click_toggles_only_the_clicked_tick_box() {
    let downloads = folder(&["a.torrent"]);
    let mut app = delivered();
    app.jobs[0].job.origin = Some(downloads.path().join("a.torrent"));
    let both = |downloads, torrent| {
        Some(Request::Delete {
            id: "1".to_owned(),
            downloads,
            torrent,
        })
    };
    click(&mut app, "Delete d");
    click(&mut app, "[x] Also move the .torrent");
    assert_eq!(click(&mut app, "Delete y"), both(false, false));

    click(&mut app, "Delete d");
    click(&mut app, "[ ] Also move 1 file");
    assert_eq!(click(&mut app, "Delete y"), both(true, true));

    // Space on the focused box: back from Keep to the last one.
    press(&mut app, KeyCode::Char('d'));
    press(&mut app, KeyCode::BackTab);
    press(&mut app, KeyCode::Char(' '));
    assert_eq!(press(&mut app, KeyCode::Char('y')), both(false, false));
}

#[test]
fn the_delete_button_can_be_clicked_in_the_queue_and_the_job_view() {
    let mut app = delivered();
    click(&mut app, "Delete d");
    assert_eq!(click(&mut app, "Delete y"), Some(delete(false)));

    press(&mut app, KeyCode::Enter);
    click(&mut app, "Delete d");
    click(&mut app, "[ ] Also move");
    assert_eq!(click(&mut app, "Delete y"), Some(delete(true)));
}

#[test]
fn input_that_was_waiting_cannot_answer_a_new_question() {
    let mut app = delivered();
    let keys = [
        KeyCode::Char('d'),
        KeyCode::Char('y'),
        KeyCode::Tab,
        KeyCode::Enter,
    ];
    let mut waiting = VecDeque::from(keys.map(|code| Event::Key(KeyEvent::from(code))));
    let mut sent = Vec::new();
    read(
        &mut app,
        &mut Regions::default(),
        Instant::now(),
        Duration::ZERO,
        |_| Ok(waiting.pop_front()),
        |request| sent.push(request),
    )
    .expect("input");
    assert_eq!(sent, []);
    assert!(app.asking() && waiting.is_empty());
}

#[test]
fn y_or_tab_then_enter_releases() {
    assert_eq!(press(&mut asking(), KeyCode::Char('y')), Some(release()));
    let mut app = asking();
    assert_eq!(press(&mut app, KeyCode::Tab), None);
    assert_eq!(press(&mut app, KeyCode::Enter), Some(release()));
    assert!(!app.asking());
}

#[test]
fn enter_on_a_fresh_question_and_esc_keep_the_file_held() {
    for code in [KeyCode::Enter, KeyCode::Esc] {
        let mut app = asking();
        assert_eq!(press(&mut app, code), None, "{code:?}");
        assert!(!app.asking(), "{code:?}");
        assert!(matches!(app.screen, Screen::Job { .. }), "{code:?}");
    }
}

#[test]
fn other_keys_leave_the_question_open() {
    for code in ['r', 'Y', ' ', 'd', 'q'].map(KeyCode::Char) {
        let mut app = asking();
        assert_eq!(press(&mut app, code), None, "{code:?}");
        assert!(app.asking() && !app.quit, "{code:?}");
    }
}

#[test]
fn delete_file_asks_about_the_selected_held_file_also_a_threat() {
    let files = vec![held(3, "virus.exe", HeldReason::Threat, "x")];
    let mut app = listing(vec![job("1", "Show", JobState::Held, files)]);
    press(&mut app, KeyCode::Enter);
    let delete = || {
        Some(Request::DeleteHeld {
            id: "1".to_owned(),
            file: 3,
        })
    };

    press(&mut app, KeyCode::Char('x'));
    assert!(app.asking());
    assert_eq!(press(&mut app, KeyCode::Enter), None);
    assert!(!app.asking());

    press(&mut app, KeyCode::Char('x'));
    assert_eq!(press(&mut app, KeyCode::Char('y')), delete());
    click(&mut app, "Delete file x");
    assert_eq!(click(&mut app, "Delete y"), delete());
}

#[test]
fn a_file_that_is_not_held_is_not_offered_for_deletion() {
    let mut app = delivered();
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('x'));
    assert!(!app.asking());
}

#[test]
fn the_buttons_of_a_question_can_be_clicked() {
    assert_eq!(click(&mut asking(), "Release y"), Some(release()));
    let mut app = asking();
    assert_eq!(click(&mut app, "Keep held"), None);
    assert!(!app.asking());
}

#[test]
fn nothing_behind_a_question_reacts_to_the_mouse() {
    let files = ["a.exe", "b.exe"].map(|name| held(0, name, HeldReason::NotAllowlisted, "x"));
    let mut app = listing(vec![job("1", "Show", JobState::Held, files.into())]);
    app.open_job();
    let row = |app: &App| match app.screen {
        Screen::Job { row, .. } => row,
        _ => panic!("no job view"),
    };
    // The file rows are outside the modal.
    mouse_on(&mut app, MouseEventKind::ScrollDown, "a.exe");
    assert_eq!(row(&app), 1);
    app.ask_release();
    mouse_on(&mut app, MouseEventKind::ScrollUp, "a.exe");
    assert_eq!(click(&mut app, "a.exe"), None);
    assert_eq!(row(&app), 1);
    assert!(app.asking());
}

#[test]
fn releasing_or_repeating_a_key_does_not_answer() {
    let mut app = asking();
    for kind in [KeyEventKind::Release, KeyEventKind::Repeat] {
        let key = KeyEvent::new_with_kind(KeyCode::Char('y'), KeyModifiers::NONE, kind);
        assert_eq!(send(&mut app, key), None);
        assert!(app.asking());
    }
}

#[test]
fn altgr_types_and_ctrl_c_quits() {
    let mut app = App::default();
    press(&mut app, KeyCode::Char('a'));
    let altgr = KeyModifiers::CONTROL | KeyModifiers::ALT;
    send(&mut app, KeyEvent::new(KeyCode::Char('@'), altgr));
    // Letters that are commands elsewhere are plain text here.
    press(&mut app, KeyCode::Char('q'));
    assert_eq!(typed(&app), "@q");
    send(
        &mut app,
        KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL),
    );
    assert!(app.quit);
}

#[test]
fn typing_and_pasting_go_into_the_add_dialog_from_any_focus() {
    let mut app = App::default();
    press(&mut app, KeyCode::Char('a'));
    for c in "magnet:?x y".chars() {
        press(&mut app, KeyCode::Char(c));
    }
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Char('z'));
    press(&mut app, KeyCode::Backspace);
    assert_eq!(typed(&app), "magnet:?x y");
    let source = Source::Magnet("magnet:?x y".to_owned());
    assert_eq!(
        press(&mut app, KeyCode::Enter),
        Some(Request::Preview { source })
    );
}

#[test]
fn the_add_field_is_edited_at_the_caret_and_arrows_move_focus_on_buttons() {
    let mut app = App::default();
    press(&mut app, KeyCode::Char('a'));
    for c in "magnet:x".chars() {
        press(&mut app, KeyCode::Char(c));
    }
    press(&mut app, KeyCode::Left);
    press(&mut app, KeyCode::Char('?'));
    press(&mut app, KeyCode::Home);
    press(&mut app, KeyCode::Delete);
    press(&mut app, KeyCode::Char('M'));
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Backspace);
    press(&mut app, KeyCode::End);
    press(&mut app, KeyCode::Char('y'));
    assert_eq!(typed(&app), "Mgnet:?xy");

    // From the field to Cancel, and on to "List files" with an arrow.
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Right);
    assert!(press(&mut app, KeyCode::Enter).is_none());
    assert!(matches!(app.screen, Screen::Add(_)), "not a magnet link");
    press(&mut app, KeyCode::Left);
    assert_eq!(press(&mut app, KeyCode::Enter), None);
    assert!(matches!(app.screen, Screen::Queue));
}

#[test]
fn a_quoted_path_typed_key_by_key_loses_its_quotes() {
    let mut app = App::default();
    press(&mut app, KeyCode::Char('a'));
    for c in "\"C:\\my files\\a.torrent\"".chars() {
        press(&mut app, KeyCode::Char(c));
    }
    assert_eq!(typed(&app), "C:\\my files\\a.torrent");
}

#[test]
fn the_buttons_of_the_add_dialog_work_with_keys_and_clicks() {
    let mut app = App::default();
    click(&mut app, "Add a");
    press(&mut app, KeyCode::Char('m'));
    // Cancel has the focus after one Tab.
    press(&mut app, KeyCode::Tab);
    assert_eq!(press(&mut app, KeyCode::Enter), None);
    assert!(matches!(app.screen, Screen::Queue));

    click(&mut app, "Add a");
    for c in "magnet:?x".chars() {
        press(&mut app, KeyCode::Char(c));
    }
    assert!(click(&mut app, "List files").is_some());
    assert!(matches!(app.screen, Screen::Loading { .. }));
    click(&mut app, "Back Esc");
    assert_eq!(typed(&app), "magnet:?x");
    click(&mut app, "Cancel");
    assert!(matches!(app.screen, Screen::Queue));
}

#[test]
fn a_held_enter_neither_submits_nor_leaves_the_loading_dialog() {
    let held_enter =
        KeyEvent::new_with_kind(KeyCode::Enter, KeyModifiers::NONE, KeyEventKind::Repeat);
    let mut app = App::default();
    press(&mut app, KeyCode::Char('a'));
    for c in "magnet:?x".chars() {
        press(&mut app, KeyCode::Char(c));
    }
    assert_eq!(send(&mut app, held_enter), None);
    assert!(press(&mut app, KeyCode::Enter).is_some());
    send(&mut app, held_enter);
    assert!(matches!(app.screen, Screen::Loading { .. }));
    press(&mut app, KeyCode::Esc);
    assert_eq!(typed(&app), "magnet:?x");
}

#[test]
fn a_click_selects_a_job_and_a_second_click_opens_it() {
    let done = |id: &str, name: &str| job(id, name, JobState::Done, Vec::new());
    let mut app = listing(vec![done("1", "First"), done("2", "Second")]);
    click(&mut app, "Second");
    assert_eq!(app.selected, 1);
    assert!(matches!(app.screen, Screen::Queue));
    mouse_on(&mut app, MouseEventKind::ScrollUp, "Second");
    assert_eq!(app.selected, 0);
    click(&mut app, "Second");
    click(&mut app, "Second");
    assert!(matches!(&app.screen, Screen::Job { id, .. } if id == "2"));
    click(&mut app, "Back Esc");
    assert!(matches!(app.screen, Screen::Queue));
    click(&mut app, "Open");
    assert!(matches!(app.screen, Screen::Job { .. }));
}

#[test]
fn picker_keys_tick_fold_and_apply() {
    let mut app = picking(&[("S1/a.mkv", true), ("b.exe", false)]);
    press(&mut app, KeyCode::Left);
    press(&mut app, KeyCode::Char('n'));
    assert_eq!(press(&mut app, KeyCode::Enter), None);
    press(&mut app, KeyCode::Char('a'));
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Up);
    press(&mut app, KeyCode::Right);
    let held_enter =
        KeyEvent::new_with_kind(KeyCode::Enter, KeyModifiers::NONE, KeyEventKind::Repeat);
    assert_eq!(send(&mut app, held_enter), None);
    let request = press(&mut app, KeyCode::Enter);
    let Some(Request::Add { files, .. }) = request else {
        panic!("nothing added: {request:?}");
    };
    assert_eq!(files, Some(vec![0]));
}

#[test]
fn f_and_the_files_button_ask_for_the_file_list() {
    let files = Some(Request::Files { id: "1".to_owned() });
    let mut app = listing(vec![job("1", "Show", JobState::Queued, Vec::new())]);
    assert_eq!(press(&mut app, KeyCode::Char('f')), files);
    assert_eq!(click(&mut app, "Files f"), files);
    press(&mut app, KeyCode::Enter);
    assert_eq!(press(&mut app, KeyCode::Char('f')), files);
    assert_eq!(click(&mut app, "Files f"), files);
}
