//! A Windows terminal sends a paste as single keys, which must not act as keys. Characters that arrive in one go are
//! gathered here, to tell a paste from typing.

use std::io;
use std::time::Duration;

use ratatui::crossterm::event::{Event, KeyCode, KeyEventKind, KeyModifiers};

/// Nobody types the next key this soon, and a held key repeats more slowly.
const GAP: Duration = Duration::from_millis(30);
/// Fewer characters than this are keys. The shortest thing to paste is an info hash of 32.
const SHORTEST: usize = 20;

pub enum Burst {
    /// What was pasted, with its line ends.
    Paste(String),
    /// What arrived, to be handled one by one.
    Keys(Vec<Event>),
}

/// The character that a key types. Of a paste, also a line end or a tab.
fn typed(event: &Event) -> Option<char> {
    let Event::Key(key) = event else {
        return None;
    };
    // Windows reports AltGr as Control+Alt, and it types characters.
    let control =
        key.modifiers.contains(KeyModifiers::CONTROL) && !key.modifiers.contains(KeyModifiers::ALT);
    if key.kind == KeyEventKind::Release || control {
        return None;
    }
    match key.code {
        KeyCode::Char(c) => Some(c),
        KeyCode::Enter => Some('\n'),
        KeyCode::Tab => Some('\t'),
        _ => None,
    }
}

/// Whether a paste can begin with this event.
pub fn begins(event: &Event) -> bool {
    typed(event).is_some_and(|c| !c.is_control())
}

/// Takes what follows `first` in one go.
pub fn gather(
    first: Event,
    next: &mut impl FnMut(Duration) -> io::Result<Option<Event>>,
) -> io::Result<Burst> {
    let mut text = String::new();
    text.extend(typed(&first));
    let mut events = vec![first];
    while let Some(event) = next(GAP)? {
        // Windows reports each release between the presses, and a release does nothing.
        if matches!(&event, Event::Key(key) if key.kind == KeyEventKind::Release) {
            continue;
        }
        let c = typed(&event);
        events.push(event);
        match c {
            Some(c) => text.push(c),
            None => break,
        }
    }
    let printable = text.chars().filter(|c| !c.is_control()).count();
    Ok(if printable >= SHORTEST {
        Burst::Paste(text)
    } else {
        Burst::Keys(events)
    })
}
