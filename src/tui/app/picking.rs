//! The choice of files: for a torrent that is about to be added, and later for its job.

use std::collections::HashSet;
use std::path::PathBuf;

use mmagnet::worker::ipc::{JobStatus, Request, Response, Source};
use mmagnet::worker::queue::JobState;

use super::super::file_tree::FileTree;
use super::super::widgets::Scroll;
use super::{App, Screen};

/// The choice of files of a torrent.
#[derive(Debug)]
pub struct Picker {
    pub target: Target,
    pub name: String,
    pub tree: FileTree,
    /// The selected row of the tree.
    pub row: usize,
    pub scroll: Scroll,
}

/// What the choice is for.
#[derive(Debug)]
pub enum Target {
    New {
        source: Source,
        origin: Option<PathBuf>,
    },
    /// The job with this id.
    Job(String),
}

impl Picker {
    pub(super) fn new(target: Target, name: String, tree: FileTree) -> Self {
        Self {
            target,
            name,
            tree,
            row: 0,
            scroll: Scroll::default(),
        }
    }
}

impl App {
    /// The job whose choice of files can be changed.
    pub fn changeable(&self) -> Option<&JobStatus> {
        match &self.screen {
            Screen::Queue => self.jobs.get(self.selected),
            Screen::Job { id, .. } => self.job(id),
            _ => None,
        }
        .filter(|status| matches!(status.job.state, JobState::Queued | JobState::Downloading))
    }

    /// Asks for the file list of a job, to change its choice.
    pub fn change_files(&mut self) -> Option<Request> {
        let id = self.changeable()?.job.id.clone();
        self.opening = Some(id.clone());
        Some(Request::Files { id })
    }

    pub fn toggle(&mut self) {
        if let Screen::Picker(picker) = &mut self.screen {
            picker.tree.toggle(picker.row);
        }
    }

    pub fn pick_all(&mut self, on: bool) {
        if let Screen::Picker(picker) = &mut self.screen {
            picker.tree.pick_all(on);
        }
    }

    /// Folds or unfolds the selected folder of the picker.
    pub fn set_folded(&mut self, folded: bool) {
        if let Screen::Picker(picker) = &mut self.screen {
            picker.tree.set_folded(picker.row, folded);
        }
    }

    /// A click on the fold mark of a folder.
    pub fn flip_fold(&mut self, row: usize) {
        if let Screen::Picker(picker) = &mut self.screen {
            picker.row = row;
            picker.tree.flip_fold(row);
        }
    }

    /// Adds the torrent with the picked files, or changes the files of the job. Files outside the
    /// allowlist are allowed here: they stay in quarantine until released.
    pub fn apply(&mut self) -> Option<Request> {
        let Screen::Picker(picker) = &self.screen else {
            return None;
        };
        let files = picker.tree.picked();
        if files.is_empty() {
            self.notice = Some("pick at least one file".to_owned());
            return None;
        }
        let request = match &picker.target {
            Target::New { source, origin } => Request::Add {
                source: source.clone(),
                files: Some(files),
                origin: origin.clone(),
            },
            Target::Job(id) => Request::Select {
                id: id.clone(),
                files,
            },
        };
        self.screen = Screen::Queue;
        Some(request)
    }

    /// Opens the picker for a job, unless the user has gone elsewhere since asking for it.
    pub(super) fn opened(&mut self, id: &str, reply: Result<Response, String>) {
        let here = match &self.screen {
            Screen::Queue => true,
            Screen::Job { id: open, .. } => open == id,
            _ => false,
        };
        if self.opening.as_deref() != Some(id) || !here || self.asking() {
            return;
        }
        self.opening = None;
        let problem = match reply {
            Ok(Response::Files { preview, picked }) => {
                let picked: HashSet<usize> = picked.into_iter().collect();
                let tree = FileTree::new(&preview.files, |file, _| picked.contains(&file.index));
                let target = Target::Job(id.to_owned());
                self.screen = Screen::Picker(Picker::new(target, preview.name, tree));
                return;
            }
            Ok(_) => "the background worker gave an unexpected answer".to_owned(),
            Err(problem) => problem,
        };
        self.notice = Some(problem);
        self.screen = Screen::Queue;
    }
}
