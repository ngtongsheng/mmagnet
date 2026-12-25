//! A clicked magnet link or .torrent file, at a fresh start or from a second one. A website chooses the argument, so it is
//! checked here and stays here: the page learns that there is one, and asks for its file list by number.

use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

use mmagnet::open;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::vpn_commands::sentence;

/// Tells the page to ask for `newest_click`.
const EVENT: &str = "clicked";

/// What the page gets of a click.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Click {
    number: u64,
    /// Peers have to send its file list, which takes a while.
    magnet: bool,
    /// Why it is not opened.
    refused: Option<String>,
}

/// The newest click. An older one is forgotten.
#[derive(Debug, Default)]
pub struct Clicked(Mutex<Kept>);

#[derive(Debug, Default)]
struct Kept {
    /// 0 before the first click.
    number: u64,
    target: Option<Result<PathBuf, &'static str>>,
    /// The page knows of it.
    told: bool,
}

impl Clicked {
    /// Takes the command line of a start, the program first. Anything but `open -- <arguments>` is no click.
    pub fn take(&self, command_line: &[OsString]) -> bool {
        let Some(arguments) = behind_open(command_line) else {
            return false;
        };
        let target = open::check(arguments);
        let mut kept = self.kept();
        *kept = Kept {
            number: kept.number + 1,
            target: Some(target),
            told: false,
        };
        true
    }

    /// The newest click, once.
    fn newest(&self) -> Option<Click> {
        let mut kept = self.kept();
        if kept.told {
            return None;
        }
        let target = kept.target.as_ref()?;
        let click = Click {
            number: kept.number,
            magnet: matches!(target, Ok(target) if target.to_string_lossy().starts_with("magnet:")),
            refused: target.as_ref().err().map(|reason| sentence(reason)),
        };
        kept.told = true;
        Some(click)
    }

    /// What `Source::read` takes, for the click with this number.
    pub fn target(&self, number: u64) -> Result<PathBuf, String> {
        let kept = self.kept();
        match &kept.target {
            Some(target) if kept.number == number => target.clone().map_err(str::to_owned),
            _ => Err("something else was clicked since then".to_owned()),
        }
    }

    fn kept(&self) -> MutexGuard<'_, Kept> {
        // Every change is a single assignment, so a panic elsewhere leaves nothing half done.
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The arguments behind `open --`, which has to be the start of the command line as Windows was told to run it.
fn behind_open(command_line: &[OsString]) -> Option<&[OsString]> {
    match command_line {
        [_program, command, separator, arguments @ ..]
            if command == "open" && separator == "--" =>
        {
            Some(arguments)
        }
        _ => None,
    }
}

/// Shows the running window after a second start, and takes its click if it is one.
pub fn second_start(app: &AppHandle, command_line: Vec<String>) {
    let command_line: Vec<OsString> = command_line.into_iter().map(OsString::from).collect();
    let clicked = app.state::<Clicked>().take(&command_line);
    // There is no window yet if the first start has only begun; it is about to be shown then. A step that fails
    // leaves nothing to do but the next one.
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
    if clicked {
        // A page that does not listen yet asks when it does.
        let _ = app.emit(EVENT, ());
    }
}

/// The newest click, if the page has not been told of it.
#[tauri::command]
pub fn newest_click(clicked: State<'_, Clicked>) -> Option<Click> {
    clicked.newest()
}

#[cfg(test)]
mod tests;
