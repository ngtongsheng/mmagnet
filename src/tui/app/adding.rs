//! The add dialog: a text field, and the `.torrent` files found in the downloads folder.

use std::path::{Path, PathBuf};

use mmagnet::worker::ipc::{JobStatus, Request, Response, Source};
use mmagnet::{pasted, suggestions};
use ratatui::crossterm::event::KeyCode;
use ratatui::style::Style;

use super::super::input::{Action, Shield};
use super::super::modal::{Button, Modal, Passage};
use super::super::theme;
use super::super::widgets::Scroll;
use super::{App, Screen};

const WEB_LINK: &str = "use Magnet or `mmagnet add` for web links";

/// What the add dialog lists: the torrents of the downloads folder that are not in the queue.
pub(super) fn found_in(downloads: Option<&Path>, jobs: &[JobStatus]) -> Vec<PathBuf> {
    let queued = jobs.iter().map(|status| status.job.info_hash.as_str());
    let queued = queued.collect();
    let found = downloads.map(|folder| suggestions::scan(folder, &queued));
    found.unwrap_or_default()
}

#[derive(Debug)]
pub struct AddDialog {
    pub modal: Modal,
    /// Newest first.
    pub found: Vec<PathBuf>,
    /// The selected one of `found`.
    pub row: usize,
    pub scroll: Scroll,
}

impl AddDialog {
    fn new(typed: String, found: Vec<PathBuf>) -> Self {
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
        let modal = Modal::new("Add torrent", passages, Vec::new(), "Cancel", vec![list]);
        Self {
            modal: modal.with_field(typed),
            found,
            row: 0,
            scroll: Scroll::default(),
        }
    }

    /// What the field names, if it is not blank.
    fn typed_path(&self) -> Option<&str> {
        // Explorer's "Copy as path" puts quotes around it.
        let text = self.modal.text(0)?.trim().trim_matches('"');
        (!text.trim().is_empty()).then_some(text)
    }

    /// Whether Enter opens the selected file: nothing is typed, and Cancel does not have the focus.
    pub fn enter_takes_the_list(&self) -> bool {
        let cancel = self.modal.focused_button() == Some(0);
        !cancel && self.typed_path().is_none()
    }
}

impl App {
    pub fn start_add(&mut self) {
        self.screen = Screen::Add(self.add_dialog(String::new()));
    }

    /// Starts a window that a click opened: on the way to the file picker of `target`, as after
    /// typing it, or in the add dialog with the reason why it was refused.
    pub fn open(&mut self, target: Result<PathBuf, &str>) -> Option<Request> {
        self.shield = Shield::Armed;
        match target {
            Ok(path) => {
                self.screen = Screen::Add(self.add_dialog(path.display().to_string()));
                self.preview(&path)
            }
            Err(reason) => {
                self.start_add();
                self.notice = Some(reason.to_owned());
                None
            }
        }
    }

    /// A paste outside a text field: on to the file picker, as after typing it.
    pub fn paste(&mut self, text: &str) -> Option<Request> {
        match pasted::read(text) {
            Ok(path) => {
                self.screen = Screen::Add(self.add_dialog(path.display().to_string()));
                self.preview(&path)
            }
            Err(reason) => {
                let is_web = pasted::web_link(pasted::unquoted(text));
                self.notice = Some(if is_web { WEB_LINK } else { reason }.to_owned());
                None
            }
        }
    }

    /// Looks into the downloads folder anew each time.
    pub(super) fn add_dialog(&self, typed: String) -> AddDialog {
        AddDialog::new(typed, found_in(self.downloads.as_deref(), &self.jobs))
    }

    /// What is in the field of the add dialog.
    pub fn typed(&self) -> Option<&str> {
        match &self.screen {
            Screen::Add(dialog) => dialog.modal.text(0),
            _ => None,
        }
    }

    /// The .torrent file of a link goes on like one that was read; dropped if nobody waits for it.
    pub(super) fn fetched(&mut self, url: &str, reply: Result<Response, String>) {
        let Screen::Loading { source, .. } = &mut self.screen else {
            return;
        };
        if !matches!(source, Source::Magnet(asked) if asked == url) {
            return;
        }
        let problem = match reply {
            Ok(Response::Torrent(torrent)) => {
                *source = Source::Torrent(torrent);
                let source = source.clone();
                self.follow_up = Some(Request::Preview { source });
                return;
            }
            Ok(_) => "the background worker gave an unexpected answer".to_owned(),
            Err(problem) => problem,
        };
        self.notice = Some(problem);
        self.back();
    }

    /// Asks for the file list of what was typed, or else of the selected file.
    pub fn submit(&mut self) -> Option<Request> {
        let Screen::Add(dialog) = &self.screen else {
            return None;
        };
        let path = match dialog.typed_path() {
            Some(text) => PathBuf::from(text),
            None => dialog.found.get(dialog.row)?.clone(),
        };
        self.preview(&path)
    }

    /// Asks for the file list of a listed file, whatever is in the field.
    pub fn open_torrent(&mut self, row: usize) -> Option<Request> {
        let Screen::Add(dialog) = &mut self.screen else {
            return None;
        };
        let path = dialog.found.get(row)?.clone();
        dialog.row = row;
        self.preview(&path)
    }

    fn preview(&mut self, path: &Path) -> Option<Request> {
        let typed = self.typed()?.to_owned();
        if let Some(url) = path.to_str().filter(|text| pasted::torrent_link(text)) {
            let url = url.to_owned();
            // The link stands for the torrent until the worker has fetched it.
            self.screen = Screen::Loading {
                typed,
                source: Source::Magnet(url.clone()),
                origin: None,
            };
            return Some(Request::FetchTorrent { url });
        }
        if path.to_str().is_some_and(pasted::web_link) {
            self.notice = Some(WEB_LINK.to_owned());
            return None;
        }
        match Source::read(path) {
            Ok(source) => {
                self.screen = Screen::Loading {
                    typed,
                    source: source.clone(),
                    origin: source.origin(path),
                };
                Some(Request::Preview { source })
            }
            Err(problem) => {
                self.notice = Some(problem);
                None
            }
        }
    }
}
