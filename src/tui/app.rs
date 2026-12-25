//! What the interface shows and what each action does to it. Nothing here touches the terminal or the
//! worker: the caller sends the returned requests and hands back the replies.

use std::collections::VecDeque;
use std::mem;
use std::path::PathBuf;

use mmagnet::settings::SettingsChange;
use mmagnet::worker::ipc::{JobStatus, Request, Response, Source};
use mmagnet::worker::queue::{FileState, JobFile, JobState};
use ratatui::crossterm::event::Event;

use super::field::Caret;
use super::file_tree::FileTree;
use super::input::Shield;
use super::modal::{Modal, Tick};
use super::view::questions;
use super::widgets::Scroll;

mod adding;
mod picking;
mod settings;
mod vpn;

pub use adding::AddDialog;
pub use picking::{Picker, Target};
pub use settings::SettingsDialog;
pub use vpn::{Network, VpnDialog};

#[derive(Debug, Default)]
pub enum Screen {
    #[default]
    Queue,
    /// Naming or picking a torrent, in a modal over the queue.
    Add(AddDialog),
    /// Waiting for the torrent's file list.
    Loading {
        typed: String,
        source: Source,
        /// The .torrent file that `source` was read from.
        origin: Option<PathBuf>,
    },
    Picker(Picker),
    /// The two settings that can be changed, in a modal over the queue.
    Settings(SettingsDialog),
    /// The adapter of the VPN lock, in a modal over the queue.
    Vpn(VpnDialog),
    /// One job and its files. `row` is the selected file.
    Job {
        id: String,
        row: usize,
    },
}

/// A question in a modal over the screen it came from.
#[derive(Debug)]
pub struct Dialog {
    pub modal: Modal,
    pub question: Question,
}

#[derive(Debug)]
pub enum Question {
    Release(HeldFile),
    DeleteFile(HeldFile),
    Delete(Delete),
    /// Whether to turn the VPN lock off.
    Unlock,
}

/// The job the user is asked about, as it was when the question opened.
#[derive(Debug)]
pub struct Delete {
    pub id: String,
    pub state: JobState,
    pub files: Vec<JobFile>,
}

/// The held file the user is asked about.
#[derive(Debug, Clone)]
pub struct HeldFile {
    pub id: String,
    pub row: usize,
    pub file: JobFile,
}

#[derive(Debug, Default)]
pub struct App {
    pub jobs: Vec<JobStatus>,
    /// The selected row of the queue.
    pub selected: usize,
    pub screen: Screen,
    pub dialog: Option<Dialog>,
    /// The outcome of the last action, until the next one.
    pub notice: Option<String>,
    /// Why the queue cannot be read right now.
    pub link_error: Option<String>,
    /// The folder whose `.torrent` files the add dialog lists.
    pub downloads: Option<PathBuf>,
    /// Settings was asked for: the caller reads `config.toml` and calls `show_settings`.
    pub settings_wanted: bool,
    /// The VPN lock was opened: the caller reads the adapters and calls `show_adapters`.
    pub vpn_wanted: bool,
    /// What an answer led to: the caller sends it.
    pub follow_up: Option<Request>,
    /// Settings was saved: the caller writes it and calls `settings_saved`.
    pub settings_to_save: Option<SettingsChange>,
    /// What the worker said last about the VPN lock. None before it was asked.
    pub network: Option<Network>,
    pub quit: bool,
    /// Whether the next picker is deaf at first, as in a window that a click opened.
    pub shield: Shield,
    pub queue_scroll: Scroll,
    /// Keys that were taken to tell a paste from typing, and are still to be handled.
    pub typed_ahead: VecDeque<Event>,
    /// Of the files in the job view.
    pub file_scroll: Scroll,
    /// A new job to select once the queue lists it.
    wanted: Option<String>,
    /// The job whose file list is awaited, to change its choice.
    opening: Option<String>,
}

impl App {
    pub fn job(&self, id: &str) -> Option<&JobStatus> {
        self.jobs.iter().find(|status| status.job.id == id)
    }

    /// The job that Delete would remove. One that is being checked cannot be deleted now.
    pub fn deletable(&self) -> Option<&JobStatus> {
        match &self.screen {
            Screen::Queue => self.jobs.get(self.selected),
            Screen::Job { id, .. } => self.job(id),
            _ => None,
        }
        .filter(|status| status.job.state != JobState::Checking)
    }

