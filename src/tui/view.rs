//! Draws the screen. Every name, path and message goes through `printable` on its way out, because
//! torrents come from strangers.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Style, Stylize};
use ratatui::text::Line;
use ratatui::widgets::{Paragraph, Row, Table, TableState, Wrap};
use rsmagnet::text::{printable, size};
use rsmagnet::worker::ipc::{JobStatus, Progress};
use rsmagnet::worker::queue::{FileState, JobFile, JobState};

use super::app::{App, Picker, Screen};
use super::clicks::Regions;
use super::text::{fit, folded, shown};
use super::theme;
use super::widgets::{modal, panel, progress_bar};

const VPN_WARNING: &str = "no VPN: your IP is visible to peers";
/// The two borders of a block.
const BORDERS: u16 = 2;
/// The borders and the space around a title.
const TITLE_EDGES: u16 = 4;
/// The columns of a job state and of a file state, symbol included.
const JOB_STATE: u16 = 13;
const FILE_STATE: u16 = 22;
/// The selection mark in front of a table row.
const MARK: &str = "> ";

/// Records in `regions` what reacts to the mouse.
pub fn draw(frame: &mut Frame, app: &App, regions: &mut Regions) {
    regions.clear();
    let screen = frame.area();
    let base = Style::new().fg(theme::TEXT).bg(theme::BACKGROUND);
    frame.buffer_mut().set_style(screen, base);
    let [body, message, warning, keys] = Layout::vertical([
        Constraint::Min(0),
        Constraint::Length(2),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(screen);

    match &app.screen {
        Screen::Queue => queue(frame, regions, body, app),
        Screen::Add { typed } => add(frame, body, typed),
        Screen::Loading { .. } => text(
            frame,
            body,
            "Add torrent",
            vec![
                "Getting the file list.".into(),
                "For a magnet link this can take up to 60 s.".into(),
            ],
        ),
        Screen::Picker(picker) => file_picker(frame, regions, body, picker),
        Screen::Job { id, row } => {
            if let Some(status) = app.job(id) {
                job(frame, regions, body, status, *row);
            }
        }
    }

    if let Some(problem) = app.notice.as_ref().or(app.link_error.as_ref()) {
        paragraph(frame, message, problem);
    }
    frame.render_widget(Line::from(VPN_WARNING).bold(), warning);
    frame.render_widget(Line::from(footer(app)), keys);
    if let Some(dialog) = &app.dialog {
        modal(frame, regions, &dialog.modal);
    }
}

fn footer(app: &App) -> String {
    if app.asking() {
        return "Tab next button  Enter press  Esc back".to_owned();
    }
    let mut keys: Vec<&str> = match &app.screen {
        Screen::Queue => vec!["↑↓ move", "Enter files", "a add"],
        Screen::Add { .. } => vec!["Enter list files", "Esc back", "Ctrl+C quit"],
        Screen::Loading { .. } => vec!["Esc back", "Ctrl+C quit"],
        Screen::Picker(_) => vec!["↑↓ move", "Space toggle", "Enter download", "Esc back"],
        Screen::Job { .. } => vec!["↑↓ move"],
    };
    if app.releasable().is_some() {
        keys.push("r release");
    }
    if app.cancellable().is_some() {
        keys.push("c cancel");
    }
    match app.screen {
        Screen::Queue => keys.push("q quit"),
        Screen::Job { .. } => keys.push("Esc back"),
        _ => {}
    }
    keys.join("  ")
}

fn queue(frame: &mut Frame, regions: &mut Regions, area: Rect, app: &App) {
    let block = panel("Queue");
    if app.jobs.is_empty() {
        let empty = wrapped(vec!["No jobs. Press a to add one.".into()]).block(block);
        frame.render_widget(empty, area);
        return;
    }
    let widths = [JOB_STATE, 5, 12, 12];
    let name = name_width(area, &widths);
    let rows = app.jobs.iter().map(|status| {
        Row::new([
            fit(&job_name(status), name).into(),
            theme::job_look(status.job.state).line(),
            percent(status).into(),
            speed(status, |progress| progress.bytes_per_second).into(),
            speed(status, |progress| progress.upload_bytes_per_second).into(),
        ])
    });
    let table = Table::new(rows, columns(&[name as u16, JOB_STATE, 5, 12, 12]))
        .header(Row::new(["Name", "State", "Done", "Down", "Up"]).bold())
        .block(block);
    selectable(frame, regions, area, table, app.selected);
}

fn add(frame: &mut Frame, area: Rect, typed: &str) {
    let room = usize::from(area.width.saturating_sub(BORDERS))
        * usize::from(area.height.saturating_sub(BORDERS + 3));
    text(
        frame,
        area,
        "Add torrent",
        vec![
            "Paste a magnet link or the path of a .torrent file:".into(),
            "".into(),
            format!("{}_", fit(&printable(typed), room.saturating_sub(1))).into(),
        ],
    );
}

fn file_picker(frame: &mut Frame, regions: &mut Regions, area: Rect, picker: &Picker) {
    let [list, detail] = Layout::vertical([Constraint::Min(3), Constraint::Length(6)]).areas(area);
    let files = &picker.preview.files;
    let picked = files.iter().zip(&picker.picked).filter(|(_, p)| **p);
    let (count, bytes) = picked.fold((0, 0_u64), |(count, bytes), (file, _)| {
        (count + 1, bytes.saturating_add(file.size))
    });
    let summary = format!(" - {count} of {} picked, {}", files.len(), size(bytes));
    let title_room =
        usize::from(area.width.saturating_sub(TITLE_EDGES)).saturating_sub(summary.len());
    let title = format!("{}{summary}", fit(&shown(&picker.preview.name), title_room));

    let name = name_width(list, &[3, 10, 12]);
    let rows = files.iter().zip(&picker.picked).map(|(file, &picked)| {
        Row::new([
            if picked { "[x]" } else { "[ ]" }.to_owned(),
            size(file.size),
            fit(&shown(&file.path.join("/")), name),
            if file.allowlisted { "" } else { "will be held" }.to_owned(),
        ])
    });
    let table = Table::new(rows, columns(&[3, 10, name as u16, 12])).block(panel(&title));
    selectable(frame, regions, list, table, picker.row);

    let mut lines = Vec::new();
    if let Some(file) = files.get(picker.row) {
        lines = folded(&shown(&file.path.join("/")), inner_width(detail), 2);
        if !file.allowlisted {
            lines.push("Not on the allowlist: it stays in quarantine until you release it.".into());
        }
    }
    let selected = wrapped(lines).block(panel("Selected file"));
    frame.render_widget(selected, detail);
}

fn job(frame: &mut Frame, regions: &mut Regions, area: Rect, status: &JobStatus, row: usize) {
    let job = &status.job;
    let note_height = if job.detail.is_some() { 2 } else { 0 };
    let done = status.progress.map(percent_done);
    let bar_height = if done.is_some() { 1 } else { 0 };
    let [note, bar, list, detail] = Layout::vertical([
        Constraint::Length(note_height),
        Constraint::Length(bar_height),
        Constraint::Min(3),
        Constraint::Length(8),
    ])
    .areas(area);
    if let Some(problem) = &job.detail {
        paragraph(frame, note, problem);
    }
    if let Some(done) = done {
        let color = theme::job_look(job.state).color;
        frame.render_widget(progress_bar(bar.width, done, color), bar);
    }

    let mut summary = format!("  {}", job.state);
    if status.progress.is_some() {
        summary = format!(
            "{summary}  {}  down {}  up {}",
            percent(status),
            speed(status, |progress| progress.bytes_per_second),
            speed(status, |progress| progress.upload_bytes_per_second)
        );
    }
    let title_room =
        usize::from(area.width.saturating_sub(TITLE_EDGES)).saturating_sub(summary.len());
    let title = format!("{}{summary}", fit(&job_name(status), title_room));
    let block = panel(&title);
    if job.files.is_empty() {
        let empty = wrapped(vec!["No file list yet.".into()]).block(block);
        frame.render_widget(empty, list);
        return;
    }
    let name = name_width(list, &[FILE_STATE, 10]);
    let rows = job.files.iter().map(|file| {
        Row::new([
            theme::file_look(&file.state).line(),
            size(file.size).into(),
            fit(&shown(&file.path.join("/")), name).into(),
        ])
    });
    let table = Table::new(rows, columns(&[FILE_STATE, 10, name as u16])).block(block);
    selectable(frame, regions, list, table, row);

    let lines = job
        .files
        .get(row)
        .map_or_else(Vec::new, |file| file_detail(file, inner_width(detail)));
    let selected = wrapped(lines).block(panel("Selected file"));
    frame.render_widget(selected, detail);
}

fn file_detail(file: &JobFile, width: usize) -> Vec<Line<'static>> {
    let mut lines = vec![theme::file_look(&file.state).line()];
    lines.extend(folded(
        &format!("File: {}", shown(&file.path.join("/"))),
        width,
        2,
    ));
    match &file.state {
        FileState::Pending => {}
        FileState::Clean { path } | FileState::Released { path } => {
            let target = shown(&path.display().to_string());
            lines.extend(folded(&format!("Moved to: {target}"), width, 3));
        }
        FileState::Held { reason, detail } => {
            if !reason.releasable() {
                lines[0].push_span(", can never be released");
            }
            lines.push(format!("Why: {}", fit(&shown(detail), width * 2)).into());
        }
    }
    lines
}

fn text(frame: &mut Frame, area: Rect, title: &str, lines: Vec<Line<'_>>) {
    frame.render_widget(wrapped(lines).block(panel(title)), area);
}

fn wrapped(lines: Vec<Line<'_>>) -> Paragraph<'_> {
    Paragraph::new(lines).wrap(Wrap { trim: false })
}

/// A message in a fixed space.
fn paragraph(frame: &mut Frame, area: Rect, message: &str) {
    let lines = folded(
        &shown(message),
        usize::from(area.width),
        usize::from(area.height),
    );
    frame.render_widget(Paragraph::new(lines), area);
}

fn selectable(frame: &mut Frame, regions: &mut Regions, area: Rect, table: Table<'_>, row: usize) {
    let table = table
        .row_highlight_style(Style::new().bg(theme::SELECTED).bold())
        .highlight_symbol(MARK);
    let mut state = TableState::default().with_selected(row);
    frame.render_stateful_widget(table, area, &mut state);
    regions.on_wheel(area);
}

fn columns(widths: &[u16]) -> Vec<Constraint> {
    widths.iter().copied().map(Constraint::Length).collect()
}

/// What is left for the name column of a bordered, selectable table.
fn name_width(area: Rect, others: &[u16]) -> usize {
    // One space between columns.
    let fixed: u16 = others.iter().map(|width| width + 1).sum();
    usize::from(
        area.width
            .saturating_sub(BORDERS + MARK.len() as u16 + fixed),
    )
}

fn inner_width(area: Rect) -> usize {
    usize::from(area.width.saturating_sub(BORDERS))
}

fn job_name(status: &JobStatus) -> String {
    let name = status.job.name.as_deref();
    name.map_or_else(|| "(name not known yet)".to_owned(), shown)
}

fn percent_done(progress: Progress) -> u64 {
    progress.done_bytes.saturating_mul(100) / progress.total_bytes.max(1)
}

fn percent(status: &JobStatus) -> String {
    match (status.progress, status.job.state) {
        (Some(progress), _) => format!("{}%", percent_done(progress)),
        (None, JobState::Checking | JobState::Done | JobState::Held) => "100%".to_owned(),
        (None, _) => "-".to_owned(),
    }
}

fn speed(status: &JobStatus, direction: impl Fn(Progress) -> u64) -> String {
    status.progress.map_or_else(
        || "-".to_owned(),
        |progress| format!("{}/s", size(direction(progress))),
    )
}

#[cfg(test)]
mod tests;
