//! The Settings modal over the queue.

use ratatui::Frame;

use super::super::app::{App, Screen};
use super::super::clicks::Regions;
use super::super::widgets::modal;

pub(super) fn draw(frame: &mut Frame, regions: &mut Regions, app: &App) {
    if let Screen::Settings(dialog) = &app.screen {
        modal(frame, regions, &dialog.modal, dialog.problem.as_deref());
    }
}
