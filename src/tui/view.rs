//! Draws the screen. Every name, path and message goes through `printable` on its way out, because
//! torrents come from strangers.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph, Row, Table, TableState, Wrap};
use rsmagnet::text::{printable, size};
use rsmagnet::worker::ipc::{JobStatus, Progress};
use rsmagnet::worker::queue::{FileState, JobFile, JobState};

use super::app::{App, Picker, Release, Screen};

const VPN_WARNING: &str = "no VPN: your IP is visible to peers";
/// The two borders of a block.
const BORDERS: u16 = 2;
/// The selection mark in front of a table row.
const MARK: &str = "> ";

pub fn draw(frame: &mut Frame, app: &App) {
    let [body, message, warning, keys] = Layout::vertical([
        Constraint::Min(0),
        Constraint::Length(2),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(frame.area());

    match &app.screen {
        Screen::Queue => queue(frame, body, app),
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
        Screen::Picker(picker) => file_picker(frame, body, picker),
        Screen::Job { id, row } => {
            if let Some(status) = app.job(id) {
                job(frame, body, status, *row);
            }
        }
        Screen::ConfirmRelease(release) => confirm_release(frame, body, release),
        Screen::ConfirmCancel { id, .. } => confirm_cancel(frame, body, id, app.job(id)),
    }

    if let Some(problem) = app.notice.as_ref().or(app.link_error.as_ref()) {
        paragraph(frame, message, problem);
    }
    frame.render_widget(Line::from(VPN_WARNING).bold(), warning);
    frame.render_widget(Line::from(footer(app)), keys);
}

fn footer(app: &App) -> String {
    let mut keys: Vec<&str> = match &app.screen {
        Screen::Queue => vec!["↑↓ move", "Enter files", "a add"],
        Screen::Add { .. } => vec!["Enter list files", "Esc back", "Ctrl+C quit"],
        Screen::Loading { .. } => vec!["Esc back", "Ctrl+C quit"],
        Screen::Picker(_) => vec!["↑↓ move", "Space toggle", "Enter download", "Esc back"],
        Screen::Job { .. } => vec!["↑↓ move"],
        Screen::ConfirmRelease(_) => vec!["y release", "any other key keeps it held"],
        Screen::ConfirmCancel { .. } => vec!["y cancel the job", "any other key goes back"],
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

fn queue(frame: &mut Frame, area: Rect, app: &App) {
    let block = Block::bordered().title("Queue");
    if app.jobs.is_empty() {
        let empty = wrapped(vec!["No jobs. Press a to add one.".into()]).block(block);
        frame.render_widget(empty, area);
        return;
    }
    let widths = [11, 5, 12, 12];
    let name = name_width(area, &widths);
    let rows = app.jobs.iter().map(|status| {
        Row::new([
            fit(&job_name(status), name),
            status.job.state.to_string(),
            percent(status),
            speed(status, |progress| progress.bytes_per_second),
            speed(status, |progress| progress.upload_bytes_per_second),
        ])
    });
    let table = Table::new(rows, columns(&[name as u16, 11, 5, 12, 12]))
        .header(Row::new(["Name", "State", "Done", "Down", "Up"]).bold())
        .block(block);
    selectable(frame, area, table, app.selected);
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

fn file_picker(frame: &mut Frame, area: Rect, picker: &Picker) {
    let [list, detail] = Layout::vertical([Constraint::Min(3), Constraint::Length(6)]).areas(area);
    let files = &picker.preview.files;
    let picked = files.iter().zip(&picker.picked).filter(|(_, p)| **p);
    let (count, bytes) = picked.fold((0, 0_u64), |(count, bytes), (file, _)| {
        (count + 1, bytes.saturating_add(file.size))
    });
    let summary = format!(" - {count} of {} picked, {}", files.len(), size(bytes));
    let title_room = usize::from(area.width.saturating_sub(BORDERS)).saturating_sub(summary.len());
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
    let table =
        Table::new(rows, columns(&[3, 10, name as u16, 12])).block(Block::bordered().title(title));
    selectable(frame, list, table, picker.row);

    let mut lines = Vec::new();
    if let Some(file) = files.get(picker.row) {
        lines = folded(&shown(&file.path.join("/")), inner_width(detail), 2);
        if !file.allowlisted {
            lines.push("Not on the allowlist: it stays in quarantine until you release it.".into());
        }
    }
    let selected = wrapped(lines).block(Block::bordered().title("Selected file"));
    frame.render_widget(selected, detail);
}

fn job(frame: &mut Frame, area: Rect, status: &JobStatus, row: usize) {
    let job = &status.job;
    let note_height = if job.detail.is_some() { 2 } else { 0 };
    let [note, list, detail] = Layout::vertical([
        Constraint::Length(note_height),
        Constraint::Min(3),
        Constraint::Length(8),
    ])
    .areas(area);
    if let Some(problem) = &job.detail {
        paragraph(frame, note, problem);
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
    let title_room = usize::from(area.width.saturating_sub(BORDERS)).saturating_sub(summary.len());
    let title = format!("{}{summary}", fit(&job_name(status), title_room));
    let block = Block::bordered().title(title);
    if job.files.is_empty() {
        let empty = wrapped(vec!["No file list yet.".into()]).block(block);
        frame.render_widget(empty, list);
        return;
    }
    let name = name_width(list, &[21, 10]);
    let rows = job.files.iter().map(|file| {
        Row::new([
            verdict(file),
            size(file.size),
            fit(&shown(&file.path.join("/")), name),
        ])
    });
    let table = Table::new(rows, columns(&[21, 10, name as u16])).block(block);
    selectable(frame, list, table, row);

    let lines = job
        .files
        .get(row)
        .map_or_else(Vec::new, |file| file_detail(file, inner_width(detail)));
    let selected = wrapped(lines).block(Block::bordered().title("Selected file"));
    frame.render_widget(selected, detail);
}

fn verdict(file: &JobFile) -> String {
    match &file.state {
        FileState::Pending => "pending".to_owned(),
        FileState::Clean { .. } => "clean".to_owned(),
        FileState::Released { .. } => "released".to_owned(),
        FileState::Held { reason, .. } => format!("held: {reason}"),
    }
}

fn file_detail(file: &JobFile, width: usize) -> Vec<Line<'static>> {
    let mut lines = vec![Line::from(verdict(file))];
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

fn confirm_release(frame: &mut Frame, area: Rect, release: &Release) {
    let width = inner_width(area);
    let (reason, detail) = match &release.file.state {
        FileState::Held { reason, detail } => (reason.to_string(), shown(detail)),
        _ => (String::new(), String::new()),
    };
    // The reason comes first, so no name can push it off the screen.
    let mut lines = vec![Line::from(format!("Held as: {reason}")).bold(), "".into()];
    let path = shown(&release.file.path.join("/"));
    lines.extend(folded(&format!("File: {path}"), width, 5));
    lines.extend([
        "".into(),
        format!("Why: {}", fit(&detail, width * 4)).into(),
        "".into(),
        "Releasing moves it out of quarantine into your output folder.".into(),
        "Press y to release it. Any other key keeps it held.".into(),
    ]);
    text(frame, area, "Release this file?", lines);
}

fn confirm_cancel(frame: &mut Frame, area: Rect, id: &str, status: Option<&JobStatus>) {
    let name = status.map_or_else(String::new, job_name);
    text(
        frame,
        area,
        "Cancel this job?",
        vec![
            format!("Job {id}: {}", fit(&name, inner_width(area) * 5)).into(),
            "".into(),
            "What is downloaded stays in quarantine.".into(),
            "Press y to cancel the job. Any other key goes back.".into(),
        ],
    );
}

fn text(frame: &mut Frame, area: Rect, title: &str, lines: Vec<Line<'_>>) {
    frame.render_widget(wrapped(lines).block(Block::bordered().title(title)), area);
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

/// Breaks text into at most `rows` lines at any character, so that nothing is lost at the edges: the
/// middle is cut out if it does not fit.
fn folded(text: &str, width: usize, rows: usize) -> Vec<Line<'static>> {
    // A wide character can leave the last column of a row unused.
    let cut = fit(text, (width * rows).saturating_sub(rows));
    let mut rest = cut.as_str();
    let mut lines = Vec::new();
    while !rest.is_empty() && lines.len() < rows {
        let line = leading(rest.chars(), width);
        if line.is_empty() {
            break;
        }
        rest = &rest[line.len()..];
        lines.push(Line::from(line));
    }
    lines
}

fn selectable(frame: &mut Frame, area: Rect, table: Table<'_>, row: usize) {
    let table = table
        .row_highlight_style(Style::new().reversed())
        .highlight_symbol(MARK);
    let mut state = TableState::default().with_selected(row);
    frame.render_stateful_widget(table, area, &mut state);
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

fn percent(status: &JobStatus) -> String {
    match (status.progress, status.job.state) {
        (Some(progress), _) => {
            let percent = progress.done_bytes.saturating_mul(100) / progress.total_bytes.max(1);
            format!("{percent}%")
        }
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

/// Text on one line, without hidden characters. Runs of spaces become one, so none can push the end
/// of a name out of sight.
fn shown(text: &str) -> String {
    printable(&text.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// Cuts from the middle, so the end of a name, where the extension is, stays visible.
fn fit(text: &str, width: usize) -> String {
    if Span::raw(text).width() <= width {
        return text.to_owned();
    }
    let room = width.saturating_sub(1);
    let reversed = leading(text.chars().rev(), room.div_ceil(2));
    let tail: String = reversed.chars().rev().collect();
    let head = leading(text.chars(), room.saturating_sub(Span::raw(&tail).width()));
    format!("{head}…{tail}")
}

/// As many of the characters as fit into `room` columns.
fn leading(chars: impl Iterator<Item = char>, mut room: usize) -> String {
    let fits = |c: &char| {
        let left = room.checked_sub(Span::raw(c.to_string()).width());
        room = left.unwrap_or(0);
        left.is_some()
    };
    chars.take_while(fits).collect()
}

#[cfg(test)]
mod tests;
