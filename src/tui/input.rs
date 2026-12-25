//! What each key and click does. Both become an `Action` and take the same path from there. The
//! buttons and the hints in `view` name the keys.

mod burst;

use std::io;
use std::time::{Duration, Instant};

use mmagnet::worker::ipc::Request;
use ratatui::crossterm::event::{
    Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseEventKind,
};

use super::app::{App, Screen};
use super::clicks::Regions;
use super::field::Caret;
use burst::Burst;

/// How long the picker of a window that a click opened must be on screen before it listens.
const SHIELD: Duration = Duration::from_secs(1);

/// A window that a click opened takes the focus while the user types elsewhere, so a stray Enter
/// must not start the download.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Shield {
    #[default]
    Off,
    /// The picker has yet to appear.
    Armed,
    /// The picker is on screen since then.
    Since(Instant),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Moves the selection of the list.
    Move(isize),
    /// A click on a row of the list, by its position in the list.
    ClickRow(usize),
    Open,
    StartAdd,
    OpenSettings,
    /// A click on a text field.
    FocusField(usize),
    SaveSettings,
    OpenVpn,
    SaveVpn,
    /// Asks which address outsiders see.
    CheckVpn,
    Type(char),
    Erase,
    EraseAhead,
    MoveCaret(Caret),
    Submit,
    /// A click on a file in the add dialog, by its position in the list.
    OpenTorrent(usize),
    TogglePick,
    /// Ticks or clears every file.
    PickAll(bool),
    /// Folds or unfolds the selected folder.
    Fold(bool),
    /// A click on the fold mark of a row.
    FlipFold(usize),
    /// Downloads the picked files, or applies the changed choice to the job.
    Apply,
    ChangeFiles,
    AskRelease,
    AskDeleteFile,
    /// Shows the SHA-256 of the selected held file.
    HashFile,
    AskDelete,
    /// Pauses the job, or resumes a paused one.
    TogglePause,
    FocusNext,
    FocusPrevious,
    /// Ticks or clears the tick box of a question, by its position.
    ToggleTick(usize),
    /// Yes to the question in the modal.
    Confirm,
    /// Closes the modal or leaves the screen.
    Back,
    Quit,
    /// Of a button that cannot be pressed now.
    Nothing,
}

/// Handles all input that is waiting, so a pasted link is drawn once and not once per character.
/// `now` is the time of this call, after the screen was drawn. `next` returns the next event if one
/// arrives within the given time.
pub fn read(
    app: &mut App,
    regions: &mut Regions,
    now: Instant,
    mut wait: Duration,
    mut next: impl FnMut(Duration) -> io::Result<Option<Event>>,
    mut send: impl FnMut(Request),
) -> io::Result<()> {
    if let Some(wait) = deaf(app, regions, now, wait) {
        return discard(app, wait, &mut next);
    }
    while !app.quit {
        let event = match app.typed_ahead.pop_front() {
            Some(event) => event,
            None => {
                let Some(event) = next(wait)? else {
                    break;
                };
                if takes_a_paste(app) && burst::begins(&event) {
                    match burst::gather(event, &mut next)? {
                        Burst::Keys(events) => app.typed_ahead.extend(events),
                        Burst::Paste(text) => {
                            // It must not answer a question, nor act unseen.
                            if !app.asking() && !regions.is_blind() {
                                app.notice = None;
                                if let Some(request) = app.paste(&text) {
                                    send(request);
                                }
                                break;
                            }
                        }
                    }
                    wait = Duration::ZERO;
                    continue;
                }
                event
            }
        };
        wait = Duration::ZERO;
        let asked = app.asking();
        if let Some(request) = handle(app, regions, &event) {
            send(request);
        }
        if app.settings_wanted || app.vpn_wanted {
            // What follows belongs to the modal, which the caller has yet to fill.
            break;
        }
        if app.asking() && !asked {
            // Keys and clicks from before a question is on screen must not answer it.
            app.typed_ahead.clear();
            while next(Duration::ZERO)?.is_some() {}
            break;
        }
        if matches!(&event, Event::Mouse(mouse) if matches!(mouse.kind, MouseEventKind::Down(_))) {
            // The next click belongs to what this one puts on screen.
            break;
        }
    }
    Ok(())
}

