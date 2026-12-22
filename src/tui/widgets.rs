//! Drawing pieces that the screens share.

use std::cell::Cell;

use ratatui::Frame;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::{Alignment, Constraint, Layout, Margin, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Clear, Paragraph};

use super::clicks::Regions;
use super::input::Action;
use super::modal::{Button, Modal};
use super::text::{fit, folded, shown};
use super::theme;

const MODAL_WIDTH: u16 = 64;
/// Border and space on both sides of the text in a modal.
const MODAL_EDGES: u16 = 6;
const PROBLEM_ROWS: usize = 3;

pub fn panel(title: &str) -> Block<'static> {
    let title = Line::from(format!(" {title} ")).fg(theme::TEXT).bold();
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(theme::LINE)
        .title(title)
}

/// The first visible item of a list. It is kept from one frame to the next, so that rows do not move
/// under the mouse.
#[derive(Debug, Default)]
pub struct Scroll(Cell<usize>);

impl Scroll {
    /// Moves no further than it takes to show the selected item.
    pub fn follow(&self, selected: usize, len: usize, visible: usize) -> usize {
        let lowest = (selected + 1).saturating_sub(visible);
        let top = self.0.get().max(lowest).min(selected);
        let top = top.min(len.saturating_sub(visible));
        self.0.set(top);
        top
    }
}

/// Marks a row of a list that is selected or under the mouse. Call it before drawing the text.
pub fn highlight(frame: &mut Frame, regions: &Regions, area: Rect, selected: bool) {
    let back = if selected {
        theme::SELECTED
    } else if regions.hovers(area) {
        theme::MODAL
    } else {
        return;
    };
    frame.buffer_mut().set_style(area, Style::new().bg(back));
    if selected {
        for row in area.rows() {
            let mark = Rect { width: 1, ..row };
            frame.render_widget(Span::styled("▌", theme::ACCENT), mark);
        }
    }
}

pub fn progress_bar(width: u16, percent: u64, color: Color) -> Line<'static> {
    let width = usize::from(width);
    let percent = usize::try_from(percent.min(100)).unwrap_or(100);
    let filled = (width * percent + 50) / 100;
    Line::from_iter([
        Span::styled("━".repeat(filled), color),
        Span::styled("━".repeat(width - filled), theme::LINE),
    ])
}

fn hint(key: KeyCode) -> String {
    match key {
        KeyCode::Esc => "Esc".to_owned(),
        KeyCode::Enter => "⏎".to_owned(),
        KeyCode::Char(c) => c.to_string(),
        _ => String::new(),
    }
}

fn button_line(button: &Button, hints: bool, focused: bool, hovered: bool) -> Line<'static> {
    let (text, back) = match (focused, button.danger) {
        (true, true) => (theme::ON_FOCUS, theme::BAD),
        (true, false) => (theme::ON_FOCUS, theme::ACCENT),
        (false, danger) => (
            if danger { theme::BAD } else { theme::TEXT },
            if hovered {
                theme::HOVERED
            } else {
                theme::BUTTON
            },
        ),
    };
    let disabled = button.action == Action::Nothing;
    let text = if disabled { theme::DIM } else { text };
    let mut line = Line::from(format!("  {}", button.label));
    if hints && !disabled {
        let color = if focused { text } else { theme::ACCENT };
        line.push_span(Span::styled(format!(" {}", hint(button.key)), color));
    }
    line.push_span("  ");
    line.style(Style::new().fg(text).bg(back).bold())
}

fn row_width(buttons: &[Button], hints: bool) -> u16 {
    let widths = buttons
        .iter()
        .map(|button| button_line(button, hints, false, false).width() + 1);
    let width = widths.sum::<usize>().saturating_sub(1);
    u16::try_from(width).unwrap_or(u16::MAX)
}

/// A row of buttons at one end of the area. The key hints go first if there is no room.
pub fn button_row(
    frame: &mut Frame,
    regions: &mut Regions,
    area: Rect,
    buttons: &[Button],
    focus: Option<usize>,
    align: Alignment,
) {
    let hints = row_width(buttons, true) <= area.width;
    let mut x = match align {
        Alignment::Right => area.right() - row_width(buttons, hints).min(area.width),
        _ => area.x,
    };
    for (index, button) in buttons.iter().enumerate() {
        let width = row_width(std::slice::from_ref(button), hints);
        let place = Rect::new(x, area.y, width, 1).intersection(area);
        let enabled = button.action != Action::Nothing;
        let hovered = enabled && regions.hovers(place);
        let line = button_line(button, hints, focus == Some(index), hovered);
        frame.render_widget(line, place);
        if enabled {
            regions.on_click(place, button.action);
        }
        x = x.saturating_add(width + 1);
    }
}

/// Draws the modal over the finished screen, which stops reacting to the mouse. `problem` is what
/// went wrong with the last try.
pub fn modal(frame: &mut Frame, regions: &mut Regions, modal: &Modal, problem: Option<&str>) {
    list_modal(frame, regions, modal, problem, 0);
}

