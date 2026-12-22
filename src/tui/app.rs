//! What the interface shows and what each action does to it. Nothing here touches the terminal or the
//! worker: the caller sends the returned requests and hands back the replies.

use std::mem;
use std::path::Path;

use ratatui::crossterm::event::KeyCode;
use ratatui::style::Style;
use rsmagnet::worker::ipc::{JobStatus, Preview, Request, Response, Source};
use rsmagnet::worker::queue::{FileState, JobFile, JobState};

use super::input::Action;
use super::modal::{Button, Modal, Passage};
use super::theme;
use super::widgets::Scroll;

#[derive(Debug, Default)]
pub enum Screen {
    #[default]
    Queue,
    /// Typing or pasting a magnet link or a path, in a modal over the queue.
    Add(Modal),
    /// Waiting for the torrent's file list.
    Loading {
        typed: String,
        source: Source,
    },
    Picker(Picker),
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
    Release(Release),
    Cancel { id: String },
}

#[derive(Debug)]
pub struct Picker {
    pub source: Source,
    pub preview: Preview,
    /// One for each file of the preview.
    pub picked: Vec<bool>,
    pub row: usize,
}

/// The held file the user is asked about.
#[derive(Debug, Clone)]
pub struct Release {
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
    pub quit: bool,
    pub queue_scroll: Scroll,
    /// Of the files in the job view.
    pub file_scroll: Scroll,
    /// A new job to select once the queue lists it.
    wanted: Option<String>,
}

fn can_cancel(state: JobState) -> bool {
    matches!(
        state,
        JobState::Queued | JobState::Fetching | JobState::Downloading
    )
}

fn add_modal(typed: String) -> Modal {
    let passages = vec![Passage {
        text: "Paste a magnet link or a .torrent path:".to_owned(),
        style: Style::new().fg(theme::DIM),
        rows: 2,
    }];
    let list = Button {
        label: "List files",
        key: KeyCode::Enter,
        danger: false,
        action: Action::Submit,
    };
    Modal::new("Add torrent", passages, None, "Cancel", vec![list]).with_field(typed)
}

fn release_modal(file: &JobFile) -> Modal {
    let why = match &file.state {
        FileState::Held { detail, .. } => detail.as_str(),
        _ => "",
    };
    // The reason comes first, so no name can push it off the screen.
    let passages = vec![
        Passage {
            text: format!("Held: {}", theme::file_look(&file.state).word),
            style: Style::new().fg(theme::HELD).bold(),
            rows: 1,
        },
        Passage {
            text: format!("File: {}", file.path.join("/")),
            style: Style::new(),
            rows: 4,
        },
        Passage {
            text: format!("Why: {why}"),
            style: Style::new(),
            rows: 3,
        },
        Passage {
            text: "Moves it out of quarantine into your output folder.".to_owned(),
            style: Style::new().fg(theme::DIM),
            rows: 1,
        },
    ];
    let release = Button {
        label: "Release",
        key: KeyCode::Char('y'),
        danger: false,
        action: Action::Confirm,
    };
    Modal::new(
        "Release this file?",
        passages,
        None,
        "Keep held",
        vec![release],
    )
}

fn cancel_modal(status: &JobStatus) -> Modal {
    let name = status.job.name.as_deref().unwrap_or("(name not known yet)");
    let passages = vec![
        Passage {
            text: format!("Job {}: {name}", status.job.id),
            style: Style::new().bold(),
            rows: 3,
        },
        Passage {
            text: "What is downloaded stays in quarantine.".to_owned(),
            style: Style::new().fg(theme::DIM),
            rows: 1,
        },
    ];
    let cancel = Button {
        label: "Cancel job",
        key: KeyCode::Char('y'),
        danger: true,
        action: Action::Confirm,
    };
    Modal::new("Cancel this job?", passages, None, "Keep", vec![cancel])
}

impl App {
    pub fn job(&self, id: &str) -> Option<&JobStatus> {
        self.jobs.iter().find(|status| status.job.id == id)
    }

    /// The job that `cancel` would stop.
    pub fn cancellable(&self) -> Option<&JobStatus> {
        match &self.screen {
            Screen::Queue => self.jobs.get(self.selected),
            Screen::Job { id, .. } => self.job(id),
            _ => None,
        }
        .filter(|status| can_cancel(status.job.state))
    }

    /// The file that `release` would ask about. A threat or a missing file is never offered.
    pub fn releasable(&self) -> Option<Release> {
        let Screen::Job { id, row } = &self.screen else {
            return None;
        };
        let job = &self.job(id)?.job;
        let file = job.files.get(*row)?;
        let releasable = job.state == JobState::Held
            && matches!(&file.state, FileState::Held { reason, .. } if reason.releasable());
        releasable.then(|| Release {
            id: id.clone(),
            row: *row,
            file: file.clone(),
        })
    }

    /// Whether a modal is open.
    pub fn asking(&self) -> bool {
        self.dialog.is_some()
    }

    pub fn move_focus(&mut self, forward: bool) {
        if let Some(dialog) = &mut self.dialog {
            dialog.modal.move_focus(forward);
        } else if let Screen::Add(modal) = &mut self.screen {
            modal.move_focus(forward);
        }
    }

    pub fn toggle_tick(&mut self) {
        if let Some(dialog) = &mut self.dialog {
            dialog.modal.toggle_tick();
        }
    }