/// Whether a paste is more than typing here: there is no text field that would take it.
fn takes_a_paste(app: &App) -> bool {
    app.asking() || !matches!(app.screen, Screen::Add(_) | Screen::Settings(_))
}

/// Moves the shield on to what is on screen now. While it holds, returns how long to wait for input
/// that is then thrown away.
fn deaf(app: &mut App, regions: &Regions, now: Instant, wait: Duration) -> Option<Duration> {
    if app.shield == Shield::Off || !matches!(app.screen, Screen::Picker(_)) {
        return None;
    }
    match app.shield {
        // Only a request for a larger window is on screen, so the picker is not.
        _ if regions.is_blind() => app.shield = Shield::Armed,
        Shield::Since(since) if now.duration_since(since) >= SHIELD => {
            app.shield = Shield::Off;
            // What is waiting arrived before the end, and goes too.
            return Some(Duration::ZERO);
        }
        Shield::Since(_) => {}
        Shield::Armed | Shield::Off => app.shield = Shield::Since(now),
    }
    Some(wait)
}

/// Throws away the input that arrives. Only Ctrl+C still quits.
fn discard(
    app: &mut App,
    mut wait: Duration,
    next: &mut impl FnMut(Duration) -> io::Result<Option<Event>>,
) -> io::Result<()> {
    while !app.quit {
        let Some(event) = next(wait)? else {
            break;
        };
        wait = Duration::ZERO;
        // In a picker no other key means this.
        app.quit = matches!(event, Event::Key(key) if key_action(app, key) == Some(Action::Quit));
    }
    Ok(())
}

/// Returns what to ask the worker, if the event asks for something.
pub fn handle(app: &mut App, regions: &mut Regions, event: &Event) -> Option<Request> {
    let action = match event {
        Event::Key(key) => key_action(app, *key).filter(|action| {
            // Behind the request for a larger window, only leaving is possible.
            !regions.is_blind() || matches!(action, Action::Back | Action::Quit)
        }),
        Event::Mouse(mouse) => regions.receive(*mouse),
        _ => None,
    }?;
    app.notice = None;
    perform(app, action)
}