    /// The job that `p` would pause or resume. One that is being checked or has ended takes neither.
    pub fn pausable(&self) -> Option<&JobStatus> {
        match &self.screen {
            Screen::Queue => self.jobs.get(self.selected),
            Screen::Job { id, .. } => self.job(id),
            _ => None,
        }
        .filter(|status| {
            matches!(
                status.job.state,
                JobState::Queued | JobState::Fetching | JobState::Downloading
            )
        })
    }

    /// No question first: the other press undoes it.
    pub fn toggle_pause(&self) -> Option<Request> {
        let job = &self.pausable()?.job;
        let id = job.id.clone();
        Some(match job.paused {
            None => Request::Pause { id },
            Some(_) => Request::Resume { id },
        })
    }

    /// Asks for the SHA-256 of the selected held file.
    pub fn hash_file(&mut self) -> Option<Request> {
        let held = self.held_file()?;
        self.notice = Some("computing the SHA-256".to_owned());
        Some(Request::HashHeld {
            id: held.id,
            file: held.file.index,
        })
    }

    /// The selected held file of a held job, which `delete file` would ask about.
    pub fn held_file(&self) -> Option<HeldFile> {
        let Screen::Job { id, row } = &self.screen else {
            return None;
        };
        let job = &self.job(id)?.job;
        let file = job.files.get(*row)?;
        let held = job.state == JobState::Held && matches!(file.state, FileState::Held { .. });
        held.then(|| HeldFile {
            id: id.clone(),
            row: *row,
            file: file.clone(),
        })
    }

    /// The file that `release` would ask about. A threat or a missing file is never offered.
    pub fn releasable(&self) -> Option<HeldFile> {
        self.held_file().filter(|held| {
            matches!(&held.file.state, FileState::Held { reason, .. } if reason.releasable())
        })
    }

    /// Whether a modal is open.
    pub fn asking(&self) -> bool {
        self.dialog.is_some()
    }

    /// The modal of a screen that has text fields.
    fn form(&mut self) -> Option<&mut Modal> {
        match &mut self.screen {
            Screen::Add(dialog) => Some(&mut dialog.modal),
            Screen::Settings(dialog) => Some(&mut dialog.modal),
            Screen::Vpn(dialog) => Some(&mut dialog.modal),
            _ => None,
        }
    }

    pub fn move_focus(&mut self, forward: bool) {
        if let Some(dialog) = &mut self.dialog {
            dialog.modal.move_focus(forward);
        } else if let Some(form) = self.form() {
            form.move_focus(forward);
        }
    }

    pub fn focus_field(&mut self, index: usize) {
        if let Some(form) = self.form() {
            form.focus_field(index);
        }
    }

    pub fn type_char(&mut self, c: char) {
        // The fields of Settings hold numbers.
        if matches!(self.screen, Screen::Settings(_)) && !c.is_ascii_digit() {
            return;
        }
        if let Some(form) = self.form() {
            form.type_char(c);
        }
    }

    pub fn erase(&mut self) {
        if let Some(form) = self.form() {
            form.erase();
        }
    }

    pub fn erase_ahead(&mut self) {
        if let Some(form) = self.form() {
            form.erase_ahead();
        }
    }

    pub fn move_caret(&mut self, to: Caret) {
        if let Some(form) = self.form() {
            form.move_caret(to);
        }
    }

    pub fn toggle_tick(&mut self, index: usize) {
        if let Some(dialog) = &mut self.dialog {
            dialog.modal.toggle_tick(index);
        } else if let Some(form) = self.form() {
            form.toggle_tick(index);
        }
    }

    pub fn move_by(&mut self, step: isize) {
        let (row, rows) = match &mut self.screen {
            Screen::Queue => (&mut self.selected, self.jobs.len()),
            Screen::Add(dialog) => (&mut dialog.row, dialog.found.len()),
            Screen::Vpn(dialog) => {
                let rows = dialog.rows();
                (&mut dialog.row, rows)
            }
            Screen::Picker(picker) => (&mut picker.row, picker.tree.len()),
            Screen::Job { id, row } => {
                let files = self.jobs.iter().find(|status| status.job.id == *id);
                (row, files.map_or(0, |status| status.job.files.len()))
            }
            _ => return,
        };
        *row = row.saturating_add_signed(step).min(rows.saturating_sub(1));
    }

