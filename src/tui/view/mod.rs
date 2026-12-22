//! Draws the screen. Every name, path and message goes through `printable` on its way out, because
//! torrents come from strangers.

mod add;
mod job;
mod picker;
pub mod questions;
mod queue;

use ratatui::Frame;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::{Alignment, Constraint, Layout, Margin, Rect};
use ratatui::style::{Style, Stylize};
use ratatui::text::Line;
use ratatui::widgets::{Block, Paragraph, Wrap};
use rsmagnet::text::size;
use rsmagnet::worker::ipc::{JobStatus, Progress};
use rsmagnet::worker::queue::JobState;

use super::app::{App, Screen};
use super::clicks::Regions;
use super::input::Action;
use super::modal::Button;
use super::text::{folded, shown};
use super::theme;
use super::widgets::{button_row, modal};

/// Below this the screens do not fit.
const MIN_WIDTH: u16 = 60;
const MIN_HEIGHT: u16 = 20;
const VPN_WARNING: &str = "no VPN: your IP is visible to peers";

/// What one screen puts around its content.
struct View {
    /// The border and titles around the whole window.
    block: Block<'static>,
    buttons: Vec<Button>,
}

/// Records in `regions` what reacts to the mouse.
pub fn draw(frame: &mut Frame, app: &App, regions: &mut Regions) {
    regions.clear();
    let screen = frame.area();
    let base = Style::new().fg(theme::TEXT).bg(theme::BACKGROUND);
    frame.buffer_mut().set_style(screen, base);
    if screen.width < MIN_WIDTH || screen.height < MIN_HEIGHT {
        too_small(frame, regions);
        return;
    }
    let [content, message, buttons, _] = Layout::vertical([
        Constraint::Min(0),
        Constraint::Length(2),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(screen.inner(Margin::new(1, 1)));

    let view = match &app.screen {
        Screen::Picker(picker) => picker::draw(frame, regions, content, picker),
        Screen::Job { id, row } => match app.job(id) {
            Some(status) => job::draw(frame, regions, content, app, status, *row),
            None => queue::draw(frame, regions, content, app),
        },
        _ => queue::draw(frame, regions, content, app),
    };
    let hints = Line::from(border_hints(app)).fg(theme::DIM);
    frame.render_widget(view.block.title_bottom(hints.right_aligned()), screen);
    let row = buttons.inner(Margin::new(1, 0));
    button_row(frame, regions, row, &view.buttons, None, Alignment::Left);

    // The add dialog shows its own problem.
    let notice = app.notice.as_ref();
    let notice = notice.filter(|_| !matches!(app.screen, Screen::Add(_)));
    if let Some(problem) = notice.or(app.link_error.as_ref()) {
        paragraph(frame, message.inner(Margin::new(2, 0)), problem);
    }
    add::draw(frame, regions, app);
    if let Some(dialog) = &app.dialog {
        modal(frame, regions, &dialog.modal, None);
    }
    // Last, so that neither a notice nor a modal ever hides or dims it.
    let warning = Line::from(format!(" ! {VPN_WARNING} ")).bold();
    let bottom = Rect::new(1, screen.bottom() - 1, screen.width - 2, 1);
    let warning_width = u16::try_from(warning.width()).unwrap_or(u16::MAX);
    let place = Rect {
        width: warning_width.min(bottom.width),
        ..bottom
    };
    frame.render_widget(warning.style(Style::new().fg(theme::TEXT)), place);
}

fn too_small(frame: &mut Frame, regions: &mut Regions) {
    regions.blind();
    let lines = vec![
        Line::from(format!("Enlarge the window to {MIN_WIDTH}x{MIN_HEIGHT}.")),
        Line::from(VPN_WARNING).bold(),
    ];
    let request = Paragraph::new(lines).wrap(Wrap { trim: false });
    frame.render_widget(request, frame.area());
}

/// The keys that no button names.
fn border_hints(app: &App) -> String {
    let mut hints: Vec<&str> = Vec::new();
    if matches!(app.screen, Screen::Picker(_)) {
        hints.extend(["↑↓ move", "Space toggle"]);
    }
    if matches!(app.screen, Screen::Queue) {
        hints.push("q quit");
    }
    if hints.is_empty() {
        return String::new();
    }
    format!(" {} ", hints.join("  "))
}

fn delete_button() -> Button {
    Button {
        label: "Delete",
        key: KeyCode::Char('d'),
        danger: true,
        action: Action::AskDelete,
    }
}

/// A message in a fixed space.
fn paragraph(frame: &mut Frame, area: Rect, message: &str) {
    let lines = folded(
        &shown(message),
        usize::from(area.width),
        usize::from(area.height),
    );
    frame.render_widget(Paragraph::new(lines).fg(theme::ACCENT), area);
}

/// One row of `area`, `width` columns from column `x` of it, cut at its edges.
fn cell(area: Rect, x: u16, y: u16, width: u16) -> Rect {
    let place = Rect::new(area.x.saturating_add(x), area.y.saturating_add(y), width, 1);
    place.intersection(area)
}

fn job_name(status: &JobStatus) -> String {
    let name = status.job.name.as_deref();
    name.map_or_else(|| "(name not known yet)".to_owned(), shown)
}

/// `None` if nothing says how far the job is.
fn percent(status: &JobStatus) -> Option<u64> {
    let done =
        |progress: Progress| progress.done_bytes.saturating_mul(100) / progress.total_bytes.max(1);
    let complete = matches!(
        status.job.state,
        JobState::Checking | JobState::Done | JobState::Held
    );
    status.progress.map(done).or(complete.then_some(100))
}

/// Download and upload speed.
fn speeds(down: u64, up: u64) -> [String; 2] {
    [format!("↓ {}/s", size(down)), format!("↑ {}/s", size(up))]
}

#[cfg(test)]
mod tests;
