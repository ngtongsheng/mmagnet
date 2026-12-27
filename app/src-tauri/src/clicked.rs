//! A clicked magnet link or .torrent file, at a fresh start or from a second one. A website chooses the argument, so it is
//! checked here and stays here: the page learns that there is one, and asks for its file list by number. What is pasted or
//! dropped on the window is kept the same way.
//! A clicked notification arrives the same way, as `show <job id>`: the page chooses that job, and nothing is opened.

use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

use mmagnet::open;
use mmagnet::worker::queue::is_job_id;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::tray::show_main;
use crate::vpn_commands::sentence;

/// Tells the page to ask for `newest_click`.
pub const EVENT: &str = "clicked";

/// What the page gets of a click.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Click {
    number: u64,
    /// Peers have to send its file list, which takes a while.
    magnet: bool,
    /// Why it is not opened.
    refused: Option<String>,
    /// Pasted or dropped on the window, so no stray key or click can be meant for another one.
    deliberate: bool,
}

/// What `Source::read` takes, the bytes of a copied .torrent file, or several of these.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Path(PathBuf),
    Torrent(Vec<u8>),
    Several(Handed),
}

/// Torrents that were handed over in one go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Handed {
    pub torrents: Vec<Target>,
    /// How much of what came with them is no torrent.
    pub left_out: usize,
}

pub const MOST_AT_ONCE: usize = 50;
const TOO_MANY: &str = "add at most 50 torrents in one go";

impl Target {
    /// What was handed over in one go. A single torrent with nothing beside it is no list. `none` says what is wrong if
    /// there is no torrent at all.
    pub fn of(
        mut torrents: Vec<Self>,
        left_out: usize,
        none: &'static str,
    ) -> Result<Self, &'static str> {
        if torrents.len() > MOST_AT_ONCE {
            return Err(TOO_MANY);
        }
        if torrents.len() > 1 || left_out > 0 && !torrents.is_empty() {
            return Ok(Self::Several(Handed { torrents, left_out }));
        }
        torrents.pop().ok_or(none)
    }
}

/// The newest click. An older one is forgotten.
#[derive(Debug, Default)]
pub struct Clicked(Mutex<Kept>);

#[derive(Debug, Default)]
struct Kept {
    /// 0 before the first click.
    number: u64,
    target: Option<Result<Target, &'static str>>,
    deliberate: bool,
    /// The page knows of it.
    told: bool,
    /// The job of a clicked notification, until the page asks.
    show: Option<String>,
}

impl Clicked {
    /// Takes the command line of a start, the program first. Anything but `open -- <arguments>` and `show <job id>`
    /// is no click.
    pub fn take(&self, command_line: &[OsString]) -> bool {
        if let Some(job) = job_to_show_in(command_line) {
            self.kept().show = Some(job);
            return true;
        }
        let Some(arguments) = behind_open(command_line) else {
            return false;
        };
        self.put(open::check(arguments).map(Target::Path), false);
        true
    }

    /// Makes this the newest one.
    pub fn put(&self, target: Result<Target, &'static str>, deliberate: bool) {
        let mut kept = self.kept();
        kept.number += 1;
        kept.target = Some(target);
        kept.deliberate = deliberate;
        kept.told = false;
    }

    /// The newest click, once.
    pub fn newest(&self) -> Option<Click> {
        let mut kept = self.kept();
        if kept.told {
            return None;
        }
        let target = kept.target.as_ref()?;
        let click = Click {
            number: kept.number,
            magnet: matches!(target, Ok(Target::Path(path)) if path.to_string_lossy().starts_with("magnet:")),
            refused: target.as_ref().err().map(|reason| sentence(reason)),
            deliberate: kept.deliberate,
        };
        kept.told = true;
        Some(click)
    }

    /// The job of the newest clicked notification, once.
    fn take_show(&self) -> Option<String> {
        self.kept().show.take()
    }

    /// The target of the click with this number.
    pub fn target(&self, number: u64) -> Result<Target, String> {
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

/// The id in `show <job id>`, if that is the command line.
fn job_to_show_in(command_line: &[OsString]) -> Option<String> {
    match command_line {
        [_program, command, id] if command == "show" => {
            id.to_str().filter(|id| is_job_id(id)).map(str::to_owned)
        }
        _ => None,
    }
}

/// Shows the running window after a second start, and takes its click if it is one.
pub fn second_start(app: &AppHandle, command_line: Vec<String>) {
    let command_line: Vec<OsString> = command_line.into_iter().map(OsString::from).collect();
    let clicked = app.state::<Clicked>().take(&command_line);
    show_main(app);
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

/// The job of a clicked notification, if the page has not been told of it.
#[tauri::command]
pub fn job_to_show(clicked: State<'_, Clicked>) -> Option<String> {
    clicked.take_show()
}

#[cfg(test)]
mod tests;
