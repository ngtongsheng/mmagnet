//! Draws the screen. Every name, path and message goes through `printable` on its way out, because
//! torrents come from strangers.

mod add;
mod job;
mod picker;
pub mod questions;
mod queue;
mod settings;
mod vpn;

use ratatui::Frame;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::{Alignment, Constraint, Layout, Margin, Rect};
use ratatui::style::{Style, Stylize};
use ratatui::text::Line;
use ratatui::widgets::{Block, Paragraph, Wrap};
use rsmagnet::text::size;
use rsmagnet::worker::ipc::{JobStatus, Progress};
use rsmagnet::worker::queue::JobState;

use super::app::{App, Network, Screen};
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
/// The warning under a lock. The lock cannot tell whether its adapter is a VPN.
const LOCK_WARNING: &str = "peers see your IP if the adapter is no VPN";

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
        too_small(frame, regions, warning_text(app.network.as_ref()));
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
    let warning = Line::from(format!(" ! {} ", warning_text(app.network.as_ref()))).bold();
    let warning_width = u16::try_from(warning.width()).unwrap_or(u16::MAX);
    let hint_room = screen.width.saturating_sub(warning_width.saturating_add(2));
    let hints = Line::from(border_hints(app, hint_room)).fg(theme::DIM);
    frame.render_widget(view.block.title_bottom(hints.right_aligned()), screen);
    let row = buttons.inner(Margin::new(1, 0));
    // The button that Enter presses in the picker is lit.
    let lit = matches!(&app.screen, Screen::Picker(picker) if picker.tree.summary().picked > 0);
    let lit = lit.then(|| view.buttons.len().saturating_sub(1));
    button_row(frame, regions, row, &view.buttons, lit, Alignment::Left);

    // The add dialog shows its own problem.
    let notice = app.notice.as_ref();
    let notice = notice.filter(|_| !matches!(app.screen, Screen::Add(_)));
    if let Some(problem) = notice.or(app.link_error.as_ref()) {
        paragraph(frame, message.inner(Margin::new(2, 0)), problem);
    }
    add::draw(frame, regions, app);
    settings::draw(frame, regions, app);
    vpn::draw(frame, regions, app);
    if let Some(dialog) = &app.dialog {
        modal(frame, regions, &dialog.modal, None);
    }
    // Last, so that neither a notice nor a modal ever hides or dims it.
    let bottom = Rect::new(1, screen.bottom() - 1, screen.width - 2, 1);
    let place = Rect {
        width: warning_width.min(bottom.width),
        ..bottom
    };
    frame.render_widget(warning.style(Style::new().fg(theme::TEXT)), place);
}

/// A worker that says nothing may have no lock, so only a known one changes the warning.
fn warning_text(network: Option<&Network>) -> &'static str {
    match network {
        Some(Network::Known(status)) if status.vpn_adapter.is_some() => LOCK_WARNING,
        _ => VPN_WARNING,
    }
}

fn too_small(frame: &mut Frame, regions: &mut Regions, warning: &'static str) {
    regions.blind();
    let lines = vec![
        Line::from(format!("Enlarge the window to {MIN_WIDTH}x{MIN_HEIGHT}.")),
        Line::from(warning).bold(),
    ];
    let request = Paragraph::new(lines).wrap(Wrap { trim: false });
    frame.render_widget(request, frame.area());
}

/// The keys that no button names. The first ones go if there is no room beside the warning.
fn border_hints(app: &App, room: u16) -> String {
    let mut hints: Vec<&str> = match app.screen {
        Screen::Picker(_) => vec!["↑↓ move", "←→ fold", "Space tick"],
        Screen::Queue => vec!["v VPN lock", "q quit"],
        _ => Vec::new(),
    };
    while !hints.is_empty() {
        let line = format!(" {} ", hints.join("  "));
        if Line::from(line.as_str()).width() <= usize::from(room) {
            return line;
        }
        hints.remove(0);
    }
    String::new()
}

fn files_button() -> Button {
    Button {
        label: "Files",
        key: KeyCode::Char('f'),
        danger: false,
        action: Action::ChangeFiles,
    }
}

fn pause_button(status: &JobStatus) -> Button {
    Button {
        label: if status.job.paused.is_some() {
            "Resume"
        } else {
            "Pause"
        },
        key: KeyCode::Char('p'),
        danger: false,
        action: Action::TogglePause,
    }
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
