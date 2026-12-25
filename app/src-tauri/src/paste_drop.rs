//! A paste or a drop on the window. What was handed over is checked here and kept like the target of a click, so the page
//! gets no path: while a file is dragged it learns one name, or that it will not be taken.

use std::path::{Path, PathBuf};

use mmagnet::pasted;
use mmagnet::worker::ipc::MAX_TORRENT_BYTES;
use serde::Serialize;
use tauri::ipc::{InvokeBody, Request};
use tauri::{DragDropEvent, Emitter, Manager, State, Window, WindowEvent};

use crate::add_commands::shown_name;
use crate::clicked::{self, Click, Clicked, Target};
use crate::queue_snapshot::UNEXPECTED;

/// Tells the page what is dragged over the window, or with null that nothing is.
const DRAG_EVENT: &str = "dragged";
const ONE_FILE: &str = "drop one .torrent file";
const TOO_LARGE: &str = "the .torrent file is too large";

#[derive(Debug, Clone, Serialize)]
struct Drag {
    /// Null if the drop will not be taken.
    file: Option<String>,
}

/// The one .torrent file that a drop takes.
fn droppable(paths: &[PathBuf]) -> Result<&Path, &'static str> {
    let [path] = paths else {
        return Err(ONE_FILE);
    };
    let torrent = path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("torrent"));
    if torrent && path.is_file() {
        Ok(path)
    } else {
        Err(ONE_FILE)
    }
}

fn drag(paths: &[PathBuf]) -> Option<Drag> {
    // Without paths it is not files that are dragged, such as text of the page.
    (!paths.is_empty()).then(|| Drag {
        file: droppable(paths).ok().map(shown_name),
    })
}

/// A copied file, which arrives without a name. A .torrent file is one bencoded dictionary.
fn copied(bytes: &[u8]) -> Result<Target, &'static str> {
    if bytes.len() > MAX_TORRENT_BYTES {
        Err(TOO_LARGE)
    } else if bytes.first() != Some(&b'd') {
        Err(pasted::REFUSED)
    } else {
        Ok(Target::Torrent(bytes.to_vec()))
    }
}

pub fn on_window_event(window: &Window, event: &WindowEvent) {
    // The tray's panel takes nothing.
    let WindowEvent::DragDrop(event) = event else {
        return;
    };
    if window.label() != "main" {
        return;
    }
    // A page that cannot be told shows nothing, and there is nothing else to do about it.
    match event {
        DragDropEvent::Enter { paths, .. } => {
            let _ = window.emit(DRAG_EVENT, drag(paths));
        }
        DragDropEvent::Drop { paths, .. } => {
            let _ = window.emit(DRAG_EVENT, None::<Drag>);
            if !paths.is_empty() {
                let target = droppable(paths).map(|path| Target::Path(path.to_owned()));
                window.state::<Clicked>().put(target, true);
                let _ = window.emit(clicked::EVENT, ());
            }
        }
        DragDropEvent::Leave => {
            let _ = window.emit(DRAG_EVENT, None::<Drag>);
        }
        _ => {}
    }
}

/// What a pasted text names. A web link is taken here only: a click from outside never downloads one.
fn pasted_target(text: &str) -> Result<Target, &'static str> {
    let link = pasted::unquoted(text);
    if pasted::web_link(link) {
        return Ok(Target::Path(link.into()));
    }
    pasted::read(text).map(Target::Path)
}

/// Text from the clipboard, as it was.
#[tauri::command]
pub fn paste_text(clicked: State<'_, Clicked>, text: String) -> Option<Click> {
    clicked.put(pasted_target(&text), true);
    clicked.newest()
}

/// A copied file, as its bytes in a raw body.
#[tauri::command]
pub fn paste_file(
    clicked: State<'_, Clicked>,
    request: Request<'_>,
) -> Result<Option<Click>, String> {
    let InvokeBody::Raw(bytes) = request.body() else {
        return Err(UNEXPECTED.to_owned());
    };
    clicked.put(copied(bytes), true);
    Ok(clicked.newest())
}

#[cfg(test)]
mod tests;
