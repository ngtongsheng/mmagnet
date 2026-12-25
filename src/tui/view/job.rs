//! One job: how far it is, and each file with its verdict.

use mmagnet::text::size;
use mmagnet::worker::ipc::JobStatus;
use mmagnet::worker::queue::{FileState, JobFile};
use ratatui::Frame;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use super::super::app::App;
use super::super::clicks::Regions;
use super::super::input::Action;
use super::super::modal::Button;
use super::super::text::{fit, folded, shown};
use super::super::theme;
use super::super::widgets::{highlight, panel, progress_bar};
use super::{View, cell, delete_button, files_button, job_name, pause_button, percent, speeds};

/// The columns of a file state, symbol included, and of a size.
const VERDICT: u16 = 22;
const SIZE: u16 = 10;
/// The note, the path and the reason of the selected file.
const SELECTED_ROWS: u16 = 5;
/// The borders and the space around both titles.
const TITLE_EDGES: u16 = 8;

pub(super) fn draw(
    frame: &mut Frame,
    regions: &mut Regions,
    area: Rect,
    app: &App,
    status: &JobStatus,
    row: usize,
) -> View {
    let job = &status.job;
    let look = theme::job_look(job);
    let state = Line::from(format!(" {} {} ", look.symbol, look.word)).fg(look.color);
    let name_room =
        usize::from(area.width).saturating_sub(state.width() + usize::from(TITLE_EDGES));
    let block = panel(&fit(&job_name(status), name_room)).title_top(state.right_aligned());

    let mut buttons = vec![Button {
        label: "Back",
        key: KeyCode::Esc,
        danger: false,
        action: Action::Back,
    }];
    let releasable = app.releasable().is_some();
    if releasable {
        buttons.push(Button {
            label: "Release",
            key: KeyCode::Char('r'),
            danger: false,
            action: Action::AskRelease,
        });
    }
    if app.held_file().is_some() {
        buttons.push(Button {
            label: "Delete file",
            key: KeyCode::Char('x'),
            danger: true,
            action: Action::AskDeleteFile,
        });
    }
    if let Some(status) = app.pausable() {
        buttons.push(pause_button(status));
    }
    if app.changeable().is_some() {
        buttons.push(files_button());
    }
    if app.deletable().is_some() {
        buttons.push(delete_button());
    }
    // Last, so that the others keep their places.
    if app.held_file().is_some() {
        buttons.push(Button {
            label: "SHA-256",
            key: KeyCode::Char('h'),
            danger: false,
            action: Action::HashFile,
        });
    }

    let speed_rows = u16::from(status.progress.is_some());
    let problem = status.waiting.as_ref().or(job.detail.as_ref());
    let reason_rows = if problem.is_some() { 2 } else { 0 };
    let [_, bar, speed, reason, _, list, _, selected] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(speed_rows),
        Constraint::Length(reason_rows),
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(1),
        Constraint::Length(SELECTED_ROWS),
    ])
    .areas(area);
    let text_width = area.width.saturating_sub(4);

    if let Some(done) = percent(status) {
        let bar_width = area.width.saturating_sub(10);
        let filled = progress_bar(bar_width, done, look.color);
        frame.render_widget(filled, cell(bar, 2, 0, bar_width));
        let done = Line::from(format!("{done:>4}%"));
        frame.render_widget(done, cell(bar, bar_width + 3, 0, 5));
    }
    if let Some(progress) = status.progress {
        let [down, up] = speeds(progress.bytes_per_second, progress.upload_bytes_per_second);
        let line = Line::from(format!("{down}  {up}")).fg(theme::DIM);
        frame.render_widget(line, cell(speed, 2, 0, text_width));
    }
    if let Some(problem) = problem {
        let lines = folded(&shown(problem), usize::from(text_width), 2);
        let place = Rect {
            x: reason.x + 2,
            width: text_width,
            ..reason
        };
        frame.render_widget(Paragraph::new(lines).fg(look.color), place);
    }

    if job.files.is_empty() {
        let empty = Line::from("No file list yet.").fg(theme::DIM);
        frame.render_widget(empty, cell(list, 2, 0, text_width));
    } else {
        files(frame, regions, list, app, &job.files, row);
    }
    if let Some(file) = job.files.get(row) {
        let lines = file_detail(file, releasable, usize::from(text_width));
        let place = Rect {
            x: selected.x + 2,
            width: text_width,
            ..selected
        };
        frame.render_widget(Paragraph::new(lines), place);
    }
    View { block, buttons }
}

/// Name, size and verdict on one row each, with a blank row between them if all fit that way.
fn files(
    frame: &mut Frame,
    regions: &mut Regions,
    area: Rect,
    app: &App,
    files: &[JobFile],
    selected: usize,
) {
    let spread = files.len().saturating_mul(2) <= usize::from(area.height) + 1;
    let pitch: u16 = if spread { 2 } else { 1 };
    let visible = usize::from(area.height.div_ceil(pitch));
    let top = app.file_scroll.follow(selected, files.len(), visible);
    regions.on_wheel(area);
    let rows = files.iter().enumerate().skip(top).take(visible);
    for ((index, file), y) in rows.zip((area.y..).step_by(usize::from(pitch))) {
        let row = Rect::new(area.x, y, area.width, 1);
        highlight(frame, regions, row, index == selected);
        let width = row.width.saturating_sub(3);
        let inner = Rect {
            x: row.x + 2,
            width,
            ..row
        };
        let name_width = width.saturating_sub(VERDICT + SIZE + 2);
        let mut name = Span::raw(fit(&shown(&file.path.join("/")), usize::from(name_width)));
        if index == selected {
            name = name.bold();
        }
        frame.render_widget(name, cell(inner, 0, 0, name_width));
        let bytes = Line::from(size(file.size)).fg(theme::DIM).right_aligned();
        frame.render_widget(bytes, cell(inner, name_width + 1, 0, SIZE));
        let verdict = theme::file_look(&file.state).line();
        let place = cell(inner, width.saturating_sub(VERDICT), 0, VERDICT);
        frame.render_widget(verdict, place);
        regions.on_click(row, Action::ClickRow(index));
    }
}

fn file_detail(file: &JobFile, releasable: bool, width: usize) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    match &file.state {
        FileState::Held { .. } if releasable => {
            let note = "Held in quarantine. You can release it.";
            lines.push(Line::styled(note, Style::new().fg(theme::HELD)));
        }
        FileState::Held { reason, .. } if !reason.releasable() => {
            let note = "It can never be released.";
            lines.push(Line::styled(note, Style::new().fg(theme::BAD)));
        }
        _ => {}
    }
    let path = shown(&file.path.join("/"));
    lines.extend(folded(&format!("File: {path}"), width, 2));
    match &file.state {
        FileState::Pending => {}
        FileState::Clean { path } | FileState::Released { path } => {
            let target = shown(&path.display().to_string());
            lines.extend(folded(&format!("Moved to: {target}"), width, 3));
        }
        FileState::Held { detail, .. } => {
            lines.extend(folded(&format!("Why: {}", shown(detail)), width, 2));
        }
    }
    lines
}