    pub fn move_by(&mut self, step: isize) {
        let (row, rows) = match &mut self.screen {
            Screen::Queue => (&mut self.selected, self.jobs.len()),
            Screen::Picker(picker) => (&mut picker.row, picker.preview.files.len()),
            Screen::Job { id, row } => {
                let files = self.jobs.iter().find(|status| status.job.id == *id);
                (row, files.map_or(0, |status| status.job.files.len()))
            }
            _ => return,
        };
        *row = row.saturating_add_signed(step).min(rows.saturating_sub(1));
    }

    /// The first click selects a row of the queue, a click on the selected row opens it.
    pub fn click_row(&mut self, clicked: usize) {
        match &mut self.screen {
            Screen::Queue if clicked == self.selected => self.open_job(),
            Screen::Queue => self.selected = clicked,
            Screen::Job { row, .. } => *row = clicked,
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

    pub fn start_add(&mut self) {
        self.screen = Screen::Add(add_modal(String::new()));
    }

    pub fn type_char(&mut self, c: char) {
        if let Screen::Add(modal) = &mut self.screen {
            modal.type_char(c);
        }
    }

    pub fn erase(&mut self) {
        if let Screen::Add(modal) = &mut self.screen {
            modal.erase();
        }
    }

    /// What is in the field of the add dialog.
    pub fn typed(&self) -> Option<&str> {
        match &self.screen {
            Screen::Add(modal) => modal.field.as_deref(),
            _ => None,
        }
    }

    /// Asks for the file list of what was typed.
    pub fn submit(&mut self) -> Option<Request> {
        let typed = self.typed()?.to_owned();
        // Explorer's "Copy as path" puts quotes around it.
        let text = typed.trim().trim_matches('"');
        if text.is_empty() {
            return None;
        }
        match Source::read(Path::new(text)) {
            Ok(source) => {
                self.screen = Screen::Loading {
                    typed,
                    source: source.clone(),
                };
                Some(Request::Preview { source })
            }
            Err(problem) => {
                self.notice = Some(problem);
                None
            }
        }
    }

    pub fn toggle(&mut self) {
        if let Screen::Picker(picker) = &mut self.screen
            && let Some(picked) = picker.picked.get_mut(picker.row)
        {
            *picked = !*picked;
        }
    }

    /// Adds the torrent with the picked files. Files outside the allowlist are allowed here: they
    /// stay in quarantine until released.
    pub fn download(&mut self) -> Option<Request> {
        let Screen::Picker(picker) = &self.screen else {
            return None;
        };
        let files: Vec<usize> = picker
            .preview
            .files
            .iter()
            .zip(&picker.picked)
            .filter_map(|(file, &picked)| picked.then_some(file.index))
            .collect();
        if files.is_empty() {
            self.notice = Some("pick at least one file".to_owned());
            return None;
        }
        let request = Request::Add {
            source: picker.source.clone(),
            files: Some(files),
        };
        self.screen = Screen::Queue;
        Some(request)
    }

    pub fn ask_release(&mut self) {
        if let Some(release) = self.releasable() {
            self.dialog = Some(Dialog {
                modal: release_modal(&release.file),
                question: Question::Release(release),
            });
        }
    }

    pub fn ask_cancel(&mut self) {
        if let Some(status) = self.cancellable() {
            self.dialog = Some(Dialog {
                modal: cancel_modal(status),
                question: Question::Cancel {
                    id: status.job.id.clone(),
                },
            });
        }
    }

    /// Says yes to the open question.
    pub fn confirm(&mut self) -> Option<Request> {
        Some(match self.dialog.take()?.question {
            Question::Release(release) => Request::Release {
                id: release.id,
                file: release.file.index,
            },
            Question::Cancel { id } => Request::Cancel { id },
        })
    }

    /// Closes the modal, or else leaves the screen.
    pub fn back(&mut self) {
        if self.dialog.take().is_some() {
            return;
        }
        self.screen = match mem::take(&mut self.screen) {
            Screen::Loading { typed, .. } => Screen::Add(add_modal(typed)),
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
            (Request::List, Err(problem)) => self.link_error = Some(problem),
            (Request::Preview { source }, reply) => self.previewed(source, reply),
            (_, Ok(Response::Added { id })) => {
                self.notice = Some(format!("added job {id}"));
                self.wanted = Some(id);
            }
            (Request::Cancel { id }, Ok(Response::Cancelled)) => {
                self.notice = Some(format!("cancelled job {id}"));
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
        let Screen::Loading { source, .. } = &self.screen else {
            return;
        };
        if source != asked {
            return;
        }
        let problem = match reply {
            Ok(Response::Preview(preview)) => {
                let picked = preview.files.iter().map(|file| file.allowlisted).collect();
                self.screen = Screen::Picker(Picker {
                    source: asked.clone(),
                    preview,
                    picked,
                    row: 0,
                });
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
        self.jobs = jobs;
        let found = keep.and_then(|id| self.jobs.iter().position(|s| s.job.id == id));
        if let Some(found) = found {
            self.selected = found;
            if self.wanted.as_ref() == Some(&self.jobs[found].job.id) {
                self.wanted = None;
            }
        }
        self.selected = self.selected.min(self.jobs.len().saturating_sub(1));

        let applies = match self.dialog.as_ref().map(|dialog| &dialog.question) {
            Some(Question::Release(release)) => self.job(&release.id).is_some_and(|status| {
                status.job.state == JobState::Held
                    && status.job.files.get(release.row) == Some(&release.file)
            }),
            Some(Question::Cancel { id }) => self.job(id).is_some_and(|s| can_cancel(s.job.state)),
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

#[cfg(test)]
mod tests;
