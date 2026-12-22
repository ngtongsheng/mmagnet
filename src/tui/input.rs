//! Which key does what. The footer in `view` lists these keys.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use rsmagnet::worker::ipc::Request;

use super::app::{App, Screen};

/// Returns what to ask the worker, if the key asks for something.
pub fn handle(app: &mut App, key: KeyEvent) -> Option<Request> {
    // Windows reports releases too.
    if key.kind == KeyEventKind::Release {
        return None;
    }
    // Windows reports AltGr as Control+Alt, and it types characters.
    if key.modifiers.contains(KeyModifiers::CONTROL) && !key.modifiers.contains(KeyModifiers::ALT) {
        app.quit |= key.code == KeyCode::Char('c');
        return None;
    }
    // A held key must not answer a question it has just opened.
    if app.asking() && key.kind != KeyEventKind::Press {
        return None;
    }
    app.notice = None;
    match (&app.screen, key.code) {
        (Screen::Queue | Screen::Picker(_) | Screen::Job { .. }, KeyCode::Up) => app.move_by(-1),
        (Screen::Queue | Screen::Picker(_) | Screen::Job { .. }, KeyCode::Down) => app.move_by(1),

        (Screen::Queue, KeyCode::Enter) => app.open_job(),
        (Screen::Queue, KeyCode::Char('a')) => app.start_add(),
        (Screen::Queue, KeyCode::Char('q')) => app.quit = true,
        (Screen::Queue | Screen::Job { .. }, KeyCode::Char('c')) => app.ask_cancel(),
        (Screen::Job { .. }, KeyCode::Char('r')) => app.ask_release(),

        (Screen::Add { .. }, KeyCode::Enter) => return app.submit(),
        (Screen::Add { .. }, KeyCode::Backspace) => app.erase(),
        (Screen::Add { .. }, KeyCode::Char(c)) => app.type_char(c),

        (Screen::Picker(_), KeyCode::Char(' ')) => app.toggle(),
        (Screen::Picker(_), KeyCode::Enter) => return app.download(),

        // Only `y` says yes: every other key, Enter included, is a no.
        (Screen::ConfirmRelease(_) | Screen::ConfirmCancel { .. }, KeyCode::Char('y')) => {
            return app.yes();
        }
        (Screen::ConfirmRelease(_) | Screen::ConfirmCancel { .. }, _) => app.back(),

        (_, KeyCode::Esc) => app.back(),
        _ => {}
    }
    None
}

#[cfg(test)]
mod tests;