    /// The first click selects a row of the queue, a click on the selected row opens it. A click on
    /// a row of the picker ticks it.
    pub fn click_row(&mut self, clicked: usize) {
        match &mut self.screen {
            Screen::Queue if clicked == self.selected => self.open_job(),
            Screen::Queue => self.selected = clicked,
            Screen::Job { row, .. } => *row = clicked,
            Screen::Vpn(dialog) => dialog.row = clicked,
            Screen::Picker(picker) => {
                picker.row = clicked;
                picker.tree.toggle(clicked);
            }
            _ => return,
        }
        self.move_by(0);
    }

    pub fn open_job(&mut self) {
        if let Some(status) = self.jobs.get(self.selected) {
            self.screen = Screen::Job {
                id: status.job.id.clone(),
                row: 0,
            };
        }
    }

    pub fn ask_release(&mut self) {
        if let Some(release) = self.releasable() {
            self.dialog = Some(Dialog {
                modal: questions::release(&release.file),
                question: Question::Release(release),
            });
        }
    }

    pub fn ask_delete_file(&mut self) {
        if let Some(held) = self.held_file() {
            self.dialog = Some(Dialog {
                modal: questions::delete_file(&held.file),
                question: Question::DeleteFile(held),
            });
        }
    }

    pub fn ask_delete(&mut self) {
        if let Some(status) = self.deletable() {
            self.dialog = Some(Dialog {
                modal: questions::delete(status),
                question: Question::Delete(Delete {
                    id: status.job.id.clone(),
                    state: status.job.state,
                    files: status.job.files.clone(),
                }),
            });
        }
    }

    /// Says yes to the open question.
    pub fn confirm(&mut self) -> Option<Request> {
        let Dialog { modal, question } = self.dialog.take()?;
        Some(match question {
            Question::Unlock => return self.send_lock(None),
            Question::Release(release) => Request::Release {
                id: release.id,
                file: release.file.index,
            },
            Question::DeleteFile(held) => Request::DeleteHeld {
                id: held.id,
                file: held.file.index,
            },
            Question::Delete(delete) => Request::Delete {
                id: delete.id,
                downloads: modal.ticked(Tick::Downloads),
                torrent: modal.ticked(Tick::Torrent),
            },
        })
    }

    /// Closes the modal, or else leaves the screen.
    pub fn back(&mut self) {
        self.opening = None;
        if self.dialog.take().is_some() {
            return;
        }
        self.screen = match mem::take(&mut self.screen) {
            Screen::Loading { typed, .. } => Screen::Add(self.add_dialog(typed)),
            _ => Screen::Queue,
        };
    }

    /// Takes the worker's answer to a request.
    pub fn receive(&mut self, request: &Request, reply: Result<Response, String>) {
        match (request, reply) {
            (Request::List, Ok(Response::Jobs(jobs))) => {
                self.link_error = None;
                self.refresh(jobs);
            }
            (Request::List, Err(problem)) => {
                self.link_error = Some(problem);
                // What was said before may no longer hold.
                self.network = Some(Network::Unknown);
            }
            (Request::Network, Ok(Response::Network(status))) => {
                self.network = Some(Network::Known(status));
            }
            (Request::Network, _) => self.network = Some(Network::Unknown),
            (Request::LeakCheck, reply) => self.leak_checked(reply),
            (Request::Preview { source }, reply) => self.previewed(source, reply),
            (Request::FetchTorrent { url }, reply) => self.fetched(url, reply),
            (Request::HashHeld { .. }, Ok(Response::Hash(hash))) => {
                self.notice = Some(format!("SHA-256 {hash}"));
            }
            (Request::Files { id }, reply) => self.opened(id, reply),
            (Request::Select { id, .. }, Ok(Response::Selected)) => {
                self.notice = Some(format!("changed the files of job {id}"));
            }
            (Request::Pause { id }, Ok(Response::Paused)) => {
                self.notice = Some(format!("paused job {id}"));
            }
            (Request::Resume { id }, Ok(Response::Resumed)) => {
                self.notice = Some(format!("resumed job {id}"));
            }
            (_, Ok(Response::Added { id })) => {
                self.notice = Some(format!("added job {id}"));
                self.wanted = Some(id);
            }
            (Request::Delete { id, .. }, Ok(Response::Deleted { trashed, problems })) => {
                self.notice = Some(deletion(id, &trashed, &problems));
            }
            (Request::DeleteHeld { id, .. }, Ok(Response::Deleted { .. })) => {
                self.notice = Some(format!("deleted a held file of job {id}"));
            }
            (_, Ok(Response::Released { path })) => {
                self.notice = Some(format!("released to {}", path.display()));
            }
            (_, Err(problem)) => self.notice = Some(problem),
            (_, Ok(_)) => {
                self.notice = Some("the background worker gave an unexpected answer".to_owned());
            }
        }
    }

