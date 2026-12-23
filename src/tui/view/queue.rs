//! The list of jobs, two lines each.

use ratatui::Frame;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;
use ratatui::style::{Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use rsmagnet::text::size;
use rsmagnet::worker::ipc::JobStatus;

use super::super::app::App;
use super::super::clicks::Regions;
use super::super::input::Action;
use super::super::modal::Button;
use super::super::text::{fit, shown};
use super::super::theme;
use super::super::widgets::{buttons_fit, highlight, panel, progress_bar};
use super::{
    View, cell, delete_button, files_button, job_name, pause_button, percent, speeds, vpn,
};

/// Two lines and a blank one.
const PITCH: u16 = 3;
/// The columns of a job state, symbol included.
const STATE: u16 = 13;
/// The columns of one speed and of both.
const DOWN: u16 = 14;
const DOWN_AND_UP: u16 = 30;
const LONGEST_BAR: u16 = 40;
/// Percent, size, file count and the spaces around them.
const FIGURES: u16 = 31;
const SHORTEST_BAR: u16 = 10;

pub(super) fn draw(frame: &mut Frame, regions: &mut Regions, area: Rect, app: &App) -> View {
    let totals = app.jobs.iter().filter_map(|status| status.progress);
    let (down, up) = totals.fold((0_u64, 0_u64), |(down, up), progress| {
        (
            down.saturating_add(progress.bytes_per_second),
            up.saturating_add(progress.upload_bytes_per_second),
        )
    });
    let [down, up] = speeds(down, up);
    let block = vpn::titled(
        panel("rsmagnet"),
        app.network.as_ref(),
        [down, up],
        area.width,
    );

    let add = Button {
        label: "Add",
        key: KeyCode::Char('a'),
        danger: false,
        action: Action::StartAdd,
    };
    let settings = Button {
        label: "Settings",
        key: KeyCode::Char('s'),
        danger: false,
        action: Action::OpenSettings,
    };
    let mut buttons = vec![add];
    // A blank row under the border and one above the message.
    let list = Rect {
        y: area.y.saturating_add(1),
        height: area.height.saturating_sub(1),
        ..area
    };
    if app.jobs.is_empty() {
        let empty = Paragraph::new("Nothing here yet. Press a to add a torrent.").fg(theme::DIM);
        frame.render_widget(empty, cell(list, 3, 1, list.width));
        buttons.push(settings);
        return View { block, buttons };
    }
    buttons.push(Button {
        label: "Open",
        key: KeyCode::Enter,
        danger: false,
        action: Action::Open,
    });
    let after_open = buttons.len();
    if app.changeable().is_some() {
        buttons.push(files_button());
    }
    if app.deletable().is_some() {
        buttons.push(delete_button());
    }
    buttons.push(settings);
    if let Some(status) = app.pausable() {
        buttons.insert(after_open, pause_button(status));
        // The button row is a column narrower than the list on each side. In a window too narrow
        // for one button more, the key works without it.
        if !buttons_fit(&buttons, area.width.saturating_sub(2)) {
            buttons.remove(after_open);
        }
    }

    let visible = usize::from((list.height + 1) / PITCH);
    let top = app
        .queue_scroll
        .follow(app.selected, app.jobs.len(), visible);
    regions.on_wheel(list);
    let rows = app.jobs.iter().enumerate().skip(top).take(visible);
    for ((index, status), y) in rows.zip((list.y..).step_by(usize::from(PITCH))) {
        let row = Rect::new(list.x, y, list.width, 2);
        let selected = index == app.selected;
        highlight(frame, regions, row, selected);
        job(frame, row, status, selected);
        regions.on_click(row, Action::ClickRow(index));
    }
    View { block, buttons }
}

/// Name and state above, progress and speed below. The upload speed goes first if there is no room.
fn job(frame: &mut Frame, row: Rect, status: &JobStatus, selected: bool) {
    // The selection mark, a space, and a space at the right end.
    let inner = Rect {
        x: row.x + 2,
        width: row.width.saturating_sub(3),
        ..row
    };
    let width = inner.width;
    let look = theme::job_look(&status.job);
    let name_width = width.saturating_sub(STATE + 1);
    let mut name = Span::raw(fit(&job_name(status), usize::from(name_width)));
    if selected {
        name = name.bold();
    }
    frame.render_widget(name, cell(inner, 0, 0, name_width));
    frame.render_widget(
        look.line(),
        cell(inner, width.saturating_sub(STATE), 0, STATE),
    );

    let done = percent(status);
    // Why it waits now says more than what went wrong before. A download that has progress gives
    // up its bar only for a reason to wait.
    let earlier = status.job.detail.as_ref();
    let earlier = earlier.filter(|_| status.progress.is_none());
    if let Some(problem) = status.waiting.as_ref().or(earlier) {
        let mut line = shown(problem);
        if let Some(done) = status.progress.and(done) {
            line = format!("{done}%  {line}");
        }
        let line = Line::from(fit(&line, usize::from(width))).fg(theme::DIM);
        frame.render_widget(line, cell(inner, 0, 1, width));
        return;
    }
    let speed_width = if width >= SHORTEST_BAR + FIGURES + DOWN_AND_UP {
        DOWN_AND_UP
    } else {
        DOWN
    };
    let bar_width = width.saturating_sub(FIGURES + speed_width).min(LONGEST_BAR);
    let bar = progress_bar(bar_width, done.unwrap_or(0), look.color);
    frame.render_widget(bar, cell(inner, 0, 1, bar_width));

    let done = done.map_or_else(|| "-".to_owned(), |done| format!("{done}%"));
    let mut figures = format!("{done:>4}");
    let files = &status.job.files;
    if !files.is_empty() {
        let bytes = files.iter().map(|file| file.size);
        let bytes = bytes.fold(0, u64::saturating_add);
        let noun = if files.len() == 1 { "file" } else { "files" };
        figures = format!("{figures}  {:<10}  {} {noun}", size(bytes), files.len());
    } else if let Some(progress) = status.progress {
        figures = format!("{figures}  {}", size(progress.total_bytes));
    }
    let figures_width = width.saturating_sub(bar_width + 1);
    let figures = Line::from(figures).style(Style::new().fg(theme::DIM));
    frame.render_widget(figures, cell(inner, bar_width + 1, 1, figures_width));

    if let Some(progress) = status.progress {
        let [down, up] = speeds(progress.bytes_per_second, progress.upload_bytes_per_second);
        let speed = if speed_width == DOWN {
            down
        } else {
            format!("{down}  {up}")
        };
        let place = cell(inner, width.saturating_sub(speed_width), 1, speed_width);
        frame.render_widget(Line::from(speed).right_aligned(), place);
    }
}
