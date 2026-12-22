use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use rsmagnet::gate::HeldReason;
use rsmagnet::worker::queue::JobState;

use super::super::fixtures::{held, job, listing};
use super::*;

fn press(app: &mut App, code: KeyCode) -> Option<Request> {
    handle(app, KeyEvent::from(code))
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

#[test]
fn only_y_releases() {
    let release = Request::Release {
        id: "1".to_owned(),
        file: 0,
    };
    assert_eq!(press(&mut asking(), KeyCode::Char('y')), Some(release));
    for code in [
        KeyCode::Enter,
        KeyCode::Esc,
        KeyCode::Char('r'),
        KeyCode::Char('Y'),
        KeyCode::Char(' '),
    ] {
        let mut app = asking();
        assert_eq!(press(&mut app, code), None, "{code:?}");
        assert!(!app.asking(), "{code:?}");
    }
}

#[test]
fn releasing_or_repeating_a_key_does_not_answer() {
    let mut app = asking();
    for kind in [KeyEventKind::Release, KeyEventKind::Repeat] {
        let key = KeyEvent::new_with_kind(KeyCode::Char('y'), KeyModifiers::NONE, kind);
        assert_eq!(handle(&mut app, key), None);
        assert!(app.asking());
    }
}

#[test]
fn altgr_types_and_ctrl_c_quits() {
    let mut app = App::default();
    press(&mut app, KeyCode::Char('a'));
    let altgr = KeyModifiers::CONTROL | KeyModifiers::ALT;
    handle(&mut app, KeyEvent::new(KeyCode::Char('@'), altgr));
    // Letters that are commands elsewhere are plain text here.
    press(&mut app, KeyCode::Char('q'));
    assert!(matches!(&app.screen, Screen::Add { typed } if typed == "@q"));
    handle(
        &mut app,
        KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL),
    );
    assert!(app.quit);
}