    /// An answer for a list the user no longer waits for is dropped.
    fn previewed(&mut self, asked: &Source, reply: Result<Response, String>) {
        let Screen::Loading { source, origin, .. } = &self.screen else {
            return;
        };
        if source != asked {
            return;
        }
        let problem = match reply {
            Ok(Response::Preview(preview)) => {
                let tree = FileTree::new(&preview.files, |file, junk| {
                    file.allowlisted && junk.is_none()
                });
                let target = Target::New {
                    source: asked.clone(),
                    origin: origin.clone(),
                };
                self.screen = Screen::Picker(Picker::new(target, preview.name, tree));
                return;
            }
            Ok(_) => "the background worker gave an unexpected answer".to_owned(),
            Err(problem) => problem,
        };
        self.notice = Some(problem);
        self.back();
    }

    /// Keeps the same job selected, and closes what the new list no longer supports.
    fn refresh(&mut self, jobs: Vec<JobStatus>) {
        let listed = |id: &String| jobs.iter().any(|status| status.job.id == *id);
        let keep = self
            .wanted
            .clone()
            .filter(listed)
            .or_else(|| self.jobs.get(self.selected).map(|s| s.job.id.clone()));
        // A click can open the add dialog before the queue has been read.
        let first_jobs = self.jobs.is_empty() && !jobs.is_empty();
        self.jobs = jobs;
        if first_jobs && let Screen::Add(dialog) = &mut self.screen {
            dialog.found = adding::found_in(self.downloads.as_deref(), &self.jobs);
        }
        let found = keep.and_then(|id| self.jobs.iter().position(|s| s.job.id == id));
        if let Some(found) = found {
            self.selected = found;
            if self.wanted.as_ref() == Some(&self.jobs[found].job.id) {
                self.wanted = None;
            }
        }
        self.selected = self.selected.min(self.jobs.len().saturating_sub(1));

        let applies = match self.dialog.as_ref().map(|dialog| &dialog.question) {
            Some(Question::Release(held) | Question::DeleteFile(held)) => {
                self.job(&held.id).is_some_and(|status| {
                    status.job.state == JobState::Held
                        && status.job.files.get(held.row) == Some(&held.file)
                })
            }
            Some(Question::Delete(delete)) => self.job(&delete.id).is_some_and(|status| {
                status.job.state == delete.state && status.job.files == delete.files
            }),
            Some(Question::Unlock) => matches!(self.screen, Screen::Vpn(_)),
            None => true,
        };
        if !applies {
            self.dialog = None;
        }
        if let Screen::Job { id, .. } = &self.screen
            && self.job(id).is_none()
        {
            self.screen = Screen::Queue;
        }
        // The file list of a job arrives after the job itself.
        self.move_by(0);
    }
}

/// The count of the problems comes first, so it is read even if the line is too long for them all.
fn deletion(id: &str, trashed: &[PathBuf], problems: &[String]) -> String {
    let mut notice = format!("deleted job {id}");
    match trashed.len() {
        0 => {}
        1 => notice.push_str(", 1 file is in the Recycle Bin"),
        files => notice.push_str(&format!(", {files} files are in the Recycle Bin")),
    }
    if !problems.is_empty() {
        let noun = if problems.len() == 1 {
            "problem"
        } else {
            "problems"
        };
        let all = problems.join("; ");
        notice.push_str(&format!("; {} {noun}: {all}", problems.len()));
    }
    notice
}

#[cfg(test)]
mod tests;
