//! A paste or a drop on the window. What was handed over is checked here and kept like the target of a click, so the page
//! gets no path: while files are dragged it learns one name or how many there are, or that they will not be taken.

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
const NO_TORRENT_FILE: &str = "drop .torrent files";
const TOO_LARGE: &str = "the .torrent file is too large";

#[derive(Debug, Clone, Serialize)]
struct Drag {
    /// The name of the only .torrent file. Null if there are several, or if the drop will not be taken.
    file: Option<String>,
    /// How many .torrent files there are, if more than one.
    #[serde(skip_serializing_if = "Option::is_none")]
    several: Option<usize>,
}

/// The .torrent files among what is dragged.
fn torrent_files(paths: &[PathBuf]) -> Vec<&Path> {
    let torrent = |path: &&Path| {
        path.extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("torrent"))
            && path.is_file()
    };
    paths.iter().map(PathBuf::as_path).filter(torrent).collect()
}

/// The only .torrent file among what is dragged.
fn droppable(paths: &[PathBuf]) -> Result<&Path, &'static str> {
    match torrent_files(paths)[..] {
        [file] => Ok(file),
        _ => Err(NO_TORRENT_FILE),
    }
}

fn dropped(paths: &[PathBuf]) -> Result<Target, &'static str> {
    let files = torrent_files(paths);
    let left_out = paths.len() - files.len();
    let torrents = files
        .into_iter()
        .map(|path| Target::Path(path.to_owned()))
        .collect();
    Target::of(torrents, left_out, NO_TORRENT_FILE)
}

fn drag(paths: &[PathBuf]) -> Option<Drag> {
    // Without paths it is not files that are dragged, such as text of the page.
    (!paths.is_empty()).then(|| {
        let count = torrent_files(paths).len();
        Drag {
            file: droppable(paths).ok().map(shown_name),
            several: (count > 1).then_some(count),
        }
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

/// Several copied files in one body: before each one its length, as four bytes, the lowest first. `None` if the body is
/// not that.
fn split_files(mut body: &[u8]) -> Option<Vec<&[u8]>> {
    let mut files = Vec::new();
    while !body.is_empty() {
        let (length, rest) = body.split_first_chunk()?;
        let length = usize::try_from(u32::from_le_bytes(*length)).ok()?;
        let (file, rest) = rest.split_at_checked(length)?;
        files.push(file);
        body = rest;
    }
    Some(files)
}

fn copied_files(files: &[&[u8]]) -> Result<Target, &'static str> {
    let torrents: Vec<Target> = files.iter().filter_map(|file| copied(file).ok()).collect();
    let left_out = files.len() - torrents.len();
    Target::of(torrents, left_out, pasted::REFUSED)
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
                window.state::<Clicked>().put(dropped(paths), true);
                let _ = window.emit(clicked::EVENT, ());
            }
        }
        DragDropEvent::Leave => {
            let _ = window.emit(DRAG_EVENT, None::<Drag>);
        }
        _ => {}
    }
}

/// What a pasted text names, or each of its lines. A web link is taken here only, and only on its own: a click from
/// outside never downloads one.
fn pasted_target(text: &str) -> Result<Target, &'static str> {
    let lines: Vec<&str> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    if lines.len() > 1 {
        let torrents: Vec<Target> = lines
            .iter()
            .filter_map(|line| pasted::read(line).ok())
            .map(Target::Path)
            .collect();
        let left_out = lines.len() - torrents.len();
        return Target::of(torrents, left_out, pasted::REFUSED);
    }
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

/// Several copied files. One that the page found to be no .torrent file comes empty, to be counted.
#[tauri::command]
pub fn paste_files(
    clicked: State<'_, Clicked>,
    request: Request<'_>,
) -> Result<Option<Click>, String> {
    let InvokeBody::Raw(body) = request.body() else {
        return Err(UNEXPECTED.to_owned());
    };
    let files = split_files(body).ok_or(UNEXPECTED)?;
    clicked.put(copied_files(&files), true);
    Ok(clicked.newest())
}

#[cfg(test)]
mod tests;