fn perform(app: &mut App, action: Action) -> Option<Request> {
    match action {
        Action::Move(step) => app.move_by(step),
        Action::ClickRow(row) => app.click_row(row),
        Action::Open => app.open_job(),
        Action::StartAdd => app.start_add(),
        Action::OpenSettings => app.settings_wanted = true,
        Action::FocusField(index) => app.focus_field(index),
        Action::SaveSettings => app.save_settings(),
        Action::OpenVpn => app.open_vpn(),
        Action::SaveVpn => return app.save_vpn(),
        Action::CheckVpn => return app.check_vpn(),
        Action::Type(c) => app.type_char(c),
        Action::Erase => app.erase(),
        Action::EraseAhead => app.erase_ahead(),
        Action::MoveCaret(to) => app.move_caret(to),
        Action::Submit => return app.submit(),
        Action::OpenTorrent(row) => return app.open_torrent(row),
        Action::TogglePick => app.toggle(),
        Action::PickAll(on) => app.pick_all(on),
        Action::Fold(folded) => app.set_folded(folded),
        Action::FlipFold(row) => app.flip_fold(row),
        Action::Apply => return app.apply(),
        Action::ChangeFiles => return app.change_files(),
        Action::AskRelease => app.ask_release(),
        Action::AskDeleteFile => app.ask_delete_file(),
        Action::HashFile => return app.hash_file(),
        Action::AskDelete => app.ask_delete(),
        Action::TogglePause => return app.toggle_pause(),
        Action::FocusNext => app.move_focus(true),
        Action::FocusPrevious => app.move_focus(false),
        Action::ToggleTick(index) => app.toggle_tick(index),
        Action::Confirm => return app.confirm(),
        Action::Back => app.back(),
        Action::Quit => app.quit = true,
        Action::Nothing => {}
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
    let pressed = key.kind == KeyEventKind::Press;
    if let Some(dialog) = &app.dialog {
        // A held key must not answer a question it has just opened.
        return pressed.then(|| dialog.modal.action(key.code)).flatten();
    }
    match &app.screen {
        Screen::Add(dialog) => {
            // A held Enter must not submit, leave and submit again.
            let held = key.code == KeyCode::Enter && !pressed;
            return match key.code {
                // These select in the list, wherever the focus is.
                KeyCode::Up => Some(Action::Move(-1)),
                KeyCode::Down => Some(Action::Move(1)),
                code => dialog.modal.action(code).filter(|_| !held),
            };
        }
        Screen::Settings(dialog) => {
            // A held Enter must not save what the first press did not.
            let held = key.code == KeyCode::Enter && !pressed;
            return match key.code {
                KeyCode::Up => Some(Action::FocusPrevious),
                KeyCode::Down => Some(Action::FocusNext),
                // The fields take only digits, so the letter is free for its button.
                KeyCode::Char('v') => Some(Action::OpenVpn),
                code => dialog.modal.action(code).filter(|_| !held),
            };
        }
        Screen::Vpn(dialog) => {
            // A held Enter must not answer what the first press asked.
            let held = key.code == KeyCode::Enter && !pressed;
            return match key.code {
                KeyCode::Up => Some(Action::Move(-1)),
                KeyCode::Down => Some(Action::Move(1)),
                code => dialog.modal.action(code).filter(|_| !held),
            };
        }
        Screen::Loading { .. } => {
            let leave = matches!(key.code, KeyCode::Enter | KeyCode::Esc);
            return (leave && pressed).then_some(Action::Back);
        }
        _ => {}
    }
    Some(match (&app.screen, key.code) {
        (Screen::Queue | Screen::Picker(_) | Screen::Job { .. }, KeyCode::Up) => Action::Move(-1),
        (Screen::Queue | Screen::Picker(_) | Screen::Job { .. }, KeyCode::Down) => Action::Move(1),

        (Screen::Queue, KeyCode::Enter) => Action::Open,
        (Screen::Queue, KeyCode::Char('a')) => Action::StartAdd,
        (Screen::Queue, KeyCode::Char('s')) => Action::OpenSettings,
        (Screen::Queue, KeyCode::Char('v')) => Action::OpenVpn,
        (Screen::Queue, KeyCode::Char('q')) => Action::Quit,
        (Screen::Queue | Screen::Job { .. }, KeyCode::Char('d')) => Action::AskDelete,
        (Screen::Queue | Screen::Job { .. }, KeyCode::Char('f')) => Action::ChangeFiles,
        (Screen::Job { .. }, KeyCode::Char('r')) => Action::AskRelease,
        (Screen::Job { .. }, KeyCode::Char('x')) => Action::AskDeleteFile,
        (Screen::Job { .. }, KeyCode::Char('h')) => Action::HashFile,
        // A held key must not pause and resume over and over.
        (Screen::Queue | Screen::Job { .. }, KeyCode::Char('p')) if pressed => Action::TogglePause,

        (Screen::Picker(_), KeyCode::Char(' ')) => Action::TogglePick,
        (Screen::Picker(_), KeyCode::Left) => Action::Fold(true),
        (Screen::Picker(_), KeyCode::Right) => Action::Fold(false),
        (Screen::Picker(_), KeyCode::Char('a')) => Action::PickAll(true),
        (Screen::Picker(_), KeyCode::Char('n')) => Action::PickAll(false),
        // A held Enter from the add dialog must not start the download.
        (Screen::Picker(_), KeyCode::Enter) if pressed => Action::Apply,

        (_, KeyCode::Esc) => Action::Back,
        _ => return None,
    })
}

#[cfg(test)]
mod tests;