/// A modal with room for a list under the field. Returns that room: `list_rows` rows, or fewer in a
/// small window.
pub fn list_modal(
    frame: &mut Frame,
    regions: &mut Regions,
    modal: &Modal,
    problem: Option<&str>,
    list_rows: usize,
) -> Rect {
    dim(frame);
    regions.clear();

    let screen = frame.area();
    let width = MODAL_WIDTH.min(screen.width.saturating_sub(4));
    let text_width = usize::from(width.saturating_sub(MODAL_EDGES));
    let lines: Vec<Line> = modal
        .passages
        .iter()
        .flat_map(|passage| {
            folded(&shown(&passage.text), text_width, passage.rows)
                .into_iter()
                .map(|line| line.style(passage.style))
        })
        .collect();
    let problem = problem.map_or_else(Vec::new, |problem| {
        folded(&shown(problem), text_width, PROBLEM_ROWS)
    });
    // A blank row and the tick boxes or the field itself.
    let rows = modal.tick_boxes.len() + usize::from(modal.field.is_some());
    let rows = u16::try_from(rows).unwrap_or(u16::MAX);
    let extra_height = if rows > 0 { rows + 1 } else { 0 };
    let problem_height = u16::try_from(problem.len()).unwrap_or(u16::MAX);
    let text_height = u16::try_from(lines.len()).unwrap_or(u16::MAX);
    // Two borders, a blank row above and below the text, and the buttons.
    let height = text_height.saturating_add(extra_height + problem_height + 5);
    // A blank row above the list. One row of the window stays free above and below the modal.
    let room = screen.height.saturating_sub(height.saturating_add(3));
    let list_rows = u16::try_from(list_rows).unwrap_or(u16::MAX).min(room);
    let list_height = if list_rows > 0 { list_rows + 1 } else { 0 };
    let height = height.saturating_add(list_height);
    let area = screen.centered(Constraint::Length(width), Constraint::Length(height));

    let danger = modal.buttons.iter().any(|button| button.danger);
    let border = if danger { theme::BAD } else { theme::ACCENT };
    let block = panel(modal.title)
        .border_style(border)
        .style(Style::new().fg(theme::TEXT).bg(theme::MODAL));
    // A wide character that reaches under the modal would hide its border.
    for y in area.top()..area.bottom() {
        if let Some(cell) = frame.buffer_mut().cell_mut((area.x.wrapping_sub(1), y))
            && Span::raw(cell.symbol()).width() > 1
        {
            cell.set_symbol(" ");
        }
    }
    frame.render_widget(Clear, area);
    frame.render_widget(block, area);

    // In a small terminal the text gives way, not the buttons.
    let [_, text, extra, list, below, _, buttons] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Fill(1),
        Constraint::Length(extra_height),
        Constraint::Length(list_height),
        Constraint::Length(problem_height),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(area.inner(Margin::new(MODAL_EDGES / 2, 1)));
    frame.render_widget(Paragraph::new(lines), text);
    frame.render_widget(Paragraph::new(problem).fg(theme::BAD), below);
    let row = Rect::new(extra.x, extra.bottom().saturating_sub(1), extra.width, 1);
    let row = row.intersection(extra);
    if let Some(field) = &modal.field {
        let cursor = if modal.focused_button().is_none() {
            "▏"
        } else {
            ""
        };
        let (before, after) = field.window(text_width.saturating_sub(3));
        let style = Style::new().bg(theme::ON_FOCUS);
        let line = Line::from(format!(" {before}{cursor}{after}"));
        frame.render_widget(line.style(style), row);
    }
    tick_boxes(frame, regions, extra, modal, text_width);
    // In the field, the button that Enter presses is lit.
    let in_field = modal.field.is_some().then_some(1);
    button_row(
        frame,
        regions,
        buttons,
        &modal.buttons,
        modal.focused_button().or(in_field),
        Alignment::Right,
    );
    Rect {
        y: list.y.saturating_add(1),
        height: list.height.saturating_sub(1),
        ..list
    }
}

/// The boxes take the last rows of the area, one each.
fn tick_boxes(
    frame: &mut Frame,
    regions: &mut Regions,
    area: Rect,
    modal: &Modal,
    text_width: usize,
) {
    let count = u16::try_from(modal.tick_boxes.len()).unwrap_or(u16::MAX);
    let rows = area.bottom().saturating_sub(count)..;
    for ((index, tick_box), y) in modal.tick_boxes.iter().enumerate().zip(rows) {
        let row = Rect::new(area.x, y, area.width, 1).intersection(area);
        let mark = if tick_box.ticked { "[x]" } else { "[ ]" };
        let label = fit(&shown(&tick_box.label), text_width.saturating_sub(4));
        let mut style = Style::new();
        if modal.focused_box() == Some(index) {
            style = style.fg(theme::ACCENT).bold();
        } else if regions.hovers(row) {
            style = style.bg(theme::HOVERED);
        }
        frame.render_widget(Line::from(format!("{mark} {label}")).style(style), row);
        regions.on_click(row, Action::ToggleTick(index));
    }
}

fn dim(frame: &mut Frame) {
    for cell in &mut frame.buffer_mut().content {
        cell.fg = theme::BEHIND;
        if cell.bg != theme::BACKGROUND {
            cell.bg = theme::BEHIND_FILLED;
        }
        cell.modifier = Modifier::empty();
    }
}
