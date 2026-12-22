//! The add dialog: a text field, and the `.torrent` files found in the downloads folder.

use std::path::{Path, PathBuf};

use ratatui::crossterm::event::KeyCode;
use ratatui::style::Style;
use rsmagnet::worker::ipc::{Request, Source};

use super::super::field::{Caret, Field};
use super::super::input::Action;
use super::super::modal::{Button, Modal, Passage};
use super::super::theme;
use super::super::torrents;
use super::super::widgets::Scroll;
use super::{App, Screen};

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
        let text = self.modal.field.as_ref()?.text().trim().trim_matches('"');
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

    /// Looks into the downloads folder anew each time.
    pub(super) fn add_dialog(&self, typed: String) -> AddDialog {
        let found = self.downloads.as_deref().map(torrents::scan);
        AddDialog::new(typed, found.unwrap_or_default())
    }

    pub fn type_char(&mut self, c: char) {
        if let Screen::Add(dialog) = &mut self.screen {
            dialog.modal.type_char(c);
        }
    }

    pub fn erase(&mut self) {
        if let Screen::Add(dialog) = &mut self.screen {
            dialog.modal.erase();
        }
    }

    pub fn erase_ahead(&mut self) {
        if let Screen::Add(dialog) = &mut self.screen {
            dialog.modal.erase_ahead();
        }
    }

    pub fn move_caret(&mut self, to: Caret) {
        if let Screen::Add(dialog) = &mut self.screen {
            dialog.modal.move_caret(to);
        }
    }

    /// What is in the field of the add dialog.
    pub fn typed(&self) -> Option<&str> {
        match &self.screen {
            Screen::Add(dialog) => dialog.modal.field.as_ref().map(Field::text),
            _ => None,
        }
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
