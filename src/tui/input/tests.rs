use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
use rsmagnet::gate::HeldReason;
use rsmagnet::worker::queue::JobState;

use super::super::fixtures::{held, job, listing};
use super::super::view;
use super::*;

fn send(app: &mut App, key: KeyEvent) -> Option<Request> {
    handle(app, &mut Regions::default(), &Event::Key(key))
}

fn press(app: &mut App, code: KeyCode) -> Option<Request> {
    send(app, KeyEvent::from(code))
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
    for code in ['r', 'Y', ' ', 'c', 'q'].map(KeyCode::Char) {
        let mut app = asking();
        assert_eq!(press(&mut app, code), None, "{code:?}");
        assert!(app.asking() && !app.quit, "{code:?}");
    }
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
    // The title is part of the list, outside the modal.
    mouse_on(&mut app, MouseEventKind::ScrollDown, "Show");
    assert_eq!(row(&app), 1);
    app.ask_release();
    mouse_on(&mut app, MouseEventKind::ScrollUp, "Show");
    assert_eq!(click(&mut app, "Show"), None);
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
    assert!(matches!(&app.screen, Screen::Add { typed } if typed == "@q"));
    send(
        &mut app,
        KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL),
    );
    assert!(app.quit);
}
