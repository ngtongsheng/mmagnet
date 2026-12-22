//! The add dialog: a modal over the queue, first with the text field and the files of the downloads
//! folder, then while the file list loads.

use std::path::Path;

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Style, Stylize};
use ratatui::text::{Line, Span};

use super::super::app::{AddDialog, App, Screen};
use super::super::clicks::Regions;
use super::super::input::Action;
use super::super::modal::{Modal, Passage};
use super::super::text::{fit, shown};
use super::super::theme;
use super::super::widgets::{highlight, list_modal, modal};

/// The files in sight at once, if the window is high enough.
const LIST_ROWS: usize = 8;

pub(super) fn draw(frame: &mut Frame, regions: &mut Regions, app: &App) {
    match &app.screen {
        Screen::Add(dialog) => {
            // One row says that there is no file.
            let rows = dialog.found.len().clamp(1, LIST_ROWS);
            let problem = app.notice.as_deref();
            let area = list_modal(frame, regions, &dialog.modal, problem, rows);
            files(frame, regions, area, dialog);
        }
        Screen::Loading { .. } => modal(frame, regions, &loading(), None),
        _ => {}
    }
}

fn files(frame: &mut Frame, regions: &mut Regions, area: Rect, dialog: &AddDialog) {
    if dialog.found.is_empty() {
        let none = Line::from("No .torrent files in Downloads.").fg(theme::DIM);
        frame.render_widget(none, area);
        return;
    }
    let visible = usize::from(area.height);
    let top = dialog
        .scroll
        .follow(dialog.row, dialog.found.len(), visible);
    regions.on_wheel(area);
    let lit = dialog.enter_takes_the_list();
    let rows = dialog.found.iter().enumerate().skip(top).take(visible);
    for ((index, path), y) in rows.zip(area.y..) {
        let row = Rect::new(area.x, y, area.width, 1);
        file(frame, regions, row, path, index == dialog.row, lit);
        regions.on_click(row, Action::OpenTorrent(index));
    }
}

/// The selection is dimmed to its mark while Enter would not open it.
fn file(frame: &mut Frame, regions: &Regions, row: Rect, path: &Path, selected: bool, lit: bool) {
    if selected && lit {
        highlight(frame, regions, row, true);
    } else {
        // `highlight` shows the pointer with the colour of a modal, which would not be seen here.
        if regions.hovers(row) {
            let hovered = Style::new().bg(theme::HOVERED);
            frame.buffer_mut().set_style(row, hovered);
        }
        if selected {
            let mark = Rect { width: 1, ..row };
            frame.render_widget(Span::styled("▌", theme::DIM), mark);
        }
    }
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    // The selection mark, a space, and a space at the right end.
    let place = Rect {
        x: row.x.saturating_add(2),
        width: row.width.saturating_sub(3),
        ..row
    };
    let mut name = Span::raw(fit(&shown(&name), usize::from(place.width)));
    if selected && lit {
        name = name.bold();
    }
    frame.render_widget(name, place);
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
    Modal::new("Add torrent", passages, Vec::new(), "Back", Vec::new())
}
