//! What each key and click does. Both become an `Action` and take the same path from there. The footer
//! in `view` lists the keys.

use ratatui::crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use rsmagnet::worker::ipc::Request;

use super::app::{App, Screen};
use super::clicks::Regions;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Moves the selection of the list.
    Move(isize),
    Open,
    StartAdd,
    Type(char),
    Erase,
    Submit,
    TogglePick,
    Download,
    AskRelease,
    AskCancel,
    FocusNext,
    FocusPrevious,
    ToggleTick,
    /// Yes to the question in the modal.
    Confirm,
    /// Closes the modal or leaves the screen.
    Back,
    Quit,
}

/// Returns what to ask the worker, if the event asks for something.
pub fn handle(app: &mut App, regions: &mut Regions, event: &Event) -> Option<Request> {
    let action = match event {
        Event::Key(key) => key_action(app, *key),
        Event::Mouse(mouse) => regions.receive(*mouse),
        _ => None,
    }?;
    app.notice = None;
    perform(app, action)
}

fn perform(app: &mut App, action: Action) -> Option<Request> {
    match action {
        Action::Move(step) => app.move_by(step),
        Action::Open => app.open_job(),
        Action::StartAdd => app.start_add(),
        Action::Type(c) => app.type_char(c),
        Action::Erase => app.erase(),
        Action::Submit => return app.submit(),
        Action::TogglePick => app.toggle(),
        Action::Download => return app.download(),
        Action::AskRelease => app.ask_release(),
        Action::AskCancel => app.ask_cancel(),
        Action::FocusNext => app.move_focus(true),
        Action::FocusPrevious => app.move_focus(false),
        Action::ToggleTick => app.toggle_tick(),
        Action::Confirm => return app.confirm(),
        Action::Back => app.back(),
        Action::Quit => app.quit = true,
    }
    None
}

fn key_action(app: &App, key: KeyEvent) -> Option<Action> {
    // Windows reports releases too.
    if key.kind == KeyEventKind::Release {
        return None;
    }
    // Windows reports AltGr as Control+Alt, and it types characters.
    if key.modifiers.contains(KeyModifiers::CONTROL) && !key.modifiers.contains(KeyModifiers::ALT) {
        return (key.code == KeyCode::Char('c')).then_some(Action::Quit);
    }
    if let Some(dialog) = &app.dialog {
        // A held key must not answer a question it has just opened.
        let pressed = key.kind == KeyEventKind::Press;
        return pressed.then(|| dialog.modal.action(key.code)).flatten();
    }
    Some(match (&app.screen, key.code) {
        (Screen::Queue | Screen::Picker(_) | Screen::Job { .. }, KeyCode::Up) => Action::Move(-1),
        (Screen::Queue | Screen::Picker(_) | Screen::Job { .. }, KeyCode::Down) => Action::Move(1),

        (Screen::Queue, KeyCode::Enter) => Action::Open,
        (Screen::Queue, KeyCode::Char('a')) => Action::StartAdd,
        (Screen::Queue, KeyCode::Char('q')) => Action::Quit,
        (Screen::Queue | Screen::Job { .. }, KeyCode::Char('c')) => Action::AskCancel,
        (Screen::Job { .. }, KeyCode::Char('r')) => Action::AskRelease,

        (Screen::Add { .. }, KeyCode::Enter) => Action::Submit,
        (Screen::Add { .. }, KeyCode::Backspace) => Action::Erase,
        (Screen::Add { .. }, KeyCode::Char(c)) => Action::Type(c),

        (Screen::Picker(_), KeyCode::Char(' ')) => Action::TogglePick,
        (Screen::Picker(_), KeyCode::Enter) => Action::Download,

        (_, KeyCode::Esc) => Action::Back,
        _ => return None,
    })
}

#[cfg(test)]
mod tests;
