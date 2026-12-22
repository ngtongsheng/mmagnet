//! The add dialog: a modal over the queue, first with the text field, then while the file list loads.

use ratatui::Frame;
use ratatui::style::Style;

use super::super::app::{App, Screen};
use super::super::clicks::Regions;
use super::super::modal::{Modal, Passage};
use super::super::widgets::modal;

pub(super) fn draw(frame: &mut Frame, regions: &mut Regions, app: &App) {
    match &app.screen {
        Screen::Add(dialog) => modal(frame, regions, dialog, app.notice.as_deref()),
        Screen::Loading { .. } => modal(frame, regions, &loading(), None),
        _ => {}
    }
}

fn loading() -> Modal {
    let line = |text: &str| Passage {
        text: text.to_owned(),
        style: Style::new(),
        rows: 2,
    };
    let passages = vec![
        line("Getting the file list."),
        line("For a magnet link this can take up to 60 s."),
    ];
    Modal::new("Add torrent", passages, None, "Back", Vec::new())
}
