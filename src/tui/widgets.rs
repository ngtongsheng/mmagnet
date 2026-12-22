//! Drawing pieces that the screens share.

use ratatui::Frame;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::{Constraint, Layout, Margin, Rect};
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

pub fn panel(title: &str) -> Block<'static> {
    let title = Line::from(format!(" {title} ")).fg(theme::TEXT).bold();
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(theme::LINE)
        .title(title)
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
    let mut line = Line::from(format!("  {}", button.label));
    if hints {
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

/// A row of buttons at the right end of the area. The key hints go first if there is no room.
fn button_row(
    frame: &mut Frame,
    regions: &mut Regions,
    area: Rect,
    buttons: &[Button],
    focus: Option<usize>,
) {
    let hints = row_width(buttons, true) <= area.width;
    let mut x = area.right() - row_width(buttons, hints).min(area.width);
    for (index, button) in buttons.iter().enumerate() {
        let width = row_width(std::slice::from_ref(button), hints);
        let place = Rect::new(x, area.y, width, 1).intersection(area);
        let hovered = regions.hovers(place);
        let line = button_line(button, hints, focus == Some(index), hovered);
        frame.render_widget(line, place);
        regions.on_click(place, button.action);
        x = x.saturating_add(width + 1);
    }
}

/// Draws the modal over the finished screen, which stops reacting to the mouse.
pub fn modal(frame: &mut Frame, regions: &mut Regions, modal: &Modal) {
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
    let tick_height = if modal.tick_box.is_some() { 2 } else { 0 };
    let text_height = u16::try_from(lines.len()).unwrap_or(u16::MAX);
    // Two borders, a blank row above and below the text, and the buttons.
    let height = text_height.saturating_add(tick_height + 5);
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
    let [_, text, tick, _, buttons] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Fill(1),
        Constraint::Length(tick_height),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(area.inner(Margin::new(MODAL_EDGES / 2, 1)));
    frame.render_widget(Paragraph::new(lines), text);
    if let Some(tick_box) = &modal.tick_box {
        let row = Rect::new(tick.x, tick.bottom().saturating_sub(1), tick.width, 1);
        let row = row.intersection(tick);
        let mark = if tick_box.ticked { "[x]" } else { "[ ]" };
        let label = fit(&shown(&tick_box.label), text_width.saturating_sub(4));
        let mut style = Style::new();
        if modal.focused_button().is_none() {
            style = style.fg(theme::ACCENT).bold();
        } else if regions.hovers(row) {
            style = style.bg(theme::HOVERED);
        }
        frame.render_widget(Line::from(format!("{mark} {label}")).style(style), row);
        regions.on_click(row, Action::ToggleTick);
    }
    button_row(
        frame,
        regions,
        buttons,
        &modal.buttons,
        modal.focused_button(),
    );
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
